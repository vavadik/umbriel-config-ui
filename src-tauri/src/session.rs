//! What the app has loaded, and everything that changes it. One at a time, so saves never mix.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use tokio::sync::{Mutex, Notify, broadcast};
use tokio::time::{Instant, sleep};
use ts_rs::TS;

use crate::actions::ActionInfo;
use crate::backup;
use crate::config_tree::{ConfigTree, LoadedConfig, Text, load_config_with};
use crate::display::{RunningTrial, TrialEnded, TrialStart, TrialSubject, refuse_during_trial, tried_files};
use crate::message::{AppMessage, MessageCode};
use crate::request::{NameChange, Request};
use crate::save::{FileChange, check, create, is_risky, plan_request, read_planned, requested_value, reversed, write};
use crate::schema::Schema;
use crate::state::{ConfigState, Loaded, list_in, load_state, same_value, user_config_path, value_at};
use crate::transfer::run::{Opened, Ready};
use crate::umbriel::{Display, OpenWindow, UmbrielCli};

pub type Env = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

const POLL: Duration = Duration::from_millis(50);
const RETRY: Duration = Duration::from_millis(200);

pub struct Session {
    pub(crate) cli: UmbrielCli,
    pub(crate) env: Env,
    pub(crate) state_folder: PathBuf,
    confirm: Duration,
    pub(crate) trial_length: Duration,
    pub(crate) trial_ended: broadcast::Sender<TrialEnded>,
    pub(crate) inner: Mutex<Inner>,
    loaded: Notify,
}

#[derive(Default)]
pub(crate) struct Inner {
    pub loaded: Option<Loaded>,
    pub undo: Vec<UndoStep>,
    pub trial: Option<RunningTrial>,
    /// How many there were.
    pub trials: u32,
    /// Made before the first save of this run.
    pub backup: Option<PathBuf>,
    /// The config was loaded without the interface asking for it.
    pub is_unseen: bool,
    /// What the last export offer was about.
    pub exported: Option<(LoadedConfig, Schema)>,
    /// How many imports were opened or shown.
    pub offers: u32,
    pub opened: Option<Opened>,
    pub ready: Option<Ready>,
}

/// What undo would take back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind", content = "paths")]
#[ts(export)]
pub enum UndoLabel {
    Settings(Vec<Vec<String>>),
    Import,
    Restore,
    /// Other included files.
    Includes,
}

#[derive(Clone)]
pub(crate) struct UndoStep {
    pub changes: Vec<FileChange>,
    /// What Umbriel used before, for each changed setting.
    pub values: Vec<(Vec<String>, Value)>,
    /// The rotations and resolutions that displays used before, as TOML.
    pub live: Vec<(Vec<String>, String)>,
    pub label: UndoLabel,
}

impl UndoStep {
    fn is_back(&self, values: &Value) -> bool {
        self.values.iter().all(|(path, old)| same_value(old, value_at(values, path)))
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SaveResult {
    /// Missing when the settings couldn't be read afterwards. They are saved all the same.
    pub state: Option<ConfigState>,
    /// False when Umbriel still uses the old value.
    pub applied: bool,
}

/// Where backups go: `~/.local/state/umbriel-settings`.
pub fn state_folder(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name: &str| env(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let folder = set("XDG_STATE_HOME").or_else(|| set("HOME").map(|home| home.join(".local/state")))?;
    Some(folder.join("umbriel-settings"))
}

impl Session {
    pub async fn displays(&self) -> Result<Vec<Display>, AppMessage> {
        Ok(self.cli.outputs().await?.iter().map(Display::from).collect())
    }

    pub async fn actions(&self) -> Result<Vec<ActionInfo>, AppMessage> {
        self.cli.actions().await
    }

    pub async fn suggest_arguments(&self, words: &[String]) -> Result<Vec<String>, AppMessage> {
        self.cli.suggest_arguments(words).await
    }

    pub async fn windows(&self) -> Result<Vec<OpenWindow>, AppMessage> {
        self.cli.windows().await
    }

    pub fn new(cli: UmbrielCli, env: Env, state_folder: PathBuf) -> Self {
        Self {
            cli,
            env,
            state_folder,
            confirm: Duration::from_secs(2),
            trial_length: Duration::from_secs(15),
            trial_ended: broadcast::channel(16).0,
            inner: Mutex::default(),
            loaded: Notify::new(),
        }
    }

    /// How long to wait until Umbriel uses a saved value.
    pub fn confirm_within(self, confirm: Duration) -> Self {
        Self { confirm, ..self }
    }

    /// How long the user has to keep a display setting.
    pub fn trials_of(self, trial_length: Duration) -> Self {
        Self { trial_length, ..self }
    }

    pub async fn load(&self) -> Result<ConfigState, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        inner.is_unseen = false;
        self.reload(inner).await
    }

    pub async fn save(&self, request: impl Into<Request>) -> Result<SaveResult, AppMessage> {
        let request = request.into();
        if let Request::Values(changes) = &request
            && let Some(change) = changes.iter().find(|change| is_risky(&change.path))
        {
            return Err(AppMessage::new(MessageCode::SaveNeedsTrial, [("path", &change.path.join("."))]));
        }
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        self.save_locked(inner, &request).await
    }

    /// Takes back the last save, if nobody changed its files since. Counts down when that changes
    /// a connected display.
    pub async fn undo(self: &Arc<Self>) -> Result<TrialStart, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        let step = inner.undo.last().cloned().ok_or_else(|| AppMessage::new(MessageCode::NothingToUndo, []))?;
        let check_files = || {
            let changed = step.changes.iter().find(|change| fs::read_to_string(&change.path).ok() != change.before);
            changed.map_or(Ok(()), |change| {
                let file = change.path.display().to_string();
                Err(AppMessage::new(MessageCode::UndoFileChanged, [("file", &file)]))
            })
        };
        check_files()?;
        self.refresh(inner).await?;
        let loaded = inner.loaded.as_ref().expect("just loaded");
        let displays = match self.after_undo(loaded, &step) {
            Some(after) => self.display_changes(loaded, &after).await?,
            // Umbriel can't read it either, so it changes nothing.
            None => Vec::new(),
        };
        // Umbriel takes a moment to answer.
        check_files()?;
        if displays.is_empty() {
            return Ok(TrialStart::Saved(self.undo_now(inner, step).await?));
        }

        let (tried, defaults) = tried_files(&displays, step.changes.clone(), &loaded.state.values, TrialSubject::Undo);
        self.note_files(&tried)?;
        if let Err(error) = write(&step.changes, inner.backup.as_deref()) {
            if error.code != MessageCode::SaveWriteFailedPartly {
                self.remove_note();
            }
            return Err(error);
        }
        self.confirm_large(|values| step.is_back(values)).await;
        let _ = self.read_back(inner).await;
        // What the display used before is better than what it would use by itself.
        let live: BTreeMap<_, _> = defaults.into_iter().chain(step.live).collect();
        for (path, live) in live {
            if let Err(error) = self.settle(inner, &path, Some(live)).await {
                self.take_back_files(inner, &tried).await?;
                return Err(error);
            }
        }
        Ok(self.begin_files(inner, tried))
    }

    /// The config once this step is taken back.
    fn after_undo(&self, Loaded { state, config }: &Loaded, step: &UndoStep) -> Option<LoadedConfig> {
        let root = config.as_ref().map_or(Path::new(&state.config_path), |config| &config.root);
        let texts = step.changes.iter().map(|change| {
            let text = match &change.after {
                Some(text) => Text::Is(text),
                // Without a config of the user's, no file sets anything for a display.
                None if change.path == root => Text::Is(""),
                None => Text::Missing,
            };
            (change.path.as_path(), text)
        });
        let texts = texts.collect();
        load_config_with(root, &*self.env, &texts).ok()
    }

    async fn undo_now(&self, inner: &mut Inner, step: UndoStep) -> Result<SaveResult, AppMessage> {
        write(&step.changes, inner.backup.as_deref())?;
        inner.undo.pop();
        let mut applied = match step.label {
            UndoLabel::Settings(_) => self.confirm(|values| step.is_back(values)).await,
            _ => self.confirm_large(|values| step.is_back(values)).await,
        };
        let state = self.read_back(inner).await.ok();
        for (path, live) in step.live {
            applied &= self.settle(inner, &path, Some(live)).await.is_ok();
        }
        Ok(SaveResult { state, applied })
    }

    /// Drops a value set with `umbriel config set`.
    pub async fn clear_override(&self, path: &[String]) -> Result<ConfigState, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        if inner.loaded.is_none() {
            self.reload(inner).await?;
        }
        match self.default_value(path).await {
            Some(old) => self.settle(inner, path, Some(old)).await?,
            None => self.cli.clear_override(path).await?,
        }
        self.reload(inner).await
    }

    /// Copies the config that Umbriel uses now to the user's folder.
    pub async fn create_config(&self) -> Result<ConfigState, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        let state = self.reload(inner).await?;
        let failed = |file: String, detail: String| {
            AppMessage::new(MessageCode::SaveWriteFailed, [("file", &file), ("detail", &detail)])
        };
        let target =
            user_config_path(&*self.env).ok_or_else(|| failed("config.toml".into(), "HOME is not set".into()))?;
        let name = target.display().to_string();
        let exists = || AppMessage::new(MessageCode::ConfigExists, [("file", &name)]);
        if state.is_user_config {
            return Err(exists());
        }
        let text =
            fs::read(&state.config_path).map_err(|error| failed(state.config_path.clone(), error.to_string()))?;
        let created = target.parent().map_or(Ok(()), fs::create_dir_all);
        // Fails when there is a file, even one that Umbriel doesn't use yet.
        match created.and_then(|()| create(&target, &text)) {
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Err(exists()),
            Err(error) => Err(failed(name, error.to_string())),
            Ok(()) => self.read_back(inner).await,
        }
    }

    /// Returns after the next load, or at once if there was one since the last call.
    pub async fn loaded(&self) {
        self.loaded.notified().await;
    }

    /// Waits for a running save, so the app's own changes don't count.
    pub async fn changed_on_disk(&self) -> bool {
        let inner = self.inner.lock().await;
        let Some(loaded) = inner.loaded.as_ref().filter(|_| !inner.is_unseen) else { return true };
        let new_config = || user_config_path(&*self.env).is_some_and(|path| path.exists());
        match &loaded.config {
            // The unreadable file isn't known, so any event may be the repair.
            None => true,
            Some(config) => changed_file(config).is_some() || (!loaded.state.is_user_config && new_config()),
        }
    }

    /// Every existing folder where a change could matter.
    pub async fn folders(&self) -> BTreeSet<PathBuf> {
        let inner = self.inner.lock().await;
        let mut files: Vec<PathBuf> = user_config_path(&*self.env).into_iter().collect();
        if let Some(Loaded { state, config }) = &inner.loaded {
            files.push(PathBuf::from(&state.config_path));
            if let Some(config) = config {
                files.extend(config.tree.files.iter().map(|file| PathBuf::from(&file.path)));
                // Watched even before anything includes it.
                files.push(config.app_folder().join("index.toml"));
            }
        }
        let targets: Vec<_> = files.iter().filter_map(|file| fs::canonicalize(file).ok()).collect();
        let existing = |file: &PathBuf| file.ancestors().skip(1).find(|folder| folder.is_dir()).map(Path::to_path_buf);
        files.iter().chain(&targets).filter_map(existing).collect()
    }

    pub(crate) async fn reload(&self, inner: &mut Inner) -> Result<ConfigState, AppMessage> {
        inner.loaded = None;
        let env = self.env.clone();
        let mut loaded = load_state(&self.cli, &move |name| env(name)).await?;
        loaded.state.undo = inner.undo.last().map(|step| step.label.clone());
        self.loaded.notify_one();
        Ok(inner.loaded.insert(loaded).state.clone())
    }

    /// Reads the settings after a change. Umbriel can be busy right then, so it gets another try.
    pub(crate) async fn read_back(&self, inner: &mut Inner) -> Result<ConfigState, AppMessage> {
        if let Ok(state) = self.reload(inner).await {
            return Ok(state);
        }
        sleep(RETRY).await;
        self.reload(inner).await
    }

    pub(crate) async fn save_locked(&self, inner: &mut Inner, request: &Request) -> Result<SaveResult, AppMessage> {
        if inner.loaded.is_none() {
            self.reload(inner).await?;
        }
        let Some(Loaded { state, config: Some(config) }) = inner.loaded.as_ref().filter(|loaded| loaded.state.can_save)
        else {
            return Err(AppMessage::new(MessageCode::SaveDisabled, []));
        };
        if let Some(file) = changed_file(config) {
            // The interface reloads too. This only makes the next save work.
            let _ = self.reload(inner).await;
            return Err(AppMessage::new(MessageCode::SaveFileChanged, [("file", &file)]));
        }
        if let Request::List(change) = request
            && state.mismatched_lists.iter().any(|list| list == change.list())
        {
            let list = change.list().join(".");
            return Err(AppMessage::new(MessageCode::ListReadOnly, [("list", &list), ("file", &state.config_path)]));
        }
        if let Request::Name(change) = request {
            self.protect_displays(state, change).await?;
        }
        let plan = plan_request(config, &state.schema, request)?;
        if plan.is_empty() {
            return Ok(SaveResult { state: Some(state.clone()), applied: true });
        }
        let after = read_planned(config, &*self.env, &plan, request)?;
        if let Some(problem) = check(&self.cli, config, &state.diagnostics, &plan).await?.into_iter().next() {
            let line = problem.line.map(|line| line.to_string()).unwrap_or_default();
            let file = problem.file.unwrap_or_default();
            let params = [("file", file.as_str()), ("line", &line), ("detail", &problem.message)];
            return Err(AppMessage::new(MessageCode::SaveRejected, params));
        }
        self.back_up(&mut inner.backup, config)?;
        // Checking takes a moment, in which someone else may have saved.
        if let Some(file) = changed_file(config) {
            let _ = self.reload(inner).await;
            return Err(AppMessage::new(MessageCode::SaveFileChanged, [("file", &file)]));
        }
        write(&plan, inner.backup.as_deref())?;

        let (paths, expected): (Vec<_>, Vec<_>) = match request {
            Request::Values(changes) => {
                changes.iter().map(|change| (change.path.clone(), requested_value(&state.schema, change))).unzip()
            }
            Request::List(change) => {
                let list = change.list().to_vec();
                let expected = list_in(&after, &list);
                (vec![list], vec![expected])
            }
            Request::Name(change) => renamed(&state.values, &after, change).into_iter().unzip(),
        };
        let values: Vec<_> =
            paths.into_iter().map(|path| (path.clone(), value_at(&state.values, &path).clone())).collect();
        let label = UndoLabel::Settings(values.iter().map(|(path, _)| path.clone()).collect());
        inner.undo.push(UndoStep { changes: reversed(plan), values: values.clone(), live: Vec::new(), label });
        let applied = self
            .confirm(|now| {
                values.iter().zip(&expected).all(|((path, old), expected)| {
                    let now = value_at(now, path);
                    // Umbriel may write the new value in another form.
                    now != old || same_value(expected, now)
                })
            })
            .await;
        Ok(SaveResult { state: self.read_back(inner).await.ok(), applied })
    }

    pub(crate) fn back_up(&self, backup: &mut Option<PathBuf>, config: &LoadedConfig) -> Result<(), AppMessage> {
        if backup.is_none() {
            *backup = Some(backup::create(&self.backup_folder(), &config.texts, OffsetDateTime::now_utc())?);
        }
        Ok(())
    }

    pub(crate) fn backup_folder(&self) -> PathBuf {
        self.state_folder.join("backups")
    }

    pub(crate) async fn confirm(&self, is_used: impl Fn(&Value) -> bool) -> bool {
        self.confirm_for(self.confirm, is_used).await
    }

    /// For many files at once, which take Umbriel longer.
    pub(crate) async fn confirm_large(&self, is_used: impl Fn(&Value) -> bool) -> bool {
        self.confirm_for(self.confirm * 5 / 2, is_used).await
    }

    async fn confirm_for(&self, limit: Duration, is_used: impl Fn(&Value) -> bool) -> bool {
        let end = Instant::now() + limit;
        loop {
            if self.cli.dump().await.is_ok_and(|dump| is_used(&dump.base)) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            sleep(POLL).await;
        }
    }
}

/// The values Umbriel should use after the change of a name.
fn renamed(values: &Value, after: &ConfigTree, change: &NameChange) -> Vec<(Vec<String>, Value)> {
    let path = change.path().to_vec();
    match (change, change.new_path()) {
        // Umbriel doesn't mention an empty section.
        (NameChange::Add { value, .. }, _) if value.as_object().is_some_and(|fields| fields.is_empty()) => Vec::new(),
        (NameChange::Add { value, .. }, _) => vec![(path, value.clone())],
        (_, Some(new)) => {
            let value = value_at(values, &path).clone();
            vec![(path, Value::Null), (new, value)]
        }
        // The keybind that was turned off is back, if there still is one.
        _ if value_at(values, &path) == "unbind" => vec![(path, Value::Null)],
        _ if after.origins.iter().any(|origin| origin.path == path) => vec![(path, "unbind".into())],
        _ => vec![(path, Value::Null)],
    }
}

/// The first file that differs from what was loaded.
pub(crate) fn changed_file(config: &LoadedConfig) -> Option<String> {
    let edited = config.texts.iter().find(|(path, text)| fs::read_to_string(path).ok().as_ref() != Some(text));
    let edited = edited.map(|(path, _)| path.display().to_string());
    let appeared = || {
        let missing = config.tree.files.iter().filter(|file| !file.exists);
        missing.map(|file| file.path.clone()).find(|path| fs::exists(path).unwrap_or(false))
    };
    edited.or_else(appeared)
}
