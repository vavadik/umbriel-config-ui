//! What goes into an exported config, and what is left out of it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::archive::MAX_FILE;
use crate::config_tree::{FileOwner, LoadedConfig};
use crate::editor::{self, Edit, EditError, EntryAt};
use crate::mentions::{Mention, mentions, named_files};
use crate::message::{AppMessage, MessageCode};
use crate::schema::Schema;

pub const MAIN: &str = "config.toml";
/// Where files from outside the config folder go.
const OUTSIDE: &str = "imported";
/// Shorter values are found everywhere.
const SEARCHED: usize = 4;

type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ExportOffer {
    pub files: Vec<ExportFile>,
    pub mentions: Vec<Mention>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ExportFile {
    pub path: String,
    /// Relative to the config folder where possible.
    pub name: String,
    pub kind: ExportFileKind,
    /// Without a choice by the user.
    pub included: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExportFileKind {
    Config,
    /// Included by the config, but from another folder.
    Outside,
    /// Named by a setting, such as a shader.
    Named,
    /// Named by a setting, but in another folder, too big or not text.
    Unusable,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct ExportChoice {
    /// The paths of the outside files that go in.
    pub outside: Vec<String>,
    /// Places in the offer's `mentions`.
    pub leave_out: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct ExportContent {
    pub files: BTreeMap<String, String>,
    pub still_there: Vec<StillThere>,
    /// Without the values.
    pub left_out: Vec<String>,
}

/// Where a value that was left out is still written, for example in a comment.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[ts(export)]
pub struct StillThere {
    pub file: String,
    pub line: u32,
}

pub fn offer(config: &LoadedConfig, schema: &Schema, env: Env) -> ExportOffer {
    let folder = folder_of(config);
    let name = |path: &Path| match path.strip_prefix(folder) {
        Ok(name) => name.display().to_string(),
        Err(_) => path.file_name().unwrap_or_default().display().to_string(),
    };
    let entry = |path: &Path, kind| ExportFile {
        path: path.display().to_string(),
        name: name(path),
        kind,
        included: matches!(kind, ExportFileKind::Config | ExportFileKind::Named),
    };
    let mut files = Vec::new();
    for path in config_files(config) {
        let kind = if path.starts_with(folder) { ExportFileKind::Config } else { ExportFileKind::Outside };
        files.push(entry(path, kind));
    }
    for path in named_files(config, schema, env).iter().filter(|path| path.is_file()) {
        if !config.texts.contains_key(path) {
            let is_usable = path.starts_with(folder) && read_named(path).is_some();
            files.push(entry(path, if is_usable { ExportFileKind::Named } else { ExportFileKind::Unusable }));
        }
    }
    ExportOffer { files, mentions: mentions(config, schema) }
}

pub fn collect(
    config: &LoadedConfig,
    schema: &Schema,
    env: Env,
    choice: &ExportChoice,
) -> Result<ExportContent, AppMessage> {
    let offer = offer(config, schema, env);
    let is_chosen = |file: &&ExportFile| file.included || choice.outside.contains(&file.path);
    let chosen = offer.files.iter().filter(is_chosen).filter(|file| file.kind != ExportFileKind::Unusable);
    let mut names: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut taken: BTreeSet<String> = offer.files.iter().map(|file| file.name.clone()).collect();
    for file in chosen {
        let path = PathBuf::from(&file.path);
        let name = match file.kind {
            _ if path == config.root => MAIN.to_string(),
            ExportFileKind::Outside => free_name(&path, &taken),
            _ => file.name.clone(),
        };
        taken.insert(name.clone());
        names.insert(path, name);
    }

    let left_out: Vec<&Mention> =
        choice.leave_out.iter().filter_map(|index| offer.mentions.get(*index as usize)).collect();
    let mut files = BTreeMap::new();
    for (path, name) in &names {
        let text = match config.texts.get(path) {
            Some(text) => {
                let text = with_new_includes(config, path, text, &names);
                without(path, &text, &left_out)?
            }
            None => read_named(path).unwrap_or_default(),
        };
        files.insert(name.clone(), text);
    }
    let still_there = search(&files, &spellings(config, &left_out));
    let left_out = left_out.iter().map(|mention| mention.path.join(".")).collect();
    Ok(ExportContent { files, still_there, left_out })
}

pub fn folder_of(config: &LoadedConfig) -> &Path {
    config.root.parent().unwrap_or(Path::new(""))
}

fn config_files(config: &LoadedConfig) -> impl Iterator<Item = &Path> {
    let files = config.tree.files.iter().filter(|file| file.exists && file.owner != FileOwner::Noctalia);
    files.map(|file| Path::new(file.path.as_str()))
}

fn read_named(path: &Path) -> Option<String> {
    let size = fs::metadata(path).ok()?.len();
    (size <= MAX_FILE).then(|| fs::read_to_string(path).ok())?
}

fn free_name(path: &Path, taken: &BTreeSet<String>) -> String {
    let stem = path.file_stem().unwrap_or_default().display();
    let end = path.extension().map(|end| format!(".{}", end.display())).unwrap_or_default();
    let first = format!("{OUTSIDE}/{stem}{end}");
    let others = (2..).map(|number| format!("{OUTSIDE}/{stem}-{number}{end}"));
    std::iter::once(first).chain(others).find(|name| !taken.contains(name)).expect("there is always another number")
}

/// Points include lines at the new places. Full paths would show the home folder, and lead
/// nowhere on another computer.
fn with_new_includes(config: &LoadedConfig, path: &Path, text: &str, names: &BTreeMap<PathBuf, String>) -> String {
    let folder = folder_of(config);
    let is_moved = |path: &Path| !path.starts_with(folder);
    let renamed = editor::rename_includes(text, &|raw| {
        let include = config.includes.iter().find(|include| include.from == path && include.raw == raw)?;
        let target = names.get(&include.to)?;
        let is_full = raw.starts_with(['/', '~']) || raw.contains('$');
        (is_full || is_moved(path) || is_moved(&include.to)).then(|| relative(&names[path], target))
    });
    renamed.unwrap_or_else(|_| text.to_string())
}

/// `to` as seen from the folder of `from`. Both are relative to the same folder.
pub(crate) fn relative(from: &str, to: &str) -> String {
    let from: Vec<&str> = from.split('/').collect();
    let to: Vec<&str> = to.split('/').collect();
    let folders = from.len() - 1;
    let common = from[..folders].iter().zip(&to[..to.len() - 1]).take_while(|(a, b)| a == b).count();
    let up = vec![".."; folders - common];
    [up.as_slice(), &to[common..]].concat().join("/")
}

fn without(path: &Path, text: &str, left_out: &[&Mention]) -> Result<String, AppMessage> {
    let file = path.display().to_string();
    let mut text = text.to_string();
    for mention in left_out {
        let result = match &mention.entry {
            Some(entry) if entry.file == file => {
                let at = EntryAt { list: mention.path.clone(), index: entry.index as usize };
                editor::edit_entry(&text, &at, &[Edit::Remove { path: entry.field.clone() }])
            }
            Some(_) => continue,
            None => editor::discard(&text, &mention.path),
        };
        text = result.map_err(|_: EditError| {
            let params = [("path", mention.path.join(".")), ("file", file.clone())];
            AppMessage::new(
                MessageCode::ExportCannotLeaveOut,
                params.each_ref().map(|(key, value)| (*key, value.as_str())),
            )
        })?;
    }
    Ok(text)
}

/// The values as they are, and as the files write them.
fn spellings(config: &LoadedConfig, left_out: &[&Mention]) -> BTreeSet<String> {
    let values: BTreeSet<&str> = left_out.iter().flat_map(|mention| mention.text.lines()).collect();
    let mut found: BTreeSet<String> = values.iter().map(|value| value.to_string()).collect();
    for text in config.texts.values() {
        for (value, written) in editor::strings(text) {
            if !value.is_empty() && value.lines().all(|line| values.contains(line)) {
                found.extend(written.lines().map(str::to_string));
            }
        }
    }
    found
}

fn search(files: &BTreeMap<String, String>, values: &BTreeSet<String>) -> Vec<StillThere> {
    let values = values.iter().map(|value| value.trim());
    let values: Vec<&str> = values.filter(|value| value.chars().count() >= SEARCHED).collect();
    let mut found = BTreeSet::new();
    for (file, text) in files {
        for (line, content) in (1..).zip(text.lines()) {
            if values.iter().any(|value| content.contains(value)) {
                found.insert(StillThere { file: file.clone(), line });
            }
        }
    }
    found.into_iter().collect()
}
