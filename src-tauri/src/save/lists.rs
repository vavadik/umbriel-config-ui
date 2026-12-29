//! Plans changes of whole list entries.

use std::path::PathBuf;

use serde_json::Map;

use super::values::{Plan, new_value};
use super::*;
use crate::config_tree::ListEntry;
use crate::editor::EntryAt;
use crate::request::{EntryRef, ListChange};
use crate::state::same_value;

impl Plan<'_> {
    pub(super) fn list(&mut self, schema: &Schema, change: &ListChange) -> Result<(), AppMessage> {
        match change {
            ListChange::Edit { entry, changes } => {
                let (file, at, _) = self.editable(entry)?;
                let mut edits = Vec::new();
                for Change { path, action } in changes {
                    let option = schema.find_in_list(&entry.list, path).filter(|option| !is_group(option));
                    let option = option.ok_or_else(|| unknown_field(&entry.list, path))?;
                    let path = path.clone();
                    edits.push(match new_value(option, &path, action)? {
                        Some(value) => Edit::Set { path, value },
                        None => Edit::Remove { path },
                    });
                }
                self.change(&file, &entry.list, |text| editor::edit_entry(text, &at, &edits))
            }
            ListChange::Add { list, value, after } => {
                let value = checked_entry(schema, list, value)?;
                let text = editor::new_entry(list, &value).map_err(|_| unknown_field(list, &[]))?;
                let beside = after.as_ref().map(|entry| self.editable(entry)).transpose();
                match beside {
                    Ok(Some((file, at, _))) => {
                        let below = EntryAt { index: at.index + 1, ..at };
                        self.change(&file, list, |old| editor::insert_entry(old, &below, &text))
                    }
                    // Its file can't be changed, so the copy goes where new entries go.
                    Err(error) if error.code == MessageCode::ListChanged => Err(error),
                    Ok(None) | Err(_) => {
                        let name = format!("{}.toml", list[0]);
                        let end = EntryAt { list: list.clone(), index: usize::MAX };
                        let file = self.config.app_folder().join(&name);
                        self.change(&file, list, |old| editor::insert_entry(old, &end, &text))?;
                        self.include_app_file(&name)
                    }
                }
            }
            ListChange::Remove { entry } => {
                let (file, at, _) = self.editable(entry)?;
                self.change(&file, &entry.list, |text| editor::remove_entry(text, &at))
            }
            ListChange::Move { entry, beside, below } => {
                let (from, at, text) = self.editable(entry)?;
                let (to, mut target, _) = self.editable(beside)?;
                if entry.list != beside.list {
                    return Err(message(MessageCode::ListChanged, [("list", &entry.list.join("."))]));
                }
                target.index += usize::from(*below);
                if from == to && at.index < target.index {
                    target.index -= 1;
                }
                self.change(&from, &entry.list, |text| editor::remove_entry(text, &at))?;
                self.change(&to, &entry.list, |old| editor::insert_entry(old, &target, &text))
            }
        }
    }

    /// Where the entry is, and its text, if it is still what the user saw and may be changed.
    fn editable(&self, entry: &EntryRef) -> Result<(PathBuf, EntryAt, String), AppMessage> {
        let list = entry.list.join(".");
        let is_same =
            |other: &&ListEntry| other.list == entry.list && other.file == entry.file && other.index == entry.index;
        let found = self.config.tree.entries.iter().find(is_same).filter(|other| same_value(&other.value, &entry.was));
        let found = found.ok_or_else(|| message(MessageCode::ListChanged, [("list", &list)]))?;
        if self.is_read_only(&found.file) {
            return Err(message(MessageCode::ListReadOnly, [("list", &list), ("file", &found.file)]));
        }
        let file = PathBuf::from(&found.file);
        let at = EntryAt { list: entry.list.clone(), index: entry.index as usize };
        let line = found.line.to_string();
        let text = editor::entry_text(&self.config.texts[&file], &at).map_err(|error| {
            let code = match error {
                EditError::Inline => MessageCode::SaveListInline,
                EditError::Split => MessageCode::SaveEntrySplit,
                _ => MessageCode::SaveGuardFailed,
            };
            message(code, [("file", &found.file), ("line", &line)])
        })?;
        Ok((file, at, text))
    }
}

/// The entry with every value in the form its option asks for.
pub(super) fn checked_entry(schema: &Schema, list: &[String], value: &Json) -> Result<Json, AppMessage> {
    if schema.find(list).is_none_or(|option| option.kind != "array_of_tables") {
        return Err(unknown_field(list, &[]));
    }
    let find = |field: &[String]| schema.find_in_list(list, field);
    checked(&find, list, &mut Vec::new(), value)
}

/// Tables without an option of their own are only groups of options.
pub(super) fn checked<'a>(
    find: &dyn Fn(&[String]) -> Option<&'a SchemaOption>,
    parent: &[String],
    field: &mut Vec<String>,
    value: &Json,
) -> Result<Json, AppMessage> {
    if let Some(option) = find(field).filter(|option| !is_group(option)) {
        let new = new_value(option, &[parent, field].concat(), &Action::Set(value.clone()))?;
        return Ok(new.map_or(Json::Null, |value| value_json(&value)));
    }
    let fields = value.as_object().ok_or_else(|| unknown_field(parent, field))?;
    let mut result = Map::new();
    for (key, value) in fields {
        field.push(key.clone());
        result.insert(key.clone(), checked(find, parent, field, value)?);
        field.pop();
    }
    Ok(Json::Object(result))
}

pub(super) fn is_group(option: &SchemaOption) -> bool {
    matches!(option.kind.as_str(), "table" | "map" | "array_of_tables")
}

pub(super) fn unknown_field(parent: &[String], field: &[String]) -> AppMessage {
    message(MessageCode::RuleFieldUnknown, [("path", &[parent, field].concat().join("."))])
}
