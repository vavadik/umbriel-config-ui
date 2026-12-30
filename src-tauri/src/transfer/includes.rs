//! Changes which files the config includes.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use toml_edit::DocumentMut;
use ts_rs::TS;

use super::replace::{edit, load_only, read_foreign};
use super::{Env, Planned, guard_place};
use crate::config_tree::{FileOwner, LoadedConfig, resolve, unreadable};
use crate::editor;
use crate::message::{AppMessage, MessageCode};
use crate::save::FileChange;

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind")]
#[ts(export)]
pub enum IncludeChange {
    /// Loads it after the other files of `config.toml` that have to be there.
    Add { path: String },
    /// `raw` is what `from` says.
    Remove { from: String, raw: String },
    /// Within its list. Without `before`, to the end.
    Move { from: String, raw: String, before: Option<String> },
}

pub fn plan_includes(now: &LoadedConfig, change: &IncludeChange, env: Env) -> Result<Planned, AppMessage> {
    let folder = now.root.parent().unwrap_or(Path::new(""));
    let mut files: BTreeMap<PathBuf, String> = now.texts.clone();
    let path = match change {
        IncludeChange::Add { path } => {
            let path = Path::new(path);
            let entry = new_entry(now, path, folder, env)?;
            edit(&mut files, &now.root, |text| editor::add_include(text, false, &entry, None))?;
            now.root.clone()
        }
        IncludeChange::Remove { from, raw } => {
            let from = line(now, from, raw)?;
            edit(&mut files, &from, |text| editor::remove_include(text, raw))?;
            from
        }
        IncludeChange::Move { from, raw, before } => {
            let from = line(now, from, raw)?;
            let is_optional = |raw: &String| {
                now.includes.iter().find(|line| line.from == from && line.raw == *raw).map(|line| line.optional)
            };
            if before.as_ref().is_some_and(|before| is_optional(before) != is_optional(raw)) {
                return Err(AppMessage::new(MessageCode::ListChanged, []));
            }
            edit(&mut files, &from, |text| editor::move_include(text, raw, before.as_deref()))?;
            from
        }
    };
    guard_place(&path, folder, true)?;

    let after = load_only(&now.root, &files, &read_foreign, env)?;
    let (before, text) = (now.texts[&path].clone(), files[&path].clone());
    let is_same = before == text;
    let changes = vec![FileChange { path, before: Some(before), after: Some(text) }];
    let old = now.tree.files.iter().filter(|file| file.exists).map(|file| file.path.clone());
    let unused = old.filter(|path| !after.texts.contains_key(Path::new(path))).collect();
    Ok(Planned { changes: if is_same { Vec::new() } else { changes }, after, unused, skipped: Vec::new() })
}

/// The file with this include line, if it may be changed.
fn line(now: &LoadedConfig, from: &str, raw: &str) -> Result<PathBuf, AppMessage> {
    let from = Path::new(from);
    let line = now.includes.iter().find(|line| line.from == from && line.raw == raw);
    let line = line.ok_or_else(|| AppMessage::new(MessageCode::ListChanged, []))?;
    let file = |path: &Path| now.tree.files.iter().find(|file| Path::new(&file.path) == path);
    let name = from.display().to_string();
    if file(from).is_some_and(|file| file.read_only.is_some()) {
        return Err(AppMessage::new(MessageCode::SaveReadOnly, [("file", &name)]));
    }
    // Without it, nothing that the app saved would be used.
    if file(&line.to).is_some_and(|file| file.owner == FileOwner::App) {
        return Err(AppMessage::new(MessageCode::ListReadOnly, [("file", &name)]));
    }
    Ok(from.to_path_buf())
}

/// What to write for a file that the user chose.
fn new_entry(now: &LoadedConfig, path: &Path, folder: &Path, env: Env) -> Result<String, AppMessage> {
    let name = path.display().to_string();
    let unusable = || AppMessage::new(MessageCode::IncludeUnusable, [("file", &name)]);
    let real = fs::canonicalize(path).map_err(|_| unusable())?;
    let is_same = |file: &str| fs::canonicalize(file).is_ok_and(|other| other == real);
    if now.tree.files.iter().any(|file| is_same(&file.path)) {
        return Err(AppMessage::new(MessageCode::IncludeKnown, [("file", &name)]));
    }
    let text = read_foreign(path).map_err(|_| unusable())?;
    text.parse::<DocumentMut>().map_err(|error| unreadable(path, &error.to_string()))?;

    let home = env("HOME").filter(|home| !home.is_empty());
    let in_home = home.and_then(|home| Some(format!("~/{}", path.strip_prefix(home).ok()?.display())));
    let inside = path.strip_prefix(folder).ok().map(|path| path.display().to_string());
    let entry = inside.or(in_home).unwrap_or_else(|| name.clone());
    // For example a "$" in the name, which Umbriel takes for a variable.
    if fs::canonicalize(resolve(&entry, folder, env)).ok() != Some(real) {
        return Err(unusable());
    }
    Ok(entry)
}
