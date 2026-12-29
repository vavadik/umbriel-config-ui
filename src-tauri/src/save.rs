//! Turns a request into new file texts, checks them, and writes them.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value as Json;
use toml_edit::{Array, DocumentMut, InlineTable, Item, Value};
use ts_rs::TS;

use crate::config_tree::{LoadedConfig, Origin};
use crate::editor::{self, Edit, EditError};
use crate::message::{AppMessage, MessageCode};
use crate::schema::{NAME, Schema, SchemaOption};

const NOCTALIA_INCLUDE: &str = "noctalia.toml";
const INDEX: &str = "index.toml";

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct Change {
    pub path: Vec<String>,
    pub action: Action,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
#[ts(export)]
pub enum Action {
    Set(Json),
    /// For values without a control of their own.
    SetToml(String),
    Reset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: PathBuf,
    /// None when there is no file.
    pub before: Option<String>,
    pub after: Option<String>,
}

/// The new file texts, in write order: a file comes before the files that include it.
pub fn plan_changes(
    config: &LoadedConfig,
    schema: &Schema,
    changes: &[Change],
) -> Result<Vec<FileChange>, AppMessage> {
    let mut plan = Plan { config, files: BTreeMap::new() };
    for change in changes {
        let path = &change.path;
        let option = schema.find(path).filter(|option| is_changeable(option));
        let option = option.ok_or_else(|| message(MessageCode::SaveUnknownSetting, [("path", &path.join("."))]))?;
        match new_value(option, path, &change.action)? {
            Some(value) => plan.set(path, value)?,
            None => plan.reset(path)?,
        }
    }
    Ok(plan.finish())
}

/// Lists, keybinds and values whose name the user chose need their own editors.
fn is_changeable(option: &SchemaOption) -> bool {
    let top = option.path.split('.').next().unwrap_or_default();
    !matches!(top, "include" | "keybinds" | "global_shortcuts")
        && !matches!(option.kind.as_str(), "table" | "map" | "array_of_tables")
        && !option.path.ends_with(NAME)
}

struct Plan<'a> {
    config: &'a LoadedConfig,
    files: BTreeMap<PathBuf, (Option<String>, String)>,
}

impl Plan<'_> {
    fn set(&mut self, path: &[String], value: Value) -> Result<(), AppMessage> {
        let origins = &self.config.tree.origins;
        if let Some(parent) = origins.iter().find(|origin| path.starts_with(&origin.path) && origin.path != path) {
            return Err(needs_manual_edit(path, &parent.file));
        }
        // A value made of several keys has an origin for each of them.
        let set_by: Vec<&Origin> = origins.iter().filter(|origin| origin.path.starts_with(path)).collect();
        if let Some(other) = set_by.iter().find(|origin| origin.file != set_by[0].file) {
            return Err(needs_manual_edit(path, &other.file));
        }
        let edit = Edit::Set { path: path.to_vec(), value };
        match set_by.first() {
            Some(origin) if self.is_read_only(&origin.file) => {
                Err(message(MessageCode::SaveReadOnly, [("file", &origin.file)]))
            }
            Some(origin) => self.edit(Path::new(&origin.file), edit),
            // Umbriel wants this section in the main file.
            None if path[0] == "drm" => self.edit(&self.config.root.clone(), edit),
            None => {
                let name = format!("{}.toml", path[0]);
                self.edit(&self.config.app_folder().join(&name), edit)?;
                self.include_app_file(&name)
            }
        }
    }

    fn reset(&mut self, path: &[String]) -> Result<(), AppMessage> {
        let setting = |(_, text): &(&PathBuf, &String)| editor::is_set(text, path);
        let files: Vec<&PathBuf> = self.config.texts.iter().filter(setting).map(|(file, _)| file).collect();
        let editable: Vec<PathBuf> =
            files.iter().filter(|file| !self.is_read_only(&file.display().to_string())).map(|&file| file.clone()).collect();
        if let (Some(file), true) = (files.first(), editable.is_empty()) {
            return Err(message(MessageCode::SaveReadOnly, [("file", &file.display().to_string())]));
        }
        editable.iter().try_for_each(|file| self.edit(file, Edit::Remove { path: path.to_vec() }))
    }

    fn include_app_file(&mut self, name: &str) -> Result<(), AppMessage> {
        let folder = self.config.app_folder();
        let index = folder.join(INDEX);
        let includes = &self.config.includes;
        if !includes.iter().any(|include| include.from == index && include.to == folder.join(name)) {
            self.change(&index, &[], |text| editor::add_include(text, false, name, None))?;
        }
        if !includes.iter().any(|include| include.to == index) {
            let entry = format!("{}/{INDEX}", folder.file_name().unwrap_or_default().display());
            let before = Some(NOCTALIA_INCLUDE);
            self.change(&self.config.root.clone(), &[], |text| editor::add_include(text, true, &entry, before))?;
        }
        Ok(())
    }

    fn edit(&mut self, file: &Path, edit: Edit) -> Result<(), AppMessage> {
        let (Edit::Set { path, .. } | Edit::Remove { path }) = &edit;
        self.change(file, &path.clone(), |text| editor::apply(text, &[edit]))
    }

    fn change(
        &mut self,
        file: &Path,
        path: &[String],
        change: impl FnOnce(&str) -> Result<String, EditError>,
    ) -> Result<(), AppMessage> {
        let (before, text) = match self.files.remove(file) {
            Some(entry) => entry,
            None => {
                let known = self.config.texts.get(file).cloned();
                // The app's own file may exist without being included.
                let before = known.or_else(|| fs::read_to_string(file).ok());
                (before.clone(), before.unwrap_or_default())
            }
        };
        let name = file.display().to_string();
        let text = change(&text).map_err(|error| match error {
            EditError::NotATable(_) | EditError::LosesComment => needs_manual_edit(path, &name),
            EditError::Invalid(_) | EditError::Unexpected => message(MessageCode::SaveGuardFailed, [("file", &name)]),
        })?;
        self.files.insert(file.to_path_buf(), (before, text));
        Ok(())
    }

    fn is_read_only(&self, file: &str) -> bool {
        self.config.tree.files.iter().any(|other| other.path == file && other.read_only.is_some())
    }

    fn finish(self) -> Vec<FileChange> {
        let index = self.config.app_folder().join(INDEX);
        let order = &self.config.tree.files;
        let rank = |path: &Path| {
            let known = order.iter().position(|file| Path::new(&file.path) == path);
            known.map_or(if path == index { 1 } else { 0 }, |position| position + 2)
        };
        let mut changes: Vec<FileChange> = self
            .files
            .into_iter()
            .map(|(path, (before, after))| FileChange { path, before, after: Some(after) })
            .filter(|change| change.before != change.after)
            .collect();
        changes.sort_by_key(|change| rank(&change.path));
        changes
    }
}

/// None for a reset.
fn new_value(option: &SchemaOption, path: &[String], action: &Action) -> Result<Option<Value>, AppMessage> {
    let bad = |detail: String| message(MessageCode::SaveBadValue, [("path", &path.join(".")), ("detail", &detail)]);
    match action {
        Action::Reset => Ok(None),
        Action::SetToml(text) => parse_value(text).map(Some).map_err(bad),
        Action::Set(value) => {
            let converted = match option.kind.as_str() {
                "bool" => value.as_bool().map(Value::from),
                "int" => whole_number(value).map(Value::from),
                "float" => value.as_f64().map(Value::from),
                "string" | "enum" | "color" => value.as_str().map(Value::from),
                _ => from_json(value),
            };
            converted.map(Some).ok_or_else(|| bad(format!("{value} ≠ {}", option.kind)))
        }
    }
}

fn whole_number(value: &Json) -> Option<i64> {
    let number = value.as_f64().filter(|number| number.fract() == 0.0 && number.abs() < 9e15)?;
    Some(value.as_i64().unwrap_or(number as i64))
}

fn parse_value(text: &str) -> Result<Value, String> {
    let line = format!("x = {}\n", text.trim());
    let mut document: DocumentMut = line.parse().map_err(|error: toml_edit::TomlError| error.message().to_string())?;
    match document.remove("x") {
        Some(Item::Value(value)) if document.is_empty() => Ok(value),
        _ => Err(text.trim().to_string()),
    }
}

/// None when TOML has no way to write the value.
pub fn from_json(value: &Json) -> Option<Value> {
    match value {
        Json::Null => None,
        Json::Bool(flag) => Some((*flag).into()),
        Json::Number(number) => Some(number.as_i64().map(Value::from).unwrap_or(number.as_f64()?.into())),
        Json::String(text) => Some(text.as_str().into()),
        Json::Array(items) => items.iter().map(from_json).collect::<Option<Array>>().map(Value::Array),
        Json::Object(fields) => {
            let mut table = InlineTable::new();
            for (key, value) in fields {
                table.insert(key, from_json(value)?);
            }
            Some(Value::InlineTable(table))
        }
    }
}

fn needs_manual_edit(path: &[String], file: &str) -> AppMessage {
    message(MessageCode::SaveNeedsManualEdit, [("path", &path.join(".")), ("file", file)])
}

fn message<const N: usize>(code: MessageCode, params: [(&str, &str); N]) -> AppMessage {
    AppMessage::new(code, params)
}
