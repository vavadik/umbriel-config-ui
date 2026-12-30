mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use common::setup::{MAIN, Setup, change};
use serde_json::{Value, json};
use umbriel_settings_lib::message::MessageCode;
use umbriel_settings_lib::request::{NameChange, Request};
use umbriel_settings_lib::save::Action;
use umbriel_settings_lib::session::SaveResult;

const GENERAL: &str = "[environment]\nA = \"1\"\n\n[keybinds]\n\"Mod+Q\" = \"window-close\" # why\n";
const NOCTALIA: &str = "[keybinds]\n\"Mod+V\" = \"overview-toggle\"\n\n[environment]\nN = \"1\"\n";

struct Names(Setup);

impl Names {
    fn new(general: &str, main: &str) -> Self {
        let setup = Setup::new();
        fs::write(setup.path("general.toml"), general).unwrap();
        fs::write(setup.path("noctalia.toml"), NOCTALIA).unwrap();
        fs::write(setup.path("config.toml"), format!("{MAIN}{main}")).unwrap();
        setup.follow_everything();
        Self(setup)
    }

    async fn save(&self, change: NameChange) -> Result<SaveResult, MessageCode> {
        self.0.session.save(Request::Name(change)).await.map_err(|error| error.code)
    }

    async fn add(&self, keys: &[&str], value: Value) -> Result<SaveResult, MessageCode> {
        self.save(NameChange::Add { path: path(keys), value }).await
    }

    async fn rename(&self, keys: &[&str], to: &str) -> Result<SaveResult, MessageCode> {
        self.save(NameChange::Rename { path: path(keys), to: to.into() }).await
    }

    async fn remove(&self, keys: &[&str]) -> Result<SaveResult, MessageCode> {
        self.save(NameChange::Remove { path: path(keys) }).await
    }

    fn main(&self) -> String {
        self.0.read("config.toml").replacen(MAIN, "", 1)
    }
}

fn path(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|key| key.to_string()).collect()
}

#[tokio::test]
async fn a_new_name_joins_the_others() {
    let names = Names::new(GENERAL, "");
    assert!(names.add(&["environment", "B"], json!("2")).await.unwrap().applied);
    assert_eq!(names.0.read("general.toml"), GENERAL.replace("\"1\"\n", "\"1\"\nB = \"2\"\n"));
    assert!(names.add(&["animation", "beziers", "soft"], json!([0, 0.5, 1, 1])).await.unwrap().applied);
    let text = names.0.read("umbriel-settings/animation.toml");
    assert_eq!(text, "[animation.beziers]\nsoft = [0.0, 0.5, 1.0, 1.0]\n");
}

#[tokio::test]
async fn a_new_keybind_goes_where_most_keybinds_are() {
    let main = "[keybinds]\n\"Mod+1\" = \"overview-toggle\"\n\"Mod+2\" = \"overview-toggle\"\n";
    let names = Names::new(GENERAL, main);
    assert!(names.add(&["keybinds", "Mod+3"], json!("window-close")).await.unwrap().applied);
    assert_eq!(names.main(), format!("{main}\"Mod+3\" = \"window-close\"\n"));
    names.add(&["keybinds", "Mod+4"], json!({ "action": "window-close", "repeat": false })).await.unwrap();
    let added = names.main();
    let line = added.lines().last().unwrap();
    assert!(line.starts_with("\"Mod+4\" = { ") && line.contains("repeat = false"), "{line}");
}

#[tokio::test]
async fn named_tables_get_a_section() {
    let names = Names::new("", "");
    assert!(names.add(&["output", "Dell U27.5 X"], json!({})).await.unwrap().applied);
    assert_eq!(names.0.read("umbriel-settings/output.toml"), "[output.\"Dell U27.5 X\"]\n");
    let preset = json!({ "kind": "window", "passes": [{ "shader": "a" }, { "shader": "b" }] });
    assert!(names.add(&["effects", "preset", "lines"], preset).await.unwrap().applied);
    let expected = "[effects.preset.lines]\nkind = \"window\"\n\n[[effects.preset.lines.passes]]\nshader = \"a\"\n\n\
                    [[effects.preset.lines.passes]]\nshader = \"b\"\n";
    assert_eq!(names.0.read("umbriel-settings/effects.toml"), expected);
}

#[tokio::test]
async fn a_taken_name_is_refused() {
    let names = Names::new(GENERAL, "");
    let taken = Some(MessageCode::NameTaken);
    assert_eq!(names.add(&["environment", "A"], json!("2")).await.err(), taken);
    assert_eq!(names.add(&["keybinds", "Mod+V"], json!("window-close")).await.err(), taken);
    assert_eq!(names.rename(&["environment", "A"], "N").await.err(), taken);
    assert_eq!(names.rename(&["environment", "A"], "  ").await.err(), Some(MessageCode::NameEmpty));
    assert_eq!(names.add(&["environment", ""], json!("2")).await.err(), Some(MessageCode::NameEmpty));
}

#[tokio::test]
async fn only_real_names_can_be_added() {
    let names = Names::new(GENERAL, "");
    let unknown = Some(MessageCode::SaveUnknownSetting);
    assert_eq!(names.add(&["layout", "gap"], json!(1)).await.err(), unknown);
    assert_eq!(names.add(&["nope", "x"], json!(1)).await.err(), unknown);
    assert_eq!(names.remove(&["appearance", "corner_radius"]).await.err(), unknown);
    let wrong = names.add(&["effects", "pool", "a"], json!({ "nope": 1 })).await;
    assert_eq!(wrong.err(), Some(MessageCode::RuleFieldUnknown));
}

#[tokio::test]
async fn renaming_happens_in_every_file() {
    let names = Names::new("[effects.preset.a]\nkind = \"window\"\n", "[[effects.preset.a.passes]]\nshader = \"x\"\n");
    assert!(names.rename(&["effects", "preset", "a"], "b").await.unwrap().applied);
    assert_eq!(names.0.read("general.toml"), "[effects.preset.b]\nkind = \"window\"\n");
    assert_eq!(names.main(), "[[effects.preset.b.passes]]\nshader = \"x\"\n");
    assert!(common::saved(names.0.session.undo().await.unwrap()).applied);
    assert!(names.main().contains("preset.a.passes"));
}

#[tokio::test]
async fn renaming_something_read_only_is_refused() {
    let names = Names::new(GENERAL, "[environment]\nN = \"2\"\n");
    assert_eq!(names.rename(&["environment", "N"], "M").await.err(), Some(MessageCode::NameReadOnly));
}

#[tokio::test]
async fn removing_happens_in_every_editable_file() {
    let names = Names::new(GENERAL, "[environment]\nA = \"2\"\nB = \"3\"\n");
    assert!(names.remove(&["environment", "A"]).await.unwrap().applied);
    assert_eq!(names.main(), "[environment]\nB = \"3\"\n");
    assert_eq!(names.0.read("general.toml"), GENERAL.replace("A = \"1\"\n", ""));
}

#[tokio::test]
async fn a_keybind_from_noctalia_is_unbound_in_the_main_file() {
    let names = Names::new(GENERAL, "");
    let result = names.remove(&["keybinds", "Mod+V"]).await.unwrap();
    assert!(result.applied);
    assert_eq!(result.state.unwrap().values["keybinds"]["Mod+V"], "unbind");
    assert_eq!(names.main(), "\n[keybinds]\n\"Mod+V\" = \"unbind\"\n");
    assert_eq!(names.0.read("noctalia.toml"), NOCTALIA);
}

#[tokio::test]
async fn a_keybind_in_both_is_removed_and_unbound() {
    let general = GENERAL.replace("Mod+Q", "Mod+V");
    let names = Names::new(&general, "");
    assert!(names.remove(&["keybinds", "Mod+V"]).await.unwrap().applied);
    assert!(!names.0.read("general.toml").contains("Mod+V"));
    assert!(names.main().contains("\"Mod+V\" = \"unbind\""));
}

#[tokio::test]
async fn unbinding_needs_a_writable_main_file() {
    let names = Names::new(GENERAL, "");
    fs::set_permissions(names.0.path("config.toml"), fs::Permissions::from_mode(0o444)).unwrap();
    assert_eq!(names.remove(&["keybinds", "Mod+V"]).await.err(), Some(MessageCode::NameReadOnly));
}

#[tokio::test]
async fn only_keybinds_can_be_unbound() {
    let names = Names::new(GENERAL, "");
    assert_eq!(names.remove(&["environment", "N"]).await.err(), Some(MessageCode::NameReadOnly));
    assert_eq!(names.main(), "");
}

#[tokio::test]
async fn turning_a_plain_keybind_into_one_with_options_keeps_the_comment() {
    let names = Names::new(GENERAL, "");
    let bind = ["keybinds", "Mod+Q"];
    let table = json!({ "action": "window-close", "repeat": false });
    assert!(names.0.save(vec![change(&bind, Action::Set(table))]).await.unwrap().applied);
    let text = GENERAL.replace("\"window-close\"", "{ action = \"window-close\", repeat = false }");
    assert_eq!(names.0.read("general.toml"), text);
    let repeat = ["keybinds", "Mod+Q", "repeat"];
    names.0.save(vec![change(&repeat, Action::Set(json!(true)))]).await.unwrap();
    assert_eq!(names.0.read("general.toml"), text.replace("false", "true"));
    names.0.save(vec![change(&bind, Action::Set(json!("overview-toggle")))]).await.unwrap();
    assert_eq!(names.0.read("general.toml"), GENERAL.replace("window-close", "overview-toggle"));
}

#[tokio::test]
async fn a_connected_monitor_with_display_settings_stays() {
    let general = "[output.DP-1]\nscale = 1.5\n\n[output.DP-2]\nvrr = \"on\"\n\n[output.HDMI-A-1]\nscale = 2.0\n";
    let names = Names::new(general, "");
    let output =
        |name: &str| json!({ "name": name, "config_name": null, "enabled": true, "transform": "normal", "modes": [] });
    let outputs = json!([output("DP-1"), output("DP-2")]).to_string();
    names.0.fake.set_reply("outputs --json", &outputs, "", 0);
    let in_use = Some(MessageCode::DisplayInUse);
    assert_eq!(names.remove(&["output", "DP-1"]).await.err(), in_use);
    assert_eq!(names.rename(&["output", "DP-1"], "DP-3").await.err(), in_use);
    assert_eq!(names.rename(&["output", "HDMI-A-1"], "Other").await.map(|result| result.applied), Ok(true));
    // Its settings would suddenly apply to a display that is on.
    names.remove(&["output", "DP-2"]).await.unwrap();
    assert_eq!(names.rename(&["output", "Other"], "DP-2").await.err(), in_use);
    let risky = names.add(&["output", "DP-2"], json!({ "scale": 2 })).await;
    assert_eq!(risky.err(), Some(MessageCode::SaveNeedsTrial));
}

const OFF: &str = "[keybinds]\n\"Mod+V\" = \"unbind\"\n\"Mod+Q\" = \"unbind\"\n";

#[tokio::test]
async fn keys_that_are_turned_off_are_free() {
    let names = Names::new(GENERAL, OFF);
    let bind = json!({ "action": "spawn x", "repeat": false });
    assert!(names.add(&["keybinds", "Mod+V"], bind).await.unwrap().applied);
    let main = names.main();
    assert!(!main.contains("\"Mod+V\" = \"unbind\"") && main.contains("\"Mod+V\" = { "), "{main}");
    assert_eq!(main.matches("Mod+V").count(), 1);
}

#[tokio::test]
async fn a_keybind_can_move_to_keys_that_are_turned_off() {
    let names = Names::new(GENERAL, "[keybinds]\n\"Mod+W\" = \"unbind\"\n\"Mod+E\" = \"overview-toggle\"\n");
    assert!(names.rename(&["keybinds", "Mod+E"], "Mod+W").await.unwrap().applied);
    assert_eq!(names.main(), "[keybinds]\n\"Mod+W\" = \"overview-toggle\"\n");
}

#[tokio::test]
async fn moving_onto_a_keybind_that_noctalia_has_is_refused() {
    let names = Names::new(GENERAL, "[keybinds]\n\"Mod+V\" = \"unbind\"\n");
    assert_eq!(names.rename(&["keybinds", "Mod+Q"], "Mod+V").await.err(), Some(MessageCode::NameTaken));
}

#[tokio::test]
async fn removing_the_unbind_line_brings_the_keybind_back() {
    let names = Names::new(GENERAL, OFF);
    let result = names.remove(&["keybinds", "Mod+V"]).await.unwrap();
    assert!(result.applied);
    assert_eq!(result.state.unwrap().values["keybinds"]["Mod+V"], "overview-toggle");
    assert_eq!(names.main(), "[keybinds]\n\"Mod+Q\" = \"unbind\"\n");
    let result = names.remove(&["keybinds", "Mod+Q"]).await.unwrap();
    assert_eq!(result.state.unwrap().values["keybinds"]["Mod+Q"], "window-close");
    assert_eq!(names.0.read("general.toml"), GENERAL);
}

const IDENTITY: &str = "Acme Wide 27 X1";

/// One display is connected, and it can be named by its port or by what it is.
fn with_display(general: &str) -> Names {
    let names = Names::new(general, "");
    let output =
        json!([{ "name": "DP-1", "config_name": IDENTITY, "enabled": true, "transform": "normal", "modes": [] }]);
    names.0.fake.set_reply("outputs --json", &output.to_string(), "", 0);
    names
}

#[tokio::test]
async fn a_section_for_the_same_display_must_not_replace_its_settings() {
    let in_use = Some(MessageCode::DisplayInUse);
    // Umbriel uses only the section with the identity, in any case, so the scale would be gone.
    let names = with_display("[output.DP-1]\nscale = 1.5\n");
    assert_eq!(names.add(&["output", "acme wide 27 x1"], json!({})).await.err(), in_use);
    assert!(names.add(&["output", "HDMI-A-1"], json!({})).await.unwrap().applied);

    let names = with_display("[output.OLD]\nenabled = false\n");
    assert_eq!(names.rename(&["output", "OLD"], "acme wide 27 x1").await.err(), in_use);

    let general = format!("[output.DP-1]\nscale = 1.5\n\n[output.\"{IDENTITY}\"]\nvrr = \"on\"\n");
    assert_eq!(with_display(&general).remove(&["output", IDENTITY]).await.err(), in_use);

    // Nobody uses this section, because the other one wins.
    let general = format!("[output.DP-1]\nscale = 1.5\n\n[output.\"{IDENTITY}\"]\nscale = 2.0\n");
    assert!(with_display(&general).remove(&["output", "DP-1"]).await.unwrap().applied);
}

#[tokio::test]
async fn a_keybind_with_a_section_of_its_own_can_lose_its_options() {
    let sections = [
        "[keybinds.\"Mod+K\"]\naction = \"window-close\"\nrepeat = false\n",
        "[keybinds]\n\"Mod+K\".action = \"window-close\"\n\"Mod+K\".repeat = false\n",
    ];
    for section in sections {
        let names = Names::new(section, "");
        let plain = change(&["keybinds", "Mod+K"], Action::Set(json!("overview-toggle")));
        names.0.save(vec![plain]).await.unwrap();
        let text = section.replace("window-close", "overview-toggle");
        let left: String =
            text.lines().filter(|line| !line.contains("repeat")).map(|line| format!("{line}\n")).collect();
        assert_eq!(names.0.read("general.toml"), left);
    }
}
