//! Tries settings that can leave a display unusable, and goes back unless the user keeps them.
//!
//! A new value is only set for the running Umbriel, so the files change when it is kept.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use tokio::sync::broadcast::Receiver;
use tokio::time::sleep;
use toml_edit::Value;
use ts_rs::TS;

use crate::message::{AppMessage, MessageCode};
use crate::save::{Action, Change, from_json, is_risky, new_value, parse_value, plan_changes};
use crate::session::{Inner, SaveResult, Session, value_at};
use crate::state::{ConfigState, Loaded, same_value};
use crate::umbriel::{Mode, Output};

const NOTE: &str = "trial.json";
const ATTEMPTS: u32 = 5;
const PAUSE: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Trial {
    pub id: u32,
    pub path: Vec<String>,
    pub seconds: u32,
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
    Value { change: Change, note: Note },
    /// The line is already gone from the files, and undo brings it back.
    Reset,
}

/// What is needed to go back. Also kept in a file, in case the app is killed.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Note {
    path: Vec<String>,
    /// All values are written as TOML.
    tried: String,
    /// A temporary value from before the trial.
    earlier: Option<String>,
    /// What the display used before the trial.
    live: Option<String>,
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
            return Ok(TrialStart::Saved(self.save_locked(inner, &[change]).await?));
        };
        let turns_off = change.path[2] == "enabled" && matches!(change.action, Action::Set(Json::Bool(false)));
        if turns_off && !outputs.iter().any(|other| other.enabled && other.name != output.name) {
            return Err(AppMessage::new(MessageCode::LastDisplay, []));
        }
        let kind = if matches!(change.action, Action::Reset) {
            let steps = inner.undo.len();
            let result = self.save_locked(inner, std::slice::from_ref(&change)).await?;
            if inner.undo.len() == steps {
                return Ok(TrialStart::Saved(result));
            }
            if let Err(error) = self.settle(inner, &change.path, default_of(output, &change.path)).await {
                self.undo_locked(inner).await?;
                return Err(error);
            }
            Kind::Reset
        } else {
            let note = self.try_value(inner, &change, output).await?;
            Kind::Value { change: change.clone(), note }
        };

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
        Ok(TrialStart::Trial(Trial { id, path: change.path, seconds: self.trial_length.as_secs() as u32 }))
    }

    pub async fn keep_trial(&self, id: u32) -> Result<SaveResult, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        let trial = take_trial(inner, id)?;
        let Kind::Value { change, note } = &trial.kind else {
            self.announce(id, TrialEnd::Kept);
            return Ok(SaveResult { state: self.reload(inner).await?, applied: true });
        };
        let steps = inner.undo.len();
        let mut result = match self.save_locked(inner, std::slice::from_ref(change)).await {
            Ok(result) => result,
            Err(error) => {
                let end = self.go_back(inner, trial).await.map_or_else(TrialEnd::Failed, |()| TrialEnd::Reverted);
                self.announce(id, end);
                return Err(error);
            }
        };
        if inner.undo.len() > steps {
            inner.undo.last_mut().expect("just added").live = note.live.clone();
        }
        // If this fails, the temporary value is the same as the saved one, so nothing looks wrong.
        let _ = self.persist(|| self.cli.clear_override(&change.path)).await;
        self.remove_note();
        self.announce(id, TrialEnd::Kept);
        if let Ok(state) = self.reload(inner).await {
            result.state = state;
        }
        Ok(result)
    }

    pub async fn revert_trial(&self, id: u32) -> Result<ConfigState, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        let trial = take_trial(inner, id)?;
        let result = self.go_back(inner, trial).await;
        self.announce(id, result.clone().map_or_else(TrialEnd::Failed, |()| TrialEnd::Reverted));
        result?;
        self.reload(inner).await
    }

    /// Goes back at once if a trial is running, for when the app closes.
    pub async fn end_trial(&self) {
        let inner = &mut *self.inner.lock().await;
        if let Some(trial) = inner.trial.take() {
            let _ = self.go_back(inner, trial).await;
        }
    }

    /// The setting that a killed app was trying, if Umbriel still uses the tried value.
    pub async fn leftover_trial(&self) -> Option<Vec<String>> {
        let inner = self.inner.lock().await;
        if inner.trial.is_some() {
            return None;
        }
        let note = self.read_note()?;
        let used = self.cli.dump().await.ok()?.runtime_overrides;
        let tried = parse_value(&note.tried).ok().map(|value| crate::config_tree::value_json(&value));
        if tried.is_some_and(|tried| same_value(&tried, value_at(&used, &note.path))) {
            return Some(note.path);
        }
        self.remove_note();
        None
    }

    pub async fn clear_leftover(&self) -> Result<ConfigState, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        self.reload(inner).await?;
        if let Some(note) = self.read_note() {
            self.restore(inner, &note).await?;
        }
        self.reload(inner).await
    }

    /// Sets the value for this session only.
    async fn try_value(&self, inner: &Inner, change: &Change, output: &Output) -> Result<Note, AppMessage> {
        let Some(Loaded { state, config: Some(config) }) = inner.loaded.as_ref().filter(|loaded| loaded.state.can_save)
        else {
            return Err(AppMessage::new(MessageCode::SaveDisabled, []));
        };
        // Better to refuse it now than after the countdown.
        plan_changes(config, &state.schema, std::slice::from_ref(change))?;
        let option = state.schema.find(&change.path).expect("planned above");
        let value = new_value(option, &change.path, &change.action)?.expect("not a reset");
        let earlier = from_json(value_at(&self.cli.dump().await?.runtime_overrides, &change.path));
        let note = Note {
            path: change.path.clone(),
            tried: text_of(&value),
            earlier: earlier.as_ref().map(text_of),
            live: live_value(output, &change.path),
        };
        self.write_note(&note)?;
        if let Err(error) = self.cli.set_override(&change.path, &note.tried).await {
            // It may have arrived even if there was no answer.
            self.restore(inner, &note).await?;
            return Err(error);
        }
        Ok(note)
    }

    async fn go_back(&self, inner: &mut Inner, trial: RunningTrial) -> Result<(), AppMessage> {
        match trial.kind {
            Kind::Value { note, .. } => self.restore(inner, &note).await,
            Kind::Reset => self.undo_locked(inner).await.map(drop),
        }
    }

    async fn restore(&self, inner: &Inner, note: &Note) -> Result<(), AppMessage> {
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
    pub(crate) async fn settle(
        &self,
        inner: &Inner,
        path: &[String],
        old: Option<String>,
    ) -> Result<(), AppMessage> {
        if let Some(old) = old.filter(|_| stays_as_it_is(path) && !is_in_files(inner, path)) {
            self.persist(|| self.cli.set_override(path, &old)).await?;
        }
        self.persist(|| self.cli.clear_override(path)).await
    }

    /// What Umbriel would use for a rotation or resolution that nothing sets.
    pub(crate) async fn default_value(&self, path: &[String]) -> Option<String> {
        if !stays_as_it_is(path) {
            return None;
        }
        default_of(find_output(&self.cli.outputs().await.ok()?, path)?, path)
    }

    async fn persist<F>(&self, call: impl Fn() -> F) -> Result<(), AppMessage>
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

    fn write_note(&self, note: &Note) -> Result<(), AppMessage> {
        let text = serde_json::to_string(note).expect("a note is plain text");
        fs::create_dir_all(&self.state_folder).and_then(|()| fs::write(self.note_path(), text)).map_err(|error| {
            let file = self.note_path().display().to_string();
            AppMessage::new(MessageCode::SaveWriteFailed, [("file", &file), ("detail", &error.to_string())])
        })
    }

    fn remove_note(&self) {
        let _ = fs::remove_file(self.note_path());
    }
}

pub(crate) fn refuse_during_trial(inner: &Inner) -> Result<(), AppMessage> {
    match inner.trial {
        Some(_) => Err(AppMessage::new(MessageCode::TrialRunning, [])),
        None => Ok(()),
    }
}

fn take_trial(inner: &mut Inner, id: u32) -> Result<RunningTrial, AppMessage> {
    inner.trial.take_if(|trial| trial.id == id).ok_or_else(|| AppMessage::new(MessageCode::TrialOver, []))
}

fn find_output<'a>(outputs: &'a [Output], path: &[String]) -> Option<&'a Output> {
    let name = path.get(1).filter(|_| path[0] == "output")?;
    let by_config = outputs.iter().find(|output| output.config_name.as_ref() == Some(name));
    by_config.or_else(|| outputs.iter().find(|output| output.name == *name))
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
        "mode" => output.modes.iter().find(|mode| mode.current).map(mode_text),
        _ => None,
    }
}

fn default_of(output: &Output, path: &[String]) -> Option<String> {
    match path.last()?.as_str() {
        "transform" => Some(text_of(&"normal".into())),
        "mode" => output.modes.iter().find(|mode| mode.preferred).map(mode_text),
        _ => None,
    }
}

fn mode_text(mode: &Mode) -> String {
    let Mode { width, height, refresh_mhz, .. } = mode;
    let size = format!("{width}x{height}");
    let mode = if *refresh_mhz == 0 { size } else { format!("{size}@{}", f64::from(*refresh_mhz) / 1000.0) };
    text_of(&mode.into())
}

fn text_of(value: &Value) -> String {
    value.to_string().trim().to_string()
}
