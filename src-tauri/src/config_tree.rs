//! Reads the config files the way Umbriel does, and remembers where each value was set.

use std::collections::{BTreeMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::io::{self, ErrorKind};
use std::ops::Range;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use serde_json::Value as Json;
use toml_edit::{Document, Item, TableLike, Value};
use ts_rs::TS;

use crate::message::{AppMessage, MessageCode};

const APP_FOLDER: &str = "umbriel-settings";
const NOCTALIA_FILE: &str = "noctalia.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FileOwner {
    User,
    App,
    Noctalia,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ConfigFile {
    pub path: String,
    pub owner: FileOwner,
    pub optional: bool,
    pub exists: bool,
    /// Why the app can't change this file.
    pub read_only: Option<ReadOnlyReason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ReadOnlyReason {
    /// Noctalia overwrites its file.
    Noctalia,
    Permission,
}

/// The place that decides a value.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Origin {
    /// Key names, not a dotted string, because monitor names can contain dots.
    pub path: Vec<String>,
    pub file: String,
    pub line: u32,
    /// Other files that set it too, without effect. Only those the app can change.
    pub also_in: Vec<String>,
}

/// One `[[window_rule]]` or similar.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ListEntry {
    /// Key names, as in `Origin`.
    pub list: Vec<String>,
    pub file: String,
    /// Its place among the entries of that list in that file.
    pub index: u32,
    pub line: u32,
    pub value: Json,
    /// Written as `list = [{ ... }]`, which the app can't edit.
    pub inline: bool,
}

/// A file named in an include list.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct IncludeLine {
    pub from: String,
    pub to: String,
    /// As written in the file.
    pub raw: String,
    pub optional: bool,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct ConfigTree {
    /// In the order they apply: later files win.
    pub files: Vec<ConfigFile>,
    /// Those of one list are in its order.
    pub includes: Vec<IncludeLine>,
    pub origins: Vec<Origin>,
    /// Tables without a single key, such as `[output.DP-1]`, in every file that has them.
    pub empty_tables: Vec<Origin>,
    pub entries: Vec<ListEntry>,
}

/// The config files as they were read.
#[derive(Debug, Clone)]
pub struct LoadedConfig {
    pub root: PathBuf,
    pub tree: ConfigTree,
    pub texts: BTreeMap<PathBuf, String>,
    pub includes: Vec<Include>,
}

#[derive(Debug, Clone)]
pub struct Include {
    pub from: PathBuf,
    pub to: PathBuf,
    /// As written in the file.
    pub raw: String,
    pub optional: bool,
}

impl LoadedConfig {
    /// The folder with the files this app creates.
    pub fn app_folder(&self) -> PathBuf {
        self.root.parent().unwrap_or(Path::new("")).join(APP_FOLDER)
    }
}

/// What a file says, instead of what is on the disk.
#[derive(Debug, Clone, Copy)]
pub enum Text<'a> {
    Is(&'a str),
    /// As if there were no such file.
    Missing,
}

pub fn load_config(root: &Path, env: &dyn Fn(&str) -> Option<String>) -> Result<LoadedConfig, AppMessage> {
    load_config_with(root, env, &BTreeMap::new())
}

/// As if these files had other texts.
pub fn load_config_with(
    root: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    replaced: &BTreeMap<&Path, Text>,
) -> Result<LoadedConfig, AppMessage> {
    let read = |path: &Path| match replaced.get(path) {
        Some(Text::Is(text)) => Ok(text.to_string()),
        Some(Text::Missing) => Err(ErrorKind::NotFound.into()),
        None => fs::read_to_string(path),
    };
    load_config_from(root, env, &read)
}

/// Every file comes from `read`. A file that is "not found" counts as missing.
pub fn load_config_from(
    root: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    read: &dyn Fn(&Path) -> io::Result<String>,
) -> Result<LoadedConfig, AppMessage> {
    let mut loader = Loader {
        env,
        read,
        config_folder: root.parent().unwrap_or(Path::new("")).to_path_buf(),
        visited: HashSet::new(),
        files: Vec::new(),
        texts: BTreeMap::new(),
        includes: Vec::new(),
    };
    let merged = loader.load(root, false)?;
    let includes = loader.includes.iter().map(|line| IncludeLine {
        from: line.from.display().to_string(),
        to: line.to.display().to_string(),
        raw: line.raw.clone(),
        optional: line.optional,
    });
    let mut tree = ConfigTree { files: loader.files, includes: includes.collect(), ..Default::default() };
    collect(merged, &mut Vec::new(), &mut tree);
    find_other_files(&mut tree, &loader.texts);
    find_empty_tables(&mut tree, &loader.texts);
    Ok(LoadedConfig { root: root.to_path_buf(), tree, texts: loader.texts, includes: loader.includes })
}

type Table = BTreeMap<String, Node>;

enum Node {
    Table(Table),
    /// An array holding only tables. Umbriel adds these up across files.
    List(Vec<Entry>),
    Value(Place),
}

struct Entry {
    place: Place,
    value: Json,
    inline: bool,
}

struct Place {
    file: String,
    line: u32,
}

struct Loader<'a> {
    env: &'a dyn Fn(&str) -> Option<String>,
    read: &'a dyn Fn(&Path) -> io::Result<String>,
    config_folder: PathBuf,
    visited: HashSet<PathBuf>,
    files: Vec<ConfigFile>,
    texts: BTreeMap<PathBuf, String>,
    includes: Vec<Include>,
}

impl Loader<'_> {
    /// A file merged with its own includes, before anything else is applied to it.
    fn load(&mut self, path: &Path, optional: bool) -> Result<Table, AppMessage> {
        let identity = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if self.visited.contains(&identity) {
            return Ok(Table::new());
        }
        let text = match (self.read)(path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                self.record(path, optional, false);
                return Ok(Table::new());
            }
            Err(error) => return Err(unreadable(path, &error.to_string())),
        };
        self.visited.insert(identity);
        let document = Document::parse(text.as_str()).map_err(|error| unreadable(path, &error.to_string()))?;

        let mut merged = Table::new();
        for (raw, target, optional) in self.includes(document.as_table(), path) {
            self.includes.push(Include { from: path.to_path_buf(), to: target.clone(), raw, optional });
            let included = self.load(&target, optional)?;
            merge(&mut merged, included);
        }
        let source = Source { file: path.display().to_string(), text: &text };
        let mut own = source.table(document.as_table());
        own.remove("include");
        merge(&mut merged, own);
        self.record(path, optional, true);
        self.texts.insert(path.to_path_buf(), text);
        Ok(merged)
    }

    fn includes(&self, table: &dyn TableLike, path: &Path) -> Vec<(String, PathBuf, bool)> {
        let Some(include) = table.get("include").and_then(Item::as_table_like) else {
            return Vec::new();
        };
        let optional = include.get("optional").and_then(Item::as_table_like);
        let files = |section: &dyn TableLike| -> Vec<String> {
            let array = section.get("files").and_then(Item::as_array);
            array.into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
        };
        let folder = path.parent().unwrap_or(Path::new(""));
        let required = files(include).into_iter().map(|file| (file, false));
        let optional = optional.map(files).unwrap_or_default().into_iter().map(|file| (file, true));
        required
            .chain(optional)
            .map(|(file, optional)| (file.clone(), resolve(&file, folder, self.env), optional))
            .collect()
    }

    fn record(&mut self, path: &Path, optional: bool, exists: bool) {
        let owner = if path == self.config_folder.join(NOCTALIA_FILE) {
            FileOwner::Noctalia
        } else if path.starts_with(self.config_folder.join(APP_FOLDER)) {
            FileOwner::App
        } else {
            FileOwner::User
        };
        let read_only = match owner {
            FileOwner::Noctalia => Some(ReadOnlyReason::Noctalia),
            // It may exist only in memory.
            _ if exists && path.exists() && !can_replace(path) => Some(ReadOnlyReason::Permission),
            _ => None,
        };
        self.files.push(ConfigFile { path: path.display().to_string(), owner, optional, exists, read_only });
    }
}

/// The path that a file in `folder` means, with `~` and variables as in Umbriel.
pub(crate) fn resolve(raw: &str, folder: &Path, env: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    let expanded = expand(raw, env);
    let home = env("HOME").filter(|home| !home.is_empty());
    let path = match (expanded.strip_prefix('~'), home) {
        (Some(""), Some(home)) => PathBuf::from(home),
        (Some(rest), Some(home)) if rest.starts_with('/') => Path::new(&home).join(&rest[1..]),
        _ => PathBuf::from(&expanded),
    };
    normalize(&folder.join(path))
}

/// Replaces `$NAME` and `${NAME}`. Unset variables become empty, as in Umbriel.
fn expand(raw: &str, env: &dyn Fn(&str) -> Option<String>) -> String {
    let mut result = String::new();
    let mut rest = raw;
    while let Some(start) = rest.find('$') {
        result.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let (name, tail) = if let Some(braced) = after.strip_prefix('{') {
            match braced.split_once('}') {
                Some(parts) => parts,
                None => ("", after),
            }
        } else {
            let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let end = after.find(|c| !is_name(c)).unwrap_or(after.len());
            match after.chars().next() {
                Some(first) if first.is_ascii_digit() => ("", after),
                _ => after.split_at(end),
            }
        };
        if tail.len() == after.len() {
            result.push('$');
        } else {
            result.push_str(&env(name).unwrap_or_default());
        }
        rest = tail;
    }
    result + rest
}

/// Replacing a file needs write access to its folder too. This only asks, because opening the
/// file for writing would make Umbriel reload.
pub(crate) fn can_replace(path: &Path) -> bool {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let writable = |path: &Path| {
        CString::new(path.as_os_str().as_bytes())
            // SAFETY: the pointer is a valid C string for the duration of the call.
            .is_ok_and(|path| unsafe { libc::access(path.as_ptr(), libc::W_OK) } == 0)
    };
    writable(&target) && target.parent().is_some_and(writable)
}

/// The same rules as `deepMerge` in Umbriel's `config_merge.cpp`.
fn merge(base: &mut Table, overlay: Table) {
    for (key, node) in overlay {
        match (base.get_mut(&key), node) {
            (Some(Node::Table(base)), Node::Table(overlay)) => merge(base, overlay),
            (Some(Node::List(base)), Node::List(overlay)) => base.extend(overlay),
            (_, node) => {
                base.insert(key, node);
            }
        }
    }
}

struct Source<'a> {
    file: String,
    text: &'a str,
}

impl Source<'_> {
    fn table(&self, table: &dyn TableLike) -> Table {
        table.iter().map(|(key, item)| (key.to_string(), self.node(item))).collect()
    }

    fn node(&self, item: &Item) -> Node {
        if let Some(table) = item.as_table_like() {
            return Node::Table(self.table(table));
        }
        if let Some(tables) = item.as_array_of_tables() {
            let entry = |table: &toml_edit::Table| Entry {
                place: self.place(table.span()),
                value: table_json(table),
                inline: false,
            };
            return Node::List(tables.iter().map(entry).collect());
        }
        if let Some(array) = item.as_array()
            && !array.is_empty()
            && array.iter().all(Value::is_inline_table)
        {
            let entry =
                |value: &Value| Entry { place: self.place(value.span()), value: value_json(value), inline: true };
            return Node::List(array.iter().map(entry).collect());
        }
        Node::Value(self.place(item.span()))
    }

    fn place(&self, span: Option<Range<usize>>) -> Place {
        let start = span.map_or(0, |span| span.start);
        let line = 1 + self.text.as_bytes()[..start].iter().filter(|byte| **byte == b'\n').count();
        Place { file: self.file.clone(), line: line as u32 }
    }
}

fn collect(table: Table, path: &mut Vec<String>, tree: &mut ConfigTree) {
    for (key, node) in table {
        path.push(key);
        match node {
            Node::Table(table) => collect(table, path, tree),
            Node::Value(place) => {
                tree.origins.push(Origin {
                    path: path.clone(),
                    file: place.file,
                    line: place.line,
                    also_in: Vec::new(),
                });
            }
            Node::List(entries) => {
                let mut counts: BTreeMap<String, u32> = BTreeMap::new();
                for Entry { place, value, inline } in entries {
                    let count = counts.entry(place.file.clone()).or_default();
                    let index = std::mem::replace(count, *count + 1);
                    let Place { file, line } = place;
                    tree.entries.push(ListEntry { list: path.clone(), file, index, line, value, inline });
                }
            }
        }
        path.pop();
    }
}

fn find_empty_tables(tree: &mut ConfigTree, texts: &BTreeMap<PathBuf, String>) {
    fn collect(source: &Source, table: &dyn TableLike, path: &mut Vec<String>, found: &mut Vec<Origin>) {
        for (key, item) in table.iter() {
            let Some(inner) = item.as_table_like() else { continue };
            path.push(key.to_string());
            if inner.is_empty() {
                let Place { file, line } = source.place(item.span());
                found.push(Origin { path: path.clone(), file, line, also_in: Vec::new() });
            }
            collect(source, inner, path, found);
            path.pop();
        }
    }
    for file in &tree.files {
        let Some(text) = texts.get(Path::new(&file.path)) else { continue };
        let Ok(document) = Document::parse(text.as_str()) else { continue };
        let source = Source { file: file.path.clone(), text };
        collect(&source, document.as_table(), &mut Vec::new(), &mut tree.empty_tables);
    }
}

fn find_other_files(tree: &mut ConfigTree, texts: &BTreeMap<PathBuf, String>) {
    let editable = tree.files.iter().filter(|file| file.read_only.is_none());
    let documents: Vec<_> = editable
        .filter_map(|file| Some((file.path.clone(), Document::parse(texts.get(Path::new(&file.path))?.as_str()).ok()?)))
        .collect();
    for origin in &mut tree.origins {
        let others = documents.iter().filter(|(file, _)| *file != origin.file);
        origin.also_in = others
            .filter(|(_, document)| {
                let table: &dyn TableLike = document.as_table();
                let (last, groups) = origin.path.split_last().expect("a value has a name");
                let group = groups.iter().try_fold(table, |table, key| table.get(key)?.as_table_like());
                group.is_some_and(|group| group.contains_key(last))
            })
            .map(|(file, _)| file.clone())
            .collect();
        origin.also_in.dedup();
    }
}

pub(crate) fn table_json(table: &dyn TableLike) -> Json {
    Json::Object(table.iter().map(|(key, item)| (key.to_string(), item_json(item))).collect())
}

fn item_json(item: &Item) -> Json {
    match item {
        Item::None => Json::Null,
        Item::Value(value) => value_json(value),
        Item::Table(table) => table_json(table),
        Item::ArrayOfTables(tables) => tables.iter().map(|table| table_json(table)).collect(),
    }
}

pub(crate) fn value_json(value: &Value) -> Json {
    match value {
        Value::String(text) => text.value().as_str().into(),
        Value::Integer(number) => (*number.value()).into(),
        Value::Float(number) => (*number.value()).into(),
        Value::Boolean(flag) => (*flag.value()).into(),
        Value::Datetime(date) => date.value().to_string().into(),
        Value::Array(array) => array.iter().map(value_json).collect(),
        Value::InlineTable(table) => table_json(table),
    }
}

/// Resolves `.` and `..` by name only, so a link's own folder stays the reference point.
fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            part => result.push(part),
        }
    }
    result
}

pub(crate) fn unreadable(path: &Path, detail: &str) -> AppMessage {
    AppMessage::new(MessageCode::ConfigUnreadable, [("file", &path.display().to_string()), ("detail", detail.trim())])
}
