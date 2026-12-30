//! Changes TOML text by replacing only the characters of the value concerned, so everything
//! else stays as the user wrote it. Knows nothing about files.

use std::ops::Range;

use serde_json::{Map, Value as Json};
use toml_edit::{Document, Item, Key, Value};

use crate::config_tree::{table_json, value_json};

mod entries;
mod names;
mod pieces;
mod values;

pub use entries::{EntryAt, edit_entry, entry_text, insert_entry, new_entry, remove_entry};
pub use names::{add_table, discard, remove_named, rename};
pub use values::{add_include, move_include, remove_include, rename_includes};
use values::{inline_parent, remove, set};

#[derive(Debug, Clone)]
pub enum Edit {
    Set { path: Vec<String>, value: Value },
    Remove { path: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// The text isn't TOML.
    Invalid(String),
    /// A parent holds a plain value, or the target itself is a table.
    NotATable(Vec<String>),
    /// The old value has comments inside it.
    LosesComment,
    /// Another table stands between the parts of a list entry.
    Split,
    /// The list is written on one line.
    Inline,
    /// Something other than the intended value would change.
    Unexpected,
}

pub fn apply(text: &str, edits: &[Edit]) -> Result<String, EditError> {
    let mut result = text.to_string();
    for edit in edits {
        result = match edit {
            Edit::Set { path, value } => set(&result, path, value)?,
            Edit::Remove { path } => remove(&result, path)?,
        };
    }
    guard(text, &result, edits)?;
    Ok(result)
}

pub fn is_set(text: &str, path: &[String]) -> bool {
    parse(text).is_ok_and(|document| matches!(find(&document, path), Found::Value(_) | Found::Table))
}

/// Without the comments around it. None for a table with a header of its own.
pub fn value_in(text: &str, path: &[String]) -> Option<Value> {
    match find(&parse(text).ok()?, path) {
        Found::Value(value) => Some(value.clone().decorated("", "")),
        _ => None,
    }
}

/// Everything the text says. None when it isn't TOML.
pub fn json_of(text: &str) -> Option<Json> {
    parse(text).ok().map(|document| table_json(document.as_table()))
}

/// Every string value, with the way it is written, without the quotes.
pub fn strings(text: &str) -> Vec<(String, &str)> {
    fn collect<'a>(item: &Item, text: &'a str, found: &mut Vec<(String, &'a str)>) {
        if let Some(table) = item.as_table_like() {
            table.iter().for_each(|(_, item)| collect(item, text, found));
        } else if let Some(tables) = item.as_array_of_tables() {
            tables.iter().flatten().for_each(|(_, item)| collect(item, text, found));
        } else if let Some(items) = item.as_array() {
            items.iter().for_each(|value| collect(&Item::Value(value.clone()), text, found));
        } else if let (Some(value), Some(span)) = (item.as_str(), item.span()) {
            found.push((value.to_string(), text[span].trim_matches(['"', '\''])));
        }
    }
    let mut found = Vec::new();
    if let Ok(document) = parse(text) {
        collect(document.as_item(), text, &mut found);
    }
    found
}

fn parse(text: &str) -> Result<Document<&str>, EditError> {
    Document::parse(text).map_err(|error| EditError::Invalid(error.to_string().trim().to_string()))
}

enum Found<'a> {
    Value(&'a Value),
    Table,
    /// Nothing at this path. The parents exist up to this many keys.
    Missing(usize),
    /// The value at this many keys is not a table.
    Blocked(usize),
}

fn find<'a>(document: &'a Document<&str>, path: &[String]) -> Found<'a> {
    let mut item = document.as_item();
    for (depth, key) in path.iter().enumerate() {
        let Some(table) = item.as_table_like() else {
            return Found::Blocked(depth);
        };
        match table.get(key) {
            Some(next) => item = next,
            None => return Found::Missing(depth),
        }
    }
    match item {
        Item::Value(value) => Found::Value(value),
        _ => Found::Table,
    }
}

/// Key names as TOML writes them, quoted where needed.
pub fn dotted(path: &[String]) -> String {
    path.iter().map(|key| Key::new(key).display_repr().into_owned()).collect::<Vec<_>>().join(".")
}

fn splice(text: &str, range: Range<usize>, new: &str) -> String {
    format!("{}{new}{}", &text[..range.start], &text[range.end..])
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn line_start(text: &str, position: usize) -> usize {
    text[..position].rfind('\n').map_or(0, |index| index + 1)
}

/// After the line break.
fn line_end(text: &str, position: usize) -> usize {
    text[position..].find('\n').map_or(text.len(), |index| position + index + 1)
}

/// Where the comments are, skipping "#" inside strings.
fn comments(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'#' => {
                let end = text[at..].find('\n').map_or(text.len(), |index| at + index);
                found.push(at..end);
                at = end;
            }
            quote @ (b'"' | b'\'') => {
                let triple = [quote; 3];
                let long = bytes[at..].starts_with(&triple);
                at += if long { 3 } else { 1 };
                while at < bytes.len() {
                    if bytes[at] == b'\\' && quote == b'"' {
                        at += 2;
                    } else if long && bytes[at..].starts_with(&triple) {
                        at += 3;
                        // Up to two more quotes may belong to the string.
                        while bytes.get(at) == Some(&quote) {
                            at += 1;
                        }
                        break;
                    } else if !long && bytes[at] == quote {
                        at += 1;
                        break;
                    } else {
                        at += 1;
                    }
                }
            }
            _ => at += 1,
        }
    }
    found
}

fn comment_lines(text: &str) -> Vec<&str> {
    let whole_line = |range: &Range<usize>| text[line_start(text, range.start)..range.start].trim().is_empty();
    comments(text).into_iter().filter(whole_line).map(|range| text[range].trim_end()).collect()
}

/// Proves that nothing but the intended values changed.
fn guard(before: &str, after: &str, edits: &[Edit]) -> Result<(), EditError> {
    let json = |text: &str| parse(text).map(|document| table_json(document.as_table()));
    let mut expected = json(before)?;
    for edit in edits {
        match edit {
            Edit::Set { path, value } => put(&mut expected, path, Some(value_json(value))),
            Edit::Remove { path } => put(&mut expected, path, None),
        }
    }
    let mut actual = json(after).map_err(|_| EditError::Unexpected)?;
    prune(&mut expected);
    prune(&mut actual);
    if expected == actual && comment_lines(before) == comment_lines(after) {
        Ok(())
    } else {
        Err(EditError::Unexpected)
    }
}

fn put(target: &mut Json, path: &[String], value: Option<Json>) {
    let (last, parents) = path.split_last().expect("a path is never empty");
    let mut target = target;
    for key in parents {
        let Json::Object(fields) = target else { return };
        if value.is_none() && !fields.contains_key(key) {
            return;
        }
        target = fields.entry(key.clone()).or_insert(Json::Object(Map::new()));
    }
    if let Json::Object(fields) = target {
        match value {
            Some(value) => fields.insert(last.clone(), value),
            None => fields.remove(last),
        };
    }
}

/// Removing the only dotted key of a table removes the table too, which makes no difference.
fn prune(value: &mut Json) {
    if let Json::Object(fields) = value {
        fields.values_mut().for_each(prune);
        fields.retain(|_, field| field.as_object().is_none_or(|field| !field.is_empty()));
    }
}
