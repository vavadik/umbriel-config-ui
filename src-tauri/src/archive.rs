//! The file an exported config is saved in. Knows nothing about Umbriel.
//!
//! Archives come from other people, so reading one never writes to the disk, and stops at limits.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::rc::Rc;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use tar::{Builder, EntryType, Header};
use ts_rs::TS;

use crate::message::{AppMessage, MessageCode};
use crate::save::new_path;

pub const FORMAT: u32 = 1;
pub const MAX_FILE: u64 = 1024 * 1024;
const MAX_FILES: usize = 200;
/// Of the unpacked stream, with everything that belongs to the format.
const MAX_TOTAL: u64 = 16 * 1024 * 1024;

const MANIFEST: &str = "manifest.json";
const FILES: &str = "files/";
const MAIN: &str = "config.toml";
/// Noctalia writes this one.
const FOREIGN: &str = "noctalia.toml";
/// The app's own temporary files start like this.
const TEMPORARY: &str = ".umbriel-settings-";

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Manifest {
    pub format: u32,
    pub app_version: String,
    pub umbriel_version: String,
    pub created: String,
    /// What the user left out, without the values.
    pub left_out: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Archive {
    pub manifest: Manifest,
    /// Texts by their name relative to the config folder.
    pub files: BTreeMap<String, String>,
}

/// Replaces the file in one step. Only the user can read it.
pub fn write(path: &Path, archive: &Archive) -> Result<(), AppMessage> {
    let new = new_path(path);
    let result = pack(archive).and_then(|bytes| {
        let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&new, path)
    });
    result.map_err(|error| {
        let _ = fs::remove_file(&new);
        let params = [("file", &*path.display().to_string()), ("detail", &*error.to_string())];
        AppMessage::new(MessageCode::ExportFailed, params)
    })
}

fn pack(archive: &Archive) -> io::Result<Vec<u8>> {
    let mut tar = Builder::new(Vec::new());
    let mut add = |name: &str, text: &str| {
        // What can't be imported again is no use.
        if text.len() as u64 > MAX_FILE {
            return Err(io::Error::other(format!("{name} > 1 MiB")));
        }
        let mut header = Header::new_gnu();
        header.set_entry_type(EntryType::Regular);
        header.set_mode(0o644);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(0);
        header.set_size(text.len() as u64);
        tar.append_data(&mut header, name, text.as_bytes())
    };
    add(MANIFEST, &serde_json::to_string_pretty(&archive.manifest)?)?;
    for (name, text) in &archive.files {
        add(&format!("{FILES}{name}"), text)?;
    }
    let bytes = tar.into_inner()?;
    if archive.files.len() > MAX_FILES || bytes.len() as u64 > MAX_TOTAL {
        return Err(io::Error::other("> 200 files, > 16 MiB"));
    }
    let mut packed = GzEncoder::new(Vec::new(), Compression::default());
    packed.write_all(&bytes)?;
    packed.finish()
}

pub fn read(path: &Path) -> Result<Archive, AppMessage> {
    let name = path.display().to_string();
    let not_an_export = || AppMessage::new(MessageCode::ImportNotAnExport, [("file", &name)]);
    let too_big = || AppMessage::new(MessageCode::ImportTooBig, [("file", &name)]);
    let is_file = fs::metadata(path).is_ok_and(|data| data.is_file());
    let file = fs::File::open(path).ok().filter(|_| is_file).ok_or_else(not_an_export)?;
    let left = Rc::new(Cell::new(MAX_TOTAL));
    let mut tar = tar::Archive::new(Limited { inner: GzDecoder::new(file), left: left.clone() });
    // Reading fails at the limit too, and then the size is the reason.
    let failed = || if left.get() == 0 { too_big() } else { not_an_export() };

    let mut manifest = None;
    let mut files = BTreeMap::new();
    for entry in tar.entries().map_err(|_| failed())? {
        let mut entry = entry.map_err(|_| failed())?;
        let raw = entry.path_bytes().into_owned();
        let shown = String::from_utf8_lossy(&raw).into_owned();
        let refused = || AppMessage::new(MessageCode::ImportUnsafe, [("name", &shown)]);
        if entry.header().entry_type() != EntryType::Regular {
            return Err(refused());
        }
        if entry.size() > MAX_FILE {
            return Err(too_big());
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|_| failed())?;
        if raw == MANIFEST.as_bytes() && manifest.is_none() {
            manifest = Some(read_manifest(&bytes, &name)?);
            continue;
        }
        let inner = shown.strip_prefix(FILES).filter(|inner| is_safe(inner) && shown.as_bytes() == raw);
        let inner = inner.ok_or_else(refused)?.to_string();
        let text = String::from_utf8(bytes).map_err(|_| not_an_export())?;
        if files.insert(inner, text).is_some() {
            return Err(refused());
        }
        if files.len() > MAX_FILES {
            return Err(too_big());
        }
    }
    // A cut-off archive can end between two entries, so the packed stream has to end properly too.
    io::copy(&mut tar.into_inner(), &mut io::sink()).map_err(|_| failed())?;
    match manifest {
        Some(manifest) if files.contains_key(MAIN) => Ok(Archive { manifest, files }),
        _ => Err(not_an_export()),
    }
}

fn read_manifest(bytes: &[u8], file: &str) -> Result<Manifest, AppMessage> {
    #[derive(Deserialize)]
    struct Version {
        format: u32,
    }
    let not_an_export = |_| AppMessage::new(MessageCode::ImportNotAnExport, [("file", file)]);
    let version: Version = serde_json::from_slice(bytes).map_err(not_an_export)?;
    if version.format > FORMAT {
        return Err(AppMessage::new(MessageCode::ImportNewer, [("file", file)]));
    }
    serde_json::from_slice(bytes).map_err(not_an_export)
}

/// Whether this is the plain name of a file below the config folder.
fn is_safe(name: &str) -> bool {
    let is_plain = |part: &str| !matches!(part, "" | "." | "..") && !part.starts_with(TEMPORARY);
    name != FOREIGN
        && !name.contains(|letter: char| letter == '\\' || letter.is_control())
        && name.split('/').all(is_plain)
}

/// Fails after a number of bytes. Counts what is really unpacked, whatever the archive claims.
struct Limited<R> {
    inner: R,
    left: Rc<Cell<u64>>,
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.left.get();
        if left == 0 {
            return Err(io::Error::other("too big"));
        }
        let size = buffer.len().min(left.min(usize::MAX as u64) as usize);
        let count = self.inner.read(&mut buffer[..size])?;
        self.left.set(left - count as u64);
        Ok(count)
    }
}
