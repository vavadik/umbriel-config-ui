//! Changes TOML text by replacing only the characters of the value concerned, so everything
//! else stays as the user wrote it. Knows nothing about files.

use std::ops::Range;

use serde_json::{Map, Value as Json};
use toml_edit::{Array, Document, DocumentMut, Item, Key, TableLike, Value};

use crate::config_tree::{table_json, value_json};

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

/// Adds `entry` to `include.files` or `include.optional.files`, before `before` if that is listed.
pub fn add_include(text: &str, optional: bool, entry: &str, before: Option<&str>) -> Result<String, EditError> {
    let path = include_path(optional);
    let document = parse(text)?;
    let quoted = Value::from(entry).to_string();
    let position = match find(&document, &path) {
        Found::Value(Value::Array(files)) => {
            if files.iter().any(|file| file.as_str() == Some(entry)) {
                return Ok(text.to_string());
            }
            let next = files.iter().find(|file| before.is_some() && file.as_str() == before);
            let neighbour = next.or_else(|| files.iter().last());
            neighbour.and_then(Value::span).map(|span| (span, next.is_some()))
        }
        _ => None,
    };
    let Some((span, goes_before)) = position else {
        let value = Value::Array(Array::from_iter([entry]));
        return apply(text, &[Edit::Set { path, value }]);
    };
    // Follow the list's own layout: one entry per line, or all on one.
    let indent = &text[line_start(text, span.start)..span.start];
    let gap = if indent.trim().is_empty() { format!("{}{indent}", newline(text)) } else { " ".into() };
    let result = if goes_before {
        splice(text, span.start..span.start, &format!("{quoted},{gap}"))
    } else {
        splice(text, span.end..span.end, &format!(",{gap}{quoted}"))
    };
    parse(&result)?;
    Ok(result)
}

/// Changes include entries, for staged copies.
pub fn rename_includes(text: &str, rename: &dyn Fn(&str) -> Option<String>) -> Result<String, EditError> {
    let document = parse(text)?;
    let mut changes = Vec::new();
    for optional in [false, true] {
        if let Found::Value(Value::Array(files)) = find(&document, &include_path(optional)) {
            for file in files {
                if let (Some(name), Some(span)) = (file.as_str().and_then(rename), file.span()) {
                    changes.push((span, Value::from(name).to_string()));
                }
            }
        }
    }
    changes.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
    Ok(changes.into_iter().fold(text.to_string(), |text, (span, name)| splice(&text, span, &name)))
}

fn include_path(optional: bool) -> Vec<String> {
    let path: &[&str] = if optional { &["include", "optional", "files"] } else { &["include", "files"] };
    path.iter().map(|key| key.to_string()).collect()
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

fn set(text: &str, path: &[String], value: &Value) -> Result<String, EditError> {
    let document = parse(text)?;
    let new = bare(value.clone());
    if let Some(depth) = inline_parent(&document, path) {
        return edit_inline(text, &document, path, depth, Some(value));
    }
    match find(&document, path) {
        Found::Value(old) => {
            let span = old.span().ok_or(EditError::Unexpected)?;
            if !comments(&text[span.clone()]).is_empty() {
                return Err(EditError::LosesComment);
            }
            Ok(splice(text, span, &new))
        }
        Found::Table => Err(EditError::NotATable(path.to_vec())),
        Found::Blocked(depth) => Err(EditError::NotATable(path[..depth].to_vec())),
        Found::Missing(depth) => Ok(insert(text, &document, path, depth, &new)),
    }
}

fn remove(text: &str, path: &[String]) -> Result<String, EditError> {
    let document = parse(text)?;
    if let Some(depth) = inline_parent(&document, path) {
        return edit_inline(text, &document, path, depth, None);
    }
    match find(&document, path) {
        Found::Value(old) => {
            let span = old.span().ok_or(EditError::Unexpected)?;
            if !comments(&text[span.clone()]).is_empty() {
                return Err(EditError::LosesComment);
            }
            Ok(splice(text, line_start(text, span.start)..line_end(text, span.end), ""))
        }
        Found::Table => Err(EditError::NotATable(path.to_vec())),
        Found::Missing(_) | Found::Blocked(_) => Ok(text.to_string()),
    }
}

/// Adds a line for a key whose first `depth` parents exist.
fn insert(text: &str, document: &Document<&str>, path: &[String], depth: usize, value: &str) -> String {
    let end = newline(text);
    // The closest parent with its own header. Tables made of dotted keys belong to it.
    let mut table = document.as_table();
    let mut header = 0;
    let mut owner = (0, table);
    for (index, key) in path[..depth].iter().enumerate() {
        table = table[key.as_str()].as_table().expect("inline tables are handled before");
        if !table.is_dotted() {
            header = index + 1;
            owner = (header, table);
        }
    }
    let (_, owner) = owner;
    // Only known through its children, like [a.b] for "a", so it needs a header of its own.
    let has_header = !owner.is_implicit() && (header > 0 || path.len() == 1);
    if has_header {
        let last = last_value(table).or_else(|| last_value(owner));
        let at = match last {
            Some(position) => line_end(text, position),
            None if header == 0 => 0,
            None => line_end(text, owner.span().map_or(0, |span| span.start)),
        };
        let line = format!("{} = {value}{end}", dotted(&path[header..]));
        let missing_end = if at > 0 && !text[..at].ends_with('\n') { end } else { "" };
        return splice(text, at..at, &format!("{missing_end}{line}"));
    }
    let (key, parents) = path.split_last().expect("a path is never empty");
    let mut result = text.to_string();
    if !result.is_empty() {
        if !result.ends_with('\n') {
            result.push_str(end);
        }
        result.push_str(end);
    }
    result + &format!("[{}]{end}{} = {value}{end}", dotted(parents), Key::new(key).display_repr())
}

/// Where the last value written directly under this table's header ends.
fn last_value(table: &toml_edit::Table) -> Option<usize> {
    let ends = table.iter().filter_map(|(_, item)| match item {
        Item::Value(value) => value.span().map(|span| span.end),
        Item::Table(table) if table.is_dotted() => last_value(table),
        _ => None,
    });
    ends.max()
}

/// How many keys lead to the outermost `{ ... }` on the way to this path.
fn inline_parent(document: &Document<&str>, path: &[String]) -> Option<usize> {
    let mut item = document.as_item();
    for (depth, key) in path.iter().enumerate() {
        if item.is_inline_table() {
            return Some(depth);
        }
        item = item.as_table_like()?.get(key)?;
    }
    None
}

fn edit_inline(
    text: &str,
    document: &Document<&str>,
    path: &[String],
    depth: usize,
    value: Option<&Value>,
) -> Result<String, EditError> {
    let Found::Value(outer) = find(document, &path[..depth]) else {
        return Err(EditError::Unexpected);
    };
    let span = outer.span().ok_or(EditError::Unexpected)?;
    if !comments(&text[span.clone()]).is_empty() {
        return Err(EditError::LosesComment);
    }
    let source = format!("x = {}\n", &text[span.clone()]);
    let mut copy: DocumentMut = source.parse().map_err(|_| EditError::Unexpected)?;
    let mut table: &mut dyn TableLike = copy["x"].as_table_like_mut().ok_or(EditError::Unexpected)?;
    let (last, parents) = path[depth..].split_last().ok_or(EditError::Unexpected)?;
    for (index, key) in parents.iter().enumerate() {
        if value.is_none() && !table.contains_key(key) {
            return Ok(text.to_string());
        }
        let item = table.entry(key).or_insert(Item::Value(Value::InlineTable(Default::default())));
        table = item.as_table_like_mut().ok_or(EditError::NotATable(path[..=depth + index].to_vec()))?;
    }
    match (value, table.get_mut(last)) {
        (Some(value), Some(Item::Value(old))) => {
            let decor = old.decor().clone();
            *old = value.clone();
            *old.decor_mut() = decor;
        }
        (Some(value), _) => {
            // The space before the closing brace belongs to the last value.
            let mut value = value.clone();
            if let Some((_, Item::Value(last))) = table.iter_mut().last() {
                let suffix = last.decor().suffix().and_then(|raw| raw.as_str()).unwrap_or("").to_string();
                last.decor_mut().set_suffix("");
                *value.decor_mut() = toml_edit::Decor::new(" ", suffix);
            }
            table.insert(last, Item::Value(value));
        }
        (None, _) => {
            table.remove(last);
        }
    }
    let new = bare(copy["x"].as_value().ok_or(EditError::Unexpected)?.clone());
    Ok(splice(text, span, &new))
}

/// The value without the space or comment around it.
fn bare(mut value: Value) -> String {
    value.decor_mut().clear();
    value.to_string()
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
    if expected == actual && comment_lines(before) == comment_lines(after) { Ok(()) } else { Err(EditError::Unexpected) }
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
