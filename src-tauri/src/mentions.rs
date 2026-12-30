//! Finds what the config files mention that matters to others: commands, environment variables
//! and files.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value as Json;
use ts_rs::TS;

use crate::config_tree::{FileOwner, LoadedConfig, resolve};
use crate::editor::json_of;
use crate::schema::Schema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MentionKind {
    Command,
    Environment,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Mention {
    pub kind: MentionKind,
    /// Of the whole keybind, setting or list.
    pub path: Vec<String>,
    /// For something inside a list.
    pub entry: Option<EntryPlace>,
    /// The commands or values, one per line. Several when more than one file sets it.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EntryPlace {
    pub file: String,
    pub index: u32,
    pub field: Vec<String>,
}

/// In every file but Noctalia's, also where a later file wins.
pub fn mentions(config: &LoadedConfig, schema: &Schema) -> Vec<Mention> {
    let mut found: Vec<Mention> = Vec::new();
    for (file, json) in jsons(config) {
        let place = |index, field: Vec<String>| EntryPlace { file: file.display().to_string(), index, field };
        let mut add = |kind, path: &[&str], entry: Option<EntryPlace>, text: String| {
            if text.is_empty() {
                return;
            }
            let same = found.iter_mut().find(|other| other.path == path && other.entry == entry);
            match same {
                Some(other) if format!("\n{}\n", other.text).contains(&format!("\n{text}\n")) => {}
                Some(other) => other.text = format!("{}\n{text}", other.text),
                None => {
                    let path = path.iter().map(|key| key.to_string()).collect();
                    found.push(Mention { kind, path, entry, text });
                }
            }
        };
        for (name, value) in fields(&json["environment"]) {
            add(MentionKind::Environment, &["environment", name], None, lines(value));
        }
        for (chord, value) in fields(&json["keybinds"]) {
            let actions = [value, &value["action"], &value["release"]];
            let commands = actions.into_iter().filter_map(Json::as_str).filter(|action| runs_something(action));
            add(MentionKind::Command, &["keybinds", chord], None, commands.collect::<Vec<_>>().join("\n"));
        }
        visit_texts(&json, &mut Vec::new(), &mut Vec::new(), &mut |path, indexes, text| {
            let is_action = || schema.find(path).is_some_and(|option| option.format.as_deref() == Some("action"));
            if path[0] == "keybinds" || !runs_something(text) || !is_action() {
                return;
            }
            let list = path.iter().position(|key| key.ends_with("[]")).zip(indexes.first());
            let (path, entry) = match list {
                Some((list, index)) => (&path[..=list], Some(place(*index, path[list + 1..].to_vec()))),
                None => (path, None),
            };
            let path: Vec<_> = path.iter().map(|key| key.trim_end_matches("[]")).collect();
            add(MentionKind::Command, &path, entry, text.into());
        });
        add(MentionKind::Command, &["general", "autostart"], None, lines(&json["general"]["autostart"]));
        for (event, value) in fields(&json["events"]) {
            add(MentionKind::Command, &["events", event], None, lines(value));
        }
        for (index, entry) in (0..).zip(json["scratchpad"].as_array().into_iter().flatten()) {
            let field = "spawn_when_empty";
            add(MentionKind::Command, &["scratchpad"], Some(place(index, vec![field.into()])), lines(&entry[field]));
        }
    }
    found
}

/// In case of doubt it does.
fn runs_something(action: &str) -> bool {
    // Umbriel removes quotes from the words, also in the middle of one. What a backslash does
    // there isn't worth copying.
    if action.contains('\\') {
        return true;
    }
    let action = action.replace(['"', '\''], "");
    let mut words = action.split_whitespace();
    words.next().is_some_and(|name| name == "spawn" || name == "spawn-floating")
        || words.any(|word| word.starts_with("--pipe"))
}

fn lines(value: &Json) -> String {
    match value {
        Json::String(text) => text.clone(),
        Json::Array(items) => items.iter().map(lines).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

fn fields(value: &Json) -> impl Iterator<Item = (&str, &Json)> {
    value.as_object().into_iter().flatten().map(|(key, value)| (key.as_str(), value))
}

/// The files that settings name, such as shaders. Whether they exist is not checked.
pub fn named_files(config: &LoadedConfig, schema: &Schema, env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for (file, json) in jsons(config) {
        let folder = file.parent().unwrap_or(Path::new(""));
        let mut visit = |path: &[String], _: &[u32], text: &str| {
            if names_file(schema, path, text) {
                found.push(resolve(text, folder, env));
            }
        };
        visit_texts(&json, &mut Vec::new(), &mut Vec::new(), &mut visit);
    }
    found.sort();
    found.dedup();
    found
}

/// Whether this is the path of a file. The path of the setting is as in the schema.
pub(crate) fn names_file(schema: &Schema, path: &[String], text: &str) -> bool {
    let is_path = || schema.find(path).is_some_and(|option| option.format.as_deref() == Some("path"));
    // The others are words such as "edid".
    text.contains(['/', '.']) && !matches!(path[0].as_str(), "drm" | "include") && is_path()
}

/// Paths are as in the schema, so a list is written `passes[]`. The numbers are the places in
/// those lists.
fn visit_texts(
    value: &Json,
    path: &mut Vec<String>,
    indexes: &mut Vec<u32>,
    visit: &mut dyn FnMut(&[String], &[u32], &str),
) {
    match value {
        Json::String(text) if !path.is_empty() => visit(path, indexes, text),
        Json::Object(fields) => {
            for (key, value) in fields {
                path.push(key.clone());
                visit_texts(value, path, indexes, visit);
                path.pop();
            }
        }
        Json::Array(items) if !path.is_empty() => {
            let last = path.len() - 1;
            let name = path[last].clone();
            for (index, item) in (0..).zip(items) {
                if item.is_object() {
                    path[last] = format!("{name}[]");
                    indexes.push(index);
                    visit_texts(item, path, indexes, visit);
                    indexes.pop();
                } else {
                    path[last] = name.clone();
                    visit_texts(item, path, indexes, visit);
                }
            }
            path[last] = name;
        }
        _ => {}
    }
}

fn jsons(config: &LoadedConfig) -> impl Iterator<Item = (&Path, Json)> {
    let files = config.tree.files.iter().filter(|file| file.exists && file.owner != FileOwner::Noctalia);
    files.filter_map(|file| {
        let (path, text) = config.texts.get_key_value(Path::new(&file.path))?;
        Some((path.as_path(), json_of(text)?))
    })
}
