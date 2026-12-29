mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use common::SCHEMA;
use serde_json::{Value, json};
use tempfile::TempDir;
use umbriel_settings_lib::config_tree::{LoadedConfig, ReadOnlyReason, load_config};
use umbriel_settings_lib::message::{AppMessage, MessageCode};
use umbriel_settings_lib::save::{Action, Change, plan_changes, reversed};

struct Folder(TempDir);

const MAIN: &str = "[include]\nfiles = [\"general.toml\"]\noptional.files = [\"noctalia.toml\"]\n";

impl Folder {
    fn new(files: &[(&str, &str)]) -> Self {
        let folder = Self(tempfile::tempdir().unwrap());
        for (name, text) in [("config.toml", MAIN), ("general.toml", "")].iter().chain(files) {
            let path = folder.path(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        folder
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn config(&self) -> LoadedConfig {
        load_config(&self.path("config.toml"), &|_| None).unwrap()
    }

    /// File name and new text of every change, in order.
    fn plan(&self, changes: Vec<Change>) -> Result<Vec<(String, String)>, AppMessage> {
        let schema = serde_json::from_str(SCHEMA).unwrap();
        let plan = plan_changes(&self.config(), &schema, &changes)?;
        let name = |path: PathBuf| path.strip_prefix(self.0.path()).unwrap().display().to_string();
        Ok(plan.into_iter().map(|change| (name(change.path), change.after.unwrap())).collect())
    }

    fn code(&self, change: Change) -> MessageCode {
        self.plan(vec![change]).unwrap_err().code
    }
}

fn change(path: &[&str], action: Action) -> Change {
    Change { path: path.iter().map(|key| key.to_string()).collect(), action }
}

fn set(path: &[&str], value: Value) -> Change {
    change(path, Action::Set(value))
}

fn toml(path: &[&str], text: &str) -> Change {
    change(path, Action::SetToml(text.into()))
}

fn file(name: &str, text: &str) -> (String, String) {
    (name.into(), text.into())
}

const GAP: [&str; 2] = ["layout", "gap"];
const RADIUS: [&str; 2] = ["appearance", "corner_radius"];
const RADIUS_TEN: &str = "[appearance]\ncorner_radius = 10\n";

#[test]
fn a_value_is_changed_in_the_file_that_decides_it() {
    let main = format!("{MAIN}[appearance]\ncorner_radius = 11\n");
    let folder = Folder::new(&[("general.toml", RADIUS_TEN), ("config.toml", &main)]);
    let expected = file("config.toml", &main.replace("11", "12"));
    assert_eq!(folder.plan(vec![set(&RADIUS, json!(12))]).unwrap(), [expected]);
}

#[test]
fn an_unset_value_goes_to_the_app_folder() {
    let plan = Folder::new(&[]).plan(vec![set(&GAP, json!(5))]).unwrap();
    let main = MAIN.replace("[\"noctalia", "[\"umbriel-settings/index.toml\", \"noctalia");
    let expected = [
        file("umbriel-settings/layout.toml", "[layout]\ngap = 5\n"),
        file("umbriel-settings/index.toml", "[include]\nfiles = [\"layout.toml\"]\n"),
        file("config.toml", &main),
    ];
    assert_eq!(plan, expected);
}

#[test]
fn unset_values_of_two_sections_are_planned_together() {
    let plan = Folder::new(&[]).plan(vec![set(&GAP, json!(5)), set(&RADIUS, json!(3))]).unwrap();
    let names: Vec<_> = plan.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names[2..], ["umbriel-settings/index.toml", "config.toml"]);
    assert_eq!(plan[2].1, "[include]\nfiles = [\"layout.toml\", \"appearance.toml\"]\n");
}

const APP_MAIN: &str = "include.optional.files = [\"umbriel-settings/index.toml\"]\n";

#[test]
fn a_second_unset_value_reuses_the_app_file() {
    let folder = Folder::new(&[
        ("config.toml", APP_MAIN),
        ("umbriel-settings/index.toml", "include.files = [\"layout.toml\"]\n"),
        ("umbriel-settings/layout.toml", "[layout]\ngap = 5\n"),
    ]);
    let plan = folder.plan(vec![toml(&["layout", "extent_presets"], "[0.5]")]).unwrap();
    assert_eq!(plan, [file("umbriel-settings/layout.toml", "[layout]\ngap = 5\nextent_presets = [0.5]\n")]);
}

#[test]
fn an_app_file_that_is_not_listed_is_listed_again() {
    let folder = Folder::new(&[
        ("config.toml", APP_MAIN),
        ("umbriel-settings/index.toml", "include.files = []\n"),
        ("umbriel-settings/layout.toml", "[layout]\ngap = 5\n"),
    ]);
    let expected = [
        file("umbriel-settings/layout.toml", "[layout]\ngap = 6\n"),
        file("umbriel-settings/index.toml", "include.files = [\"layout.toml\"]\n"),
    ];
    assert_eq!(folder.plan(vec![set(&GAP, json!(6))]).unwrap(), expected);
}

#[test]
fn unset_drm_values_go_to_the_main_file() {
    let plan = Folder::new(&[]).plan(vec![toml(&["drm", "ignored_devices"], "[\"x\"]")]).unwrap();
    assert_eq!(plan, [file("config.toml", &format!("{MAIN}\n[drm]\nignored_devices = [\"x\"]\n"))]);
}

#[test]
fn values_decided_by_noctalia_are_refused() {
    let folder = Folder::new(&[("noctalia.toml", RADIUS_TEN)]);
    let error = folder.plan(vec![set(&RADIUS, json!(1))]).unwrap_err();
    assert_eq!(error.code, MessageCode::SaveReadOnly);
    assert!(error.params["file"].ends_with("noctalia.toml"));
    assert_eq!(folder.code(change(&RADIUS, Action::Reset)), MessageCode::SaveReadOnly);
}

#[test]
fn a_file_without_write_permission_is_refused() {
    let folder = Folder::new(&[("general.toml", RADIUS_TEN)]);
    fs::set_permissions(folder.path("general.toml"), fs::Permissions::from_mode(0o444)).unwrap();
    assert_eq!(folder.code(set(&RADIUS, json!(1))), MessageCode::SaveReadOnly);
    let files = folder.config().tree.files;
    let reason = files.iter().find(|file| file.path.ends_with("general.toml")).unwrap().read_only;
    assert_eq!(reason, Some(ReadOnlyReason::Permission));
}

#[test]
fn reset_removes_the_value_from_every_editable_file() {
    let main = format!("{MAIN}[appearance]\ncorner_radius = 11\nborder_width = 1\n");
    let folder = Folder::new(&[("general.toml", RADIUS_TEN), ("config.toml", &main), ("noctalia.toml", RADIUS_TEN)]);
    let expected =
        [file("general.toml", "[appearance]\n"), file("config.toml", &main.replace("corner_radius = 11\n", ""))];
    assert_eq!(folder.plan(vec![change(&RADIUS, Action::Reset)]).unwrap(), expected);
}

#[test]
fn several_changes_to_one_file_become_one_file_change() {
    let folder = Folder::new(&[("general.toml", RADIUS_TEN)]);
    let changes = vec![set(&RADIUS, json!(1)), set(&RADIUS, json!(2))];
    assert_eq!(folder.plan(changes).unwrap(), [file("general.toml", "[appearance]\ncorner_radius = 2\n")]);
}

#[test]
fn numbers_follow_the_schema_type() {
    let folder = Folder::new(&[
        ("config.toml", APP_MAIN),
        ("umbriel-settings/index.toml", "include.files = [\"output.toml\"]\n"),
        ("umbriel-settings/output.toml", ""),
    ]);
    let scale = ["output", "Dell U27.5 X", "scale"];
    let text = |value| folder.plan(vec![set(&scale, value)]).unwrap().remove(0).1;
    assert_eq!(text(json!(1)), "[output.\"Dell U27.5 X\"]\nscale = 1.0\n");
    assert_eq!(text(json!(0.9)), "[output.\"Dell U27.5 X\"]\nscale = 0.9\n");
    assert_eq!(folder.code(set(&GAP, json!(1.5))), MessageCode::SaveBadValue);
    assert_eq!(folder.code(set(&GAP, json!("1"))), MessageCode::SaveBadValue);
    assert_eq!(folder.code(set(&GAP, json!(null))), MessageCode::SaveBadValue);
}

#[test]
fn toml_text_is_parsed_as_one_value() {
    let folder = Folder::new(&[("general.toml", "[output.a]\nposition = [0, 0]\n")]);
    let position = ["output", "a", "position"];
    let plan = folder.plan(vec![toml(&position, " [100, 0] ")]).unwrap();
    assert_eq!(plan, [file("general.toml", "[output.a]\nposition = [100, 0]\n")]);
    for bad in ["1\nx = 2", "1\ny = 2", "[", "", "1\n[a]"] {
        assert_eq!(folder.code(toml(&position, bad)), MessageCode::SaveBadValue, "{bad}");
    }
}

#[test]
fn unknown_and_unsupported_paths_are_refused() {
    let folder = Folder::new(&[]);
    let paths: [&[&str]; 5] =
        [&["layout", "nope"], &["include", "files"], &["window_rule", "0", "opacity"], &["layout"], &[]];
    for path in paths {
        assert_eq!(folder.code(set(path, json!("x"))), MessageCode::SaveUnknownSetting, "{path:?}");
    }
}

#[test]
fn a_group_and_a_plain_value_are_not_mixed() {
    let part = ["input", "mouse", "scroll_factor", "horizontal"];
    let plain = Folder::new(&[("general.toml", "[input.mouse]\nscroll_factor = 2.0\n")]);
    assert_eq!(plain.code(set(&part, json!(1))), MessageCode::SaveNeedsManualEdit);
}

#[test]
fn a_group_is_replaced_as_a_whole() {
    let factor = ["input", "mouse", "scroll_factor"];
    let both = json!({ "horizontal": 3, "vertical": 1.5 });
    let plain = Folder::new(&[("general.toml", "[input.mouse]\nscroll_factor = 2.0 # fast\n")]);
    let text = "[input.mouse]\nscroll_factor = { horizontal = 3.0, vertical = 1.5 } # fast\n";
    assert_eq!(plain.plan(vec![set(&factor, both.clone())]).unwrap(), [file("general.toml", text)]);
    let section = "[input.mouse.scroll_factor]\nhorizontal = 2.0 # wide\n";
    let table = Folder::new(&[("general.toml", section)]);
    let text = "[input.mouse.scroll_factor]\nhorizontal = 3.0 # wide\nvertical = 1.5\n";
    assert_eq!(table.plan(vec![set(&factor, both)]).unwrap(), [file("general.toml", text)]);
    let text = table.plan(vec![set(&factor, json!({ "vertical": 2 }))]).unwrap().remove(0).1;
    assert_eq!(text, "[input.mouse.scroll_factor]\nvertical = 2.0\n");
    // A single value has no place in a section.
    assert_eq!(table.code(set(&factor, json!(1))), MessageCode::SaveNeedsManualEdit);
}

#[test]
fn a_change_without_effect_plans_nothing() {
    let folder = Folder::new(&[("general.toml", RADIUS_TEN)]);
    assert_eq!(folder.plan(vec![set(&RADIUS, json!(10))]).unwrap(), []);
    assert_eq!(folder.plan(vec![change(&GAP, Action::Reset)]).unwrap(), []);
}

#[test]
fn undo_takes_references_away_first() {
    let schema = serde_json::from_str(SCHEMA).unwrap();
    let plan = plan_changes(&Folder::new(&[]).config(), &schema, &[set(&GAP, json!(5))]).unwrap();
    let undo = reversed(plan);
    let names: Vec<_> = undo.iter().map(|change| change.path.file_name().unwrap().to_str().unwrap()).collect();
    assert_eq!(names, ["config.toml", "index.toml", "layout.toml"]);
    assert_eq!((undo[0].after.as_deref(), &undo[2].after), (Some(MAIN), &None));
}

#[test]
fn resetting_a_group_removes_its_section() {
    let section = "[input.mouse]\nnatural = true\n\n[input.mouse.scroll_factor]\nhorizontal = 2.0\n";
    let folder = Folder::new(&[("general.toml", section)]);
    let path = ["input", "mouse", "scroll_factor"].map(String::from).to_vec();
    let change = Change { path, action: Action::Reset };
    assert_eq!(folder.plan(vec![change]).unwrap(), [file("general.toml", "[input.mouse]\nnatural = true\n")]);
}
