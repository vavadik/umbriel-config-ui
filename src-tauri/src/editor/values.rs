//! Setting and removing single values, and the include lists.

use std::ops::Range;

use toml_edit::{Array, Document, DocumentMut, InlineTable, Item, Key, TableLike, Value};

use super::{Edit, EditError, Found, apply, comments, dotted, find, line_end, line_start, newline, parse, splice};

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

/// Removes an entry from both include lists, with the comment on its line.
pub fn remove_include(text: &str, raw: &str) -> Result<String, EditError> {
    let mut text = text.to_string();
    for optional in [false, true] {
        while let Some(range) = include_range(&text, &include_path(optional), raw)? {
            text = splice(&text, range, "");
            parse(&text)?;
        }
    }
    Ok(text)
}

/// Moves an entry within its list, before `before` or to the end. The comments above it and on its
/// line come along.
pub fn move_include(text: &str, raw: &str, before: Option<&str>) -> Result<String, EditError> {
    for optional in [false, true] {
        let document = parse(text)?;
        let Found::Value(Value::Array(files)) = find(&document, &include_path(optional)) else { continue };
        let place = |raw: &str| files.iter().position(|file| file.as_str() == Some(raw));
        let Some(from) = place(raw) else { continue };
        let to = match before {
            Some(before) => place(before).ok_or(EditError::Unexpected)?,
            None => files.len(),
        };
        let mut order: Vec<usize> = (0..files.len()).collect();
        order.remove(from);
        order.insert(if from < to { to - 1 } else { to }, from);
        let spans: Option<Vec<_>> = files.iter().map(Value::span).collect();
        let list = files.span().ok_or(EditError::Unexpected)?;
        let result = reorder(text, list, &spans.ok_or(EditError::Unexpected)?, &order)?;
        parse(&result)?;
        return Ok(result);
    }
    Err(EditError::Unexpected)
}

fn reorder(text: &str, list: Range<usize>, spans: &[Range<usize>], order: &[usize]) -> Result<String, EditError> {
    // Each entry has its lines: the comments above it, itself, and the rest of its line.
    let first = line_end(text, list.start);
    let mut lines: Vec<Range<usize>> = Vec::new();
    for span in spans {
        lines.push(lines.last().map_or(first, |line| line.end)..line_end(text, span.end));
    }
    let has_comma = |index: usize| text[spans[index].end..].starts_with(',');
    let is_alone = |(index, span): (usize, &Range<usize>)| {
        let (start, end) = (line_start(text, span.start), lines[index].end);
        let rest = text[span.end..end].trim_start_matches(',').trim();
        let is_last = index + 1 == spans.len();
        start >= lines[index].start
            && text[start..span.start].trim().is_empty()
            && (rest.is_empty() || rest.starts_with('#'))
            && (is_last || has_comma(index))
    };
    if spans.iter().enumerate().all(is_alone) {
        let last = spans.len() - 1;
        let moved = order.iter().enumerate().map(|(place, &index)| {
            let (line, span) = (&lines[index], &spans[index]);
            let rest = &text[span.end + usize::from(has_comma(index))..line.end];
            let comma = if place < last || has_comma(last) { "," } else { "" };
            format!("{}{comma}{rest}", &text[line.start..span.end])
        });
        return Ok(splice(text, first..lines[last].end, &moved.collect::<String>()));
    }
    if !comments(&text[list]).is_empty() {
        return Err(EditError::LosesComment);
    }
    let swaps = spans.iter().zip(order).rev();
    Ok(swaps.fold(text.to_string(), |result, (span, &index)| splice(&result, span.clone(), &text[spans[index].clone()])))
}

/// What to cut out for the first such entry.
fn include_range(text: &str, path: &[String], raw: &str) -> Result<Option<Range<usize>>, EditError> {
    let document = parse(text)?;
    let Found::Value(Value::Array(files)) = find(&document, path) else { return Ok(None) };
    let Some(span) = files.iter().find(|file| file.as_str() == Some(raw)).and_then(Value::span) else {
        return Ok(None);
    };
    let rest = &text[span.end..];
    let comma = rest.trim_start().starts_with(',').then(|| span.end + rest.find(',').expect("just seen") + 1);
    let end = comma.unwrap_or(span.end);
    let line = line_start(text, span.start)..line_end(text, end);
    let after = text[end..line.end].trim();
    if text[line.start..span.start].trim().is_empty() && (after.is_empty() || after.starts_with('#')) {
        return Ok(Some(line));
    }
    let spaces = |from: usize| text[from..].len() - text[from..].trim_start_matches([' ', '\t']).len();
    if comma.is_some() {
        return Ok(Some(span.start..end + spaces(end)));
    }
    // The last one takes the comma before it along.
    let before = text[..span.start].trim_end();
    Ok(Some(if before.ends_with(',') { before.len() - 1..end } else { span.start..end }))
}

fn include_path(optional: bool) -> Vec<String> {
    let path: &[&str] = if optional { &["include", "optional", "files"] } else { &["include", "files"] };
    path.iter().map(|key| key.to_string()).collect()
}

pub(super) fn set(text: &str, path: &[String], value: &Value) -> Result<String, EditError> {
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
        Found::Table => match value {
            Value::InlineTable(fields) => replace_fields(text, &document, path, fields),
            _ => Err(EditError::NotATable(path.to_vec())),
        },
        Found::Blocked(depth) => Err(EditError::NotATable(path[..depth].to_vec())),
        Found::Missing(depth) => Ok(insert(text, &document, path, depth, &new)),
    }
}

/// Gives a table with lines of its own exactly these fields.
fn replace_fields(
    text: &str,
    document: &Document<&str>,
    path: &[String],
    fields: &InlineTable,
) -> Result<String, EditError> {
    let old = path.iter().try_fold(document.as_item(), |item, key| item.as_table_like()?.get(key));
    let old = old.and_then(Item::as_table_like).ok_or(EditError::Unexpected)?;
    let field = |key: &str| [path, &[key.to_string()]].concat();
    let gone = old.iter().map(|(key, _)| key).filter(|key| !fields.contains_key(key));
    // New fields first, because a table made of dotted keys ends with its last one.
    let text = fields.iter().try_fold(text.to_string(), |text, (key, value)| set(&text, &field(key), value))?;
    gone.map(field).try_fold(text, |text, path| remove(&text, &path))
}

pub(super) fn remove(text: &str, path: &[String]) -> Result<String, EditError> {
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
pub(super) fn inline_parent(document: &Document<&str>, path: &[String]) -> Option<usize> {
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
