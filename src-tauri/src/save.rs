//! Turns a request into new file texts, checks them, and writes them.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use toml_edit::{Array, DocumentMut, InlineTable, Item, Value};
use ts_rs::TS;

use crate::config_tree::{LoadedConfig, Origin, load_config_with, unreadable, value_json};
use crate::editor::{self, Edit, EditError};
use crate::message::{AppMessage, MessageCode};
use crate::schema::{NAME, Schema, SchemaOption};
use crate::umbriel::{Diagnostic, UmbrielCli};

const NOCTALIA_INCLUDE: &str = "noctalia.toml";
const INDEX: &str = "index.toml";
const STAGED: &str = ".umbriel-settings-staged-";
const NEW: &str = ".umbriel-settings-new-";

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct Change {
    pub path: Vec<String>,
    pub action: Action,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
#[ts(export)]
pub enum Action {
    Set(Json),
    /// For values without a control of their own.
    SetToml(String),
    Reset,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChange {
    pub path: PathBuf,
    /// None when there is no file.
    pub before: Option<String>,
    pub after: Option<String>,
}

/// Settings that can leave a display unusable.
pub fn is_risky(path: &[String]) -> bool {
    const KEYS: [&str; 7] = ["enabled", "mode", "scale", "transform", "position", "hdr", "bit_depth"];
    matches!(path, [output, _, key, ..] if output == "output" && KEYS.contains(&key.as_str()))
}

/// The value Umbriel should use after the change. Null when nothing sets it.
pub fn requested_value(schema: &Schema, change: &Change) -> Json {
    let Some(option) = schema.find(&change.path) else { return Json::Null };
    match new_value(option, &change.path, &change.action) {
        Ok(Some(value)) => value_json(&value),
        _ => option.default.clone().unwrap_or(Json::Null),
    }
}

/// The changes that take these back. Files that include others come first here, so no file ever
/// names a missing one.
pub fn reversed(changes: Vec<FileChange>) -> Vec<FileChange> {
    let swap = |change: FileChange| FileChange { path: change.path, before: change.after, after: change.before };
    changes.into_iter().rev().map(swap).collect()
}

/// The new file texts, in write order: a file comes before the files that include it.
pub fn plan_changes(
    config: &LoadedConfig,
    schema: &Schema,
    changes: &[Change],
) -> Result<Vec<FileChange>, AppMessage> {
    let mut plan = Plan { config, files: BTreeMap::new() };
    for change in changes {
        let path = &change.path;
        let option = schema.find(path).filter(|option| is_changeable(option));
        let option = option.ok_or_else(|| message(MessageCode::SaveUnknownSetting, [("path", &path.join("."))]))?;
        match new_value(option, path, &change.action)? {
            Some(value) => plan.set(path, value)?,
            None => plan.reset(path)?,
        }
    }
    Ok(plan.finish())
}

/// Files that nothing included until now, such as old ones in the app's folder, must not bring
/// other settings back.
pub fn refuse_old_settings(
    config: &LoadedConfig,
    env: &dyn Fn(&str) -> Option<String>,
    plan: &[FileChange],
    changes: &[Change],
) -> Result<(), AppMessage> {
    let texts = plan.iter().filter_map(|change| Some((change.path.as_path(), change.after.as_deref()?))).collect();
    let after = load_config_with(&config.root, env, &texts)?.tree;
    let is_new = |file: &&String| !config.texts.contains_key(Path::new(file));
    let requested = |path: &[String]| changes.iter().any(|change| path.starts_with(&change.path));
    let values = after.origins.iter().filter(|origin| !requested(&origin.path));
    let mut files = values.flat_map(|origin| origin.also_in.iter().chain([&origin.file]));
    let old = files.find(is_new).or_else(|| after.entries.iter().map(|entry| &entry.file).find(is_new));
    old.map_or(Ok(()), |file| Err(message(MessageCode::SaveOldSettings, [("file", file)])))
}

/// Lists, keybinds and values whose name the user chose need their own editors.
fn is_changeable(option: &SchemaOption) -> bool {
    let top = option.path.split('.').next().unwrap_or_default();
    !matches!(top, "include" | "keybinds" | "global_shortcuts")
        && !matches!(option.kind.as_str(), "table" | "map" | "array_of_tables")
        && !option.path.ends_with(NAME)
}

struct Plan<'a> {
    config: &'a LoadedConfig,
    files: BTreeMap<PathBuf, (Option<String>, String)>,
}

impl Plan<'_> {
    fn set(&mut self, path: &[String], value: Value) -> Result<(), AppMessage> {
        let origins = &self.config.tree.origins;
        if let Some(parent) = origins.iter().find(|origin| path.starts_with(&origin.path) && origin.path != path) {
            return Err(needs_manual_edit(path, &parent.file));
        }
        // A value made of several keys has an origin for each of them.
        let set_by: Vec<&Origin> = origins.iter().filter(|origin| origin.path.starts_with(path)).collect();
        if let Some(other) = set_by.iter().find(|origin| origin.file != set_by[0].file) {
            return Err(needs_manual_edit(path, &other.file));
        }
        let edit = Edit::Set { path: path.to_vec(), value };
        match set_by.first() {
            Some(origin) if self.is_read_only(&origin.file) => {
                Err(message(MessageCode::SaveReadOnly, [("file", &origin.file)]))
            }
            Some(origin) => self.edit(Path::new(&origin.file), edit),
            // Umbriel wants this section in the main file.
            None if path[0] == "drm" => self.edit(&self.config.root.clone(), edit),
            None => {
                let name = format!("{}.toml", path[0]);
                self.edit(&self.config.app_folder().join(&name), edit)?;
                self.include_app_file(&name)
            }
        }
    }

    fn reset(&mut self, path: &[String]) -> Result<(), AppMessage> {
        let setting = |(_, text): &(&PathBuf, &String)| editor::is_set(text, path);
        let files: Vec<&PathBuf> = self.config.texts.iter().filter(setting).map(|(file, _)| file).collect();
        let editable: Vec<PathBuf> =
            files.iter().filter(|file| !self.is_read_only(&file.display().to_string())).map(|&file| file.clone()).collect();
        if let (Some(file), true) = (files.first(), editable.is_empty()) {
            return Err(message(MessageCode::SaveReadOnly, [("file", &file.display().to_string())]));
        }
        editable.iter().try_for_each(|file| self.edit(file, Edit::Remove { path: path.to_vec() }))
    }

    fn include_app_file(&mut self, name: &str) -> Result<(), AppMessage> {
        let folder = self.config.app_folder();
        let index = folder.join(INDEX);
        let includes = &self.config.includes;
        if !includes.iter().any(|include| include.from == index && include.to == folder.join(name)) {
            self.change(&index, &[], |text| editor::add_include(text, false, name, None))?;
        }
        if !includes.iter().any(|include| include.to == index) {
            let entry = format!("{}/{INDEX}", folder.file_name().unwrap_or_default().display());
            let before = Some(NOCTALIA_INCLUDE);
            self.change(&self.config.root.clone(), &[], |text| editor::add_include(text, true, &entry, before))?;
        }
        Ok(())
    }

    fn edit(&mut self, file: &Path, edit: Edit) -> Result<(), AppMessage> {
        let (Edit::Set { path, .. } | Edit::Remove { path }) = &edit;
        self.change(file, &path.clone(), |text| editor::apply(text, &[edit]))
    }

    fn change(
        &mut self,
        file: &Path,
        path: &[String],
        change: impl FnOnce(&str) -> Result<String, EditError>,
    ) -> Result<(), AppMessage> {
        let (before, text) = match self.files.remove(file) {
            Some(entry) => entry,
            None => {
                let before = match self.config.texts.get(file) {
                    Some(text) => Some(text.clone()),
                    // The app's own file may exist without being included.
                    None => match fs::read_to_string(file) {
                        Ok(text) => Some(text),
                        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                        Err(error) => return Err(unreadable(file, &error.to_string())),
                    },
                };
                (before.clone(), before.unwrap_or_default())
            }
        };
        let name = file.display().to_string();
        let text = change(&text).map_err(|error| match error {
            EditError::NotATable(_) | EditError::LosesComment | EditError::Split | EditError::Inline => needs_manual_edit(path, &name),
            EditError::Invalid(_) | EditError::Unexpected => message(MessageCode::SaveGuardFailed, [("file", &name)]),
        })?;
        self.files.insert(file.to_path_buf(), (before, text));
        Ok(())
    }

    fn is_read_only(&self, file: &str) -> bool {
        self.config.tree.files.iter().any(|other| other.path == file && other.read_only.is_some())
    }

    fn finish(self) -> Vec<FileChange> {
        let index = self.config.app_folder().join(INDEX);
        let order = &self.config.tree.files;
        let rank = |path: &Path| {
            let known = order.iter().position(|file| Path::new(&file.path) == path);
            known.map_or(if path == index { 1 } else { 0 }, |position| position + 2)
        };
        let mut changes: Vec<FileChange> = self
            .files
            .into_iter()
            .map(|(path, (before, after))| FileChange { path, before, after: Some(after) })
            .filter(|change| change.before != change.after)
            .collect();
        changes.sort_by_key(|change| rank(&change.path));
        changes
    }
}

/// None for a reset.
pub(crate) fn new_value(option: &SchemaOption, path: &[String], action: &Action) -> Result<Option<Value>, AppMessage> {
    let bad = |detail: String| message(MessageCode::SaveBadValue, [("path", &path.join(".")), ("detail", &detail)]);
    match action {
        Action::Reset => Ok(None),
        Action::SetToml(text) => parse_value(text).map(Some).map_err(bad),
        Action::Set(value) => {
            let converted = match option.kind.as_str() {
                "bool" => value.as_bool().map(Value::from),
                "int" => whole_number(value).map(Value::from),
                "float" => value.as_f64().map(Value::from),
                "string" | "enum" | "color" => value.as_str().map(Value::from),
                _ => from_json(value),
            };
            converted.map(Some).ok_or_else(|| bad(format!("{value} ≠ {}", option.kind)))
        }
    }
}

fn whole_number(value: &Json) -> Option<i64> {
    let number = value.as_f64().filter(|number| number.fract() == 0.0 && number.abs() < 9e15)?;
    Some(value.as_i64().unwrap_or(number as i64))
}

pub(crate) fn parse_value(text: &str) -> Result<Value, String> {
    let line = format!("x = {}\n", text.trim());
    let mut document: DocumentMut = line.parse().map_err(|error: toml_edit::TomlError| error.message().to_string())?;
    match document.remove("x") {
        Some(Item::Value(value)) if document.is_empty() => Ok(value),
        _ => Err(text.trim().to_string()),
    }
}

/// None when TOML has no way to write the value.
pub fn from_json(value: &Json) -> Option<Value> {
    match value {
        Json::Null => None,
        Json::Bool(flag) => Some((*flag).into()),
        Json::Number(number) => Some(number.as_i64().map(Value::from).unwrap_or(number.as_f64()?.into())),
        Json::String(text) => Some(text.as_str().into()),
        Json::Array(items) => items.iter().map(from_json).collect::<Option<Array>>().map(Value::Array),
        Json::Object(fields) => {
            let mut table = InlineTable::new();
            for (key, value) in fields {
                table.insert(key, from_json(value)?);
            }
            Some(Value::InlineTable(table))
        }
    }
}

/// The problems a change would add, found on hidden copies next to the real files. Always
/// removes the copies.
pub async fn check(
    cli: &UmbrielCli,
    config: &LoadedConfig,
    before: &[Diagnostic],
    changes: &[FileChange],
) -> Result<Vec<Diagnostic>, AppMessage> {
    let staged = Staged::create(config, changes)?;
    let after = cli.validate_file(&staged_path(&config.root)).await?.diagnostics;
    let mut known: Vec<_> = before.iter().map(|old| (&old.severity, &old.message, &old.file)).collect();
    let mut added = Vec::new();
    for mut problem in after {
        problem.message = problem.message.replace(STAGED, "");
        problem.file = problem.file.map(|file| file.replace(STAGED, ""));
        // Line numbers move, so they say nothing about whether a problem is new.
        let same = known.iter().position(|old| *old == (&problem.severity, &problem.message, &problem.file));
        match same {
            Some(index) => drop(known.swap_remove(index)),
            None => added.push(problem),
        }
    }
    drop(staged);
    Ok(added)
}

fn staged_path(path: &Path) -> PathBuf {
    path.with_file_name(format!("{STAGED}{}", path.file_name().unwrap_or_default().display()))
}

/// Copies of the changed files and of every file that leads to them.
struct Staged {
    files: Vec<PathBuf>,
    folders: Vec<PathBuf>,
}

impl Drop for Staged {
    fn drop(&mut self) {
        for file in &self.files {
            let _ = fs::remove_file(file);
        }
        for folder in &self.folders {
            let _ = fs::remove_dir(folder);
        }
    }
}

impl Staged {
    fn create(config: &LoadedConfig, changes: &[FileChange]) -> Result<Self, AppMessage> {
        let new: BTreeMap<&Path, &str> =
            changes.iter().filter_map(|change| Some((change.path.as_path(), change.after.as_deref()?))).collect();
        let mut needed: BTreeSet<&Path> = new.keys().copied().chain([config.root.as_path()]).collect();
        while let Some(include) = config
            .includes
            .iter()
            .find(|include| needed.contains(include.to.as_path()) && !needed.contains(include.from.as_path()))
        {
            needed.insert(&include.from);
        }

        let mut staged = Self { files: Vec::new(), folders: Vec::new() };
        for &file in &needed {
            let text = new.get(file).copied().or_else(|| config.texts.get(file).map(String::as_str)).unwrap_or("");
            let folder = file.parent().unwrap_or(Path::new(""));
            let text = editor::rename_includes(text, &|raw| {
                let known = config.includes.iter().find(|include| include.from == file && include.raw == raw);
                let target = known.map_or_else(|| folder.join(raw), |include| include.to.clone());
                let copy = needed.contains(target.as_path()).then(|| staged_path(&target))?;
                let copy = copy.strip_prefix(folder).unwrap_or(&copy);
                Some(copy.display().to_string())
            });
            let text = text.map_err(|_| message(MessageCode::SaveGuardFailed, [("file", &file.display().to_string())]))?;
            staged.write(folder, &staged_path(file), &text).map_err(|error| write_failed(file, &error))?;
        }
        Ok(staged)
    }

    fn write(&mut self, folder: &Path, copy: &Path, text: &str) -> io::Result<()> {
        if !folder.exists() {
            fs::create_dir_all(folder)?;
            self.folders.push(folder.to_path_buf());
        }
        self.files.push(copy.to_path_buf());
        write_private(copy, text)
    }
}

/// Config files can hold secrets, for example in environment variables, so nobody else may read
/// a copy.
pub(crate) fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    file.write_all(text.as_bytes())
}

/// All or nothing: when one file can't be written, the ones before it get their old text back.
pub fn write(changes: &[FileChange], backup: Option<&Path>) -> Result<(), AppMessage> {
    for (index, change) in changes.iter().enumerate() {
        let Err(error) = replace(&change.path, change.after.as_deref()) else { continue };
        // Every file gets its chance, even when another one can't be restored.
        let failed = changes[..index].iter().rev().filter_map(|done| {
            replace(&done.path, done.before.as_deref()).err().map(|error| (done, error))
        });
        let left: Vec<_> = failed.collect();
        let Some((_, last)) = left.last() else { return Err(write_failed(&change.path, &error)) };
        let files: Vec<_> = left.iter().map(|(done, _)| done.path.display().to_string()).collect();
        let backup = backup.map(|path| path.display().to_string()).unwrap_or_default();
        let params = [("file", files.join(", ")), ("detail", last.to_string()), ("backup", backup)];
        let params = params.each_ref().map(|(key, value)| (*key, value.as_str()));
        return Err(message(MessageCode::SaveWriteFailedPartly, params));
    }
    Ok(())
}

/// Replaces a file in one step, so Umbriel never reads half of it. Links stay links.
fn replace(path: &Path, text: Option<&str>) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new(""));
    let Some(text) = text else {
        fs::remove_file(path)?;
        // Only works for a folder that is empty now.
        let _ = fs::remove_dir(folder);
        return Ok(());
    };
    let created = !folder.exists();
    fs::create_dir_all(folder)?;
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let new = new_path(&target);
    let old = fs::metadata(&target).ok();
    let result = (|| {
        // Private until it has the permissions of the old file.
        let mode = if old.is_some() { 0o600 } else { 0o666 };
        let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(mode).open(&new)?;
        file.write_all(text.as_bytes())?;
        if let Some(old) = &old {
            file.set_permissions(old.permissions())?;
        }
        file.sync_all()?;
        fs::rename(&new, &target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&new);
        if created {
            let _ = fs::remove_dir(folder);
        }
    }
    result
}

fn new_path(target: &Path) -> PathBuf {
    target.with_file_name(format!("{NEW}{}", target.file_name().unwrap_or_default().display()))
}

/// Makes a complete file, and fails when there is one already.
pub(crate) fn create(path: &Path, text: &[u8]) -> io::Result<()> {
    let new = new_path(path);
    let result = (|| {
        let mut file = fs::File::create(&new)?;
        file.write_all(text)?;
        file.sync_all()?;
        // Unlike renaming, this never replaces anything.
        fs::hard_link(&new, path)
    })();
    let _ = fs::remove_file(&new);
    result
}

fn write_failed(file: &Path, error: &io::Error) -> AppMessage {
    message(
        MessageCode::SaveWriteFailed,
        [("file", &file.display().to_string()), ("detail", &error.to_string())],
    )
}

pub(crate) fn needs_manual_edit(path: &[String], file: &str) -> AppMessage {
    message(MessageCode::SaveNeedsManualEdit, [("path", &path.join(".")), ("file", file)])
}

fn message<const N: usize>(code: MessageCode, params: [(&str, &str); N]) -> AppMessage {
    AppMessage::new(code, params)
}
