//! Brings a whole config in: an exported one, or a backup.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::Serialize;
use serde_json::Value as Json;
use ts_rs::TS;

use crate::config_tree::{ListEntry, LoadedConfig, can_replace, resolve, unreadable};
use crate::editor::json_of;
use crate::export::relative;
use crate::mentions::names_file;
use crate::message::{AppMessage, MessageCode};
use crate::save::FileChange;
use crate::schema::Schema;
use crate::state::same_value;

pub mod includes;
pub mod merge;
pub mod replace;
pub mod run;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Difference {
    pub path: Vec<String>,
    /// None when nothing sets it.
    pub before: Option<Json>,
    pub after: Option<Json>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ListDifference {
    pub list: Vec<String>,
    pub added: Vec<Json>,
    pub removed: Vec<Json>,
    /// The entries that stay are in another order.
    pub reordered: bool,
}

/// The values that win, as the files say them. Lists aren't among them.
pub fn values_of(config: &LoadedConfig) -> BTreeMap<Vec<String>, Json> {
    let files: BTreeMap<&Path, Json> =
        config.texts.iter().filter_map(|(path, text)| Some((path.as_path(), json_of(text)?))).collect();
    let value = |file: &str, path: &[String]| {
        path.iter().try_fold(files.get(Path::new(file))?, |value, key| value.get(key.as_str())).cloned()
    };
    let origins = config.tree.origins.iter();
    origins.filter_map(|origin| Some((origin.path.clone(), value(&origin.file, &origin.path)?))).collect()
}

/// What changes from one config to the other.
pub fn differences(before: Option<&LoadedConfig>, after: &LoadedConfig) -> (Vec<Difference>, Vec<ListDifference>) {
    let old = before.map(values_of).unwrap_or_default();
    let new = values_of(after);
    let paths: BTreeSet<&Vec<String>> = old.keys().chain(new.keys()).collect();
    let values = paths.into_iter().filter_map(|path| {
        let (before, after) = (old.get(path), new.get(path));
        let is_same = matches!((before, after), (Some(a), Some(b)) if same_value(a, b));
        (!is_same).then(|| Difference { path: path.clone(), before: before.cloned(), after: after.cloned() })
    });

    let old = before.map(lists_of).unwrap_or_default();
    let new = lists_of(after);
    let lists: BTreeSet<&Vec<String>> = old.keys().chain(new.keys()).collect();
    let none = Vec::new();
    let lists = lists.into_iter().filter_map(|list| {
        let (old, new) = (old.get(list).unwrap_or(&none), new.get(list).unwrap_or(&none));
        let (added, kept) = beyond(new, old);
        let (removed, was) = beyond(old, new);
        let reordered = !kept.iter().zip(&was).all(|(a, b)| same_value(a, b));
        let is_same = added.is_empty() && removed.is_empty() && !reordered;
        (!is_same).then(|| ListDifference { list: list.clone(), added, removed, reordered })
    });
    (values.collect(), lists.collect())
}

fn lists_of(config: &LoadedConfig) -> BTreeMap<Vec<String>, Vec<Json>> {
    let mut lists: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for entry in &config.tree.entries {
        lists.entry(entry.list.clone()).or_default().push(entry.value.clone());
    }
    lists
}

/// The entries without a counterpart among the others, and those with one.
fn beyond(entries: &[Json], others: &[Json]) -> (Vec<Json>, Vec<Json>) {
    let mut left: Vec<&Json> = others.iter().collect();
    entries.iter().cloned().partition(|entry| {
        let found = left.iter().position(|other| same_value(entry, other));
        found.map(|index| left.remove(index)).is_none()
    })
}

type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// What an import or a restore would do.
#[derive(Debug, Clone)]
pub struct Planned {
    /// In the order in which they are written. Files that are removed come last.
    pub changes: Vec<FileChange>,
    /// The config as it will be.
    pub after: LoadedConfig,
    /// Files of the user that nothing includes any more. They stay.
    pub unused: Vec<String>,
    pub skipped: Vec<Skipped>,
}

/// Part of an import that isn't used.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Skipped {
    /// Empty for a whole file.
    pub path: Vec<String>,
    pub reason: AppMessage,
}

type Anchored<'a> = (BTreeMap<Vec<String>, Json>, Vec<(&'a ListEntry, Json)>);

/// All values and list entries, with the files they name written as full paths. Such a path
/// counts from the file it is in, so it means something else in another file.
fn anchored<'a>(config: &'a LoadedConfig, schema: &Schema, env: Env) -> Anchored<'a> {
    let anchor = |value: &Json, path: &[String], file: &str| {
        let folder = Path::new(file).parent().unwrap_or(Path::new(""));
        map_files(value, path, schema, &mut |text| {
            let is_full = text.starts_with(['/', '~']) || text.contains('$');
            if is_full { text.to_string() } else { resolve(text, folder, env).display().to_string() }
        })
    };
    let mut values = values_of(config);
    for origin in &config.tree.origins {
        if let Some(value) = values.get_mut(&origin.path) {
            *value = anchor(value, &origin.path, &origin.file);
        }
    }
    let entries =
        config.tree.entries.iter().map(|entry| (entry, anchor(&entry.value, &as_list(&entry.list), &entry.file)));
    (values, entries.collect())
}

/// Turns the full paths back into paths for the file the value goes in.
fn place(value: &Json, path: &[String], schema: &Schema, change: &mut dyn FnMut(&Path) -> String) -> Json {
    let is_list = schema.find(path).is_some_and(|option| option.kind == "array_of_tables");
    let path = if is_list { as_list(path) } else { path.to_vec() };
    map_files(value, &path, schema, &mut |text| {
        if text.starts_with('/') { change(Path::new(text)) } else { text.to_string() }
    })
}

/// `target` as seen from the folder of `file`, if both are in the config folder.
fn path_from(file: &Path, target: &Path, folder: &Path) -> String {
    match (file.strip_prefix(folder), target.strip_prefix(folder)) {
        (Ok(file), Ok(target)) => relative(&file.display().to_string(), &target.display().to_string()),
        _ => target.display().to_string(),
    }
}

/// The path of an entry's fields in the schema starts with this.
fn as_list(list: &[String]) -> Vec<String> {
    let mut path = list.to_vec();
    if let Some(last) = path.last_mut() {
        last.push_str("[]");
    }
    path
}

fn map_files(value: &Json, path: &[String], schema: &Schema, change: &mut dyn FnMut(&str) -> String) -> Json {
    match value {
        Json::String(text) if names_file(schema, path, text) => change(text).into(),
        Json::Object(fields) => {
            let field = |(key, value): (&String, &Json)| {
                (key.clone(), map_files(value, &[path, std::slice::from_ref(key)].concat(), schema, change))
            };
            Json::Object(fields.iter().map(field).collect())
        }
        Json::Array(items) => {
            let list = as_list(path);
            let item = |item: &Json| map_files(item, if item.is_object() { &list } else { path }, schema, change);
            Json::Array(items.iter().map(item).collect())
        }
        value => value.clone(),
    }
}

fn lossy(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

/// None when there is no such file. Bytes that aren't text are replaced: such a file breaks the
/// config, so a restore must be able to overwrite it. The backup gets the real bytes.
fn disk_text(path: &Path) -> Result<Option<String>, AppMessage> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(lossy(bytes))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(unreadable(path, &error.to_string())),
    }
}

/// Refuses a file that can't be written, and one that a link would put somewhere else.
fn guard_place(path: &Path, folder: &Path, may_be_elsewhere: bool) -> Result<(), AppMessage> {
    let name = path.display().to_string();
    if path.exists() && !can_replace(path) {
        return Err(AppMessage::new(MessageCode::SaveReadOnly, [("file", &name)]));
    }
    let is_inside = || {
        let existing = path.ancestors().find(|path| fs::symlink_metadata(path).is_ok())?;
        // Fails for a link that leads nowhere.
        let real = fs::canonicalize(existing).ok()?;
        let folder = fs::canonicalize(folder).ok().or_else(|| Some(folder.to_path_buf()))?;
        // The folder itself may not exist yet.
        Some(path.starts_with(&folder) && !folder.exists() || real.starts_with(&folder))
    };
    if may_be_elsewhere || is_inside().unwrap_or(false) {
        Ok(())
    } else {
        Err(AppMessage::new(MessageCode::ImportUnsafe, [("name", &name)]))
    }
}
