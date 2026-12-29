use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use time::{Duration, OffsetDateTime};
use umbriel_settings_lib::backup::{create, list, read};
use umbriel_settings_lib::message::MessageCode;

fn texts() -> BTreeMap<PathBuf, String> {
    [("/c/config.toml", "a"), ("/c/sub/config.toml", "b")].map(|(path, text)| (path.into(), text.into())).into()
}

fn folders(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> = fs::read_dir(root).unwrap().map(|entry| entry.unwrap().path()).collect();
    found.sort();
    found
}

#[test]
fn a_backup_holds_every_file_and_where_it_came_from() {
    let root = tempfile::tempdir().unwrap();
    let backup = create(&root.path().join("new/backups"), &texts(), OffsetDateTime::UNIX_EPOCH).unwrap();
    assert!(backup.ends_with("1970-01-01T00-00-00Z"));
    let manifest: Value = serde_json::from_str(&fs::read_to_string(backup.join("manifest.json")).unwrap()).unwrap();
    let files = manifest["files"].as_array().unwrap();
    let restored = files.iter().map(|file| {
        let text = fs::read_to_string(backup.join(file["copy"].as_str().unwrap())).unwrap();
        (PathBuf::from(file["original"].as_str().unwrap()), text)
    });
    assert_eq!(restored.collect::<BTreeMap<_, _>>(), texts());
}

#[test]
fn twenty_backups_and_the_first_are_kept() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("0-not-ours")).unwrap();
    let time = |hour: i64| OffsetDateTime::UNIX_EPOCH + Duration::hours(hour);
    let made: Vec<_> = (0..25).map(|hour| create(root.path(), &texts(), time(hour)).unwrap()).collect();
    let left = folders(root.path());
    assert!(left[0].ends_with("0-not-ours"));
    assert_eq!(left[1..], [&made[..1], &made[5..]].concat());
}

#[test]
fn two_backups_in_one_second_do_not_collide() {
    let root = tempfile::tempdir().unwrap();
    let first = create(root.path(), &texts(), OffsetDateTime::UNIX_EPOCH).unwrap();
    assert_ne!(first, create(root.path(), &texts(), OffsetDateTime::UNIX_EPOCH).unwrap());
    assert_eq!(folders(root.path()).len(), 2);
}

#[test]
fn backups_are_listed_newest_first() {
    let root = tempfile::tempdir().unwrap();
    assert!(list(&root.path().join("none")).is_empty());
    fs::create_dir(root.path().join("0-not-ours")).unwrap();
    fs::create_dir(root.path().join("broken")).unwrap();
    fs::write(root.path().join("broken/manifest.json"), "{").unwrap();
    let time = |hour: i64| OffsetDateTime::UNIX_EPOCH + Duration::hours(hour);
    // Eleven in one second, so a name can end in "-10" as well as in "-2".
    let made: Vec<_> = (0..11).map(|_| create(root.path(), &texts(), time(0)).unwrap()).collect();
    let last = create(root.path(), &texts(), time(1)).unwrap();
    let expected = [last]
        .iter()
        .chain(made.iter().rev())
        .map(|path| path.file_name().unwrap().display().to_string())
        .collect::<Vec<_>>();
    let found = list(root.path());
    assert_eq!(found.iter().map(|backup| backup.id.clone()).collect::<Vec<_>>(), expected);
    assert_eq!(found[0].created, "1970-01-01T01-00-00Z");
    assert_eq!(found[0].files, ["/c/config.toml", "/c/sub/config.toml"]);
    assert_eq!(found.iter().filter(|backup| backup.is_first).count(), 1);
    assert!(found.last().unwrap().is_first);
}

#[test]
fn a_backup_can_be_read() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("backups");
    // As the app wrote it before it could read one.
    let old = folder.join("2026-12-29T16-00-00Z");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("0-config.toml"), "a").unwrap();
    let manifest =
        r#"{"created": "2026-12-29T16-00-00Z", "files": [{"original": "/c/config.toml", "copy": "0-config.toml"}]}"#;
    fs::write(old.join("manifest.json"), manifest).unwrap();
    let texts = read(&folder, "2026-12-29T16-00-00Z").unwrap();
    assert_eq!(texts, BTreeMap::from([(PathBuf::from("/c/config.toml"), "a".to_string())]));

    fs::create_dir_all(root.path().join("x")).unwrap();
    fs::copy(old.join("manifest.json"), root.path().join("x/manifest.json")).unwrap();
    for id in ["../x", "gone", ""] {
        assert_eq!(read(&folder, id).unwrap_err().code, MessageCode::BackupUnreadable, "{id}");
    }
    fs::remove_file(old.join("0-config.toml")).unwrap();
    assert_eq!(read(&folder, "2026-12-29T16-00-00Z").unwrap_err().code, MessageCode::BackupUnreadable);
}
