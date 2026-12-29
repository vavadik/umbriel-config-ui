mod common;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::FakeUmbriel;
use serde_json::{Value, json};
use tempfile::TempDir;
use umbriel_settings_lib::config_tree::load_config;
use umbriel_settings_lib::message::{AppMessage, MessageCode};
use umbriel_settings_lib::save::{FileChange, check, write};
use umbriel_settings_lib::umbriel::{Diagnostic, UmbrielCli};

const MAIN: &str = "[include]\nfiles = [\"general.toml\", \"other.toml\"]\n";

fn folder(files: &[(&str, &str)]) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in files {
        fs::write(folder.path().join(name), text).unwrap();
    }
    folder
}

fn config() -> TempDir {
    folder(&[("config.toml", MAIN), ("general.toml", "a = 1\n"), ("other.toml", "")])
}

fn change(path: PathBuf, after: Option<&str>) -> FileChange {
    FileChange { before: fs::read_to_string(&path).ok(), path, after: after.map(String::from) }
}

fn warning(file: &Path, line: u32, message: &str) -> Diagnostic {
    let file = Some(file.display().to_string());
    Diagnostic { severity: "warning".into(), message: message.into(), file, line: Some(line), column: Some(1) }
}

fn staged_warning(name: &str, line: u32, message: &str) -> Value {
    json!({"severity": "warning", "message": message, "file": format!("{{dir}}/{name}"), "line": line, "column": 1})
}

async fn run(
    cli: &UmbrielCli,
    folder: &TempDir,
    before: &[Diagnostic],
    changes: &[FileChange],
) -> Result<Vec<Diagnostic>, AppMessage> {
    let config = load_config(&folder.path().join("config.toml"), &|_| None).unwrap();
    check(cli, &config, before, changes).await
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

const FILES: [&str; 3] = ["config.toml", "general.toml", "other.toml"];
const STAGED: &str = ".umbriel-settings-staged-general.toml";

#[tokio::test]
async fn staged_copies_point_at_each_other() {
    let folder = config();
    let fake = FakeUmbriel::new().reply_validate_any(json!([]));
    let changes = [change(folder.path().join("general.toml"), Some("a = 2\n"))];
    assert_eq!(run(&fake.cli(), &folder, &[], &changes).await.unwrap(), []);
    assert_eq!(fake.staged(None), MAIN.replace("general.toml", STAGED));
    assert_eq!(fake.staged(Some(STAGED)), "a = 2\n");
    assert_eq!(fs::read_to_string(folder.path().join("general.toml")).unwrap(), "a = 1\n");
}

#[tokio::test]
async fn new_files_are_staged_in_a_new_folder() {
    let folder = config();
    let fake = FakeUmbriel::new().reply_validate_any(json!([]));
    let main = format!("{MAIN}optional.files = [\"app/index.toml\"]\n");
    let changes = [
        change(folder.path().join("app/layout.toml"), Some("x = 1\n")),
        change(folder.path().join("app/index.toml"), Some("include.files = [\"layout.toml\"]\n")),
        change(folder.path().join("config.toml"), Some(&main)),
    ];
    run(&fake.cli(), &folder, &[], &changes).await.unwrap();
    assert!(fake.staged(None).contains("\"app/.umbriel-settings-staged-index.toml\""));
    let index = fake.staged(Some("app/.umbriel-settings-staged-index.toml"));
    assert_eq!(index, "include.files = [\".umbriel-settings-staged-layout.toml\"]\n");
    assert_eq!(names(folder.path()), FILES);
}

#[tokio::test]
async fn staged_copies_are_removed_after_a_failure_and_a_timeout() {
    let folder = config();
    let changes = [change(folder.path().join("general.toml"), Some("a = 2\n"))];
    let broken = FakeUmbriel::new().reply("validate_any", "not json", "", 1);
    assert_eq!(run(&broken.cli(), &folder, &[], &changes).await.unwrap_err().code, MessageCode::UmbrielBadOutput);
    assert_eq!(names(folder.path()), FILES);
    let hanging = FakeUmbriel::new().hang("validate_any");
    let cli = UmbrielCli::new(hanging.path(), Duration::from_millis(300));
    assert_eq!(run(&cli, &folder, &[], &changes).await.unwrap_err().code, MessageCode::UmbrielTimedOut);
    assert_eq!(names(folder.path()), FILES);
}

#[tokio::test]
async fn only_new_problems_count() {
    let folder = config();
    let general = folder.path().join("general.toml");
    let changes = [change(general.clone(), Some("a = 2\n"))];
    let before = [warning(&general, 1, "old")];
    let fake = FakeUmbriel::new().reply_validate_any(json!([staged_warning(STAGED, 5, "old")]));
    assert_eq!(run(&fake.cli(), &folder, &before, &changes).await.unwrap(), []);
    let twice = json!([staged_warning(STAGED, 5, "old"), staged_warning(STAGED, 6, "old")]);
    let fake = FakeUmbriel::new().reply_validate_any(twice);
    assert_eq!(run(&fake.cli(), &folder, &before, &changes).await.unwrap(), [warning(&general, 6, "old")]);
}

#[tokio::test]
async fn problems_name_the_real_file() {
    let folder = config();
    let general = folder.path().join("general.toml");
    let changes = [change(general.clone(), Some("a = 2\n"))];
    let message = format!("bad {STAGED}");
    let fake = FakeUmbriel::new().reply_validate_any(json!([staged_warning(STAGED, 2, &message)]));
    let found = run(&fake.cli(), &folder, &[], &changes).await.unwrap();
    assert_eq!(found, [warning(&general, 2, "bad general.toml")]);
}

#[test]
fn writing_through_a_link_keeps_the_link() {
    let folder = folder(&[]);
    let (target, link) = (folder.path().join("dotfiles.toml"), folder.path().join("config.toml"));
    fs::write(&target, "a = 1\n").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
    symlink("dotfiles.toml", &link).unwrap();
    write(&[change(link.clone(), Some("a = 2\n"))], None).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&target).unwrap(), "a = 2\n");
    assert_eq!(fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o640);
    assert_eq!(names(folder.path()), ["config.toml", "dotfiles.toml"]);
}

#[test]
fn a_failed_write_restores_the_files_before_it() {
    let folder = config();
    let locked = folder.path().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("b.toml"), "b = 1\n").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let changes = [
        change(folder.path().join("app/new.toml"), Some("n = 1\n")),
        change(folder.path().join("general.toml"), Some("a = 2\n")),
        change(locked.join("b.toml"), Some("b = 2\n")),
    ];
    let error = write(&changes, None).unwrap_err();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(error.code, MessageCode::SaveWriteFailed);
    assert!(error.params["file"].ends_with("b.toml"));
    assert_eq!(fs::read_to_string(folder.path().join("general.toml")).unwrap(), "a = 1\n");
    assert_eq!(names(folder.path()), ["config.toml", "general.toml", "locked", "other.toml"]);
}

#[test]
fn a_file_that_should_not_exist_is_deleted() {
    let folder = config();
    write(&[change(folder.path().join("other.toml"), None)], None).unwrap();
    assert_eq!(names(folder.path()), ["config.toml", "general.toml"]);
}
