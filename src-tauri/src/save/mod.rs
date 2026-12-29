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

use crate::config_tree::{ConfigTree, LoadedConfig, Origin, Text, load_config_with, unreadable, value_json};
use crate::editor::{self, Edit, EditError};
use crate::message::{AppMessage, MessageCode};
use crate::request::Request;
use crate::schema::{Schema, SchemaOption};
use crate::umbriel::{Diagnostic, UmbrielCli};

mod lists;
mod names;
mod values;

pub(crate) use values::Plan;
pub use values::{from_json, plan_changes};
pub(crate) use values::{new_value, parse_value};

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
pub fn plan_request(config: &LoadedConfig, schema: &Schema, request: &Request) -> Result<Vec<FileChange>, AppMessage> {
    let mut plan = Plan::new(config);
    match request {
        Request::Values(changes) => plan.values(schema, changes)?,
        Request::List(change) => plan.list(schema, change)?,
        Request::Name(change) => plan.name(schema, change)?,
    }
    Ok(plan.finish())
}

/// What the files say after the change. Files that nothing included until now, such as old ones
/// in the app's folder, must not bring other settings back.
pub fn read_planned(
    config: &LoadedConfig,
    env: &dyn Fn(&str) -> Option<String>,
    plan: &[FileChange],
    request: &Request,
) -> Result<ConfigTree, AppMessage> {
    let texts =
        plan.iter().filter_map(|change| Some((change.path.as_path(), Text::Is(change.after.as_deref()?)))).collect();
    let after = load_config_with(&config.root, env, &texts)?.tree;
    let is_new = |file: &&String| !config.texts.contains_key(Path::new(file));
    let values = after.origins.iter().filter(|origin| !request.sets(&origin.path));
    let files = values.flat_map(|origin| origin.also_in.iter().chain([&origin.file]));
    let entries = after.entries.iter().filter(|entry| !request.adds(&entry.list, entry.index));
    let old = files.chain(entries.map(|entry| &entry.file)).find(is_new).cloned();
    match old {
        Some(file) => Err(message(MessageCode::SaveOldSettings, [("file", &file)])),
        None => Ok(after),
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
    let mut known: Vec<_> = before.iter().map(|old| (&old.severity, without_places(&old.message), &old.file)).collect();
    let mut added = Vec::new();
    for mut problem in after {
        problem.message = problem.message.replace(STAGED, "");
        problem.file = problem.file.map(|file| file.replace(STAGED, ""));
        // Lines and list entries move, so their numbers say nothing about whether a problem is new.
        let text = without_places(&problem.message);
        let same = known.iter().position(|old| *old == (&problem.severity, text.clone(), &problem.file));
        match same {
            Some(index) => drop(known.swap_remove(index)),
            None => added.push(problem),
        }
    }
    drop(staged);
    Ok(added)
}

/// `window_rule[3].opacity` becomes `window_rule[].opacity`.
fn without_places(message: &str) -> String {
    let mut parts = message.split('[');
    let mut text = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let rest = part.trim_start_matches(|letter: char| letter.is_ascii_digit());
        text.push('[');
        text.push_str(if rest.starts_with(']') { rest } else { part });
    }
    text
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

        // Umbriel looks for a shader under its own name, so a copy with another name is no use. One
        // that is there already is good enough for the check.
        let is_config = |path: &Path| {
            path == config.root
                || path.extension().is_some_and(|end| end == "toml")
                || config.includes.iter().any(|include| include.to == path)
        };
        let mut staged = Self { files: Vec::new(), folders: Vec::new() };
        for &file in &needed {
            if !is_config(file) {
                staged.create_new(file, new[file]).map_err(|error| write_failed(file, &error))?;
                continue;
            }
            let text = new.get(file).copied().or_else(|| config.texts.get(file).map(String::as_str)).unwrap_or("");
            let folder = file.parent().unwrap_or(Path::new(""));
            let text = editor::rename_includes(text, &|raw| {
                let known = config.includes.iter().find(|include| include.from == file && include.raw == raw);
                let target = known.map_or_else(|| folder.join(raw), |include| include.to.clone());
                let copy = needed.contains(target.as_path()).then(|| staged_path(&target))?;
                let copy = copy.strip_prefix(folder).unwrap_or(&copy);
                Some(copy.display().to_string())
            });
            let text =
                text.map_err(|_| message(MessageCode::SaveGuardFailed, [("file", &file.display().to_string())]))?;
            staged.write(folder, &staged_path(file), &text).map_err(|error| write_failed(file, &error))?;
        }
        Ok(staged)
    }

    fn write(&mut self, folder: &Path, copy: &Path, text: &str) -> io::Result<()> {
        self.create_folder(folder)?;
        self.files.push(copy.to_path_buf());
        write_private(copy, text.as_bytes())
    }

    fn create_new(&mut self, path: &Path, text: &str) -> io::Result<()> {
        if fs::symlink_metadata(path).is_ok() {
            return Ok(());
        }
        self.create_folder(path.parent().unwrap_or(Path::new("")))?;
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
        // Only now it is certain that the file is the app's own.
        self.files.push(path.to_path_buf());
        file.write_all(text.as_bytes())
    }

    fn create_folder(&mut self, folder: &Path) -> io::Result<()> {
        let missing: Vec<_> = folder.ancestors().take_while(|folder| !folder.exists()).map(PathBuf::from).collect();
        // The innermost one is removed first.
        self.folders.splice(0..0, missing);
        fs::create_dir_all(folder)
    }
}

/// Config files can hold secrets, for example in environment variables, so nobody else may read
/// a copy.
pub(crate) fn write_private(path: &Path, text: &[u8]) -> io::Result<()> {
    let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    file.write_all(text)
}

/// All or nothing: when one file can't be written, the ones before it get their old text back.
pub fn write(changes: &[FileChange], backup: Option<&Path>) -> Result<(), AppMessage> {
    for (index, change) in changes.iter().enumerate() {
        let Err(error) = replace(&change.path, change.after.as_deref()) else { continue };
        // Every file gets its chance, even when another one can't be restored.
        let failed = changes[..index]
            .iter()
            .rev()
            .filter_map(|done| replace(&done.path, done.before.as_deref()).err().map(|error| (done, error)));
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

pub(crate) fn new_path(target: &Path) -> PathBuf {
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
    message(MessageCode::SaveWriteFailed, [("file", &file.display().to_string()), ("detail", &error.to_string())])
}

pub(crate) fn needs_manual_edit(path: &[String], file: &str) -> AppMessage {
    message(MessageCode::SaveNeedsManualEdit, [("path", &path.join(".")), ("file", file)])
}

fn message<const N: usize>(code: MessageCode, params: [(&str, &str); N]) -> AppMessage {
    AppMessage::new(code, params)
}
