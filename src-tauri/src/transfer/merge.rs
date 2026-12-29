//! Adds chosen sections of an imported config to the user's own.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value as Json};

use super::{Env, Planned, Skipped, anchored, disk_text, guard_place, path_from, place};
use crate::chord::same_chord;
use crate::config_tree::{ListEntry, LoadedConfig, Text, load_config_with};
use crate::export::folder_of;
use crate::message::AppMessage;
use crate::request::{EntryRef, ListChange};
use crate::save::{Action, Change, FileChange, Plan};
use crate::schema::Schema;
use crate::state::same_value;

/// Umbriel refuses two entries with the same name or index in these.
const UNIQUE: [&str; 3] = ["scratchpad", "workspace", "input.device"];

type Values = BTreeMap<Vec<String>, Json>;

/// The imported value wins. What can't be changed is skipped.
pub fn plan_merge(
    now: &LoadedConfig,
    imported: &LoadedConfig,
    files: &BTreeMap<PathBuf, String>,
    sections: &[String],
    schema: &Schema,
    env: Env,
) -> Result<Planned, AppMessage> {
    let (old, old_entries) = anchored(now, schema, env);
    let (new, new_entries) = anchored(imported, schema, env);
    let is_chosen = |path: &Vec<String>| sections.contains(&path[0]);
    let mod_key =
        |values: &Values| Some(values.get(["general", "mod_key"].map(String::from).as_slice())?.as_str()?.to_string());
    let imported_key = mod_key(&new).filter(|_| sections.iter().any(|section| section == "general"));
    let mod_key = imported_key.or_else(|| mod_key(&old)).unwrap_or_else(|| "Super".into());

    let mut assets = Assets { files, folder: folder_of(now), used: BTreeMap::new() };
    let mut plan = Plan::fresh(now);
    let mut skipped = Vec::new();
    let mut attempt = |path: &[String],
                       assets: &mut Assets,
                       change: &mut dyn FnMut(&mut Plan, &mut Assets) -> Result<(), AppMessage>| {
        // A failed edit must not take earlier ones along.
        let mut next = plan.clone();
        let used = assets.used.clone();
        match change(&mut next, assets) {
            Ok(()) => plan = next,
            Err(reason) => {
                assets.used = used;
                skipped.push(Skipped { path: path.to_vec(), reason });
            }
        }
    };

    let lists = new_entries.iter().map(|(entry, _)| &entry.list);
    let units: BTreeSet<Vec<String>> =
        new.keys().chain(lists).filter(|path| is_chosen(path)).map(|path| unit(schema, path)).collect();
    for unit in units {
        let is_list = |entries: &[(&ListEntry, Json)]| entries.iter().any(|(entry, _)| entry.list == unit);
        if is_list(&new_entries) {
            let entries = new_entries.iter().filter(|(entry, _)| entry.list == unit);
            for (_, value) in entries {
                if old_entries.iter().any(|(entry, old)| entry.list == unit && same_value(old, value)) {
                    continue;
                }
                let twin = old_entries.iter().find(|(entry, old)| entry.list == unit && is_twin(&unit, old, value));
                attempt(&unit, &mut assets, &mut |plan, assets| match twin {
                    Some((entry, old)) => {
                        let value = assets.place(value, &unit, schema, Path::new(&entry.file));
                        let old = assets.place(old, &unit, schema, Path::new(&entry.file));
                        let changes = field_changes(&old, &value);
                        plan.list(schema, &ListChange::Edit { entry: ref_of(entry), changes })
                    }
                    None => {
                        let file = plan.own_file(&unit);
                        let value = assets.place(value, &unit, schema, &file);
                        plan.list(schema, &ListChange::Add { list: unit.clone(), value, after: None })
                    }
                });
            }
            continue;
        }
        let value = below(&new, &new_entries, &unit);
        let target = match unit.as_slice() {
            [table, chord] if table == "keybinds" => {
                let mine = old.keys().filter(|path| path[0] == "keybinds").map(|path| &path[1]);
                let mine: Vec<_> = mine.filter(|other| same_chord(other, chord, &mod_key)).collect();
                let spelling = if mine.contains(&chord) { chord } else { mine.first().copied().unwrap_or(chord) };
                vec![table.clone(), spelling.clone()]
            }
            _ => unit.clone(),
        };
        if same_value(&below(&old, &old_entries, &target), &value) {
            continue;
        }
        attempt(&unit, &mut assets, &mut |plan, assets| {
            if is_named_table(schema, &unit) {
                let file = plan.file_for_name(&target);
                let value = assets.place(&value, &unit, schema, &file);
                plan.replace_name(schema, &target, &value)
            } else {
                let file = plan.file_for(&target);
                let value = assets.place(&value, &unit, schema, &file);
                plan.values(schema, &[Change { path: target.clone(), action: Action::Set(value) }])
            }
        });
    }

    let mut changes = Vec::new();
    for (from, to) in &assets.used {
        guard_place(to, folder_of(now), false)?;
        let before = disk_text(to)?;
        if before.as_ref() != Some(&files[from]) {
            changes.push(FileChange { path: to.clone(), before, after: Some(files[from].clone()) });
        }
    }
    changes.extend(plan.finish());
    let texts = changes.iter().filter_map(|change| Some((change.path.as_path(), Text::Is(change.after.as_deref()?))));
    let after = load_config_with(&now.root, env, &texts.collect())?;
    Ok(Planned { changes, after, unused: Vec::new(), skipped })
}

/// The part of a config that is taken over as one: a setting, or something with a name and all
/// that belongs to it.
fn unit(schema: &Schema, path: &[String]) -> Vec<String> {
    let is_whole = |length: &usize| {
        let part = &path[..*length];
        is_named_table(schema, part) || schema.find(part).is_some_and(|option| option.kind.ends_with("_or_table"))
    };
    path[..(1..path.len()).find(is_whole).unwrap_or(path.len())].to_vec()
}

/// A monitor isn't one, because it is a collection of separate settings.
fn is_named_table(schema: &Schema, path: &[String]) -> bool {
    path[0] != "output" && schema.is_name(path) && schema.find(path).is_some_and(|option| option.kind == "table")
}

/// Everything at and below a path as one value. Null when there is nothing.
fn below(values: &Values, entries: &[(&ListEntry, Json)], path: &[String]) -> Json {
    let mut result = Json::Null;
    for (other, value) in values.iter().filter(|(other, _)| other.starts_with(path)) {
        put(&mut result, &other[path.len()..], value.clone());
    }
    let mut lists: BTreeMap<&[String], Vec<Json>> = BTreeMap::new();
    for (entry, value) in entries.iter().filter(|(entry, _)| entry.list.starts_with(path)) {
        lists.entry(&entry.list[path.len()..]).or_default().push(value.clone());
    }
    for (list, entries) in lists {
        put(&mut result, list, Json::Array(entries));
    }
    result
}

fn put(target: &mut Json, path: &[String], value: Json) {
    let Some((key, rest)) = path.split_first() else {
        *target = value;
        return;
    };
    if !target.is_object() {
        *target = Json::Object(Map::new());
    }
    put(&mut target[key.as_str()], rest, value);
}

fn is_twin(list: &[String], old: &Json, new: &Json) -> bool {
    let same = |key: &str| !new[key].is_null() && old[key] == new[key];
    UNIQUE.contains(&list.join(".").as_str()) && (same("name") || same("index"))
}

fn ref_of(entry: &ListEntry) -> EntryRef {
    EntryRef { file: entry.file.clone(), list: entry.list.clone(), index: entry.index, was: entry.value.clone() }
}

/// Turns the old entry into the new one, and leaves its comments alone.
fn field_changes(old: &Json, new: &Json) -> Vec<Change> {
    let (mut before, mut after) = (Values::new(), Values::new());
    flatten(old, &mut Vec::new(), &mut before);
    flatten(new, &mut Vec::new(), &mut after);
    let is_new = |(path, value): &(&Vec<String>, &Json)| before.get(*path).is_none_or(|old| !same_value(old, value));
    let set = after.iter().filter(is_new);
    let set = set.map(|(path, value)| Change { path: path.clone(), action: Action::Set(value.clone()) });
    let gone = before.keys().filter(|path| !after.contains_key(*path));
    set.chain(gone.map(|path| Change { path: path.clone(), action: Action::Reset })).collect()
}

fn flatten(value: &Json, path: &mut Vec<String>, found: &mut Values) {
    match value {
        Json::Object(fields) if !fields.is_empty() || path.is_empty() => {
            for (key, value) in fields {
                path.push(key.clone());
                flatten(value, path, found);
                path.pop();
            }
        }
        value => drop(found.insert(path.clone(), value.clone())),
    }
}

/// Files that imported settings name, such as shaders.
struct Assets<'a> {
    files: &'a BTreeMap<PathBuf, String>,
    folder: &'a Path,
    /// From the place in the import to the place on this computer.
    used: BTreeMap<PathBuf, PathBuf>,
}

impl Assets<'_> {
    /// The value for a file, with the paths in it as seen from there.
    fn place(&mut self, value: &Json, path: &[String], schema: &Schema, file: &Path) -> Json {
        let folder = self.folder;
        place(value, path, schema, &mut |target| path_from(file, &self.bring(target), folder))
    }

    fn bring(&mut self, target: &Path) -> PathBuf {
        let Some(text) = self.files.get(target) else { return target.to_path_buf() };
        if let Some(known) = self.used.get(target) {
            return known.clone();
        }
        let stem = target.file_stem().unwrap_or_default().display();
        let end = target.extension().map(|end| format!(".{}", end.display())).unwrap_or_default();
        let others = (2..).map(|number| target.with_file_name(format!("{stem}-{number}{end}")));
        // The user's own file may have the same name.
        let is_free = |path: &PathBuf| {
            let is_taken =
                self.used.values().any(|used| used == path) || self.files.contains_key(path) && path != target;
            !is_taken && matches!(disk_text(path), Ok(old) if old.as_ref().is_none_or(|old| old == text))
        };
        let new = std::iter::once(target.to_path_buf()).chain(others).find(is_free);
        let new = new.expect("there is always another number");
        self.used.insert(target.to_path_buf(), new.clone());
        new
    }
}
