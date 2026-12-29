use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;
use umbriel_settings_lib::message::AppMessage;
use umbriel_settings_lib::save::{Action, Change};
use umbriel_settings_lib::session::{SaveResult, Session};

use super::{FakeUmbriel, SCHEMA};

pub const VALIDATE: &str = "config validate --json";
pub const MAIN: &str = "# mine\n[include]\nfiles = [\"general.toml\"]\noptional.files = [\"noctalia.toml\"]\n";
pub const GENERAL: &str = "[appearance]\n# Not too round\ncorner_radius = 10 # ten\n";

const MERGE: &str = r#"
import json, os, tomllib

def merge(base, over):
    for key, value in over.items():
        if isinstance(value, dict) and isinstance(base.get(key), dict):
            merge(base[key], value)
        elif isinstance(value, list) and value and isinstance(value[0], dict) and isinstance(base.get(key), list):
            base[key] += value
        else:
            base[key] = value

def load(path):
    if not os.path.exists(path):
        return {}
    own = tomllib.load(open(path, 'rb'))
    include = own.pop('include', {})
    merged = {}
    for name in include.get('files', []) + include.get('optional', {}).get('files', []):
        merge(merged, load(os.path.join(os.path.dirname(path), name)))
    merge(merged, own)
    return merged

print(json.dumps({'base': load('config.toml'), 'effective': {}}))
"#;

/// A config folder, a stand-in Umbriel that follows it, and a session.
pub struct Setup {
    pub home: TempDir,
    pub fake: FakeUmbriel,
    pub session: Arc<Session>,
}

impl Setup {
    pub fn new() -> Self {
        Self::with(|fake| fake)
    }

    pub fn with(change: impl FnOnce(FakeUmbriel) -> FakeUmbriel) -> Self {
        Self::with_trials_of(Duration::from_secs(60), change)
    }

    pub fn with_trials_of(trial: Duration, change: impl FnOnce(FakeUmbriel) -> FakeUmbriel) -> Self {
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
        let session = new_session(&home, &fake);
        Self { session: Arc::new(session.confirm_within(Duration::from_millis(400)).trials_of(trial)), home, fake }
    }

    /// The app after it was started again.
    pub fn another_session(&self) -> Arc<Session> {
        Arc::new(new_session(&self.home, &self.fake))
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.home.path().join(".config/umbriel").join(name)
    }

    pub fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    pub fn diagnostics(&self, diagnostics: Value) {
        self.fake.set_reply(VALIDATE, &validation(&self.path("config.toml"), diagnostics), "", 1);
    }

    /// From now on the settings can't be read while this shell test is true in the config folder.
    pub fn unreadable_while(&self, test: &str) {
        let folder = self.path("");
        let reply = validation(&self.path("config.toml"), json!([]));
        let script = format!("cd '{}'\nif {test}; then exit 1; fi\ncat <<'END'\n{reply}\nEND\n", folder.display());
        self.fake.script(VALIDATE, &script);
    }

    /// Answers `config dump` with everything the files say, merged like Umbriel does.
    pub fn follow_everything(&self) {
        let script = format!("cd '{}'\npython3 - <<'END'\n{MERGE}END\n", self.path("").display());
        self.fake.script("config dump", &script);
    }

    pub fn backups(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(self.home.path().join("state/backups")) else { return Vec::new() };
        entries.map(|entry| entry.unwrap().path()).collect()
    }

    pub async fn save(&self, changes: Vec<Change>) -> Result<SaveResult, AppMessage> {
        self.session.save(changes).await
    }

    pub fn assert_untouched(&self) {
        assert_eq!((self.read("config.toml"), self.read("general.toml")), (MAIN.into(), GENERAL.into()));
        assert!(!self.path("umbriel-settings").exists());
    }
}

pub fn validation(path: &Path, diagnostics: Value) -> String {
    json!({"path": path, "valid": diagnostics == json!([]), "diagnostics": diagnostics}).to_string()
}

pub fn change(path: &[&str], action: Action) -> Change {
    Change { path: path.iter().map(|key| key.to_string()).collect(), action }
}

pub fn radius(value: i64) -> Vec<Change> {
    vec![change(&["appearance", "corner_radius"], Action::Set(json!(value)))]
}

pub fn gap(value: i64) -> Vec<Change> {
    vec![change(&["layout", "gap"], Action::Set(json!(value)))]
}

pub fn problem(severity: &str) -> Value {
    json!([{"severity": severity, "message": "m", "file": null, "line": 1, "column": 1}])
}

fn new_session(home: &TempDir, fake: &FakeUmbriel) -> Session {
    let env_home = home.path().display().to_string();
    let env = Arc::new(move |name: &str| (name == "HOME").then(|| env_home.clone()));
    Session::new(fake.cli(), env, home.path().join("state"))
}
