//! Where the parts of a document are: its headers, and the values below them.

use std::ops::Range;

use toml_edit::{Document, Item, Table};

use super::{EditError, comment_lines, line_end, line_start, newline};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Step {
    Key(String),
    /// Which entry of a list.
    Entry(usize),
}

#[derive(Debug, Clone)]
pub(super) struct Piece {
    pub path: Vec<Step>,
    pub span: Range<usize>,
    pub is_header: bool,
}

/// In the order they are written. A `{ ... }` is one value.
pub(super) fn pieces(document: &Document<&str>) -> Result<Vec<Piece>, EditError> {
    let mut found = Vec::new();
    walk(document.as_table(), &mut Vec::new(), &mut found)?;
    found.sort_by_key(|piece| piece.span.start);
    Ok(found)
}

fn walk(table: &Table, path: &mut Vec<Step>, found: &mut Vec<Piece>) -> Result<(), EditError> {
    for (key, item) in table.iter() {
        path.push(Step::Key(key.to_string()));
        match item {
            Item::None => {}
            Item::Value(value) => {
                let span = value.span().ok_or(EditError::Unexpected)?;
                found.push(Piece { path: path.clone(), span, is_header: false });
            }
            Item::Table(table) => {
                if !table.is_dotted() && !table.is_implicit() {
                    let span = table.span().ok_or(EditError::Unexpected)?;
                    found.push(Piece { path: path.clone(), span, is_header: true });
                }
                walk(table, path, found)?;
            }
            Item::ArrayOfTables(tables) => {
                for (index, table) in tables.iter().enumerate() {
                    path.push(Step::Entry(index));
                    let span = table.span().ok_or(EditError::Unexpected)?;
                    found.push(Piece { path: path.clone(), span, is_header: true });
                    walk(table, path, found)?;
                    path.pop();
                }
            }
        }
        path.pop();
    }
    Ok(())
}

/// From the first of the comment lines directly above this position.
pub(super) fn with_comment_above(text: &str, position: usize) -> usize {
    let mut start = line_start(text, position);
    while start > 0 {
        let above = line_start(text, start - 1);
        // A line inside a long string can look like a comment.
        if !text[above..start].trim_start().starts_with('#')
            || comment_lines(&text[..start]).len() == comment_lines(&text[..above]).len()
        {
            break;
        }
        start = above;
    }
    start
}

/// Takes whole lines out, with one of the blank lines they stood between.
pub(super) fn cut(text: &str, range: Range<usize>) -> String {
    let (before, after) = (&text[..range.start], &text[range.end..]);
    let blank = |line: &str| line.trim().is_empty();
    let first = line_end(after, 0);
    let last = line_start(before, before.len().saturating_sub(1));
    let is_open = before.is_empty() || blank(&before[last..]);
    if first > 0 && blank(&after[..first]) && is_open {
        format!("{before}{}", &after[first..])
    } else if after.is_empty() && !before.is_empty() && blank(&before[last..]) {
        before[..last].to_string()
    } else {
        format!("{before}{after}")
    }
}

/// Ends with a line break of the kind the text uses.
pub(super) fn lines_like(text: &str, addition: &str) -> String {
    let mut lines = addition.replace("\r\n", "\n");
    if !lines.ends_with('\n') {
        lines.push('\n');
    }
    if newline(text) == "\r\n" { lines.replace('\n', "\r\n") } else { lines }
}
