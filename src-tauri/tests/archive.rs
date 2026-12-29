use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use tar::{Archive as Tar, EntryType, Header};
use tempfile::TempDir;
use umbriel_settings_lib::archive::{Archive, Manifest, read, write};
use umbriel_settings_lib::message::MessageCode;

fn manifest() -> Manifest {
    Manifest {
        format: 1,
        app_version: "0.1.0".into(),
        umbriel_version: "1.1.0".into(),
        created: "2026-12-29T18-00-00Z".into(),
        left_out: vec!["environment.TOKEN".into()],
    }
}

fn archive(files: &[(&str, &str)]) -> Archive {
    let files = [("config.toml", "a = 1\n")].iter().chain(files);
    Archive { manifest: manifest(), files: files.map(|(name, text)| (name.to_string(), text.to_string())).collect() }
}

/// An archive as someone else might make it.
struct Made {
    folder: TempDir,
    tar: Vec<u8>,
}

impl Made {
    fn empty() -> Self {
        Self { folder: tempfile::tempdir().unwrap(), tar: Vec::new() }
    }

    /// Complete, so only what is added can be wrong with it.
    fn new() -> Self {
        let manifest = serde_json::to_string(&manifest()).unwrap();
        Self::empty().file(b"manifest.json", manifest.as_bytes()).file(b"files/config.toml", b"a = 1\n")
    }

    fn file(self, name: &[u8], text: &[u8]) -> Self {
        self.entry(name, EntryType::Regular, text, text.len() as u64)
    }

    /// Writes the name as it is, which the builder of the crate would refuse.
    fn entry(mut self, name: &[u8], kind: EntryType, text: &[u8], size: u64) -> Self {
        let mut header = Header::new_ustar();
        header.as_old_mut().name[..name.len()].copy_from_slice(name);
        header.set_entry_type(kind);
        header.set_size(size);
        header.set_mode(0o644);
        if matches!(kind, EntryType::Symlink | EntryType::Link) {
            header.set_link_name("/etc/passwd").unwrap();
        }
        header.set_cksum();
        self.tar.extend_from_slice(header.as_bytes());
        self.tar.extend_from_slice(text);
        self.tar.resize(self.tar.len().next_multiple_of(512), 0);
        self
    }

    fn path(&self) -> PathBuf {
        self.folder.path().join("x.tar.gz")
    }

    fn code(&self) -> MessageCode {
        let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
        packed.write_all(&self.tar).unwrap();
        packed.write_all(&[0; 1024]).unwrap();
        fs::write(self.path(), packed.finish().unwrap()).unwrap();
        read(&self.path()).unwrap_err().code
    }
}

#[test]
fn what_goes_in_comes_out() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("x.tar.gz");
    let long = format!("{}/{}.toml", "folder".repeat(12), "ü".repeat(60));
    let archive = archive(&[(&long, "# Grüße\r\n"), ("empty.toml", "")]);
    write(&path, &archive).unwrap();
    let again = read(&path).unwrap();
    assert_eq!(again.files, archive.files);
    assert_eq!(again.manifest.left_out, ["environment.TOKEN"]);
    assert_eq!(again.manifest.umbriel_version, "1.1.0");
}

#[test]
fn the_archive_says_nothing_about_its_owner() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("x.tar.gz");
    write(&path, &archive(&[])).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    let mut tar = Tar::new(GzDecoder::new(fs::File::open(&path).unwrap()));
    let mut names = Vec::new();
    for entry in tar.entries().unwrap() {
        let entry = entry.unwrap();
        let header = entry.header();
        assert_eq!((header.uid().unwrap(), header.gid().unwrap(), header.mtime().unwrap()), (0, 0, 0));
        assert_eq!(header.username_bytes().unwrap_or_default(), b"");
        names.push(entry.path().unwrap().display().to_string());
    }
    assert_eq!(names, ["manifest.json", "files/config.toml"]);
}

#[test]
fn a_failed_export_leaves_the_old_file() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("x.tar.gz");
    fs::write(&path, "old").unwrap();
    let access = |mode| fs::set_permissions(folder.path(), fs::Permissions::from_mode(mode)).unwrap();
    access(0o500);
    let result = write(&path, &archive(&[]));
    access(0o700);
    assert_eq!(result.unwrap_err().code, MessageCode::ExportFailed);
    assert_eq!(fs::read_to_string(&path).unwrap(), "old");

    // Something that could never be imported again isn't written either.
    let big = "x".repeat(1024 * 1024 + 1);
    assert_eq!(write(&path, &archive(&[("big.toml", &big)])).unwrap_err().code, MessageCode::ExportFailed);
    assert_eq!(fs::read_to_string(&path).unwrap(), "old");
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
}

#[test]
fn unsafe_names_are_refused() {
    let names: [&[u8]; 12] = [
        b"files/../x",
        b"/etc/x",
        b"files//etc/x",
        b"files/a/../../x",
        b"files/a\\b",
        b"files/a/./b",
        b"files/a\nb",
        b"files/config.toml",
        b"files/noctalia.toml",
        b"files/.umbriel-settings-staged-x",
        b"files/",
        b"other/x",
    ];
    for name in names {
        let code = Made::new().file(name, b"").code();
        assert_eq!(code, MessageCode::ImportUnsafe, "{}", String::from_utf8_lossy(name));
    }
}

#[test]
fn only_plain_files_are_accepted() {
    for kind in [EntryType::Symlink, EntryType::Link, EntryType::Char, EntryType::Block, EntryType::Fifo] {
        assert_eq!(Made::new().entry(b"files/x", kind, b"", 0).code(), MessageCode::ImportUnsafe, "{kind:?}");
    }
}

/// Claims a gigabyte. The zeros it really has are never in memory all at once.
fn huge(path: &Path) {
    let mut packed = GzEncoder::new(fs::File::create(path).unwrap(), Compression::fast());
    let made = Made::new().entry(b"files/huge", EntryType::Regular, b"", 1 << 30);
    packed.write_all(&made.tar).unwrap();
    io::copy(&mut io::repeat(0).take(1 << 26), &mut packed).unwrap();
    packed.finish().unwrap();
}

#[test]
fn too_much_is_refused_early() {
    let many = (0..200).fold(Made::new(), |made, index| made.file(format!("files/{index}").as_bytes(), b""));
    assert_eq!(many.code(), MessageCode::ImportTooBig);
    let one = Made::new().file(b"files/x", &vec![b'x'; 1024 * 1024 + 1]);
    assert_eq!(one.code(), MessageCode::ImportTooBig);
    let full = vec![b'x'; 1024 * 1024];
    let all = (0..17).fold(Made::new(), |made, index| made.file(format!("files/{index}").as_bytes(), &full));
    assert_eq!(all.code(), MessageCode::ImportTooBig);
    // Long names are read before the entry is seen, so their size counts too.
    let name = Made::new().entry(b"x", EntryType::GNULongName, &vec![b'a'; 17 << 20], 17 << 20).file(b"files/x", b"");
    assert_eq!(name.code(), MessageCode::ImportTooBig);

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("huge.tar.gz");
    huge(&path);
    let start = Instant::now();
    assert_eq!(read(&path).unwrap_err().code, MessageCode::ImportTooBig);
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn other_files_are_not_exports() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("x");
    let code = |bytes: &[u8]| {
        fs::write(&path, bytes).unwrap();
        read(&path).unwrap_err().code
    };
    assert_eq!(code(b"\x89PNG\r\n\x1a\n and more"), MessageCode::ImportNotAnExport);
    assert_eq!(code(b""), MessageCode::ImportNotAnExport);
    write(&path, &archive(&[("more.toml", &"x = 1\n".repeat(5000))])).unwrap();
    let whole = fs::read(&path).unwrap();
    assert_eq!(code(&whole[..whole.len() / 2]), MessageCode::ImportNotAnExport);
    assert_eq!(read(&folder.path().join("gone")).unwrap_err().code, MessageCode::ImportNotAnExport);

    assert_eq!(Made::empty().file(b"files/config.toml", b"").code(), MessageCode::ImportNotAnExport);
    let manifest = serde_json::to_vec(&manifest()).unwrap();
    assert_eq!(Made::empty().file(b"manifest.json", &manifest).code(), MessageCode::ImportNotAnExport);
    assert_eq!(Made::empty().file(b"manifest.json", b"{}").code(), MessageCode::ImportNotAnExport);
    assert_eq!(Made::new().file(b"files/x", &[0xff, 0xfe]).code(), MessageCode::ImportNotAnExport);
}

#[test]
fn a_newer_format_is_refused() {
    let newer = br#"{"format": 2, "something": "else"}"#;
    assert_eq!(Made::empty().file(b"manifest.json", newer).code(), MessageCode::ImportNewer);

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("x.tar.gz");
    write(&path, &archive(&[])).unwrap();
    let mut value = serde_json::to_value(manifest()).unwrap();
    value["later"] = 1.into();
    let made = Made::empty().file(b"manifest.json", value.to_string().as_bytes()).file(b"files/config.toml", b"");
    let mut packed = GzEncoder::new(fs::File::create(&path).unwrap(), Compression::fast());
    packed.write_all(&made.tar).unwrap();
    packed.finish().unwrap();
    assert_eq!(read(&path).unwrap().files, BTreeMap::from([("config.toml".to_string(), String::new())]));
}
