//! Plans adding, renaming and removing names the user chooses.

use std::path::PathBuf;

use serde_json::Map;

use super::lists::{checked, checked_entry, is_group};
use super::values::Plan;
use super::*;
use crate::editor::EntryAt;
use crate::request::NameChange;

impl Plan<'_> {
    pub(super) fn name(&mut self, schema: &Schema, change: &NameChange) -> Result<(), AppMessage> {
        let path = change.path();
        if !schema.is_name(path) {
            return Err(message(MessageCode::SaveUnknownSetting, [("path", &path.join("."))]));
        }
        if let Some(new) = change.new_path() {
            let name = new.last().map(|name| name.trim()).unwrap_or_default();
            if name.is_empty() {
                return Err(message(MessageCode::NameEmpty, []));
            }
            if !self.files_with(&new).is_empty() {
                return Err(message(MessageCode::NameTaken, [("name", name)]));
            }
        }
        match change {
            NameChange::Add { path, value } => self.add_name(schema, path, value),
            NameChange::Rename { path, to } => {
                let files = self.files_with(path);
                if let Some(file) = files.iter().find(|file| self.is_locked(file)) {
                    return Err(name_read_only(path, file));
                }
                files.iter().try_for_each(|file| self.change(file, path, |text| editor::rename(text, path, to)))
            }
            NameChange::Remove { path } => self.remove_name(path),
        }
    }

    fn add_name(&mut self, schema: &Schema, path: &[String], value: &Json) -> Result<(), AppMessage> {
        let find = |field: &[String]| schema.find(&[path, field].concat());
        let is_table = find(&[]).is_none_or(is_group);
        let mut lists = Vec::new();
        let mut fields = value.clone();
        if let (true, Json::Object(fields)) = (is_table, &mut fields) {
            for (key, value) in std::mem::take(fields) {
                let is_list = find(std::slice::from_ref(&key)).is_some_and(|option| option.kind == "array_of_tables");
                match value {
                    Json::Array(entries) if is_list => lists.push((key, entries)),
                    value => drop(fields.insert(key, value)),
                }
            }
        }
        let value = checked(&find, path, &mut Vec::new(), &fields)?;

        let (file, is_new) = match self.file_of_siblings(path) {
            Some(file) => (file, false),
            None => (self.config.app_folder().join(format!("{}.toml", path[0])), true),
        };
        match &value {
            Json::Object(fields) if is_table => {
                self.change(&file, path, |text| editor::add_table(text, path))?;
                self.add_fields(&file, path, fields)?;
            }
            value => {
                let value = from_json(value)
                    .ok_or_else(|| message(MessageCode::SaveBadValue, [("path", &path.join(".")), ("detail", "")]))?;
                self.change(&file, path, |text| editor::apply(text, &[Edit::Set { path: path.to_vec(), value }]))?;
            }
        }
        for (key, entries) in lists {
            let list = [path, &[key]].concat();
            for entry in entries {
                let value = checked_entry(schema, &list, &entry)?;
                let end = EntryAt { list: list.clone(), index: usize::MAX };
                self.change(&file, &list, |text| editor::insert_entry(text, &end, &editor::new_entry(&list, &value)?))?;
            }
        }
        if is_new { self.include_app_file(&format!("{}.toml", path[0])) } else { Ok(()) }
    }

    fn add_fields(&mut self, file: &Path, path: &[String], fields: &Map<String, Json>) -> Result<(), AppMessage> {
        for (key, value) in fields {
            let path = [path, std::slice::from_ref(key)].concat();
            match value {
                Json::Object(fields) => self.add_fields(file, &path, fields)?,
                value => {
                    if let Some(value) = from_json(value) {
                        self.change(file, &path.clone(), |text| editor::apply(text, &[Edit::Set { path, value }]))?;
                    }
                }
            }
        }
        Ok(())
    }

    fn remove_name(&mut self, path: &[String]) -> Result<(), AppMessage> {
        let (locked, editable): (Vec<_>, Vec<_>) =
            self.files_with(path).into_iter().partition(|file| self.is_locked(file));
        let root = self.config.root.clone();
        if let Some(file) = locked.first()
            && (path[0] != "keybinds" || self.is_locked(&root))
        {
            return Err(name_read_only(path, file));
        }
        for file in &editable {
            self.change(file, path, |text| editor::remove_named(text, path))?;
        }
        if locked.is_empty() {
            return Ok(());
        }
        // The main file has the last word. The same spelling replaces the keybind itself, so the
        // order in which Umbriel reads them doesn't matter.
        let unbind = Edit::Set { path: path.to_vec(), value: "unbind".into() };
        self.change(&root, path, |text| editor::apply(text, &[unbind]))
    }

    fn files_with(&self, path: &[String]) -> Vec<PathBuf> {
        let texts = self.config.texts.iter();
        texts.filter(|(_, text)| editor::is_set(text, path)).map(|(file, _)| file.clone()).collect()
    }

    /// The editable file with most of the names next to this one.
    fn file_of_siblings(&self, path: &[String]) -> Option<PathBuf> {
        let parent = &path[..path.len() - 1];
        let origins = &self.config.tree.origins;
        let count = |file: &PathBuf| {
            let is_here = |origin: &&Origin| origin.path.starts_with(parent) && Path::new(&origin.file) == file;
            origins.iter().filter(is_here).count()
        };
        let files = self.files_with(parent).into_iter().filter(|file| !self.is_locked(file));
        files.max_by_key(count)
    }

    fn is_locked(&self, file: &Path) -> bool {
        self.is_read_only(&file.display().to_string())
    }
}

fn name_read_only(path: &[String], file: &Path) -> AppMessage {
    let name = path.last().map(String::as_str).unwrap_or_default();
    message(MessageCode::NameReadOnly, [("name", name), ("file", &file.display().to_string())])
}
