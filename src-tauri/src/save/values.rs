//! Plans changes of plain settings, and writes texts for the files they belong in.

use super::lists::is_group;
use super::*;

/// The new file texts, in write order: a file comes before the files that include it.
pub fn plan_changes(config: &LoadedConfig, schema: &Schema, changes: &[Change]) -> Result<Vec<FileChange>, AppMessage> {
    let mut plan = Plan::new(config);
    plan.values(schema, changes)?;
    Ok(plan.finish())
}

/// Lists and names need requests of their own.
fn is_changeable(option: &SchemaOption) -> bool {
    !option.path.starts_with("include.") && !is_group(option)
}

/// A keybind may be a section of its own, and then its action goes inside.
fn only_action(edit: &Edit) -> Option<Edit> {
    let Edit::Set { path, value } = edit else { return None };
    let is_action = path[0] == "keybinds" && value.as_str().is_some_and(|text| text != "unbind");
    is_action
        .then(|| Edit::Set { path: path.clone(), value: InlineTable::from_iter([("action", value.clone())]).into() })
}

#[derive(Clone)]
pub(crate) struct Plan<'a> {
    pub(super) config: &'a LoadedConfig,
    /// Files that nothing included until now start empty.
    is_fresh: bool,
    pub(super) files: BTreeMap<PathBuf, (Option<String>, String)>,
}

impl<'a> Plan<'a> {
    pub(super) fn new(config: &'a LoadedConfig) -> Self {
        Self { config, is_fresh: false, files: BTreeMap::new() }
    }

    /// For many changes at once. Old files of the app must not bring their settings back.
    pub(crate) fn fresh(config: &'a LoadedConfig) -> Self {
        Self { is_fresh: true, ..Self::new(config) }
    }

    /// The app's file for settings of this kind.
    pub(crate) fn own_file(&self, path: &[String]) -> PathBuf {
        self.config.app_folder().join(format!("{}.toml", path[0]))
    }

    /// Where `values` puts this setting.
    pub(crate) fn file_for(&self, path: &[String]) -> PathBuf {
        let set_by = self.config.tree.origins.iter().find(|origin| origin.path.starts_with(path));
        match set_by {
            Some(origin) => PathBuf::from(&origin.file),
            None if path[0] == "drm" => self.config.root.clone(),
            None => self.own_file(path),
        }
    }

    pub(crate) fn values(&mut self, schema: &Schema, changes: &[Change]) -> Result<(), AppMessage> {
        for change in changes {
            let path = &change.path;
            let option = schema.find(path).filter(|option| is_changeable(option));
            let option = option.ok_or_else(|| message(MessageCode::SaveUnknownSetting, [("path", &path.join("."))]))?;
            match new_value(option, path, &change.action)? {
                Some(value) => self.set(path, value)?,
                None => self.reset(path, option.kind.ends_with("_or_table"))?,
            }
        }
        Ok(())
    }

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

    fn reset(&mut self, path: &[String], is_mixed: bool) -> Result<(), AppMessage> {
        let setting = |(_, text): &(&PathBuf, &String)| editor::is_set(text, path);
        let files: Vec<&PathBuf> = self.config.texts.iter().filter(setting).map(|(file, _)| file).collect();
        let editable: Vec<PathBuf> = files
            .iter()
            .filter(|file| !self.is_read_only(&file.display().to_string()))
            .map(|&file| file.clone())
            .collect();
        if let (Some(file), true) = (files.first(), editable.is_empty()) {
            return Err(message(MessageCode::SaveReadOnly, [("file", &file.display().to_string())]));
        }
        editable.iter().try_for_each(|file| {
            // A keybind with options may be a section of its own.
            self.change(file, path, |text| match editor::value_in(text, path) {
                None if is_mixed => editor::remove_named(text, path),
                _ => editor::apply(text, &[Edit::Remove { path: path.to_vec() }]),
            })
        })
    }

    pub(super) fn include_app_file(&mut self, name: &str) -> Result<(), AppMessage> {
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
        self.change(file, &path.clone(), |text| {
            let result = editor::apply(text, std::slice::from_ref(&edit));
            match (&result, only_action(&edit)) {
                (Err(EditError::NotATable(at)), Some(edit)) if at == path => editor::apply(text, &[edit]),
                _ => result,
            }
        })
    }

    pub(super) fn change(
        &mut self,
        file: &Path,
        path: &[String],
        change: impl FnOnce(&str) -> Result<String, EditError>,
    ) -> Result<(), AppMessage> {
        let (before, text) = match self.files.remove(file) {
            Some(entry) => entry,
            None => {
                let before = match self.config.texts.get(file) {
                    Some(text) => Some(text.clone()),
                    // The app's own file may exist without being included.
                    None => match fs::read_to_string(file) {
                        Ok(text) => Some(text),
                        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                        Err(error) => return Err(unreadable(file, &error.to_string())),
                    },
                };
                let is_old = self.is_fresh && !self.config.texts.contains_key(file);
                (before.clone(), before.filter(|_| !is_old).unwrap_or_default())
            }
        };
        let name = file.display().to_string();
        let text = change(&text).map_err(|error| match error {
            EditError::NotATable(_) | EditError::LosesComment | EditError::Split | EditError::Inline => {
                needs_manual_edit(path, &name)
            }
            EditError::Invalid(_) | EditError::Unexpected => message(MessageCode::SaveGuardFailed, [("file", &name)]),
        })?;
        self.files.insert(file.to_path_buf(), (before, text));
        Ok(())
    }

    pub(super) fn is_read_only(&self, file: &str) -> bool {
        self.config.tree.files.iter().any(|other| other.path == file && other.read_only.is_some())
    }

    pub(crate) fn finish(self) -> Vec<FileChange> {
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
pub(crate) fn new_value(option: &SchemaOption, path: &[String], action: &Action) -> Result<Option<Value>, AppMessage> {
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
                // Umbriel reads 1 and 1.0 alike, but only the second looks like it may have a fraction.
                "float_array" | "float_or_table" => from_json(&with_fractions(value)),
                _ => from_json(value),
            };
            converted.map(Some).ok_or_else(|| bad(format!("{value} ≠ {}", option.kind)))
        }
    }
}

fn with_fractions(value: &Json) -> Json {
    match value {
        Json::Number(number) => number.as_f64().map_or(Json::Null, Json::from),
        Json::Array(items) => items.iter().map(with_fractions).collect(),
        Json::Object(fields) => fields.iter().map(|(key, value)| (key.clone(), with_fractions(value))).collect(),
        value => value.clone(),
    }
}

fn whole_number(value: &Json) -> Option<i64> {
    let number = value.as_f64().filter(|number| number.fract() == 0.0 && number.abs() < 9e15)?;
    Some(value.as_i64().unwrap_or(number as i64))
}

pub(crate) fn parse_value(text: &str) -> Result<Value, String> {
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
