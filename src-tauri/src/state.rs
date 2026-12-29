use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use crate::config_tree::{ConfigTree, LoadedConfig, load_config};
use crate::message::AppMessage;
use crate::schema::Schema;
use crate::umbriel::{Diagnostic, UmbrielCli};

/// Everything the interface shows.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ConfigState {
    pub schema: Schema,
    pub config_path: String,
    /// False when Umbriel falls back to a system-wide config.
    pub is_user_config: bool,
    pub diagnostics: Vec<Diagnostic>,
    /// What Umbriel uses, without temporary overrides.
    pub values: Value,
    /// Values changed for this session with `umbriel config set`.
    pub overridden: Vec<Vec<String>>,
    /// Missing when a file can't be read; `tree_error` then says why.
    pub tree: Option<ConfigTree>,
    pub tree_error: Option<AppMessage>,
    /// Lists whose entries in the files differ from what Umbriel uses.
    pub mismatched_lists: Vec<String>,
    /// False while the config has errors, can't be read, or isn't the user's own.
    pub can_save: bool,
    /// The settings that undo would take back.
    pub undo: Option<Vec<Vec<String>>>,
}

pub struct Loaded {
    pub state: ConfigState,
    /// Missing when a file can't be read.
    pub config: Option<LoadedConfig>,
}

pub async fn load_state(
    cli: &UmbrielCli,
    env: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Result<Loaded, AppMessage> {
    let (schema, validation, dump) = tokio::try_join!(cli.schema(), cli.validate(), cli.dump())?;

    let config_path = PathBuf::from(&validation.path);
    let (config, tree_error) = match load_config(&config_path, env) {
        Ok(config) => (Some(config), None),
        Err(error) => (None, Some(error)),
    };
    let tree = config.as_ref().map(|config| config.tree.clone());
    let mut overridden = Vec::new();
    differences(&dump.base, &dump.effective, &mut Vec::new(), &mut overridden);

    let is_user_config = user_config_path(env).as_deref() == Some(&config_path);
    let has_errors = validation.diagnostics.iter().any(|problem| problem.severity == "error");
    let state = ConfigState {
        is_user_config,
        can_save: is_user_config && tree.is_some() && !has_errors,
        undo: None,
        mismatched_lists: tree.as_ref().map(|tree| mismatches(&schema, tree, &dump.base)).unwrap_or_default(),
        schema,
        config_path: validation.path,
        diagnostics: validation.diagnostics,
        values: dump.base,
        overridden,
        tree,
        tree_error,
    };
    Ok(Loaded { state, config })
}

pub fn user_config_path(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name: &str| env(name).filter(|value| !value.is_empty());
    let folder = set("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| set("HOME").map(|home| Path::new(&home).join(".config")))?;
    Some(folder.join("umbriel/config.toml"))
}

fn differences(base: &Value, effective: &Value, path: &mut Vec<String>, found: &mut Vec<Vec<String>>) {
    if let Some(fields) = effective.as_object() {
        for (key, value) in fields {
            path.push(key.clone());
            differences(&base[key.as_str()], value, path, found);
            path.pop();
        }
    } else if base != effective {
        found.push(path.clone());
    }
}

/// Lists that Umbriel uses differently from what the files say, for example because it
/// rejected the newest version of the files.
fn mismatches(schema: &Schema, tree: &ConfigTree, values: &Value) -> Vec<String> {
    let lists = schema.options.iter().filter(|option| option.kind == "array_of_tables" && !option.path.contains('<'));
    lists
        .filter(|option| {
            let in_files: Vec<_> = tree.entries.iter().filter(|entry| entry.list == option.path).collect();
            let used = option.path.split('.').fold(values, |value, key| &value[key]);
            let used = used.as_array().map_or(&[][..], Vec::as_slice);
            let same = in_files.len() == used.len()
                && in_files.iter().zip(used).all(|(entry, used)| same_value(&entry.value, used));
            !in_files.is_empty() && !same
        })
        .map(|option| option.path.clone())
        .collect()
}

/// Umbriel may write 1.0 as 1, and stores some fractions in 32 bits.
pub fn same_value(file: &Value, used: &Value) -> bool {
    match (file, used) {
        (Value::Number(a), Value::Number(b)) => a.as_f64().map(|n| n as f32) == b.as_f64().map(|n| n as f32),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_value(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(key, a)| b.get(key).is_some_and(|b| same_value(a, b)))
        }
        _ => file == used,
    }
}
