//! Runs against the installed Umbriel, in a private copy without a screen.
//! Start with `pnpm test:umbriel`.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;
use umbriel_settings_lib::display::{TrialEnd, TrialStart};
use umbriel_settings_lib::message::MessageCode;
use umbriel_settings_lib::save::{Action, Change, is_risky};
use umbriel_settings_lib::session::Session;
use umbriel_settings_lib::umbriel::UmbrielCli;

const MAIN: &str = "[include]\nfiles = [\"general.toml\"]\n";
const GENERAL: &str = "[layout]\n# Between windows\ngap = 7\n\n[output.\"HEADLESS-1\"]\nvrr = \"disabled\"\n";

struct Umbriel {
    process: Child,
    home: TempDir,
    cli: UmbrielCli,
    session: Arc<Session>,
}

impl Drop for Umbriel {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Umbriel {
    async fn start(general: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join(".config/umbriel");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("config.toml"), MAIN).unwrap();
        fs::write(folder.join("general.toml"), general).unwrap();
        let runtime = home.path().join("run");
        fs::create_dir(&runtime).unwrap();
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();

        let socket = runtime.join("umbriel-wayland-0.sock");
        let env: Vec<(String, String)> = [
            ("PATH", "/usr/bin"),
            ("HOME", home.path().to_str().unwrap()),
            ("XDG_RUNTIME_DIR", runtime.to_str().unwrap()),
            // Without this, Umbriel replaces the environment of the user's session.
            ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent"),
            ("WLR_BACKENDS", "headless"),
            ("WLR_LIBINPUT_NO_DEVICES", "1"),
            ("UMBRIEL_SOCKET", socket.to_str().unwrap()),
        ]
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .into();
        let mut command = Command::new("umbriel");
        command.env_clear().envs(env.iter().filter(|(name, _)| name != "UMBRIEL_SOCKET").cloned());
        let process = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();

        let cli = UmbrielCli::new("umbriel", Duration::from_secs(5)).with_env(env.clone());
        let lookup = Arc::new(move |name: &str| env.iter().find(|(other, _)| other == name).map(|(_, value)| value.clone()));
        let session = Session::new(cli.clone(), lookup, home.path().join("state")).trials_of(Duration::from_secs(1));
        let umbriel = Self { process, cli, session: Arc::new(session), home };
        for _ in 0..100 {
            if umbriel.cli.dump().await.is_ok() {
                return umbriel;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("Umbriel did not start");
    }

    fn path(&self, name: &str) -> PathBuf {
        self.home.path().join(".config/umbriel").join(name)
    }

    async fn used(&self, path: &str) -> Value {
        self.cli.dump().await.unwrap().effective.pointer(path).cloned().unwrap_or_default()
    }

    async fn rotation(&self) -> String {
        // Umbriel applies a change a moment after it accepts it.
        tokio::time::sleep(Duration::from_millis(500)).await;
        self.cli.outputs().await.unwrap()[0].transform.clone()
    }

    async fn try_rotation(&self, action: Action) -> u32 {
        let change = change("output/HEADLESS-1/transform", action);
        match self.session.start_trial(change).await.unwrap() {
            TrialStart::Trial(trial) => trial.id,
            TrialStart::Saved(_) => panic!("saved without a trial"),
        }
    }
}

fn change(path: &str, action: Action) -> Change {
    Change { path: path.split('/').map(String::from).collect(), action }
}

fn set(path: &str, value: Value) -> Vec<Change> {
    vec![change(path, Action::Set(value))]
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_saved_value_is_used_by_umbriel() {
    let umbriel = Umbriel::start(GENERAL).await;
    assert!(umbriel.session.save(set("layout/gap", json!(21))).await.unwrap().applied);
    assert_eq!(umbriel.used("/layout/gap").await, 21);
    assert_eq!(fs::read_to_string(umbriel.path("general.toml")).unwrap(), GENERAL.replace("= 7", "= 21"));
    // Three files: the setting, the index and the include in config.toml.
    assert!(umbriel.session.save(set("appearance/border_width", json!(6))).await.unwrap().applied);
    assert_eq!(umbriel.used("/appearance/border_width").await, 6);
    assert!(umbriel.path("umbriel-settings/appearance.toml").exists());
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_bad_value_is_refused_by_umbriel() {
    let umbriel = Umbriel::start(GENERAL).await;
    let error = umbriel.session.save(set("layout/gap", json!(99999))).await.unwrap_err();
    assert_eq!(error.code, MessageCode::SaveRejected);
    assert!(error.params["detail"].contains("out of range"), "{error:?}");
    assert!(error.params["file"].ends_with("/general.toml"), "{error:?}");
    assert_eq!(fs::read_to_string(umbriel.path("general.toml")).unwrap(), GENERAL);
    assert_eq!(umbriel.used("/layout/gap").await, 7);
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn undo_is_used_by_umbriel() {
    let umbriel = Umbriel::start(GENERAL).await;
    let before = umbriel.used("/appearance/border_width").await;
    umbriel.session.save(set("appearance/border_width", json!(6))).await.unwrap();
    umbriel.session.save(set("layout/gap", json!(21))).await.unwrap();
    assert!(umbriel.session.undo().await.unwrap().applied);
    assert_eq!(umbriel.used("/layout/gap").await, 7);
    assert!(umbriel.session.undo().await.unwrap().applied);
    assert_eq!(umbriel.used("/appearance/border_width").await, before);
    assert_eq!(fs::read_to_string(umbriel.path("config.toml")).unwrap(), MAIN);
    assert!(!umbriel.path("umbriel-settings").exists());
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn rotation_really_goes_back() {
    let umbriel = Umbriel::start(GENERAL).await;
    let mut events = umbriel.session.trial_events();
    umbriel.try_rotation(Action::Set(json!("90"))).await;
    assert_eq!(umbriel.rotation().await, "90");
    assert!(matches!(events.recv().await.unwrap().end, TrialEnd::TimedOut));
    assert_eq!(umbriel.rotation().await, "normal");
    assert_eq!(umbriel.cli.dump().await.unwrap().runtime_overrides, json!({}));
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_kept_rotation_can_be_undone() {
    let umbriel = Umbriel::start(GENERAL).await;
    let id = umbriel.try_rotation(Action::Set(json!("90"))).await;
    assert!(umbriel.session.keep_trial(id).await.unwrap().applied);
    assert_eq!(umbriel.rotation().await, "90");
    umbriel.session.undo().await.unwrap();
    assert_eq!(umbriel.rotation().await, "normal");
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn resetting_a_rotation_really_goes_back() {
    let umbriel = Umbriel::start(&format!("{GENERAL}transform = \"90\"\n")).await;
    assert_eq!(umbriel.rotation().await, "90");
    let id = umbriel.try_rotation(Action::Reset).await;
    umbriel.session.keep_trial(id).await.unwrap();
    assert_eq!(umbriel.rotation().await, "normal");
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn every_plain_setting_accepts_its_own_default() {
    let umbriel = Umbriel::start(GENERAL).await;
    let schema = umbriel.session.load().await.unwrap().schema;
    let mut sections = BTreeMap::<String, Vec<Change>>::new();
    for option in schema.options {
        let is_plain = !option.path.contains(['<', '[']) && !option.path.starts_with("include.");
        let is_value = !matches!(option.kind.as_str(), "table" | "map" | "array_of_tables");
        if let Some(default) = option.default.filter(|default| is_plain && is_value && !default.is_null()) {
            let change = change(&option.path.replace('.', "/"), Action::Set(default));
            assert!(!is_risky(&change.path));
            sections.entry(change.path[0].clone()).or_default().push(change);
        }
    }
    assert!(sections.len() > 10);
    for (section, changes) in sections {
        let result = umbriel.session.save(changes).await.unwrap_or_else(|error| panic!("{section}: {error:?}"));
        assert_eq!(result.state.unwrap().diagnostics, [], "{section}");
    }
}
