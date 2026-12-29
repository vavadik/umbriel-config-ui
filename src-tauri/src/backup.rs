//! Copies of the config files, made before the app changes them.

use std::collections::BTreeMap;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::Serialize;
use time::OffsetDateTime;
use time::macros::format_description;

use crate::message::{AppMessage, MessageCode};
use crate::save::write_private;

/// Besides the very first, which shows the config before this app touched it.
const KEEP: usize = 20;
const MANIFEST: &str = "manifest.json";

#[derive(Serialize)]
struct Manifest {
    created: String,
    files: Vec<ManifestFile>,
}

#[derive(Serialize)]
struct ManifestFile {
    original: String,
    copy: String,
}

/// Returns the folder of the new backup.
pub fn create(
    folder: &Path,
    texts: &BTreeMap<PathBuf, String>,
    now: OffsetDateTime,
) -> Result<PathBuf, AppMessage> {
    let failed = |error: io::Error| AppMessage::new(MessageCode::BackupFailed, [("detail", &error.to_string())]);
    let created = now
        .format(format_description!("[year]-[month]-[day]T[hour]-[minute]-[second]Z"))
        .expect("the format only uses parts every date has");
    fs::create_dir_all(folder).map_err(failed)?;
    let backup = new_folder(folder, &created).map_err(failed)?;
    copy(&backup, texts, created).map_err(failed)?;
    // An old backup that can't be removed is no reason to stop a save.
    let _ = prune(folder);
    Ok(backup)
}

fn new_folder(folder: &Path, name: &str) -> io::Result<PathBuf> {
    let mut path = folder.join(name);
    for number in 2.. {
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => path = folder.join(format!("{name}-{number}")),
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
        write_private(&backup.join(&copy), text)?;
        files.push(ManifestFile { original: original.display().to_string(), copy });
    }
    let manifest = serde_json::to_string_pretty(&Manifest { created, files })?;
    write_private(&backup.join(MANIFEST), &(manifest + "\n"))
}

fn prune(folder: &Path) -> io::Result<()> {
    let entries = fs::read_dir(folder)?.collect::<io::Result<Vec<_>>>()?;
    let mut backups: Vec<_> =
        entries.into_iter().map(|entry| entry.path()).filter(|path| path.join(MANIFEST).is_file()).collect();
    backups.sort();
    let old = backups.len().saturating_sub(KEEP);
    backups[..old].iter().skip(1).try_for_each(fs::remove_dir_all)
}
