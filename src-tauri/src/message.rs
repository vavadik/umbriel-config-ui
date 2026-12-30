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
    SaveNeedsManualEdit,
    SaveGuardFailed,
    SaveReadOnly,
    SaveEntrySplit,
    SaveListInline,
    ListChanged,
    ListReadOnly,
    RuleFieldUnknown,
    NameTaken,
    NameEmpty,
    NameReadOnly,
    DisplayInUse,
    RecordingRefused,
    SaveUnknownSetting,
    SaveBadValue,
    SaveRejected,
    SaveWriteFailed,
    SaveWriteFailedPartly,
    BackupFailed,
    BackupUnreadable,
    ExportCannotLeaveOut,
    ExportFailed,
    ImportNotAnExport,
    ImportNewer,
    ImportUnsafe,
    ImportTooBig,
    ImportFileUnused,
    ImportChanged,
    ImportOver,
    ImportHasErrors,
    IncludeKnown,
    IncludeUnusable,
    OpenFailed,
    SaveFileChanged,
    SaveOldSettings,
    SaveDisabled,
    SaveNeedsTrial,
    UndoFileChanged,
    NothingToUndo,
    ConfigExists,
    LastDisplay,
    TrialRunning,
    TrialOver,
    TrialNotReverted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AppMessage {
    pub code: MessageCode,
    pub params: BTreeMap<String, String>,
}

impl AppMessage {
    pub fn new<const N: usize>(code: MessageCode, params: [(&str, &str); N]) -> Self {
        Self { code, params: params.map(|(key, value)| (key.into(), value.into())).into() }
    }
}
