//! What the interface can ask to be saved.

use serde::Deserialize;
use serde_json::Value as Json;
use ts_rs::TS;

use crate::save::Change;

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
#[ts(export)]
pub enum Request {
    Values(Vec<Change>),
    List(ListChange),
}

/// One entry of a list, as the user saw it.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct EntryRef {
    pub file: String,
    pub list: Vec<String>,
    /// Its place among the entries of that list in that file.
    pub index: u32,
    /// Its value then. Another value there now means the list has changed.
    pub was: Json,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind")]
#[ts(export)]
pub enum ListChange {
    /// The paths are inside the entry.
    Edit {
        entry: EntryRef,
        changes: Vec<Change>,
    },
    /// Below `after` if its file can be changed, otherwise in the app's folder.
    Add {
        list: Vec<String>,
        value: Json,
        after: Option<EntryRef>,
    },
    Remove {
        entry: EntryRef,
    },
    Move {
        entry: EntryRef,
        beside: EntryRef,
        below: bool,
    },
}

impl From<Vec<Change>> for Request {
    fn from(changes: Vec<Change>) -> Self {
        Self::Values(changes)
    }
}

impl Request {
    /// Whether a value or list at this path may be new.
    pub fn sets(&self, path: &[String]) -> bool {
        match self {
            Self::Values(changes) => changes.iter().any(|change| path.starts_with(&change.path)),
            Self::List(change) => path == change.list(),
        }
    }
}

impl ListChange {
    pub fn list(&self) -> &[String] {
        match self {
            Self::Add { list, .. } => list,
            Self::Edit { entry, .. } | Self::Remove { entry } | Self::Move { entry, .. } => &entry.list,
        }
    }
}
