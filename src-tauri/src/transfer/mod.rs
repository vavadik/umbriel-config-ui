//! Brings a whole config in: an exported one, or a backup.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use serde_json::Value as Json;
use ts_rs::TS;

use crate::config_tree::LoadedConfig;
use crate::editor::json_of;
use crate::state::same_value;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Difference {
    pub path: Vec<String>,
    /// None when nothing sets it.
    pub before: Option<Json>,
    pub after: Option<Json>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ListDifference {
    pub list: Vec<String>,
    pub added: Vec<Json>,
    pub removed: Vec<Json>,
    /// The entries that stay are in another order.
    pub reordered: bool,
}

/// The values that win, as the files say them. Lists aren't among them.
pub fn values_of(config: &LoadedConfig) -> BTreeMap<Vec<String>, Json> {
    let files: BTreeMap<&Path, Json> =
        config.texts.iter().filter_map(|(path, text)| Some((path.as_path(), json_of(text)?))).collect();
    let value = |file: &str, path: &[String]| {
        path.iter().try_fold(files.get(Path::new(file))?, |value, key| value.get(key.as_str())).cloned()
    };
    let origins = config.tree.origins.iter();
    origins.filter_map(|origin| Some((origin.path.clone(), value(&origin.file, &origin.path)?))).collect()
}

/// What changes from one config to the other.
pub fn differences(before: Option<&LoadedConfig>, after: &LoadedConfig) -> (Vec<Difference>, Vec<ListDifference>) {
    let old = before.map(values_of).unwrap_or_default();
    let new = values_of(after);
    let paths: BTreeSet<&Vec<String>> = old.keys().chain(new.keys()).collect();
    let values = paths.into_iter().filter_map(|path| {
        let (before, after) = (old.get(path), new.get(path));
        let is_same = matches!((before, after), (Some(a), Some(b)) if same_value(a, b));
        (!is_same).then(|| Difference { path: path.clone(), before: before.cloned(), after: after.cloned() })
    });

    let old = before.map(lists_of).unwrap_or_default();
    let new = lists_of(after);
    let lists: BTreeSet<&Vec<String>> = old.keys().chain(new.keys()).collect();
    let none = Vec::new();
    let lists = lists.into_iter().filter_map(|list| {
        let (old, new) = (old.get(list).unwrap_or(&none), new.get(list).unwrap_or(&none));
        let (added, kept) = beyond(new, old);
        let (removed, was) = beyond(old, new);
        let reordered = !kept.iter().zip(&was).all(|(a, b)| same_value(a, b));
        let is_same = added.is_empty() && removed.is_empty() && !reordered;
        (!is_same).then(|| ListDifference { list: list.clone(), added, removed, reordered })
    });
    (values.collect(), lists.collect())
}

fn lists_of(config: &LoadedConfig) -> BTreeMap<Vec<String>, Vec<Json>> {
    let mut lists: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for entry in &config.tree.entries {
        lists.entry(entry.list.clone()).or_default().push(entry.value.clone());
    }
    lists
}

/// The entries without a counterpart among the others, and those with one.
fn beyond(entries: &[Json], others: &[Json]) -> (Vec<Json>, Vec<Json>) {
    let mut left: Vec<&Json> = others.iter().collect();
    entries.iter().cloned().partition(|entry| {
        let found = left.iter().position(|other| same_value(entry, other));
        found.map(|index| left.remove(index)).is_none()
    })
}
