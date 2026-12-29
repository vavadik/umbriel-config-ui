use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use time::{Duration, OffsetDateTime};
use umbriel_settings_lib::backup::create;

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
