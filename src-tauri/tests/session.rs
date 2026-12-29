mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{FakeUmbriel, SCHEMA};
use serde_json::{Value, json};
use tempfile::TempDir;
use umbriel_settings_lib::message::{AppMessage, MessageCode};
use umbriel_settings_lib::save::{Action, Change};
use umbriel_settings_lib::session::{SaveResult, Session};

const VALIDATE: &str = "config validate --json";
const MAIN: &str = "# mine\n[include]\nfiles = [\"general.toml\"]\noptional.files = [\"noctalia.toml\"]\n";
const GENERAL: &str = "[appearance]\n# Not too round\ncorner_radius = 10 # ten\n";

/// A config folder, a stand-in Umbriel that follows it, and a session.
struct Setup {
    home: TempDir,
    fake: FakeUmbriel,
    session: Arc<Session>,
}

impl Setup {
    fn new() -> Self {
        Self::with(|fake| fake)
    }

    fn with(change: impl FnOnce(FakeUmbriel) -> FakeUmbriel) -> Self {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join(".config/umbriel");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("config.toml"), MAIN).unwrap();
        fs::write(folder.join("general.toml"), GENERAL).unwrap();
        let settings = [("appearance", "corner_radius", 12), ("layout", "gap", 8)];
        let fake = FakeUmbriel::new()
            .reply("config schema --json", SCHEMA, "", 0)
            .reply(VALIDATE, &validation(&folder.join("config.toml"), json!([])), "", 0)
            .reply_validate_any(json!([]))
            .follow(&folder, &settings);
        let fake = change(fake);
        let env_home = home.path().display().to_string();
        let env = Arc::new(move |name: &str| (name == "HOME").then(|| env_home.clone()));
        let session = Session::new(fake.cli(), env, home.path().join("state"));
        Self { session: Arc::new(session.confirm_within(Duration::from_millis(400))), home, fake }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.home.path().join(".config/umbriel").join(name)
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    fn diagnostics(&self, diagnostics: Value) {
        self.fake.set_reply(VALIDATE, &validation(&self.path("config.toml"), diagnostics), "", 1);
    }

    fn backups(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(self.home.path().join("state/backups")) else { return Vec::new() };
        entries.map(|entry| entry.unwrap().path()).collect()
    }

    async fn save(&self, changes: Vec<Change>) -> Result<SaveResult, AppMessage> {
        self.session.save(changes).await
    }

    fn assert_untouched(&self) {
        assert_eq!((self.read("config.toml"), self.read("general.toml")), (MAIN.into(), GENERAL.into()));
        assert!(!self.path("umbriel-settings").exists());
    }
}

fn validation(path: &std::path::Path, diagnostics: Value) -> String {
    json!({"path": path, "valid": diagnostics == json!([]), "diagnostics": diagnostics}).to_string()
}

fn change(path: &[&str], action: Action) -> Change {
    Change { path: path.iter().map(|key| key.to_string()).collect(), action }
}

fn radius(value: i64) -> Vec<Change> {
    vec![change(&["appearance", "corner_radius"], Action::Set(json!(value)))]
}

fn gap(value: i64) -> Vec<Change> {
    vec![change(&["layout", "gap"], Action::Set(json!(value)))]
}

fn problem(severity: &str) -> Value {
    json!([{"severity": severity, "message": "m", "file": null, "line": 1, "column": 1}])
}

#[tokio::test]
async fn a_save_writes_the_file_and_returns_the_new_state() {
    let setup = Setup::new();
    let state = setup.session.load().await.unwrap();
    assert!(state.can_save);
    assert_eq!(state.undo, None);
    let result = setup.save(radius(20)).await.unwrap();
    assert!(result.applied);
    assert_eq!(result.state.values["appearance"]["corner_radius"], 20);
    assert_eq!(result.state.undo, Some(vec![vec!["appearance".into(), "corner_radius".into()]]));
    assert_eq!(setup.read("general.toml"), GENERAL.replace("= 10", "= 20"));
}

#[tokio::test]
async fn an_edit_made_elsewhere_is_never_overwritten() {
    let setup = Setup::new();
    setup.session.load().await.unwrap();
    let edited = GENERAL.replace("10", "11");
    fs::write(setup.path("general.toml"), &edited).unwrap();
    let error = setup.save(gap(1)).await.unwrap_err();
    assert_eq!(error.code, MessageCode::SaveFileChanged);
    assert!(error.params["file"].ends_with("general.toml"));
    assert_eq!(setup.read("general.toml"), edited);
    assert!(setup.save(radius(20)).await.unwrap().applied);
}

#[tokio::test]
async fn a_rejected_value_changes_nothing() {
    let setup = Setup::new();
    setup.fake.set_validate_any(json!([{"severity": "warning", "message": "layout.gap = 999 out of range",
        "file": "{dir}/umbriel-settings/.umbriel-settings-staged-layout.toml", "line": 2, "column": 7}]));
    let error = setup.save(gap(999)).await.unwrap_err();
    assert_eq!(error.code, MessageCode::SaveRejected);
    assert_eq!(error.params["detail"], "layout.gap = 999 out of range");
    assert!(error.params["file"].ends_with("umbriel-settings/layout.toml"));
    setup.assert_untouched();
    assert_eq!(setup.session.load().await.unwrap().undo, None);
    assert!(setup.backups().is_empty());
}

#[tokio::test]
async fn saving_is_off_while_the_config_has_errors() {
    let setup = Setup::new();
    setup.diagnostics(problem("error"));
    assert!(!setup.session.load().await.unwrap().can_save);
    assert_eq!(setup.save(gap(1)).await.unwrap_err().code, MessageCode::SaveDisabled);

    let setup = Setup::new();
    fs::write(setup.path("general.toml"), "[broken").unwrap();
    assert!(!setup.session.load().await.unwrap().can_save);
    assert_eq!(setup.save(gap(1)).await.unwrap_err().code, MessageCode::SaveDisabled);

    let packaged = tempfile::NamedTempFile::new().unwrap();
    let setup = Setup::with(|fake| fake.reply(VALIDATE, &validation(packaged.path(), json!([])), "", 0));
    assert!(!setup.session.load().await.unwrap().can_save);
    assert_eq!(setup.save(gap(1)).await.unwrap_err().code, MessageCode::SaveDisabled);
}

#[tokio::test]
async fn old_warnings_do_not_block_saving() {
    let setup = Setup::new();
    setup.diagnostics(problem("warning"));
    setup.fake.set_validate_any(problem("warning"));
    assert!(setup.session.load().await.unwrap().can_save);
    assert!(setup.save(gap(1)).await.unwrap().applied);
}

#[tokio::test]
async fn the_first_save_makes_one_backup() {
    let setup = Setup::new();
    setup.save(radius(20)).await.unwrap();
    setup.save(radius(21)).await.unwrap();
    let backups = setup.backups();
    assert_eq!(backups.len(), 1);
    let copies = fs::read_dir(&backups[0]).unwrap().map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap());
    let copies: Vec<_> = copies.collect();
    assert!(copies.contains(&GENERAL.to_string()) && copies.contains(&MAIN.to_string()));
}

#[tokio::test]
async fn a_failed_backup_stops_the_save() {
    let setup = Setup::new();
    fs::write(setup.home.path().join("state"), "").unwrap();
    assert_eq!(setup.save(gap(1)).await.unwrap_err().code, MessageCode::BackupFailed);
    setup.assert_untouched();
}

#[tokio::test]
async fn undo_restores_the_exact_text() {
    let setup = Setup::new();
    for changes in [radius(20), gap(5), vec![change(&["appearance", "corner_radius"], Action::Reset)]] {
        assert!(setup.save(changes).await.unwrap().applied);
    }
    assert!(!setup.read("general.toml").contains("corner_radius"));
    for expected in [20, 20, 10] {
        let result = setup.session.undo().await.unwrap();
        assert!(result.applied);
        assert_eq!(result.state.values["appearance"]["corner_radius"], expected);
    }
    setup.assert_untouched();
    assert_eq!(setup.session.undo().await.unwrap_err().code, MessageCode::NothingToUndo);
}

#[tokio::test]
async fn undo_does_not_overwrite_a_later_edit() {
    let setup = Setup::new();
    setup.save(radius(20)).await.unwrap();
    let edited = GENERAL.replace("10", "33");
    fs::write(setup.path("general.toml"), &edited).unwrap();
    assert_eq!(setup.session.undo().await.unwrap_err().code, MessageCode::UndoFileChanged);
    assert_eq!(setup.read("general.toml"), edited);
}

#[tokio::test]
async fn ten_saves_at_once_all_arrive() {
    let setup = Setup::new();
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let options = schema["options"].as_array().unwrap().iter();
    let paths: Vec<String> = options
        .filter(|option| option["type"] == "bool" && !option["path"].as_str().unwrap().contains(['<', '[']))
        .map(|option| option["path"].as_str().unwrap().to_string())
        .take(10)
        .collect();
    let saves = paths.iter().map(|path| {
        let (session, path) = (setup.session.clone(), path.split('.').collect::<Vec<_>>());
        let changes = vec![change(&path, Action::Set(json!(true)))];
        tokio::spawn(async move { session.save(changes).await.unwrap() })
    });
    for save in saves.collect::<Vec<_>>() {
        save.await.unwrap();
    }
    let state = setup.session.load().await.unwrap();
    let set: Vec<_> = state.tree.unwrap().origins.iter().map(|origin| origin.path.join(".")).collect();
    assert!(paths.iter().all(|path| set.contains(path)), "{set:?}");
}

#[tokio::test]
async fn a_value_umbriel_ignores_is_reported() {
    let setup = Setup::with(|fake| fake.follow("/nowhere".as_ref(), &[("layout", "gap", 8)]));
    let result = setup.save(gap(1)).await.unwrap();
    assert!(!result.applied);
    assert_eq!(result.state.undo.unwrap().len(), 1);
}

#[tokio::test]
async fn resetting_to_an_equal_default_counts_as_applied() {
    let setup = Setup::new();
    fs::write(setup.path("general.toml"), "[layout]\ngap = 8\n").unwrap();
    setup.session.load().await.unwrap();
    let start = Instant::now();
    assert!(setup.save(vec![change(&["layout", "gap"], Action::Reset)]).await.unwrap().applied);
    assert!(start.elapsed() < Duration::from_millis(400));
}

#[tokio::test]
async fn a_change_without_effect_is_no_step_to_undo() {
    let setup = Setup::new();
    let result = setup.save(radius(10)).await.unwrap();
    assert!(result.applied);
    assert_eq!(result.state.undo, None);
}

#[tokio::test]
async fn risky_display_settings_are_refused_for_now() {
    let setup = Setup::new();
    let changes = vec![change(&["output", "Dell U27.5 X", "scale"], Action::Set(json!(1)))];
    assert_eq!(setup.save(changes).await.unwrap_err().code, MessageCode::SaveNeedsTrial);
    setup.assert_untouched();
}

#[tokio::test]
async fn a_temporary_value_can_be_cleared() {
    let path: Vec<String> = ["output", "Dell U27.5 X", "vrr"].map(String::from).into();
    let args = "config unset output.\"Dell U27.5 X\".vrr";
    let missing = "error: no runtime override at output.Dell U27.5 X.vrr\n";
    for (reply, exit) in [("", 0), (missing, 1)] {
        let setup = Setup::with(|fake| fake.reply(args, "", reply, exit));
        setup.session.clear_override(&path).await.unwrap();
    }
    let setup = Setup::with(|fake| fake.reply(args, "", "error: something else\n", 1));
    assert_eq!(setup.session.clear_override(&path).await.unwrap_err().code, MessageCode::UmbrielFailed);
}

#[tokio::test]
async fn a_starting_config_never_replaces_a_file() {
    let setup = Setup::new();
    assert_eq!(setup.session.create_config().await.unwrap_err().code, MessageCode::ConfigExists);
    setup.assert_untouched();

    let packaged = tempfile::NamedTempFile::new().unwrap();
    fs::write(packaged.path(), "# packaged\n").unwrap();
    let setup = Setup::with(|fake| fake.reply(VALIDATE, &validation(packaged.path(), json!([])), "", 0));
    // Something is there although Umbriel doesn't use it yet.
    assert_eq!(setup.session.create_config().await.unwrap_err().code, MessageCode::ConfigExists);
    setup.assert_untouched();
    fs::remove_dir_all(setup.path("")).unwrap();
    setup.session.create_config().await.unwrap();
    assert_eq!(setup.read("config.toml"), "# packaged\n");
}
