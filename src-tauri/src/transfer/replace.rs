//! Makes a set of files the config, for an import or a restore.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

use serde_json::Value as Json;

use super::{Env, Planned, Skipped, anchored, disk_text, guard_place, place};
use crate::archive::MAX_FILE;
use crate::config_tree::{FileOwner, LoadedConfig, load_config_from};
use crate::editor;
use crate::mentions::named_files;
use crate::message::{AppMessage, MessageCode};
use crate::save::{Action, Change, FileChange, Plan, needs_manual_edit};
use crate::schema::Schema;

const NOCTALIA: &str = "noctalia.toml";
/// What belongs to a computer, not to a setup.
pub(super) const HARDWARE: [&str; 2] = ["output", "drm"];

pub struct NewConfig {
    pub root: PathBuf,
    /// By their full path.
    pub files: BTreeMap<PathBuf, String>,
    /// Takes the place of the displays and graphics card in the new files.
    pub keep: Option<Vec<(Vec<String>, Json)>>,
    /// The app's own backup, which may also have files outside the config folder.
    pub is_trusted: bool,
}

/// What an import leaves as it is, unless the user wants something else.
pub fn kept_values(now: &LoadedConfig, schema: &Schema, env: Env) -> Vec<(Vec<String>, Json)> {
    let values = anchored(now, schema, env).0;
    values.into_iter().filter(|(path, _)| HARDWARE.contains(&path[0].as_str())).collect()
}

/// The config that these files are. Nothing else is read from the disk.
pub fn load_new(root: &Path, files: &BTreeMap<PathBuf, String>, env: Env) -> Result<LoadedConfig, AppMessage> {
    load_only(root, files, &|_| Err(ErrorKind::NotFound.into()), env)
}

/// `other` reads the files that aren't among these.
pub(super) fn load_only(
    root: &Path,
    files: &BTreeMap<PathBuf, String>,
    other: &dyn Fn(&Path) -> io::Result<String>,
    env: Env,
) -> Result<LoadedConfig, AppMessage> {
    load_config_from(root, env, &|path| files.get(path).map_or_else(|| other(path), |text| Ok(text.clone())))
}

/// An archive can name any file, also one without an end such as `/dev/zero`, or one that
/// waits for ever. Those count as missing.
pub(super) fn read_foreign(path: &Path) -> io::Result<String> {
    if !fs::metadata(path)?.is_file() {
        return Err(ErrorKind::NotFound.into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(ErrorKind::NotFound.into());
    }
    String::from_utf8(bytes).map_err(|error| io::Error::new(ErrorKind::InvalidData, error))
}

pub fn plan_replace(
    now: Option<&LoadedConfig>,
    new: NewConfig,
    schema: &Schema,
    env: Env,
) -> Result<Planned, AppMessage> {
    let NewConfig { root, mut files, keep, is_trusted } = new;
    let folder = root.parent().unwrap_or(Path::new("")).to_path_buf();
    let noctalia = folder.join(NOCTALIA);
    files.remove(&noctalia);
    // Files in the config folder that aren't part of the import must not take part in it.
    let other = |path: &Path| match path == noctalia || !path.starts_with(&folder) {
        true => read_foreign(path),
        false => Err(ErrorKind::NotFound.into()),
    };
    let load = |files: &BTreeMap<PathBuf, String>| load_only(&root, files, &other, env);
    let mut skipped = Vec::new();

    if let Some(keep) = keep {
        let config = load(&files)?;
        for (path, text) in files.iter_mut().filter(|(path, _)| config.texts.contains_key(*path)) {
            for section in HARDWARE.map(String::from) {
                let name = path.display().to_string();
                let rest = editor::discard(text, std::slice::from_ref(&section));
                *text = rest.map_err(|_| needs_manual_edit(std::slice::from_ref(&section), &name))?;
            }
        }
        let config = load(&files)?;
        let mut plan = Plan::fresh(&config);
        for (path, value) in keep {
            let file = plan.file_for(&path);
            let value = place(&value, &path, schema, &mut |target| super::path_from(&file, target, &folder));
            // Umbriel only warns about a value it can't use, so that is no reason to stop here.
            let mut next = plan.clone();
            match next.values(schema, &[Change { path: path.clone(), action: Action::Set(value) }]) {
                Ok(()) => plan = next,
                Err(reason) => skipped.push(Skipped { path, reason }),
            }
        }
        files.extend(plan.finish().into_iter().filter_map(|change| Some((change.path, change.after?))));
    }

    let mut config = load(&files)?;
    let had_noctalia = match now {
        Some(now) => now.includes.iter().any(|include| include.to == noctalia),
        // It can't be read now, but the text of the main file tells enough.
        None => fs::read(&root).is_ok_and(|text| String::from_utf8_lossy(&text).contains(NOCTALIA)),
    };
    if had_noctalia && noctalia.exists() && !config.includes.iter().any(|include| include.to == noctalia) {
        edit(&mut files, &root, |text| editor::add_include(text, true, NOCTALIA, None))?;
        config = load(&files)?;
    }
    let tables = config.tree.origins.iter().chain(&config.tree.empty_tables).map(|origin| &origin.path);
    let has_drm = tables.chain(config.tree.entries.iter().map(|entry| &entry.list)).any(|path| path[0] == "drm");
    let exists = |path: &Path| config.tree.files.iter().any(|file| Path::new(&file.path) == path && file.exists);
    for include in config.includes.iter().filter(|include| !exists(&include.to)) {
        // Noctalia may write its file later.
        if files.contains_key(&include.from) && (has_drm || include.to != noctalia) {
            edit(&mut files, &include.from, |text| editor::remove_include(text, &include.raw))?;
        }
    }
    let after = load(&files)?;

    let named: BTreeSet<PathBuf> =
        named_files(&after, schema, env).into_iter().filter(|path| !after.texts.contains_key(path)).collect();
    let mut order: Vec<&Path> = named.iter().map(PathBuf::as_path).collect();
    order.extend(after.tree.files.iter().filter(|file| file.exists).map(|file| Path::new(file.path.as_str())));
    let is_loaded = |path: &Path| now.is_some_and(|now| now.texts.contains_key(path)) || path == root;
    let mut changes: Vec<FileChange> = Vec::new();
    for path in order {
        let Some(text) = files.get(path) else { continue };
        let before = disk_text(path)?;
        if before.as_ref() == Some(text) || changes.iter().any(|change| change.path == path) {
            continue;
        }
        guard_place(path, &folder, is_trusted || is_loaded(path))?;
        changes.push(FileChange { path: path.to_path_buf(), before, after: Some(text.clone()) });
    }
    for path in own_files(&after.app_folder()).into_iter().filter(|path| !after.texts.contains_key(path)) {
        guard_place(&path, &folder, true)?;
        changes.push(FileChange { before: disk_text(&path)?, path, after: None });
    }

    let is_unused = |path: &&PathBuf| !after.texts.contains_key(*path) && !named.contains(*path);
    skipped.extend(files.keys().filter(is_unused).map(|path| {
        let file = path.strip_prefix(&folder).unwrap_or(path).display().to_string();
        Skipped { path: Vec::new(), reason: AppMessage::new(MessageCode::ImportFileUnused, [("file", &file)]) }
    }));
    let old = now.into_iter().flat_map(|now| &now.tree.files);
    let old = old.filter(|file| file.exists && file.owner == FileOwner::User);
    let unused = old.map(|file| file.path.clone()).filter(|path| !after.texts.contains_key(Path::new(path)));
    let unused = unused.collect();
    Ok(Planned { changes, after, unused, skipped })
}

pub(super) fn edit(
    files: &mut BTreeMap<PathBuf, String>,
    path: &Path,
    change: impl FnOnce(&str) -> Result<String, editor::EditError>,
) -> Result<(), AppMessage> {
    let text = files.get_mut(path).expect("the caller checked");
    *text = change(text).map_err(|_| needs_manual_edit(&["include".into()], &path.display().to_string()))?;
    Ok(())
}

/// Also those that nothing includes.
fn own_files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let is_own = |path: &PathBuf| {
        let is_hidden = path.file_name().is_some_and(|name| name.as_encoded_bytes().starts_with(b"."));
        !is_hidden && path.extension().is_some_and(|end| end == "toml") && path.is_file()
    };
    let mut files: Vec<_> = entries.flatten().map(|entry| entry.path()).filter(is_own).collect();
    files.sort();
    files
}
