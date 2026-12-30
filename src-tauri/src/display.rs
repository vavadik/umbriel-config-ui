//! Tries settings that can leave a display unusable, and goes back unless the user keeps them.
//!
//! A new value is only set for the running Umbriel, so the files change when it is kept.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use tokio::sync::broadcast::Receiver;
use tokio::time::sleep;
use toml_edit::{InlineTable, Value};
use ts_rs::TS;

use crate::config_tree::{LoadedConfig, unreadable};
use crate::editor::{self, Edit};
use crate::message::{AppMessage, MessageCode};
use crate::request::NameChange;
use crate::save::{
    Action, Change, FileChange, from_json, is_risky, needs_manual_edit, new_value, parse_value, plan_changes, reversed,
    write, write_private,
};
use crate::session::{Inner, SaveResult, Session};
use crate::state::{ConfigState, Loaded, same_value, value_at};
use crate::transfer::values_of;
use crate::umbriel::Output;

const NOTE: &str = "trial.json";
/// The settings that decide how displays fit together.
const TRIED_TOGETHER: [&str; 5] = ["enabled", "mode", "scale", "transform", "position"];
/// What Umbriel uses without a scale. Its schema doesn't say.
const PLAIN_SCALE: &str = "1.0";
const ATTEMPTS: u32 = 5;
const PAUSE: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Trial {
    pub id: u32,
    pub subject: TrialSubject,
    pub seconds: u32,
}

/// Changes of several displays, which are tried in one step.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct DisplayTrial {
    pub changes: Vec<Change>,
    /// Where the displays without a position go when one is reset, by the name of their section.
    pub places: Vec<(String, [i32; 2])>,
}

/// What is being tried.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind", content = "path")]
#[ts(export)]
pub enum TrialSubject {
    Setting(Vec<String>),
    Import,
    Restore,
    Includes,
    /// What the Displays page collected.
    Displays,
    /// Taking back a save.
    Undo,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
#[ts(export)]
pub enum TrialStart {
    Trial(Trial),
    /// The display isn't connected, so there is nothing to try.
    Saved(SaveResult),
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TrialEnded {
    pub id: u32,
    pub end: TrialEnd,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind", content = "message")]
#[ts(export)]
pub enum TrialEnd {
    Kept,
    Reverted,
    TimedOut,
    Failed(AppMessage),
}

pub struct RunningTrial {
    id: u32,
    kind: Kind,
}

enum Kind {
    /// The value is only temporary so far.
    Value { change: Change, note: TriedValue },
    /// A temporary value is about to go. Until then the value below it is set as well.
    Clearing(TriedValue),
    /// The same as `Value` for several settings.
    Displays { changes: Vec<Change>, values: Vec<TriedValue> },
    /// The line is already gone from the files.
    Reset(ResetLine),
    /// The files are already written.
    Files(TriedFiles),
}

/// What is needed to go back, kept in a file in case the app is killed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
enum Note {
    Value(TriedValue),
    Displays { values: Vec<TriedValue> },
    Reset(ResetLine),
    Files(TriedFiles),
}

/// Several files at once, such as an import.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct TriedFiles {
    pub subject: TrialSubject,
    /// What was written, in that order.
    pub files: Vec<FileChange>,
    /// Rotations and resolutions that no file set before, as TOML.
    pub live: Vec<(Vec<String>, String)>,
    /// What Umbriel used before, for every display setting that differs.
    pub risky: Vec<(Vec<String>, Json)>,
}

impl TriedFiles {
    /// The changes that take the files back. Fails when somebody edited one of them since.
    fn missing(&self) -> Result<Vec<FileChange>, AppMessage> {
        let mut changes = Vec::new();
        for change in reversed(self.files.clone()) {
            let now = fs::read_to_string(&change.path).ok();
            if now == change.before {
                changes.push(change);
            } else if now != change.after {
                let file = change.path.display().to_string();
                return Err(AppMessage::new(MessageCode::UndoFileChanged, [("file", &file)]));
            }
        }
        Ok(changes)
    }
}

/// How another config changes a connected display.
pub(crate) struct DisplayChange {
    output: Output,
    /// The path of its section, before and after.
    old: Vec<String>,
    new: Vec<String>,
    before: BTreeMap<String, Json>,
    after: BTreeMap<String, Json>,
}

impl DisplayChange {
    /// What to set because no file does: what the display uses now, for going back.
    fn live(&self) -> impl Iterator<Item = (Vec<String>, String)> {
        only_in(&self.after, &self.before).filter_map(|key| {
            let path = [self.old.as_slice(), &[key.clone()]].concat();
            let live = live_value(&self.output, &path)?;
            Some((path, live))
        })
    }

    /// The same for the new files: the display's own rotation and resolution.
    fn defaults(&self) -> impl Iterator<Item = (Vec<String>, String)> {
        only_in(&self.before, &self.after).filter_map(|key| {
            let path = [self.new.as_slice(), &[key.clone()]].concat();
            let default = default_of(&self.output, &path)?;
            Some((path, default))
        })
    }

    /// Under both names, so it shows when Umbriel has left the new section.
    fn paths(&self) -> impl Iterator<Item = Vec<String>> {
        let keys: BTreeSet<&String> = self.before.keys().chain(self.after.keys()).collect();
        let differ = keys.into_iter().filter(|key| match (self.before.get(*key), self.after.get(*key)) {
            (Some(a), Some(b)) => !same_value(a, b) || self.old != self.new,
            _ => true,
        });
        differ.flat_map(|key| {
            let sections = BTreeSet::from([&self.old, &self.new]);
            sections.into_iter().map(|section| [section.as_slice(), &[key.clone()]].concat())
        })
    }
}

fn only_in<'a>(
    these: &'a BTreeMap<String, Json>,
    others: &'a BTreeMap<String, Json>,
) -> impl Iterator<Item = &'a String> {
    these.keys().filter(|key| !others.contains_key(*key))
}

/// What the note needs about the displays, and what to set once the new files are used.
pub(crate) fn tried_files(
    changes: &[DisplayChange],
    files: Vec<FileChange>,
    values: &Json,
    subject: TrialSubject,
) -> (TriedFiles, Vec<(Vec<String>, String)>) {
    let risky: BTreeSet<_> = changes.iter().flat_map(DisplayChange::paths).collect();
    let risky = risky.into_iter().map(|path| (path.clone(), value_at(values, &path).clone())).collect();
    let live = changes.iter().flat_map(DisplayChange::live).collect();
    let defaults = changes.iter().flat_map(DisplayChange::defaults).collect();
    (TriedFiles { subject, files, live, risky }, defaults)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct TriedValue {
    pub path: Vec<String>,
    /// All values are written as TOML.
    pub tried: String,
    /// A temporary value from before the trial.
    pub earlier: Option<String>,
    /// What the display used before the trial.
    pub live: Option<String>,
}

impl TriedValue {
    fn is_used(&self, overrides: &Json) -> bool {
        let tried = parse_value(&self.tried).ok().map(|value| crate::config_tree::value_json(&value));
        tried.is_some_and(|tried| same_value(&tried, value_at(overrides, &self.path)))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ResetLine {
    path: Vec<String>,
    /// What Umbriel used before.
    old: Json,
    files: Vec<FileChange>,
}

impl ResetLine {
    /// The changes that bring the line back. A file that was edited since then only gets the line.
    fn missing(&self) -> Result<Vec<FileChange>, AppMessage> {
        let mut changes = Vec::new();
        for change in &self.files {
            let name = change.path.display().to_string();
            let now = fs::read_to_string(&change.path).map_err(|error| unreadable(&change.path, &error.to_string()))?;
            let before = change.before.as_deref().unwrap_or_default();
            let after = if change.after.as_ref() == Some(&now) {
                before.to_string()
            } else if editor::is_set(&now, &self.path) {
                continue;
            } else {
                let value = editor::value_in(before, &self.path);
                let edit = value.map(|value| Edit::Set { path: self.path.clone(), value });
                let text = edit.and_then(|edit| editor::apply(&now, &[edit]).ok());
                text.ok_or_else(|| needs_manual_edit(&self.path, &name))?
            };
            changes.push(FileChange { path: change.path.clone(), before: Some(now), after: Some(after) });
        }
        Ok(changes)
    }
}

impl Session {
    /// Tells how each trial ended.
    pub fn trial_events(&self) -> Receiver<TrialEnded> {
        self.trial_ended.subscribe()
    }

    pub async fn start_trial(self: &Arc<Self>, change: Change) -> Result<TrialStart, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        if inner.loaded.is_none() {
            self.reload(inner).await?;
        }
        let outputs = self.cli.outputs().await?;
        let output = find_output(&outputs, &change.path).filter(|_| is_risky(&change.path));
        let Some(output) = output else {
            return Ok(TrialStart::Saved(self.save_locked(inner, &vec![change].into()).await?));
        };
        let turns_off = change.path[2] == "enabled" && matches!(change.action, Action::Set(Json::Bool(false)));
        if turns_off {
            refuse_all_off(&outputs, |other| other.enabled && other.name != output.name)?;
        }
        let kind = if matches!(change.action, Action::Reset) {
            let Some(line) = reset_line(inner, &change)? else {
                return Ok(TrialStart::Saved(self.save_locked(inner, &vec![change].into()).await?));
            };
            self.write_note(&Note::Reset(line.clone()))?;
            if let Err(error) = self.save_locked(inner, &vec![change.clone()].into()).await {
                if error.code != MessageCode::SaveWriteFailedPartly {
                    self.remove_note();
                }
                return Err(error);
            }
            if let Err(error) = self.settle(inner, &change.path, default_of(output, &change.path)).await {
                self.take_back_reset(inner, &line).await?;
                return Err(error);
            }
            Kind::Reset(line)
        } else {
            let note = self.try_value(inner, &change, output).await?;
            Kind::Value { change: change.clone(), note }
        };

        Ok(TrialStart::Trial(self.begin(inner, kind, TrialSubject::Setting(change.path))))
    }

    /// Starts the countdown for files that are written, with their note.
    pub(crate) fn begin_files(self: &Arc<Self>, inner: &mut Inner, tried: TriedFiles) -> TrialStart {
        let subject = tried.subject.clone();
        TrialStart::Trial(self.begin(inner, Kind::Files(tried), subject))
    }

    fn begin(self: &Arc<Self>, inner: &mut Inner, kind: Kind, subject: TrialSubject) -> Trial {
        inner.trials += 1;
        let id = inner.trials;
        inner.trial = Some(RunningTrial { id, kind });
        let session = self.clone();
        tokio::spawn(async move {
            sleep(session.trial_length).await;
            let inner = &mut *session.inner.lock().await;
            if let Some(trial) = inner.trial.take_if(|trial| trial.id == id) {
                let end = session.go_back(inner, trial).await.map_or_else(TrialEnd::Failed, |()| TrialEnd::TimedOut);
                session.announce(id, end);
            }
        });
        Trial { id, subject, seconds: self.trial_length.as_secs() as u32 }
    }

    pub async fn keep_trial(&self, id: u32) -> Result<SaveResult, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        let trial = take_trial(inner, id)?;
        let (changes, values) = match &trial.kind {
            Kind::Value { change, note } => (vec![change.clone()], vec![note.clone()]),
            Kind::Displays { changes, values } => (changes.clone(), values.clone()),
            Kind::Clearing(note) => {
                if let Err(error) = self.persist(|| self.cli.clear_override(&note.path)).await {
                    let end = self.go_back(inner, trial).await.map_or_else(TrialEnd::Failed, |()| TrialEnd::Reverted);
                    self.announce(id, end);
                    return Err(error);
                }
                (Vec::new(), Vec::new())
            }
            Kind::Reset(_) | Kind::Files(_) => (Vec::new(), Vec::new()),
        };
        if changes.is_empty() {
            if matches!(&trial.kind, Kind::Files(tried) if tried.subject == TrialSubject::Undo) {
                inner.undo.pop();
            }
            self.remove_note();
            self.announce(id, TrialEnd::Kept);
            return Ok(SaveResult { state: self.read_back(inner).await.ok(), applied: true });
        };
        let steps = inner.undo.len();
        let mut result = match self.save_locked(inner, &changes.into()).await {
            Ok(result) => result,
            Err(error) => {
                let end = self.go_back(inner, trial).await.map_or_else(TrialEnd::Failed, |()| TrialEnd::Reverted);
                self.announce(id, end);
                return Err(error);
            }
        };
        if inner.undo.len() > steps {
            let stays = values.iter().filter(|note| stays_as_it_is(&note.path));
            let live = stays.filter_map(|note| Some((note.path.clone(), note.live.clone()?)));
            inner.undo.last_mut().expect("just added").live = live.collect();
        }
        for note in &values {
            // If this fails, the temporary value is the same as the saved one, so nothing looks wrong.
            let _ = self.persist(|| self.cli.clear_override(&note.path)).await;
        }
        self.remove_note();
        self.announce(id, TrialEnd::Kept);
        if let Ok(state) = self.reload(inner).await {
            result.state = Some(state);
        }
        Ok(result)
    }

    pub async fn revert_trial(&self, id: u32) -> Result<ConfigState, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        let trial = take_trial(inner, id)?;
        let result = self.go_back(inner, trial).await;
        self.announce(id, result.clone().map_or_else(TrialEnd::Failed, |()| TrialEnd::Reverted));
        result?;
        self.read_back(inner).await
    }

    /// Goes back at once if a trial is running, for when the app closes.
    pub async fn end_trial(&self) {
        let inner = &mut *self.inner.lock().await;
        if let Some(trial) = inner.trial.take() {
            let _ = self.go_back(inner, trial).await;
        }
    }

    /// What a killed app was trying, if it is still in use.
    pub async fn leftover_trial(&self) -> Option<TrialSubject> {
        let inner = self.inner.lock().await;
        if inner.trial.is_some() {
            return None;
        }
        let (subject, values) = match self.read_note()? {
            Note::Value(note) => (TrialSubject::Setting(note.path.clone()), vec![note]),
            Note::Displays { values } => (TrialSubject::Displays, values),
            Note::Reset(line) if line.missing().is_ok_and(|missing| missing.is_empty()) => {
                self.remove_note();
                return None;
            }
            Note::Reset(line) => return Some(TrialSubject::Setting(line.path)),
            Note::Files(tried) => match tried.missing() {
                Ok(missing) if !missing.is_empty() || !tried.live.is_empty() => return Some(tried.subject.clone()),
                // Somebody who edits the files can see the display.
                _ => {
                    self.remove_note();
                    return None;
                }
            },
        };
        let used = self.cli.dump().await.ok()?.runtime_overrides;
        if values.iter().any(|note| note.is_used(&used)) {
            return Some(subject);
        }
        self.remove_note();
        None
    }

    pub async fn clear_leftover(&self) -> Result<ConfigState, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        self.reload(inner).await?;
        match self.read_note() {
            Some(Note::Value(note)) => self.restore(inner, &note).await?,
            Some(Note::Displays { values }) => self.restore_displays(&values).await?,
            Some(Note::Reset(line)) => {
                if let Some(config) = inner.loaded.as_ref().and_then(|loaded| loaded.config.as_ref()) {
                    self.back_up(&mut inner.backup, config)?;
                }
                self.bring_back(inner, &line).await?;
            }
            Some(Note::Files(tried)) => {
                if let Some(config) = inner.loaded.as_ref().and_then(|loaded| loaded.config.as_ref()) {
                    self.back_up(&mut inner.backup, config)?;
                }
                self.bring_files_back(inner, &tried).await?;
            }
            None => {}
        }
        self.read_back(inner).await
    }

    /// The user wants to leave the setting as it is.
    pub async fn forget_leftover(&self) {
        let inner = self.inner.lock().await;
        if inner.trial.is_none() {
            self.remove_note();
        }
    }

    /// Sets the value for this session only.
    async fn try_value(&self, inner: &Inner, change: &Change, output: &Output) -> Result<TriedValue, AppMessage> {
        let Some(Loaded { state, config: Some(config) }) = inner.loaded.as_ref().filter(|loaded| loaded.state.can_save)
        else {
            return Err(AppMessage::new(MessageCode::SaveDisabled, []));
        };
        // Better to refuse it now than after the countdown.
        plan_changes(config, &state.schema, std::slice::from_ref(change))?;
        let option = state.schema.find(&change.path).expect("planned above");
        let value = new_value(option, &change.path, &change.action)?.expect("not a reset");
        let earlier = from_json(value_at(&self.cli.dump().await?.runtime_overrides, &change.path));
        let note = TriedValue {
            path: change.path.clone(),
            tried: text_of(&value),
            earlier: earlier.as_ref().map(text_of),
            live: live_value(output, &change.path),
        };
        self.write_note(&Note::Value(note.clone()))?;
        if let Err(error) = self.cli.set_override(&change.path, &note.tried).await {
            // It may have arrived even if there was no answer.
            self.restore(inner, &note).await?;
            return Err(error);
        }
        Ok(note)
    }

    /// Tries on or off, resolution, scale, rotation and position of any displays in one step, so
    /// nothing jumps around in between. The files change only when it is kept.
    pub async fn try_displays(self: &Arc<Self>, trial: DisplayTrial) -> Result<TrialStart, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        if inner.loaded.is_none() {
            self.reload(inner).await?;
        }
        let Some(Loaded { state, config: Some(config) }) = inner.loaded.as_ref().filter(|loaded| loaded.state.can_save)
        else {
            return Err(AppMessage::new(MessageCode::SaveDisabled, []));
        };
        plan_changes(config, &state.schema, &trial.changes)?;
        let outputs = self.cli.outputs().await?;
        let overrides = self.cli.dump().await?.runtime_overrides;
        let mut values = Vec::new();
        for Change { path, action } in &trial.changes {
            let not_here = || AppMessage::new(MessageCode::SaveNeedsTrial, [("path", &path.join("."))]);
            let key = path.get(2).filter(|key| path.len() == 3 && TRIED_TOGETHER.contains(&key.as_str()));
            let key = key.ok_or_else(not_here)?;
            let output = find_output(&outputs, path);
            let option = state.schema.find(path).ok_or_else(not_here)?;
            let place = || trial.places.iter().find(|(name, _)| *name == path[1]).map(|(_, [x, y])| format!("[{x}, {y}]"));
            let tried = match new_value(option, path, action)? {
                Some(value) => Some(text_of(&value)),
                None if key == "position" => place(),
                None if key == "enabled" => Some("true".into()),
                None if key == "scale" => Some(PLAIN_SCALE.into()),
                None => output.and_then(|output| default_of(output, path)),
            };
            // Without the display there is nothing to try. It is saved with the others.
            if let Some(tried) = tried {
                let earlier = from_json(value_at(&overrides, path)).as_ref().map(text_of);
                values.push(TriedValue { path: path.clone(), tried, earlier, live: output.and_then(|o| old_value(o, path)) });
            }
        }
        for (name, [x, y]) in &trial.places {
            let path = vec!["output".to_string(), name.clone(), "position".to_string()];
            if trial.changes.iter().any(|change| change.path == path) {
                continue;
            }
            let earlier = from_json(value_at(&overrides, &path)).as_ref().map(text_of);
            let live = find_output(&outputs, &path).and_then(|output| old_value(output, &path));
            values.push(TriedValue { tried: format!("[{x}, {y}]"), path, earlier, live });
        }
        refuse_all_off(&outputs, |output| {
            let own = values.iter().find(|note| {
                note.path[2] == "enabled" && find_output(&outputs, &note.path).is_some_and(|other| other.name == output.name)
            });
            own.map_or(output.enabled, |note| note.tried == "true")
        })?;
        self.write_note(&Note::Displays { values: values.clone() })?;
        let table = output_table(values.iter().map(|note| (&note.path, &note.tried)));
        if let Err(error) = self.cli.set_override(&["output".into()], &table).await {
            // It may have arrived even if there was no answer.
            self.restore_displays(&values).await?;
            return Err(error);
        }
        let kind = Kind::Displays { changes: trial.changes, values };
        Ok(TrialStart::Trial(self.begin(inner, kind, TrialSubject::Displays)))
    }

    /// Sets the old look in one step. After that it makes no difference where a value comes from,
    /// so the temporary ones can go one by one.
    async fn restore_displays(&self, values: &[TriedValue]) -> Result<(), AppMessage> {
        let failed = |_| AppMessage::new(MessageCode::TrialNotReverted, [("path", "output")]);
        let old = values.iter().filter_map(|note| Some((&note.path, note.earlier.as_ref().or(note.live.as_ref())?)));
        let table = output_table(old);
        let outputs = ["output".into()];
        self.persist(|| self.cli.set_override(&outputs, &table)).await.map_err(failed)?;
        for note in values.iter().filter(|note| note.earlier.is_none()) {
            self.persist(|| self.cli.clear_override(&note.path)).await.map_err(failed)?;
        }
        self.remove_note();
        Ok(())
    }

    async fn go_back(&self, inner: &mut Inner, trial: RunningTrial) -> Result<(), AppMessage> {
        match trial.kind {
            Kind::Value { note, .. } | Kind::Clearing(note) => self.restore(inner, &note).await,
            Kind::Displays { values, .. } => self.restore_displays(&values).await,
            Kind::Reset(line) => self.take_back_reset(inner, &line).await,
            Kind::Files(tried) => self.take_back_files(inner, &tried).await,
        }
    }

    pub(crate) async fn take_back_files(&self, inner: &mut Inner, tried: &TriedFiles) -> Result<(), AppMessage> {
        self.bring_files_back(inner, tried).await?;
        // Nothing else is saved during a trial, so the last step is the import. An undo that isn't
        // kept leaves its step for another try.
        if tried.subject != TrialSubject::Undo {
            inner.undo.pop();
        }
        Ok(())
    }

    async fn bring_files_back(&self, inner: &mut Inner, tried: &TriedFiles) -> Result<(), AppMessage> {
        if let Err(error) = tried.missing().and_then(|files| write(&files, inner.backup.as_deref())) {
            // The displays matter most, so they get the old values for now. The note stays.
            for (path, old) in &tried.risky {
                let live = || tried.live.iter().find(|(other, _)| other == path).map(|(_, live)| live.clone());
                if let Some(old) = from_json(old).map(|old| text_of(&old)).or_else(live) {
                    let _ = self.persist(|| self.cli.set_override(path, &old)).await;
                }
            }
            return Err(error);
        }
        let is_back = |values: &Json| tried.risky.iter().all(|(path, old)| same_value(old, value_at(values, path)));
        self.confirm_large(is_back).await;
        // So the watcher doesn't take this for someone else's edit.
        let _ = self.read_back(inner).await;
        for (path, live) in &tried.live {
            let settled = self.settle(inner, path, Some(live.clone())).await;
            settled.map_err(|_| AppMessage::new(MessageCode::TrialNotReverted, [("path", &path.join("."))]))?;
        }
        self.remove_note();
        Ok(())
    }

    async fn take_back_reset(&self, inner: &mut Inner, line: &ResetLine) -> Result<(), AppMessage> {
        self.bring_back(inner, line).await?;
        // Nothing else is saved during a trial, so the last step is the reset.
        inner.undo.pop();
        // So the watcher doesn't take this for someone else's edit.
        let _ = self.reload(inner).await;
        Ok(())
    }

    async fn bring_back(&self, inner: &Inner, line: &ResetLine) -> Result<(), AppMessage> {
        if let Err(error) = line.missing().and_then(|files| write(&files, inner.backup.as_deref())) {
            // The display matters most, so it gets the old value for now. The note stays.
            if let Some(old) = from_json(&line.old).map(|old| text_of(&old)) {
                let _ = self.persist(|| self.cli.set_override(&line.path, &old)).await;
            }
            return Err(error);
        }
        self.remove_note();
        self.confirm(|values| same_value(&line.old, value_at(values, &line.path))).await;
        Ok(())
    }

    async fn restore(&self, inner: &Inner, note: &TriedValue) -> Result<(), AppMessage> {
        let result = match &note.earlier {
            Some(earlier) => self.persist(|| self.cli.set_override(&note.path, earlier)).await,
            None => self.settle(inner, &note.path, note.live.clone()).await,
        };
        // Without an answer the note stays, so the next start can offer to go back.
        result.map_err(|_| AppMessage::new(MessageCode::TrialNotReverted, [("path", &note.path.join("."))]))?;
        self.remove_note();
        Ok(())
    }

    /// Drops the temporary value. Umbriel applies a rotation or resolution only when something
    /// sets it, so without one in the files the old value is set first.
    pub(crate) async fn settle(&self, inner: &Inner, path: &[String], old: Option<String>) -> Result<(), AppMessage> {
        if let Some(old) = old.filter(|_| stays_as_it_is(path) && !is_in_files(inner, path)) {
            self.persist(|| self.cli.set_override(path, &old)).await?;
        }
        self.persist(|| self.cli.clear_override(path)).await
    }

    /// Drops a temporary value, which has a countdown like any other change of a display.
    pub async fn clear_override(self: &Arc<Self>, path: &[String]) -> Result<TrialStart, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        if inner.loaded.is_none() {
            self.reload(inner).await?;
        }
        if let Some(note) = self.value_below(inner, path).await? {
            self.write_note(&Note::Value(note.clone()))?;
            if let Err(error) = self.cli.set_override(path, &note.tried).await {
                self.restore(inner, &note).await?;
                return Err(error);
            }
            return Ok(TrialStart::Trial(self.begin(inner, Kind::Clearing(note), TrialSubject::Setting(path.to_vec()))));
        }
        match self.default_value(path).await {
            Some(old) => self.settle(inner, path, Some(old)).await?,
            None => self.cli.clear_override(path).await?,
        }
        Ok(TrialStart::Saved(SaveResult { state: Some(self.reload(inner).await?), applied: true }))
    }

    /// What a connected display would use without its temporary value. None for what can't leave
    /// it unusable. A position is among those, because its automatic value isn't known here.
    async fn value_below(&self, inner: &Inner, path: &[String]) -> Result<Option<TriedValue>, AppMessage> {
        if !is_risky(path) || path.len() != 3 || path[2] == "position" {
            return Ok(None);
        }
        let outputs = self.cli.outputs().await?;
        let Some(output) = find_output(&outputs, path) else { return Ok(None) };
        let dump = self.cli.dump().await?;
        let Some(earlier) = from_json(value_at(&dump.runtime_overrides, path)) else { return Ok(None) };
        let schema = inner.loaded.as_ref().map(|loaded| &loaded.state.schema);
        let default = || match path[2].as_str() {
            "scale" => Some(PLAIN_SCALE.into()),
            _ => schema?.find(path)?.default.as_ref().and_then(from_json).map(|value| text_of(&value)),
        };
        let below = from_json(value_at(&dump.base, path)).map(|value| text_of(&value));
        let Some(tried) = below.or_else(|| default_of(output, path)).or_else(default) else { return Ok(None) };
        if path[2] == "enabled" && tried == "false" {
            refuse_all_off(&outputs, |other| other.enabled && other.name != output.name)?;
        }
        Ok(Some(TriedValue {
            path: path.to_vec(),
            tried,
            earlier: Some(text_of(&earlier)),
            live: live_value(output, path),
        }))
    }

    /// What Umbriel would use for a rotation or resolution that nothing sets.
    pub(crate) async fn default_value(&self, path: &[String]) -> Option<String> {
        if !stays_as_it_is(path) {
            return None;
        }
        default_of(find_output(&self.cli.outputs().await.ok()?, path)?, path)
    }

    pub(crate) async fn persist<F>(&self, call: impl Fn() -> F) -> Result<(), AppMessage>
    where
        F: Future<Output = Result<(), AppMessage>>,
    {
        let mut result = call().await;
        for _ in 1..ATTEMPTS {
            if result.is_ok() {
                break;
            }
            sleep(PAUSE).await;
            result = call().await;
        }
        result
    }

    fn announce(&self, id: u32, end: TrialEnd) {
        // Nobody listens in most tests.
        let _ = self.trial_ended.send(TrialEnded { id, end });
    }

    fn note_path(&self) -> PathBuf {
        self.state_folder.join(NOTE)
    }

    fn read_note(&self) -> Option<Note> {
        serde_json::from_str(&fs::read_to_string(self.note_path()).ok()?).ok()
    }

    pub(crate) fn note_files(&self, tried: &TriedFiles) -> Result<(), AppMessage> {
        self.write_note(&Note::Files(tried.clone()))
    }

    fn write_note(&self, note: &Note) -> Result<(), AppMessage> {
        let text = serde_json::to_string(note).expect("a note is plain text");
        fs::create_dir_all(&self.state_folder).and_then(|()| write_private(&self.note_path(), text.as_bytes())).map_err(
            |error| {
                let file = self.note_path().display().to_string();
                AppMessage::new(MessageCode::SaveWriteFailed, [("file", &file), ("detail", &error.to_string())])
            },
        )
    }

    pub(crate) fn remove_note(&self) {
        let _ = fs::remove_file(self.note_path());
    }
}

pub(crate) fn refuse_during_trial(inner: &Inner) -> Result<(), AppMessage> {
    match inner.trial {
        Some(_) => Err(AppMessage::new(MessageCode::TrialRunning, [])),
        None => Ok(()),
    }
}

/// None when no file sets the value.
fn reset_line(inner: &Inner, change: &Change) -> Result<Option<ResetLine>, AppMessage> {
    let Some(Loaded { state, config: Some(config) }) = &inner.loaded else { return Ok(None) };
    let files = plan_changes(config, &state.schema, std::slice::from_ref(change))?;
    let old = value_at(&state.values, &change.path).clone();
    Ok((!files.is_empty()).then(|| ResetLine { path: change.path.clone(), old, files }))
}

/// Umbriel itself would turn off every display.
fn refuse_all_off(outputs: &[Output], stays_on: impl Fn(&Output) -> bool) -> Result<(), AppMessage> {
    if outputs.iter().any(stays_on) { Ok(()) } else { Err(AppMessage::new(MessageCode::LastDisplay, [])) }
}

fn take_trial(inner: &mut Inner, id: u32) -> Result<RunningTrial, AppMessage> {
    inner.trial.take_if(|trial| trial.id == id).ok_or_else(|| AppMessage::new(MessageCode::TrialOver, []))
}

impl Session {
    /// Refuses what would change a display that is on without the countdown.
    pub(crate) async fn protect_displays(&self, state: &ConfigState, change: &NameChange) -> Result<(), AppMessage> {
        let path = change.path();
        if path.len() != 2 || path[0] != "output" {
            return Ok(());
        }
        let risky = |key: &String| is_risky(&[path, std::slice::from_ref(key)].concat());
        if let NameChange::Add { value, .. } = change {
            let key = value.as_object().and_then(|fields| fields.keys().find(|key| risky(key)));
            if let Some(key) = key {
                let path = format!("{}.{key}", path.join("."));
                return Err(AppMessage::new(MessageCode::SaveNeedsTrial, [("path", &path)]));
            }
        }
        let is_set = |(key, value): &(&String, &Json)| risky(key) && !value.is_null();
        let risky_of = |section: &Json| -> BTreeMap<String, Json> {
            let fields = section.as_object().into_iter().flatten().filter(is_set);
            fields.map(|(key, value)| (key.clone(), value.clone())).collect()
        };
        let sections = state.values["output"].as_object().into_iter().flatten();
        let before: BTreeMap<String, _> = sections.map(|(name, section)| (name.clone(), risky_of(section))).collect();
        if before.values().all(BTreeMap::is_empty) {
            return Ok(());
        }
        let mut after = before.clone();
        let moved = after.remove(&path[1]).unwrap_or_default();
        match change {
            NameChange::Add { .. } => drop(after.insert(path[1].clone(), BTreeMap::new())),
            NameChange::Rename { to, .. } => drop(after.insert(to.clone(), moved)),
            NameChange::Remove { .. } => {}
        }
        let changes = |output: &&Output| used_by(output, &before) != used_by(output, &after);
        match self.cli.outputs().await?.iter().find(changes) {
            Some(output) => {
                let name = output.config_name.as_ref().unwrap_or(&output.name);
                Err(AppMessage::new(MessageCode::DisplayInUse, [("name", name)]))
            }
            None => Ok(()),
        }
    }
}

type Sections = BTreeMap<String, BTreeMap<String, Json>>;

impl Session {
    /// The connected displays for which another config changes something risky.
    pub(crate) async fn display_changes(
        &self,
        now: &Loaded,
        after: &LoadedConfig,
    ) -> Result<Vec<DisplayChange>, AppMessage> {
        let before = match &now.config {
            Some(config) => risky_sections(values_of(config)),
            // All that is known is what Umbriel still uses.
            None => risky_sections(flat_sections(&now.state.values["output"])),
        };
        let after = risky_sections(values_of(after));
        if before == after {
            return Ok(Vec::new());
        }
        let outputs = self.cli.outputs().await?;
        let changes = |output: &&Output| match (used_by(output, &before), used_by(output, &after)) {
            (None, None) => false,
            (Some(a), Some(b)) => {
                a.len() != b.len() || !a.iter().all(|(key, a)| b.get(key).is_some_and(|b| same_value(a, b)))
            }
            _ => true,
        };
        let section = |output: &Output, sections: &Sections| {
            let name = output.config_name.as_ref().unwrap_or(&output.name);
            vec!["output".into(), section_of(output, sections).map_or(name, |(name, _)| name).clone()]
        };
        let change = |output: &Output| DisplayChange {
            output: output.clone(),
            old: section(output, &before),
            new: section(output, &after),
            before: used_by(output, &before).cloned().unwrap_or_default(),
            after: used_by(output, &after).cloned().unwrap_or_default(),
        };
        let found: Vec<_> = outputs.iter().filter(changes).map(change).collect();
        if found.is_empty() {
            return Ok(found);
        }
        let stays_on =
            |output: &Output| used_by(output, &after).is_none_or(|set| set.get("enabled") != Some(&false.into()));
        if outputs.iter().any(stays_on) { Ok(found) } else { Err(AppMessage::new(MessageCode::LastDisplay, [])) }
    }
}

fn risky_sections(values: BTreeMap<Vec<String>, Json>) -> Sections {
    let mut sections = Sections::new();
    // Umbriel takes a section even when there is nothing risky in it.
    for (path, value) in values.into_iter().filter(|(path, _)| path.len() > 2 && path[0] == "output") {
        let section = sections.entry(path[1].clone()).or_default();
        if is_risky(&path) && !value.is_null() {
            section.insert(path[2..].join("."), value);
        }
    }
    sections
}

fn flat_sections(outputs: &Json) -> BTreeMap<Vec<String>, Json> {
    let sections = outputs.as_object().into_iter().flatten();
    let fields = sections.flat_map(|(name, section)| {
        let fields = section.as_object().into_iter().flatten();
        fields.map(|(key, value)| (vec!["output".into(), name.clone(), key.clone()], value.clone()))
    });
    fields.collect()
}

/// The settings a display gets. Umbriel takes only one section, and the one with what the display
/// is wins over the one with its port.
fn used_by<'a>(output: &Output, sections: &'a Sections) -> Option<&'a BTreeMap<String, Json>> {
    section_of(output, sections).map(|(_, settings)| settings).filter(|settings| !settings.is_empty())
}

fn section_of<'a>(output: &Output, sections: &'a Sections) -> Option<(&'a String, &'a BTreeMap<String, Json>)> {
    let named = |name: &String| sections.iter().find(|(section, _)| section.eq_ignore_ascii_case(name));
    output.config_name.as_ref().and_then(named).or_else(|| named(&output.name))
}

fn find_output<'a>(outputs: &'a [Output], path: &[String]) -> Option<&'a Output> {
    let name = path.get(1).filter(|_| path[0] == "output")?;
    let is_named = |other: &String| other.eq_ignore_ascii_case(name);
    let by_config = outputs.iter().find(|output| output.config_name.as_ref().is_some_and(is_named));
    by_config.or_else(|| outputs.iter().find(|output| is_named(&output.name)))
}

fn stays_as_it_is(path: &[String]) -> bool {
    matches!(path, [output, _, key] if output == "output" && (key == "transform" || key == "mode"))
}

fn is_in_files(inner: &Inner, path: &[String]) -> bool {
    let config = inner.loaded.as_ref().and_then(|loaded| loaded.config.as_ref());
    config.is_some_and(|config| config.tree.origins.iter().any(|origin| origin.path == path))
}

/// The rotation or resolution a display uses now.
fn live_value(output: &Output, path: &[String]) -> Option<String> {
    match path.last()?.as_str() {
        "transform" => Some(text_of(&output.transform.as_str().into())),
        "mode" => output.modes.iter().find(|mode| mode.current).map(|mode| text_of(&mode.text().into())),
        _ => None,
    }
}

/// What a display uses now for anything that is tried together.
fn old_value(output: &Output, path: &[String]) -> Option<String> {
    match path.last()?.as_str() {
        "enabled" => Some(output.enabled.to_string()),
        "scale" => Some(text_of(&output.scale.into())),
        // One that is off has no place.
        "position" => output.enabled.then(|| format!("[{}, {}]", output.position.x, output.position.y)),
        _ => live_value(output, path),
    }
}

/// `{ name = { key = value } }` in TOML.
fn output_table<'a>(values: impl Iterator<Item = (&'a Vec<String>, &'a String)>) -> String {
    let mut table = InlineTable::new();
    for (path, value) in values {
        let section = table.get_or_insert(path[1].as_str(), InlineTable::new());
        let value = parse_value(value).expect("written by this app");
        section.as_inline_table_mut().expect("only tables").insert(&path[2], value);
    }
    text_of(&table.into())
}

fn default_of(output: &Output, path: &[String]) -> Option<String> {
    match path.last()?.as_str() {
        "transform" => Some(text_of(&"normal".into())),
        "mode" => output.modes.iter().find(|mode| mode.preferred).map(|mode| text_of(&mode.text().into())),
        _ => None,
    }
}

fn text_of(value: &Value) -> String {
    value.to_string().trim().to_string()
}
