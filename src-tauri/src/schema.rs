use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Stands for a name the user chose, such as a monitor.
pub const NAME: &str = "<name>";

/// The output of `umbriel config schema --json`.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Schema {
    pub version: String,
    pub revision: Option<String>,
    pub options: Vec<SchemaOption>,
}

impl Schema {
    /// The option for real key names. A `<name>` in the schema stands for any key.
    pub fn find(&self, path: &[String]) -> Option<&SchemaOption> {
        let matches = |option: &&SchemaOption, names: bool| {
            let mut keys = option.path.split('.');
            path.iter().all(|key| keys.next().is_some_and(|part| part == key || (names && part == NAME)))
                && keys.next().is_none()
        };
        let find = |names| self.options.iter().find(|option| matches(option, names));
        find(false).or_else(|| find(true))
    }

    /// Whether the user chooses the last key of this path.
    pub fn is_name(&self, path: &[String]) -> bool {
        let is_name = |option: &SchemaOption| {
            let mut parts = option.path.split('.');
            let mut last = "";
            path.iter().all(|key| parts.next().is_some_and(|part| {
                last = part;
                part == key || part == NAME
            })) && last == NAME
        };
        self.options.iter().any(is_name)
    }

    /// The option for a field of the entries of a list.
    pub fn find_in_list(&self, list: &[String], field: &[String]) -> Option<&SchemaOption> {
        let list = self.find(list).filter(|option| option.kind == "array_of_tables")?;
        let fields = format!("{}[].", list.path);
        self.options.iter().find(|option| option.path.strip_prefix(&fields).is_some_and(|rest| rest.split('.').eq(field)))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SchemaOption {
    pub path: String,
    /// Kept as text, so a type added by a newer Umbriel is not an error.
    #[serde(rename = "type")]
    pub kind: String,
    pub format: Option<String>,
    pub values: Option<Vec<String>>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub default: Option<Value>,
}
