mod common;

use std::fs;
use std::path::Path;

use common::{FakeUmbriel, NO_SOCKET, SCHEMA};
use serde_json::{Value, json};
use tempfile::TempDir;
use umbriel_settings_lib::message::{AppMessage, MessageCode};
use umbriel_settings_lib::state::{ConfigState, load_state};

struct Setup {
    home: TempDir,
    config_path: String,
    diagnostics: Value,
    base: Value,
    effective: Option<Value>,
}

impl Setup {
    fn new(files: &[(&str, &str)], base: Value) -> Self {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join(".config/umbriel");
        fs::create_dir_all(&folder).unwrap();
        for (name, text) in files {
            fs::write(folder.join(name), text).unwrap();
        }
        let config_path = folder.join("config.toml").display().to_string();
        Self { home, config_path, diagnostics: json!([]), base, effective: None }
    }

    async fn load(&self) -> Result<ConfigState, AppMessage> {
        let validation = json!({"path": self.config_path, "valid": self.diagnostics == json!([]), "diagnostics": self.diagnostics});
        let effective = self.effective.as_ref().unwrap_or(&self.base);
        let dump = json!({"base": self.base, "effective": effective});
        let fake = FakeUmbriel::new()
            .reply("config schema --json", SCHEMA, "", 0)
            .reply("config validate --json", &validation.to_string(), "", 1)
            .reply("config dump", &dump.to_string(), "", 0);
        load_from(&fake, self.home.path()).await
    }
}

async fn load_from(fake: &FakeUmbriel, home: &Path) -> Result<ConfigState, AppMessage> {
    let home = home.display().to_string();
    load_state(&fake.cli(), &|name| (name == "HOME").then(|| home.clone())).await.map(|loaded| loaded.state)
}

const RULE: &str = "[[window_rule]]\nmatch.app_id = \"a\"\n";

#[tokio::test]
async fn loads_everything() {
    let setup = Setup::new(&[("config.toml", "[layout]\ngap = 5\n")], json!({"layout": {"gap": 5}}));
    let state = setup.load().await.unwrap();

    assert_eq!(state.schema.options.len(), 799);
    assert_eq!(state.values["layout"]["gap"], 5);
    assert_eq!(state.tree.unwrap().origins[0].path, ["layout", "gap"]);
    assert!(state.is_user_config);
    assert!(state.tree_error.is_none() && state.overridden.is_empty() && state.mismatched_lists.is_empty());
}

#[tokio::test]
async fn broken_file_keeps_values() {
    let files = [("config.toml", "[include]\nfiles = [\"a.toml\"]\n"), ("a.toml", "[layout\n")];
    let mut setup = Setup::new(&files, json!({"layout": {"gap": 5}}));
    setup.diagnostics = json!([{"severity": "error", "message": "bad", "file": "/x/a.toml", "line": 1, "column": 8}]);
    let state = setup.load().await.unwrap();

    assert_eq!(state.values["layout"]["gap"], 5);
    assert!(state.tree.is_none());
    assert_eq!(state.tree_error.unwrap().code, MessageCode::ConfigUnreadable);
    assert_eq!(state.diagnostics[0].file.as_deref(), Some("/x/a.toml"));
    assert_eq!(state.diagnostics[0].line, Some(1));
}

#[tokio::test]
async fn packaged_config() {
    let mut setup = Setup::new(&[], json!({}));
    let packaged = setup.home.path().join("share-config.toml");
    fs::write(&packaged, "").unwrap();
    setup.config_path = packaged.display().to_string();

    assert!(!setup.load().await.unwrap().is_user_config);
}

#[tokio::test]
async fn runtime_override_is_reported() {
    let base = json!({"layout": {"gap": 5, "extent_presets": [0.5]}, "output": {"A.1": {"scale": 1.0}}});
    let mut setup = Setup::new(&[("config.toml", "")], base);
    setup.effective =
        Some(json!({"layout": {"gap": 9, "extent_presets": [0.5]}, "output": {"A.1": {"scale": 2.0}}, "new": {"x": 1}}));
    let state = setup.load().await.unwrap();

    assert_eq!(state.overridden, [vec!["layout", "gap"], vec!["new", "x"], vec!["output", "A.1", "scale"]]);
}

#[tokio::test]
async fn list_mismatch_is_reported() {
    let setup = Setup::new(
        &[("config.toml", &RULE.repeat(2))],
        json!({"window_rule": [{"match": {"app_id": "a"}}]}),
    );
    assert_eq!(setup.load().await.unwrap().mismatched_lists, [["window_rule"]]);
}

#[tokio::test]
async fn changed_list_entry_is_reported() {
    // Umbriel keeps its old rules while any config file has an error.
    let setup = Setup::new(&[("config.toml", RULE)], json!({"window_rule": [{"match": {"app_id": "old"}}]}));
    assert_eq!(setup.load().await.unwrap().mismatched_lists, [["window_rule"]]);
}

#[tokio::test]
async fn numbers_written_differently_are_not_a_mismatch() {
    let rule = "[[window_rule]]\nopacity = 1.0\ndim = 0.52\n";
    let used = json!({"window_rule": [{"opacity": 1, "dim": 0.5199999809265137}]});
    assert!(Setup::new(&[("config.toml", rule)], used).load().await.unwrap().mismatched_lists.is_empty());
}

#[tokio::test]
async fn list_missing_from_the_dump_is_a_mismatch() {
    let setup = Setup::new(&[("config.toml", "[[input.device]]\nname = \"m\"\n")], json!({"input": {}}));
    assert_eq!(setup.load().await.unwrap().mismatched_lists, [["input", "device"]]);
}

#[tokio::test]
async fn default_entries_are_not_a_mismatch() {
    let setup = Setup::new(&[("config.toml", RULE)], json!({"window_rule": [{"match": {"app_id": "a"}}], "scratchpad": [{"name": "default"}]}));
    assert!(setup.load().await.unwrap().mismatched_lists.is_empty());
}

#[tokio::test]
async fn not_running() {
    let home = tempfile::tempdir().unwrap();
    let fake = FakeUmbriel::new()
        .reply("config schema --json", SCHEMA, "", 0)
        .reply("config validate --json", r#"{"path":"/c","valid":true,"diagnostics":[]}"#, "", 0)
        .reply("config dump", "", NO_SOCKET, 1);
    assert_eq!(load_from(&fake, home.path()).await.unwrap_err().code, MessageCode::UmbrielNotRunning);
}
