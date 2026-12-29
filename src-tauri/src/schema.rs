use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The output of `umbriel config schema --json`.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Schema {
    pub version: String,
    pub revision: Option<String>,
    pub options: Vec<SchemaOption>,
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
