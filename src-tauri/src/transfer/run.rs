//! Exports, imports and restores for the running app.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use time::OffsetDateTime;
use ts_rs::TS;

use super::includes::{IncludeChange, plan_includes};
use super::merge::plan_merge;
use super::replace::{HARDWARE, NewConfig, kept_values, load_new, plan_replace};
use super::{Difference, Env, ListDifference, Planned, Skipped, differences, lossy, values_of};
use crate::archive::{self, Archive, FORMAT, Manifest};
use crate::backup::{self, BackupInfo};
use crate::config_tree::LoadedConfig;
use crate::display::{TrialStart, TrialSubject, refuse_during_trial, tried_files};
use crate::export::{ExportChoice, ExportOffer, StillThere, collect, offer};
use crate::mentions::{Mention, MentionKind, mentions};
use crate::message::{AppMessage, MessageCode};
use crate::save::{check, reversed, write};
use crate::schema::Schema;
use crate::session::{Inner, SaveResult, Session, UndoLabel, UndoStep, changed_file};
use crate::state::{Loaded, list_in, same_value, user_config_path, value_at};
use crate::umbriel::Diagnostic;

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind")]
#[ts(export)]
pub enum Source {
    File { path: String },
    Backup { id: String },
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ImportOffer {
    pub id: u32,
    /// Missing for a backup.
    pub manifest: Option<Manifest>,
    /// The top-level keys that have something in them.
    pub sections: Vec<String>,
    /// False for a backup, and when there is no working config to add to.
    pub can_add: bool,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind")]
#[ts(export)]
pub enum ImportChoice {
    /// `displays` also replaces the displays and the graphics card.
    Replace {
        displays: bool,
    },
    Add {
        sections: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Preview {
    pub id: u32,
    pub files: Vec<PreviewFile>,
    pub values: Vec<Difference>,
    pub lists: Vec<ListDifference>,
    /// Those that aren't in the config today.
    pub commands: Vec<Mention>,
    pub skipped: Vec<Skipped>,
    pub warnings: Vec<Diagnostic>,
    /// With any of these it can't be applied.
    pub errors: Vec<Diagnostic>,
    /// There are some today, and none afterwards.
    pub no_keybinds: bool,
    /// A connected display changes, so there is a countdown.
    pub needs_trial: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PreviewFile {
    pub path: String,
    pub kind: PreviewKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PreviewKind {
    Created,
    Changed,
    Removed,
    /// Stays, but nothing includes it any more.
    Unused,
}

/// An archive or a backup that was read. What happens to it on the disk afterwards doesn't matter.
pub(crate) struct Opened {
    id: u32,
    files: BTreeMap<PathBuf, String>,
    is_backup: bool,
}

/// What was shown last, ready to be written.
pub(crate) struct Ready {
    id: u32,
    planned: Planned,
    /// The config it was compared with. None when that couldn't be read.
    now: Option<LoadedConfig>,
    has_errors: bool,
    has_warnings: bool,
    label: UndoLabel,
    /// For each changed setting: what Umbriel should use then.
    expected: Vec<(Vec<String>, Json)>,
}

impl Session {
    pub async fn export_offer(&self) -> Result<ExportOffer, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        self.refresh(inner).await?;
        let Loaded { state, config } = inner.loaded.as_ref().expect("just loaded");
        let Some(config) = config else {
            return Err(state.tree_error.clone().unwrap_or_else(|| AppMessage::new(MessageCode::SaveDisabled, [])));
        };
        let offer = offer(config, &state.schema, &*self.env);
        inner.exported = Some((config.clone(), state.schema.clone()));
        Ok(offer)
    }

    /// Writes what the last offer showed. The choice wouldn't fit files that changed since.
    pub async fn export(&self, choice: ExportChoice, target: PathBuf) -> Result<Vec<StillThere>, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        let (config, schema) = inner.exported.as_ref().ok_or_else(over)?;
        let content = collect(config, schema, &*self.env, &choice)?;
        let manifest = Manifest {
            format: FORMAT,
            app_version: env!("CARGO_PKG_VERSION").into(),
            umbriel_version: schema.version.clone(),
            created: backup::time_text(OffsetDateTime::now_utc()),
            left_out: content.left_out,
        };
        archive::write(&target, &Archive { manifest, files: content.files })?;
        Ok(content.still_there)
    }

    pub async fn backups(&self) -> Vec<BackupInfo> {
        backup::list(&self.backup_folder())
    }

    pub async fn open_source(&self, source: Source) -> Result<ImportOffer, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        let root = self.user_config()?;
        let folder = root.parent().unwrap_or(Path::new(""));
        let (files, manifest) = match &source {
            Source::File { path } => {
                let archive = archive::read(Path::new(path))?;
                let files = archive.files.into_iter().map(|(name, text)| (folder.join(name), text));
                (files.collect::<BTreeMap<_, _>>(), Some(archive.manifest))
            }
            Source::Backup { id } => {
                let files = backup::read(&self.backup_folder(), id)?;
                if !files.contains_key(&root) {
                    return Err(AppMessage::new(MessageCode::BackupUnreadable, [("id", id)]));
                }
                (files, None)
            }
        };
        let config = load_new(&root, &files, &*self.env)?;
        let paths = config.tree.origins.iter().map(|origin| &origin.path);
        let paths = paths.chain(config.tree.entries.iter().map(|entry| &entry.list));
        let sections: BTreeSet<_> = paths.map(|path| path[0].clone()).collect();
        if inner.loaded.is_none() {
            self.reload(inner).await?;
        }
        let can_save = inner.loaded.as_ref().is_some_and(|loaded| loaded.state.can_save);
        inner.offers += 1;
        let id = inner.offers;
        let is_backup = manifest.is_none();
        inner.opened = Some(Opened { id, files, is_backup });
        inner.ready = None;
        Ok(ImportOffer { id, manifest, sections: sections.into_iter().collect(), can_add: can_save && !is_backup })
    }

    /// Changes nothing, apart from copies that are gone afterwards.
    pub async fn preview(&self, offer: u32, choice: ImportChoice) -> Result<Preview, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        self.refresh(inner).await?;
        let opened = inner.opened.as_ref().filter(|opened| opened.id == offer).ok_or_else(over)?;
        let loaded = inner.loaded.as_ref().expect("just loaded");
        let planned = plan(loaded, opened, self.user_config()?, &choice, &*self.env)?;
        let label = if opened.is_backup { UndoLabel::Restore } else { UndoLabel::Import };
        self.show(inner, planned, label).await
    }

    /// Changes nothing, like the preview of an import. It is applied the same way.
    pub async fn preview_includes(&self, change: IncludeChange) -> Result<Preview, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        self.refresh(inner).await?;
        let Loaded { state, config } = inner.loaded.as_ref().expect("just loaded");
        // Not `can_save`: removing a file may be what repairs the config.
        let config = config.as_ref().filter(|_| state.is_user_config);
        let config = config.ok_or_else(|| AppMessage::new(MessageCode::SaveDisabled, []))?;
        let planned = plan_includes(config, &change, &*self.env)?;
        self.show(inner, planned, UndoLabel::Includes).await
    }

    async fn show(&self, inner: &mut Inner, planned: Planned, label: UndoLabel) -> Result<Preview, AppMessage> {
        let loaded = inner.loaded.as_ref().expect("the caller loaded it");
        let Loaded { state, config } = loaded;

        let (values, lists) = differences(config.as_ref(), &planned.after);
        let needs_trial = !self.display_changes(loaded, &planned.after).await?.is_empty();
        // An error that is there today would stop the new config as well.
        let known: Vec<_> = state.diagnostics.iter().filter(|old| old.severity != "error").cloned().collect();
        let problems = check(&self.cli, &planned.after, &known, &planned.changes).await?;
        let (errors, warnings): (Vec<_>, Vec<_>) = problems.into_iter().partition(|one| one.severity == "error");
        // One that is turned off does nothing.
        let has_keybinds =
            values_of(&planned.after).iter().any(|(path, value)| path[0] == "keybinds" && value != "unbind");
        let had_keybinds = state.values["keybinds"]
            .as_object()
            .is_some_and(|keybinds| keybinds.values().any(|value| value != "unbind"));

        inner.offers += 1;
        let id = inner.offers;
        inner.ready = Some(Ready {
            id,
            has_errors: !errors.is_empty(),
            has_warnings: !warnings.is_empty(),
            label,
            expected: expected(&state.schema, &planned, &values, &lists),
            planned: planned.clone(),
            now: config.clone(),
        });
        Ok(Preview {
            id,
            files: preview_files(&planned),
            values,
            lists,
            commands: new_commands(config.as_ref(), &planned.after, &state.schema),
            skipped: planned.skipped,
            warnings,
            errors,
            no_keybinds: had_keybinds && !has_keybinds,
            needs_trial,
        })
    }

    pub async fn apply(self: &Arc<Self>, preview: u32) -> Result<TrialStart, AppMessage> {
        let inner = &mut *self.inner.lock().await;
        refuse_during_trial(inner)?;
        let ready = inner.ready.take_if(|ready| ready.id == preview).ok_or_else(over)?;
        if ready.has_errors {
            inner.ready = Some(ready);
            return Err(AppMessage::new(MessageCode::ImportHasErrors, []));
        }
        if inner.loaded.is_none() || ready.now.is_none() {
            self.refresh(inner).await?;
        }
        let loaded = inner.loaded.as_ref().expect("just loaded");
        let Loaded { state, config } = loaded;
        // Not the config that is loaded now: that one may have changed since the preview as well.
        let changed = || match (&ready.now, config) {
            (Some(now), _) => changed_file(now).or_else(|| changed_since(&ready.planned)),
            (None, Some(repaired)) => Some(repaired.root.display().to_string()),
            (None, None) => changed_since(&ready.planned),
        };
        // The packaged config isn't the user's, so it isn't in the backup either.
        let config = config.as_ref().filter(|_| state.is_user_config);
        if let Some(file) = changed() {
            let _ = self.refresh(inner).await;
            return Err(AppMessage::new(MessageCode::ImportChanged, [("file", &file)]));
        }
        if ready.planned.changes.is_empty() {
            return Ok(TrialStart::Saved(SaveResult { state: Some(state.clone()), applied: true }));
        }
        // Again, because a display may have been connected since the preview.
        let displays = self.display_changes(loaded, &ready.planned.after).await?;
        // That took a moment.
        if let Some(file) = changed() {
            return Err(AppMessage::new(MessageCode::ImportChanged, [("file", &file)]));
        }
        let subject = match ready.label {
            UndoLabel::Restore => TrialSubject::Restore,
            UndoLabel::Includes => TrialSubject::Includes,
            _ => TrialSubject::Import,
        };
        let tried = tried_files(&displays, ready.planned.changes.clone(), &state.values, subject);
        let tried = (!displays.is_empty()).then_some(tried);
        let overwritten = ready.planned.changes.iter();
        // Of a config that can't be read, these are the files known to belong to it.
        let same = || {
            let files = ready.planned.after.texts.iter();
            files.filter(|(path, _)| !overwritten.clone().any(|change| &change.path == *path))
        };
        let mut texts = match config {
            Some(config) => config.texts.clone(),
            None if state.is_user_config => same().map(|(path, text)| (path.clone(), text.clone())).collect(),
            None => Default::default(),
        };
        texts.extend(overwritten.filter_map(|change| Some((change.path.clone(), change.before.clone()?))));
        let values: Vec<_> =
            ready.expected.iter().map(|(path, _)| (path.clone(), value_at(&state.values, path).clone())).collect();
        if !texts.is_empty() {
            // Always a new one, so each import and restore can be taken back later too.
            inner.backup = Some(backup::create(&self.backup_folder(), &texts, OffsetDateTime::now_utc())?);
        }
        if let Some((tried, _)) = &tried {
            self.note_files(tried)?;
        }
        if let Err(error) = write(&ready.planned.changes, inner.backup.as_deref()) {
            if error.code != MessageCode::SaveWriteFailedPartly {
                self.remove_note();
            }
            return Err(error);
        }
        inner.undo.push(UndoStep {
            changes: reversed(ready.planned.changes),
            values: values.clone(),
            live: tried.as_ref().map(|(tried, _)| tried.live.clone()).unwrap_or_default(),
            label: ready.label,
        });
        let applied = self
            .confirm_large(|now| {
                let mut settings = values.iter().zip(&ready.expected);
                let is_used = |((path, old), (_, expected)): (&(Vec<String>, Json), &(Vec<String>, Json))| {
                    let now = value_at(now, path);
                    now != old || same_value(expected, now)
                };
                // Umbriel ignores what it warned about.
                if ready.has_warnings { values.is_empty() || settings.any(is_used) } else { settings.all(is_used) }
            })
            .await;
        let state = self.read_back(inner).await.ok();
        let Some((tried, defaults)) = tried else { return Ok(TrialStart::Saved(SaveResult { state, applied })) };
        for (path, default) in defaults {
            if let Err(error) = self.settle(inner, &path, Some(default)).await {
                self.take_back_files(inner, &tried).await?;
                return Err(error);
            }
        }
        Ok(self.begin_files(inner, tried))
    }

    /// Whether the app may open this file: it does so only for files of the config.
    pub async fn is_config_file(&self, path: &str) -> bool {
        let inner = self.inner.lock().await;
        let tree = inner.loaded.as_ref().and_then(|loaded| loaded.state.tree.as_ref());
        tree.is_some_and(|tree| tree.files.iter().any(|file| file.exists && file.path == path))
    }

    fn user_config(&self) -> Result<PathBuf, AppMessage> {
        user_config_path(&*self.env).ok_or_else(|| {
            let params = [("file", "config.toml"), ("detail", "HOME is not set")];
            AppMessage::new(MessageCode::SaveWriteFailed, params)
        })
    }

    /// Loads the config again if it changed.
    pub(crate) async fn refresh(&self, inner: &mut Inner) -> Result<(), AppMessage> {
        let config = inner.loaded.as_ref().and_then(|loaded| loaded.config.as_ref());
        if config.is_none_or(|config| changed_file(config).is_some()) {
            // The interface still shows the old one.
            inner.is_unseen |= inner.loaded.is_some();
            self.reload(inner).await?;
        }
        Ok(())
    }
}

fn over() -> AppMessage {
    AppMessage::new(MessageCode::ImportOver, [])
}

fn plan(
    loaded: &Loaded,
    opened: &Opened,
    root: PathBuf,
    choice: &ImportChoice,
    env: Env,
) -> Result<Planned, AppMessage> {
    let Loaded { state, config } = loaded;
    match (choice, config) {
        (ImportChoice::Add { sections }, Some(config)) if state.can_save && !opened.is_backup => {
            let imported = load_new(&root, &opened.files, env)?;
            plan_merge(config, &imported, &opened.files, sections, &state.schema, env)
        }
        (ImportChoice::Add { .. }, _) => Err(AppMessage::new(MessageCode::SaveDisabled, [])),
        (ImportChoice::Replace { displays }, _) => {
            let kept = || match config {
                Some(config) => kept_values(config, &state.schema, env),
                None => used_values(&state.schema, &state.values),
            };
            let new = NewConfig {
                root,
                files: opened.files.clone(),
                keep: (!displays).then(kept),
                is_trusted: opened.is_backup,
            };
            let now = config.as_ref().filter(|_| state.is_user_config);
            plan_replace(now, new, &state.schema, env)
        }
    }
}

/// The displays and graphics card as Umbriel uses them, for files that can't be read.
fn used_values(schema: &Schema, values: &Json) -> Vec<(Vec<String>, Json)> {
    let mut found = Vec::new();
    for section in HARDWARE {
        collect_set(schema, &values[section], &mut vec![section.to_string()], &mut found);
    }
    found
}

fn collect_set(schema: &Schema, value: &Json, path: &mut Vec<String>, found: &mut Vec<(Vec<String>, Json)>) {
    if let Json::Object(fields) = value {
        for (key, value) in fields {
            path.push(key.clone());
            collect_set(schema, value, path, found);
            path.pop();
        }
        return;
    }
    let default = schema.find(path).and_then(|option| option.default.as_ref());
    if !value.is_null() && !default.is_some_and(|default| same_value(default, value)) {
        found.push((path.clone(), value.clone()));
    }
}

fn preview_files(planned: &Planned) -> Vec<PreviewFile> {
    let changed = planned.changes.iter().map(|change| {
        let kind = match (&change.before, &change.after) {
            (_, None) => PreviewKind::Removed,
            (None, _) => PreviewKind::Created,
            _ => PreviewKind::Changed,
        };
        PreviewFile { path: change.path.display().to_string(), kind }
    });
    let unused = planned.unused.iter().map(|path| PreviewFile { path: path.clone(), kind: PreviewKind::Unused });
    changed.chain(unused).collect()
}

fn new_commands(before: Option<&LoadedConfig>, after: &LoadedConfig, schema: &Schema) -> Vec<Mention> {
    let old = before.map(|before| mentions(before, schema)).unwrap_or_default();
    let field = |mention: &Mention| mention.entry.as_ref().map(|entry| entry.field.clone());
    let is_known =
        |new: &Mention| old.iter().any(|old| old.path == new.path && old.text == new.text && field(old) == field(new));
    mentions(after, schema).into_iter().filter(|new| new.kind == MentionKind::Command && !is_known(new)).collect()
}

/// Settings the schema doesn't know are never used, so nothing has to wait for them.
fn expected(
    schema: &Schema,
    planned: &Planned,
    values: &[Difference],
    lists: &[ListDifference],
) -> Vec<(Vec<String>, Json)> {
    let known = values.iter().filter_map(|value| {
        let option = schema.find(&value.path)?;
        let default = || option.default.clone().unwrap_or(Json::Null);
        Some((value.path.clone(), value.after.clone().unwrap_or_else(default)))
    });
    let lists = lists.iter().map(|list| (list.list.clone(), list_in(&planned.after.tree, &list.list)));
    known.chain(lists).collect()
}

/// The first file that isn't as it was when the import was planned.
fn changed_since(planned: &Planned) -> Option<String> {
    let text = |path: &Path| fs::read(path).ok().map(lossy);
    let changes = planned.changes.iter();
    let edited = changes.filter(|change| text(&change.path) != change.before).map(|change| &change.path);
    let is_new = |path: &PathBuf| planned.changes.iter().any(|change| change.path == *path);
    let same = planned.after.texts.iter().filter(|(path, _)| !is_new(path));
    let same = same.filter(|(path, old)| text(path).as_ref() != Some(old)).map(|(path, _)| path);
    edited.chain(same).next().map(|path| path.display().to_string())
}
