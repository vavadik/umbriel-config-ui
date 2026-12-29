use std::collections::BTreeMap;

use serde::Serialize;
use ts_rs::TS;

/// What went wrong. The interface turns each code into a sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MessageCode {
    UmbrielNotInstalled,
    UmbrielNotRunning,
    UmbrielTimedOut,
    UmbrielFailed,
    UmbrielBadOutput,
    ConfigUnreadable,
    SettingsNotSaved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AppMessage {
    pub code: MessageCode,
    pub params: BTreeMap<String, String>,
}

impl AppMessage {
    pub fn new<const N: usize>(code: MessageCode, params: [(&str, &str); N]) -> Self {
        Self {
            code,
            params: params.map(|(key, value)| (key.into(), value.into())).into(),
        }
    }
}
