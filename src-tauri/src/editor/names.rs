//! Names the user chose, such as `[output."DP-1"]`: changing and removing them.

use std::ops::Range;

use serde_json::Value as Json;
use toml_edit::Key;

use super::pieces::{Piece, Step, cut, pieces, with_comment_above};
use super::{
    EditError, Found, comment_lines, dotted, find, inline_parent, line_end, line_start, newline, parse, prune, put, remove, splice,
};
use crate::config_tree::table_json;

/// Changes the last name of `path` wherever it is written: keys, dotted keys and headers.
pub fn rename(text: &str, path: &[String], to: &str) -> Result<String, EditError> {
    let (last, parents) = path.split_last().ok_or(EditError::Unexpected)?;
    let mut target = parents.to_vec();
    target.push(to.to_string());
    let document = parse(text)?;
    if !matches!(find(&document, &target), Found::Missing(_)) {
        return Err(EditError::Unexpected);
    }
    let mut places: Vec<Range<usize>> = Vec::new();
    if inline_parent(&document, path).is_some() {
        let parent = parents.iter().try_fold(document.as_item(), |item, key| item.as_table_like()?.get(key));
        let key = parent.and_then(|item| item.as_table_like()).and_then(|table| table.get_key_value(last));
        places.push(key.and_then(|(key, _)| key.span()).ok_or(EditError::Unexpected)?);
    } else {
        for keys in written(text, &pieces(&document)?)? {
            if keys.len() >= path.len() && keys.iter().map(|(name, _)| name).take(path.len()).eq(path) {
                places.extend(keys[path.len() - 1].1.clone());
            }
        }
    }
    places.sort_by_key(|place| std::cmp::Reverse(place.start));
    let new = Key::new(to).display_repr().into_owned();
    let result = places.into_iter().fold(text.to_string(), |text, place| splice(&text, place, &new));

    let mut expected = table_json(document.as_table());
    let value = path.iter().try_fold(&expected, |json, key| json.get(key)).cloned();
    put(&mut expected, path, None);
    put(&mut expected, &target, value);
    same(expected, &result)?;
    if comment_lines(text) == comment_lines(&result) { Ok(result) } else { Err(EditError::Unexpected) }
}

/// An empty section, unless there is one.
pub fn add_table(text: &str, path: &[String]) -> Result<String, EditError> {
    let document = parse(text)?;
    match find(&document, path) {
        Found::Missing(_) => {}
        Found::Table => return Ok(text.to_string()),
        Found::Value(_) | Found::Blocked(_) => return Err(EditError::NotATable(path.to_vec())),
    }
    let end = newline(text);
    let gap = match text {
        "" => "",
        _ if text.ends_with('\n') => end,
        _ => &end.repeat(2),
    };
    let result = format!("{text}{gap}[{}]{end}", dotted(path));
    same(table_json(document.as_table()), &result)?;
    Ok(result)
}

/// Removes a named value, or a named table with everything below it.
pub fn remove_named(text: &str, path: &[String]) -> Result<String, EditError> {
    let document = parse(text)?;
    match find(&document, path) {
        Found::Missing(_) | Found::Blocked(_) => return Ok(text.to_string()),
        Found::Value(_) => {
            return super::apply(text, &[super::Edit::Remove { path: path.to_vec() }]);
        }
        Found::Table if inline_parent(&document, path).is_some() => return remove(text, path),
        Found::Table => {}
    }
    let all = pieces(&document)?;
    let is_below = |piece: &Piece| {
        let keys = piece.path.iter().filter_map(|step| match step {
            Step::Key(key) => Some(key),
            Step::Entry(_) => None,
        });
        keys.take(path.len()).eq(path)
    };
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut in_section = false;
    for piece in &all {
        if piece.is_header {
            in_section = is_below(piece);
        }
        if !is_below(piece) {
            continue;
        }
        let end = line_end(text, piece.span.end);
        match ranges.last_mut() {
            // Comments between the lines of a section go with it.
            Some(range) if in_section && !piece.is_header => range.end = end,
            _ if piece.is_header => ranges.push(with_comment_above(text, piece.span.start)..end),
            _ => ranges.push(line_start(text, piece.span.start)..end),
        }
    }
    let result = ranges.into_iter().rev().fold(text.to_string(), |text, range| cut(&text, range));
    let mut expected = table_json(document.as_table());
    put(&mut expected, path, None);
    same(expected, &result)?;
    Ok(result)
}

/// Like `remove_named`, but comments inside the value go with it.
pub fn discard(text: &str, path: &[String]) -> Result<String, EditError> {
    let result = remove_named(text, path);
    if result != Err(EditError::LosesComment) {
        return result;
    }
    let document = parse(text)?;
    let (Found::Value(value), None) = (find(&document, path), inline_parent(&document, path)) else { return result };
    let span = value.span().ok_or(EditError::Unexpected)?;
    let result = splice(text, line_start(text, span.start)..line_end(text, span.end), "");
    let mut expected = table_json(document.as_table());
    put(&mut expected, path, None);
    same(expected, &result)?;
    Ok(result)
}

fn same(mut expected: Json, result: &str) -> Result<(), EditError> {
    let mut actual = table_json(parse(result).map_err(|_| EditError::Unexpected)?.as_table());
    prune(&mut expected);
    prune(&mut actual);
    if expected == actual { Ok(()) } else { Err(EditError::Unexpected) }
}

type Written = Vec<(String, Option<Range<usize>>)>;

/// The full path of every header and line. Names that come from the header above a line have no
/// place of their own.
fn written(text: &str, pieces: &[Piece]) -> Result<Vec<Written>, EditError> {
    let mut header: Vec<String> = Vec::new();
    let mut found = Vec::new();
    for piece in pieces {
        if piece.is_header {
            let brackets = text[piece.span.clone()].bytes().take_while(|byte| *byte == b'[').count();
            let keys = keys_at(text, piece.span.start + brackets)?;
            header = keys.iter().map(|(name, _)| name.clone()).collect();
            found.push(keys.into_iter().map(|(name, place)| (name, Some(place))).collect());
        } else {
            let keys = keys_at(text, line_start(text, piece.span.start))?;
            let above = header.iter().map(|name| (name.clone(), None));
            found.push(above.chain(keys.into_iter().map(|(name, place)| (name, Some(place)))).collect());
        }
    }
    Ok(found)
}

/// Reads `a."b.c".d` and says where each name is.
fn keys_at(text: &str, start: usize) -> Result<Vec<(String, Range<usize>)>, EditError> {
    let bytes = text.as_bytes();
    let skip_space = |mut at: usize| {
        while matches!(bytes.get(at), Some(b' ' | b'\t')) {
            at += 1;
        }
        at
    };
    let mut keys = Vec::new();
    let mut at = skip_space(start);
    loop {
        let begin = at;
        match bytes.get(at) {
            Some(quote @ (b'"' | b'\'')) => {
                at += 1;
                while bytes.get(at).is_some_and(|byte| byte != quote) {
                    at += if bytes[at] == b'\\' && *quote == b'"' { 2 } else { 1 };
                }
                at += 1;
            }
            _ => {
                while bytes.get(at).is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')) {
                    at += 1;
                }
            }
        }
        let source = text.get(begin..at).ok_or(EditError::Unexpected)?;
        let key: Key = source.parse().map_err(|_| EditError::Unexpected)?;
        keys.push((key.get().to_string(), begin..at));
        at = skip_space(at);
        if bytes.get(at) != Some(&b'.') {
            return Ok(keys);
        }
        at = skip_space(at + 1);
    }
}
