//! Whole `[[list]]` entries: their text, changing one, and putting them elsewhere.

use std::ops::Range;

use serde_json::Value as Json;
use toml_edit::{Item, Value};

use super::pieces::{Step, cut, lines_like, pieces, with_comment_above};
use super::{
    Edit, EditError, Found, apply, comment_lines, comments, dotted, find, line_end, line_start, newline, parse, splice,
};
use crate::config_tree::table_json;
use crate::save::from_json;

/// The n-th `[[list]]` entry of one text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryAt {
    pub list: Vec<String>,
    pub index: usize,
}

/// The whole text of an entry: comments directly above, header, keys, sub-tables.
pub fn entry_text(text: &str, at: &EntryAt) -> Result<String, EditError> {
    Ok(lines_like(text, &text[range(text, at)?.lines]))
}

/// `edits` have paths inside the entry.
pub fn edit_entry(text: &str, at: &EntryAt, edits: &[Edit]) -> Result<String, EditError> {
    let place = range(text, at)?;
    let header = place.header.start - place.lines.start..place.header.end - place.lines.start;
    let mut entry = text[place.lines.clone()].to_string();
    // On its own, an entry reads like a table: [[a]] becomes " [a] ", at the same length.
    entry.replace_range(header.clone(), &format!(" {} ", &entry[header.start + 1..header.end - 1]));
    let inside = |path: &[String]| at.list.iter().chain(path).cloned().collect::<Vec<_>>();
    let edits: Vec<Edit> = edits
        .iter()
        .map(|edit| match edit {
            Edit::Set { path, value } => Edit::Set { path: inside(path), value: value.clone() },
            Edit::Remove { path } => Edit::Remove { path: inside(path) },
        })
        .collect();
    entry = apply(&entry, &edits)?;
    for edit in &edits {
        if let Edit::Remove { path } = edit {
            entry = drop_empty_parents(entry, path, at.list.len())?;
        }
    }
    entry.replace_range(header.clone(), &format!("[{}]", &entry[header.start + 1..header.end - 1]));
    let result = splice(text, place.lines, &entry);
    check(text, &result, at, |entries| {
        let changed = entries_of(&result, &at.list)?.get(at.index).cloned();
        entries[at.index] = changed.ok_or(EditError::Unexpected)?;
        Ok(())
    })?;
    Ok(result)
}

/// Before entry `index`; at the end of the list when there is no such entry.
pub fn insert_entry(text: &str, at: &EntryAt, entry: &str) -> Result<String, EditError> {
    let end = newline(text);
    let count = entries_of(text, &at.list)?.len();
    let entry = lines_like(text, entry);
    let result = if at.index < count {
        let start = range(text, at)?.lines.start;
        splice(text, start..start, &format!("{entry}{end}"))
    } else {
        let position = match count {
            0 => text.len(),
            _ => range(text, &EntryAt { index: count - 1, ..at.clone() })?.lines.end,
        };
        let (before, after) = text.split_at(position);
        let missing_end = if before.is_empty() || before.ends_with('\n') { "" } else { end };
        let is_open = before.trim().is_empty() || before.ends_with(&format!("{end}{end}"));
        let above = if is_open { "" } else { end };
        let below = if after.is_empty() || after.starts_with(end) { "" } else { end };
        format!("{before}{missing_end}{above}{entry}{below}{after}")
    };
    let added = entries_of(&entry, &at.list)?.pop().ok_or(EditError::Unexpected)?;
    check(text, &result, at, |entries| {
        entries.insert(at.index.min(entries.len()), added);
        Ok(())
    })?;
    let mut lines = comment_lines(&result);
    for line in comment_lines(&entry) {
        let position = lines.iter().position(|other| *other == line).ok_or(EditError::Unexpected)?;
        lines.remove(position);
    }
    same_lines(lines, comment_lines(text))?;
    Ok(result)
}

pub fn remove_entry(text: &str, at: &EntryAt) -> Result<String, EditError> {
    let lines = range(text, at)?.lines;
    let result = cut(text, lines.clone());
    check(text, &result, at, |entries| {
        entries.remove(at.index);
        Ok(())
    })?;
    let mut kept = comment_lines(&text[..lines.start]);
    kept.extend(comment_lines(&text[lines.end..]));
    same_lines(comment_lines(&result), kept)?;
    Ok(result)
}

/// A new entry as text. Tables inside become dotted keys: `match.app_id = "..."`.
pub fn new_entry(list: &[String], value: &Json) -> Result<String, EditError> {
    let mut lines = format!("[[{}]]\n", dotted(list));
    let fields = value.as_object().ok_or(EditError::Unexpected)?;
    let mut fields: Vec<_> = fields.iter().collect();
    // What the entry is about comes first. The sort keeps the order of the others.
    fields.sort_by_key(|(key, _)| !matches!(key.as_str(), "match" | "name" | "index"));
    for (key, value) in fields {
        write_field(&mut lines, &mut vec![key.clone()], value)?;
    }
    parse(&lines)?;
    Ok(lines)
}

fn write_field(lines: &mut String, path: &mut Vec<String>, value: &Json) -> Result<(), EditError> {
    if let Json::Object(fields) = value {
        for (key, value) in fields {
            path.push(key.clone());
            write_field(lines, path, value)?;
            path.pop();
        }
        return Ok(());
    }
    let value = from_json(value).ok_or(EditError::Unexpected)?;
    lines.push_str(&format!("{} = {value}\n", dotted(path)));
    Ok(())
}

struct Place {
    /// Whole lines, from the comment above to the last value.
    lines: Range<usize>,
    header: Range<usize>,
}

fn range(text: &str, at: &EntryAt) -> Result<Place, EditError> {
    if at.index >= entries_of(text, &at.list)?.len() {
        return Err(EditError::Unexpected);
    }
    let document = parse(text)?;
    let mut entry: Vec<Step> = at.list.iter().cloned().map(Step::Key).collect();
    entry.push(Step::Entry(at.index));
    let all = pieces(&document)?;
    let is_part = |index: &usize| all[*index].path.starts_with(&entry);
    let first = (0..all.len()).find(is_part).ok_or(EditError::Unexpected)?;
    let last = (0..all.len()).rev().find(is_part).ok_or(EditError::Unexpected)?;
    if !(first..=last).all(|index| is_part(&index)) {
        return Err(EditError::Split);
    }
    let header = all[first].span.clone();
    let end = line_end(text, all[last].span.end);
    Ok(Place { lines: with_comment_above(text, header.start)..end, header })
}

fn entries_of(text: &str, list: &[String]) -> Result<Vec<Json>, EditError> {
    let document = parse(text)?;
    if let Found::Value(_) = find(&document, list) {
        return Err(EditError::Inline);
    }
    let item = list.iter().try_fold(document.as_item(), |item, key| item.as_table_like()?.get(key));
    match item {
        None => Ok(Vec::new()),
        Some(Item::ArrayOfTables(tables)) => Ok(tables.iter().map(|table| table_json(table)).collect()),
        Some(_) => Err(EditError::NotATable(list.to_vec())),
    }
}

/// Proves that only this list changed, and only as intended.
fn check(
    before: &str,
    after: &str,
    at: &EntryAt,
    change: impl FnOnce(&mut Vec<Json>) -> Result<(), EditError>,
) -> Result<(), EditError> {
    let mut expected = entries_of(before, &at.list)?;
    change(&mut expected)?;
    let actual = entries_of(after, &at.list).map_err(|_| EditError::Unexpected)?;
    let others = |text: &str| -> Result<Json, EditError> {
        let mut json = table_json(parse(text)?.as_table());
        super::put(&mut json, &at.list, None);
        super::prune(&mut json);
        Ok(json)
    };
    if actual == expected && others(before)? == others(after)? { Ok(()) } else { Err(EditError::Unexpected) }
}

fn same_lines(mut left: Vec<&str>, mut right: Vec<&str>) -> Result<(), EditError> {
    left.sort_unstable();
    right.sort_unstable();
    if left == right { Ok(()) } else { Err(EditError::Unexpected) }
}

/// A table left without values, unless a comment on its line would be lost.
fn drop_empty_parents(text: String, path: &[String], keep: usize) -> Result<String, EditError> {
    let mut text = text;
    for depth in (keep + 1..path.len()).rev() {
        let parent = &path[..depth];
        let document = parse(&text)?;
        let item = parent.iter().try_fold(document.as_item(), |item, key| item.as_table_like()?.get(key));
        let next = match item {
            Some(Item::Value(Value::InlineTable(table))) if table.is_empty() => {
                apply(&text, &[Edit::Remove { path: parent.to_vec() }])?
            }
            Some(Item::Table(table)) if table.is_empty() && !table.is_dotted() && !table.is_implicit() => {
                let span = table.span().ok_or(EditError::Unexpected)?;
                let lines = line_start(&text, span.start)..line_end(&text, span.end);
                if !comments(&text[lines.clone()]).is_empty() {
                    break;
                }
                splice(&text, lines, "")
            }
            _ => break,
        };
        text = next;
    }
    Ok(text)
}
