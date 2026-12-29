//! Copies of the config files, made before the app changes them.

use std::collections::BTreeMap;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::macros::format_description;
use ts_rs::TS;

use crate::message::{AppMessage, MessageCode};
use crate::save::write_private;

/// Besides the very first, which shows the config before this app touched it.
const KEEP: usize = 20;
const MANIFEST: &str = "manifest.json";

#[derive(Serialize, Deserialize)]
struct Manifest {
    created: String,
    files: Vec<ManifestFile>,
}

#[derive(Serialize, Deserialize)]
struct ManifestFile {
    original: String,
    copy: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct BackupInfo {
    pub id: String,
    /// In UTC, as `2026-12-29T18-00-00Z`.
    pub created: String,
    /// It shows the config before this app touched it, and is never removed.
    pub is_first: bool,
    /// Full paths.
    pub files: Vec<String>,
}

/// Newest first. Folders that aren't backups are left out.
pub fn list(folder: &Path) -> Vec<BackupInfo> {
    let mut found: Vec<BackupInfo> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let manifest = manifest(&entry.path())?;
            let files = manifest.files.into_iter().map(|file| file.original).collect();
            Some(BackupInfo {
                id: entry.file_name().into_string().ok()?,
                created: manifest.created,
                is_first: false,
                files,
            })
        })
        .collect();
    // Backups of the same second are numbered: "-2" comes before "-10".
    found.sort_by_key(|backup| std::cmp::Reverse((backup.created.clone(), backup.id.len(), backup.id.clone())));
    if let Some(first) = found.last_mut() {
        first.is_first = true;
    }
    found
}

/// The texts by their full path.
pub fn read(folder: &Path, id: &str) -> Result<BTreeMap<PathBuf, String>, AppMessage> {
    let texts = || -> Option<BTreeMap<PathBuf, String>> {
        list(folder).iter().find(|backup| backup.id == id)?;
        let backup = folder.join(id);
        let files = manifest(&backup)?.files.into_iter();
        files
            .map(|file| Some((PathBuf::from(file.original), fs::read_to_string(backup.join(file.copy)).ok()?)))
            .collect()
    };
    texts().ok_or_else(|| AppMessage::new(MessageCode::BackupUnreadable, [("id", id)]))
}

fn manifest(backup: &Path) -> Option<Manifest> {
    serde_json::from_str(&fs::read_to_string(backup.join(MANIFEST)).ok()?).ok()
}

/// Returns the folder of the new backup.
pub fn create(folder: &Path, texts: &BTreeMap<PathBuf, String>, now: OffsetDateTime) -> Result<PathBuf, AppMessage> {
    let failed = |error: io::Error| AppMessage::new(MessageCode::BackupFailed, [("detail", &error.to_string())]);
    let created = time_text(now);
    fs::create_dir_all(folder).map_err(failed)?;
    let backup = new_folder(folder, &created).map_err(failed)?;
    copy(&backup, texts, created).map_err(failed)?;
    // An old backup that can't be removed is no reason to stop a save.
    let _ = prune(folder);
    Ok(backup)
}

/// In UTC, as `2026-12-29T18-00-00Z`.
pub(crate) fn time_text(time: OffsetDateTime) -> String {
    let format = format_description!("[year]-[month]-[day]T[hour]-[minute]-[second]Z");
    time.format(format).expect("the format only uses parts every date has")
}

fn new_folder(folder: &Path, name: &str) -> io::Result<PathBuf> {
    let mut path = folder.join(name);
    for number in 2.. {
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                path = folder.join(format!("{name}-{number}"))
            }
            result => return result.map(|()| path),
        }
    }
    unreachable!()
}

fn copy(backup: &Path, texts: &BTreeMap<PathBuf, String>, created: String) -> io::Result<()> {
    let mut files = Vec::new();
    for (index, (original, text)) in texts.iter().enumerate() {
        // Files from different folders can have the same name.
        let copy = format!("{index}-{}", original.file_name().unwrap_or_default().display());
        // Of a file that isn't valid text, only the bytes on the disk are complete.
        let bytes = fs::read(original).ok().filter(|bytes| String::from_utf8_lossy(bytes) == text.as_str());
        write_private(&backup.join(&copy), bytes.as_deref().unwrap_or(text.as_bytes()))?;
        files.push(ManifestFile { original: original.display().to_string(), copy });
    }
    let manifest = serde_json::to_string_pretty(&Manifest { created, files })?;
    write_private(&backup.join(MANIFEST), (manifest + "\n").as_bytes())
}

fn prune(folder: &Path) -> io::Result<()> {
    let entries = fs::read_dir(folder)?.collect::<io::Result<Vec<_>>>()?;
    let mut backups: Vec<_> =
        entries.into_iter().map(|entry| entry.path()).filter(|path| path.join(MANIFEST).is_file()).collect();
    backups.sort();
    let old = backups.len().saturating_sub(KEEP);
    backups[..old].iter().skip(1).try_for_each(fs::remove_dir_all)
}
