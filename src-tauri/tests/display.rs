mod common;

use std::fs;
use std::time::Duration;

use common::FakeUmbriel;
use common::setup::{MAIN, Setup, VALIDATE, change, gap, problem, validation};
use serde_json::{Value, json};
use tokio::sync::broadcast::Receiver;
use umbriel_settings_lib::archive::{self, Archive, FORMAT, Manifest};
use umbriel_settings_lib::display::{DisplayTrial, Trial, TrialEnd, TrialEnded, TrialStart, TrialSubject};
use umbriel_settings_lib::export::ExportChoice;
use umbriel_settings_lib::message::{AppMessage, MessageCode};
use umbriel_settings_lib::save::{Action, Change};
use umbriel_settings_lib::session::UndoLabel;
use umbriel_settings_lib::transfer::run::{ImportChoice, Source};

const NAME: &str = "Dell U27.5 X";
const SHORT: Duration = Duration::from_millis(200);
const LONG: Duration = Duration::from_secs(60);

struct Display(Setup);

impl Display {
    /// `config` is what general.toml says about the display.
    fn new(trial: Duration, config: &str, overrides: Value) -> Self {
        let mode = |refresh: u32, current: bool, preferred: bool| json!({"width": 2560, "height": 1440, "refresh_mhz": refresh, "current": current, "preferred": preferred});
        let outputs = json!([{
            "name": "DP-1", "config_name": NAME, "enabled": true, "transform": "normal",
            "modes": [mode(143855, true, false), mode(60000, false, true)],
        }]);
        let used = json!({"base": {"output": {NAME: {}}}, "effective": {"output": {NAME: {}}}, "runtime_overrides": overrides});
        let setup = Setup::with_trials_of(trial, |fake| fake.reply("outputs --json", &outputs.to_string(), "", 0));
        setup.fake.script("config dump", &format!("cat <<'END'\n{used}\nEND\n"));
        setup.fake.accept_overrides(0);
        let text = format!("[output.\"{NAME}\"]\nvrr = \"on\"\n{config}");
        fs::write(setup.path("general.toml"), text).unwrap();
        Self(setup)
    }

    fn plain(trial: Duration) -> Self {
        Self::new(trial, "", json!({}))
    }

    async fn start(&self, key: &str, action: Action) -> Result<TrialStart, AppMessage> {
        self.0.session.start_trial(setting(key, action)).await
    }

    async fn try_value(&self, key: &str, value: Value) -> Trial {
        match self.start(key, Action::Set(value)).await.unwrap() {
            TrialStart::Trial(trial) => trial,
            TrialStart::Saved(_) => panic!("saved without a trial"),
        }
    }

    fn text(&self) -> String {
        self.0.read("general.toml")
    }

    /// The app's own file, where values go that no file set before.
    fn saved(&self) -> String {
        self.0.read("umbriel-settings/output.toml")
    }

    fn note(&self) -> bool {
        self.0.home.path().join("state/trial.json").exists()
    }

    fn calls(&self) -> Vec<String> {
        let name = format!("output.\"{NAME}\".");
        self.0.fake.overrides().iter().map(|call| call.replace(&name, "")).collect()
    }
}

fn setting(key: &str, action: Action) -> Change {
    change(&["output", NAME, key], action)
}

async fn end(mut events: Receiver<TrialEnded>) -> TrialEnd {
    tokio::time::timeout(Duration::from_secs(5), events.recv()).await.unwrap().unwrap().end
}

#[tokio::test]
async fn trying_a_value_does_not_touch_the_files() {
    let display = Display::plain(LONG);
    let before = display.text();
    let trial = display.try_value("scale", json!(1.5)).await;
    let path = vec!["output".into(), NAME.into(), "scale".into()];
    assert_eq!((trial.seconds, trial.subject), (60, TrialSubject::Setting(path)));
    assert_eq!(display.calls(), ["set scale 1.5"]);
    assert_eq!(display.0.read("config.toml"), MAIN);
    assert_eq!(display.text(), before);
}

#[tokio::test]
async fn doing_nothing_goes_back() {
    let display = Display::plain(SHORT);
    let before = display.text();
    let events = display.0.session.trial_events();
    display.try_value("scale", json!(1.5)).await;
    assert!(matches!(end(events).await, TrialEnd::TimedOut));
    assert_eq!(display.calls(), ["set scale 1.5", "unset scale"]);
    assert_eq!(display.text(), before);
}

#[tokio::test]
async fn rotation_and_resolution_go_back_when_no_file_sets_them() {
    for (key, value, back) in
        [("transform", "90", "set transform \"normal\""), ("mode", "1920x1080", "set mode \"2560x1440@143.855\"")]
    {
        let display = Display::plain(LONG);
        let trial = display.try_value(key, json!(value)).await;
        display.0.session.revert_trial(trial.id).await.unwrap();
        // Umbriel leaves the display as it is when nothing sets these.
        assert_eq!(display.calls(), [format!("set {key} \"{value}\""), back.into(), format!("unset {key}")]);
    }
}

#[tokio::test]
async fn a_rotation_from_a_file_only_needs_clearing() {
    let display = Display::new(LONG, "transform = \"180\"\n", json!({}));
    let trial = display.try_value("transform", json!("90")).await;
    display.0.session.revert_trial(trial.id).await.unwrap();
    assert_eq!(display.calls(), ["set transform \"90\"", "unset transform"]);
}

#[tokio::test]
async fn an_earlier_temporary_value_comes_back() {
    let display = Display::new(LONG, "", json!({"output": {NAME: {"scale": 2.0}}}));
    let trial = display.try_value("scale", json!(1.5)).await;
    display.0.session.revert_trial(trial.id).await.unwrap();
    assert_eq!(display.calls(), ["set scale 1.5", "set scale 2.0"]);
}

#[tokio::test]
async fn keeping_saves_first_and_then_clears() {
    let display = Display::plain(LONG);
    let events = display.0.session.trial_events();
    let trial = display.try_value("scale", json!(1.5)).await;
    display.0.fake.copy_at_unset(&display.0.path("umbriel-settings/output.toml"));
    let result = display.0.session.keep_trial(trial.id).await.unwrap();
    assert!(display.saved().contains("scale = 1.5"));
    assert_eq!(display.calls(), ["set scale 1.5", "unset scale"]);
    assert!(display.0.fake.copied().contains("scale = 1.5"));
    let path = ["output", NAME, "scale"].map(String::from).to_vec();
    assert_eq!(result.state.unwrap().undo, Some(UndoLabel::Settings(vec![path])));
    assert!(matches!(end(events).await, TrialEnd::Kept));
    assert!(!display.note());
}

#[tokio::test]
async fn a_failed_save_goes_back() {
    let display = Display::plain(LONG);
    let before = display.text();
    let trial = display.try_value("scale", json!(1.5)).await;
    display.0.fake.set_validate_any(problem("warning"));
    let error = display.0.session.keep_trial(trial.id).await.unwrap_err();
    assert_eq!(error.code, MessageCode::SaveRejected);
    assert_eq!(display.calls(), ["set scale 1.5", "unset scale"]);
    assert_eq!(display.text(), before);
}

#[tokio::test]
async fn keeping_too_late_is_refused() {
    let display = Display::plain(SHORT);
    let before = display.text();
    let events = display.0.session.trial_events();
    let trial = display.try_value("scale", json!(1.5)).await;
    end(events).await;
    assert_eq!(display.0.session.keep_trial(trial.id).await.unwrap_err().code, MessageCode::TrialOver);
    assert_eq!(display.0.session.revert_trial(trial.id).await.unwrap_err().code, MessageCode::TrialOver);
    assert_eq!(display.text(), before);
}

#[tokio::test]
async fn nothing_else_changes_during_a_trial() {
    let display = Display::plain(LONG);
    display.try_value("scale", json!(1.5)).await;
    let session = &display.0.session;
    let second = display.start("transform", Action::Set(json!("90"))).await.unwrap_err();
    let save = session.save(gap(1)).await.unwrap_err();
    let undo = session.undo().await.unwrap_err();
    let clear = session.clear_override(&setting("scale", Action::Reset).path).await.unwrap_err();
    let preview = session.preview(1, ImportChoice::Replace { displays: true }).await.unwrap_err();
    let apply = session.apply(1).await.unwrap_err();
    let export = session.export(ExportChoice::default(), "/nowhere/x".into()).await.unwrap_err();
    for error in [second, save, undo, clear, preview, apply, export] {
        assert_eq!(error.code, MessageCode::TrialRunning);
    }
    assert_eq!(display.calls(), ["set scale 1.5"]);
}

#[tokio::test]
async fn the_last_display_stays_on() {
    let display = Display::plain(LONG);
    let error = display.start("enabled", Action::Set(json!(false))).await.unwrap_err();
    assert_eq!(error.code, MessageCode::LastDisplay);
    assert!(display.calls().is_empty());
}

#[tokio::test]
async fn a_display_that_is_not_connected_needs_no_trial() {
    let display = Display::plain(LONG);
    display.0.fake.set_reply("outputs --json", "[]", "", 0);
    let start = display.start("scale", Action::Set(json!(1.5))).await.unwrap();
    assert!(matches!(start, TrialStart::Saved(_)));
    assert!(display.calls().is_empty());
    assert!(display.saved().contains("scale = 1.5"));
}

#[tokio::test]
async fn going_back_is_repeated_when_umbriel_does_not_answer() {
    let display = Display::plain(LONG);
    let trial = display.try_value("scale", json!(1.5)).await;
    display.0.fake.accept_overrides(2);
    display.0.session.revert_trial(trial.id).await.unwrap();
    assert_eq!(display.calls().len(), 1 + 3);
    assert!(!display.note());

    let trial = display.try_value("scale", json!(1.5)).await;
    display.0.fake.accept_overrides(5);
    let error = display.0.session.revert_trial(trial.id).await.unwrap_err();
    assert_eq!(error.code, MessageCode::TrialNotReverted);
    assert_eq!(error.params["path"], format!("output.{NAME}.scale"));
    assert!(display.note());
}

#[tokio::test]
async fn a_refused_value_leaves_nothing_behind() {
    let display = Display::plain(LONG);
    display.0.fake.accept_overrides(1);
    assert_eq!(display.start("scale", Action::Set(json!(1.5))).await.unwrap_err().code, MessageCode::UmbrielFailed);
    assert!(!display.note());
    display.try_value("scale", json!(1.5)).await;
}

#[tokio::test]
async fn a_killed_app_leaves_a_note() {
    let display = Display::plain(LONG);
    let trial = display.try_value("transform", json!("90")).await;
    assert!(display.note());
    // The running trial isn't a leftover.
    assert_eq!(display.0.session.leftover_trial().await, None);

    let used = json!({"base": {}, "effective": {}, "runtime_overrides": {"output": {NAME: {"transform": "90"}}}});
    display.0.fake.script("config dump", &format!("cat <<'END'\n{used}\nEND\n"));
    let restarted = display.0.another_session();
    assert_eq!(restarted.leftover_trial().await, Some(trial.subject));
    restarted.clear_leftover().await.unwrap();
    assert_eq!(display.calls()[1..], ["set transform \"normal\"", "unset transform"]);
    assert!(!display.note());
}

#[tokio::test]
async fn a_note_without_its_temporary_value_is_dropped() {
    let display = Display::plain(LONG);
    display.try_value("scale", json!(1.5)).await;
    // The fake reports no temporary values, like an Umbriel that was started again.
    let restarted = display.0.another_session();
    assert_eq!(restarted.leftover_trial().await, None);
    assert!(!display.note());
}

#[tokio::test]
async fn resetting_a_display_setting_counts_down_too() {
    let display = Display::new(SHORT, "transform = \"90\"\n", json!({}));
    let before = display.text();
    let events = display.0.session.trial_events();
    let start = display.start("transform", Action::Reset).await.unwrap();
    assert!(matches!(start, TrialStart::Trial(_)));
    assert_eq!(display.calls(), ["set transform \"normal\"", "unset transform"]);
    assert!(!display.text().contains("transform"));
    assert!(matches!(end(events).await, TrialEnd::TimedOut));
    assert_eq!(display.text(), before);

    let display = Display::new(LONG, "mode = \"1920x1080\"\n", json!({}));
    let TrialStart::Trial(trial) = display.start("mode", Action::Reset).await.unwrap() else { panic!() };
    assert_eq!(display.calls(), ["set mode \"2560x1440@60\"", "unset mode"]);
    display.0.session.keep_trial(trial.id).await.unwrap();
    assert!(!display.text().contains("mode"));
}

#[tokio::test]
async fn undoing_a_saved_rotation_turns_the_display_back() {
    let display = Display::plain(LONG);
    let before = display.text();
    let trial = display.try_value("transform", json!("90")).await;
    display.0.session.keep_trial(trial.id).await.unwrap();
    undone(&display).await;
    assert_eq!(display.text(), before);
    let calls = ["set transform \"90\"", "unset transform", "set transform \"normal\"", "unset transform"];
    assert_eq!(display.calls(), calls);
}

#[tokio::test]
async fn clearing_a_temporary_rotation_counts_down() {
    for keeps in [true, false] {
        let display = Display::new(LONG, "", json!({"output": {NAME: {"transform": "90"}}}));
        let path = setting("transform", Action::Reset).path;
        let TrialStart::Trial(trial) = display.0.session.clear_override(&path).await.unwrap() else { panic!() };
        assert_eq!(trial.subject, TrialSubject::Setting(path));
        assert_eq!(display.calls(), ["set transform \"normal\""]);
        assert!(display.note());
        let last = if keeps {
            display.0.session.keep_trial(trial.id).await.unwrap();
            "unset transform"
        } else {
            display.0.session.revert_trial(trial.id).await.unwrap();
            "set transform \"90\""
        };
        assert_eq!(display.calls()[1..], [last]);
        assert!(!display.note() && !display.text().contains("transform"));
    }
}

#[tokio::test]
async fn clearing_a_temporary_scale_shows_what_the_file_says() {
    let display = Display::new(LONG, "scale = 1.25\n", json!({"output": {NAME: {"scale": 2.0}}}));
    display.0.follow_everything();
    let dump = json!({"base": {"output": {NAME: {"scale": 1.25}}}, "effective": {}, "runtime_overrides": {"output": {NAME: {"scale": 2.0}}}});
    display.0.fake.script("config dump", &format!("cat <<'END'\n{dump}\nEND\n"));
    let start = display.0.session.clear_override(&setting("scale", Action::Reset).path).await.unwrap();
    assert!(matches!(start, TrialStart::Trial(_)));
    assert_eq!(display.calls(), ["set scale 1.25"]);
}

#[tokio::test]
async fn clearing_another_temporary_value_needs_no_countdown() {
    let display = Display::new(LONG, "", json!({"output": {NAME: {"vrr": "always"}}}));
    common::saved(display.0.session.clear_override(&setting("vrr", Action::Reset).path).await.unwrap());
    assert_eq!(display.calls(), ["unset vrr"]);
}

#[tokio::test]
async fn closing_the_app_goes_back() {
    let display = Display::plain(LONG);
    display.try_value("scale", json!(1.5)).await;
    display.0.session.end_trial().await;
    assert_eq!(display.calls(), ["set scale 1.5", "unset scale"]);
    assert!(!display.note());
    display.0.session.end_trial().await;
    assert_eq!(display.calls().len(), 2);
}

#[tokio::test]
async fn no_trial_while_saving_is_off() {
    let display = Display::plain(LONG);
    let reply = validation(&display.0.path("config.toml"), problem("error"));
    display.0.fake.set_reply(VALIDATE, &reply, "", 1);
    let error = display.start("scale", Action::Set(json!(1.5))).await.unwrap_err();
    assert_eq!(error.code, MessageCode::SaveDisabled);
    assert!(display.calls().is_empty());
}

#[tokio::test]
async fn other_settings_are_saved_at_once() {
    let display = Display::plain(LONG);
    for path in [vec!["output", NAME, "tearing"], vec!["layout", "center_focused"]] {
        // Whether Umbriel knows the setting doesn't matter here, only that nothing is tried.
        let result = display.0.session.start_trial(change(&path, Action::Set(json!(true)))).await;
        assert!(!matches!(result, Ok(TrialStart::Trial(_))));
    }
    assert!(display.calls().is_empty());
}

const ROTATED: &str = "transform = \"90\"\n";

#[tokio::test]
async fn a_reset_counts_down_even_when_the_settings_cannot_be_read() {
    let display = Display::new(SHORT, ROTATED, json!({}));
    let before = display.text();
    display.0.session.load().await.unwrap();
    display.0.unreadable_while("! grep -q transform general.toml");
    let events = display.0.session.trial_events();
    assert!(matches!(display.start("transform", Action::Reset).await.unwrap(), TrialStart::Trial(_)));
    assert!(matches!(end(events).await, TrialEnd::TimedOut));
    assert_eq!(display.text(), before);
}

#[tokio::test]
async fn keeping_counts_even_when_the_settings_cannot_be_read() {
    let display = Display::plain(LONG);
    let events = display.0.session.trial_events();
    let trial = display.try_value("scale", json!(1.5)).await;
    display.0.unreadable_while("[ -e umbriel-settings/output.toml ]");
    display.0.session.keep_trial(trial.id).await.unwrap();
    assert!(display.saved().contains("scale = 1.5"));
    assert!(matches!(end(events).await, TrialEnd::Kept));
}

#[tokio::test]
async fn a_reset_goes_back_even_when_its_file_was_edited() {
    let display = Display::new(SHORT, ROTATED, json!({}));
    let events = display.0.session.trial_events();
    display.start("transform", Action::Reset).await.unwrap();
    let edited = display.text() + "tearing = true\n";
    fs::write(display.0.path("general.toml"), &edited).unwrap();
    assert!(matches!(end(events).await, TrialEnd::TimedOut));
    assert_eq!(display.text(), edited + ROTATED);
    assert!(!display.note());
    // Nothing is left to undo.
    assert_eq!(display.0.session.undo().await.unwrap_err().code, MessageCode::NothingToUndo);
}

#[tokio::test]
async fn a_killed_app_can_take_back_a_reset() {
    let display = Display::new(LONG, ROTATED, json!({}));
    let before = display.text();
    display.start("transform", Action::Reset).await.unwrap();
    assert!(display.note());
    let restarted = display.0.another_session();
    assert_eq!(restarted.leftover_trial().await, Some(TrialSubject::Setting(setting("transform", Action::Reset).path)));
    restarted.clear_leftover().await.unwrap();
    assert_eq!(display.text(), before);
    assert!(!display.note());
}

#[tokio::test]
async fn a_kept_reset_leaves_no_note() {
    let display = Display::new(LONG, ROTATED, json!({}));
    let TrialStart::Trial(trial) = display.start("transform", Action::Reset).await.unwrap() else { panic!() };
    display.0.session.keep_trial(trial.id).await.unwrap();
    assert!(!display.note());
}

#[tokio::test]
async fn a_forgotten_leftover_is_not_offered_again() {
    let display = Display::new(LONG, ROTATED, json!({}));
    display.start("transform", Action::Reset).await.unwrap();
    // Not while the trial still needs it.
    display.0.session.forget_leftover().await;
    assert!(display.note());
    display.0.another_session().forget_leftover().await;
    assert!(!display.note());
    assert!(!display.text().contains("transform"));
}

#[tokio::test]
async fn displays_are_listed_with_their_modes() {
    let display = Display::plain(LONG);
    let output = json!([{
        "name": "DP-1", "config_name": null, "enabled": false, "transform": "normal",
        "make": "Acme", "model": "Wide 27", "serial": "",
        "modes": [
            { "width": 2560, "height": 1440, "refresh_mhz": 143855, "current": true, "preferred": true },
            { "width": 800, "height": 600, "refresh_mhz": 0, "current": false, "preferred": false },
        ],
    }]);
    display.0.fake.set_reply("outputs --json", &output.to_string(), "", 0);
    let displays = serde_json::to_value(display.0.session.displays().await.unwrap()).unwrap();
    let expected = json!([{
        "name": "DP-1", "config_name": null, "description": "Acme Wide 27 Unknown", "label": "Acme Wide 27",
        "modes": ["2560x1440@143.855", "800x600"], "mode": "2560x1440@143.855", "preferred_mode": "2560x1440@143.855",
        "enabled": false, "position": [0, 0], "scale": 1.0, "transform": "normal",
        "hdr_active": false, "can_hdr": null, "can_vrr": false,
    }]);
    assert_eq!(displays, expected);
}

const OUTPUTS: &str = include_str!("fixtures/outputs.json");
const COLOR: &str = include_str!("fixtures/color.json");

#[tokio::test]
async fn a_display_says_what_it_can_do() {
    let fake = FakeUmbriel::new().reply("outputs --json", OUTPUTS, "", 0).reply("color --json", COLOR, "", 0);
    let displays = fake.cli().displays().await.unwrap();
    let can: Vec<_> = displays.iter().map(|display| (display.can_hdr, display.can_vrr)).collect();
    assert_eq!(can, [(Some(true), true), (Some(false), false), (None, true)]);
    let first = &displays[0];
    assert_eq!((first.position, first.scale, first.hdr_active), ([1200, 240], 1.5, true));
    assert_eq!((first.label.as_str(), first.mode.as_deref()), ("Acme Vista 27", Some("3840x2160@143.999")));
}

#[tokio::test]
async fn displays_without_color_facts() {
    let fake = FakeUmbriel::new().reply("outputs --json", OUTPUTS, "", 0).reply("color --json", "", "error", 1);
    let displays = fake.cli().displays().await.unwrap();
    assert!(displays.len() == 3 && displays.iter().all(|display| display.can_hdr.is_none()));
}

#[tokio::test]
async fn a_display_that_is_off_and_says_nothing_about_itself() {
    let fake = FakeUmbriel::new().reply("outputs --json", OUTPUTS, "", 0);
    let display = fake.cli().displays().await.unwrap().remove(2);
    assert!(!display.enabled);
    // Its preferred mode, since none is in use.
    assert_eq!((display.mode.as_deref(), display.label.as_str()), (Some("2880x1800@120"), "eDP-1"));
}

/// Imports a config that says this about the display.
async fn import(display: &Display, config: &str) -> Result<TrialStart, AppMessage> {
    display.0.follow_everything();
    let manifest = Manifest {
        format: FORMAT,
        app_version: String::new(),
        umbriel_version: String::new(),
        created: String::new(),
        left_out: Vec::new(),
    };
    let text = format!("[output.\"{NAME}\"]\nvrr = \"on\"\n{config}");
    let path = display.0.home.path().join("export.tar.gz");
    archive::write(&path, &Archive { manifest, files: [("config.toml".to_string(), text)].into() }).unwrap();
    let session = &display.0.session;
    let offer = session.open_source(Source::File { path: path.display().to_string() }).await?;
    let preview = session.preview(offer.id, ImportChoice::Replace { displays: true }).await?;
    session.apply(preview.id).await
}

async fn try_import(display: &Display, config: &str) -> Trial {
    match import(display, config).await.unwrap() {
        TrialStart::Trial(trial) => trial,
        TrialStart::Saved(_) => panic!("saved without a trial"),
    }
}

#[tokio::test]
async fn an_import_goes_back_when_nobody_answers() {
    let display = Display::plain(SHORT);
    let before = display.text();
    let events = display.0.session.trial_events();
    let trial = try_import(&display, "transform = \"90\"\nscale = 1.5\n").await;
    assert_eq!(trial.subject, TrialSubject::Import);
    assert!(display.note() && display.0.read("config.toml").contains("scale"));
    assert!(matches!(end(events).await, TrialEnd::TimedOut));
    assert_eq!((display.0.read("config.toml"), display.text()), (MAIN.into(), before));
    // Umbriel would leave the display rotated.
    assert_eq!(display.calls(), ["set transform \"normal\"", "unset transform"]);
    assert!(!display.note());
    assert_eq!(display.0.session.undo().await.unwrap_err().code, MessageCode::NothingToUndo);
}

#[tokio::test]
async fn a_kept_import_can_be_undone() {
    let display = Display::plain(LONG);
    let events = display.0.session.trial_events();
    let trial = try_import(&display, ROTATED).await;
    let state = display.0.session.keep_trial(trial.id).await.unwrap().state.unwrap();
    assert_eq!(state.undo, Some(UndoLabel::Import));
    assert!(matches!(end(events).await, TrialEnd::Kept));
    assert!(!display.note() && display.calls().is_empty());
    let trial = undone(&display).await;
    let state = display.0.session.keep_trial(trial.id).await.unwrap().state.unwrap();
    assert_eq!((state.undo, display.0.read("config.toml")), (None, MAIN.into()));
    assert_eq!(display.calls(), ["set transform \"normal\"", "unset transform"]);
}

#[tokio::test]
async fn rotation_returns_to_normal_when_the_import_has_none() {
    let display = Display::new(LONG, ROTATED, json!({}));
    let trial = try_import(&display, "").await;
    let calls = ["set transform \"normal\"", "unset transform"];
    assert_eq!(display.calls(), calls);
    display.0.session.revert_trial(trial.id).await.unwrap();
    // The file sets it again.
    assert_eq!(display.calls(), calls);
    assert!(display.text().contains("transform"));
}

#[tokio::test]
async fn a_killed_app_offers_to_go_back() {
    let display = Display::plain(LONG);
    let before = display.text();
    try_import(&display, ROTATED).await;
    let restarted = display.0.another_session();
    assert_eq!(restarted.leftover_trial().await, Some(TrialSubject::Import));
    restarted.clear_leftover().await.unwrap();
    assert_eq!((display.0.read("config.toml"), display.text()), (MAIN.into(), before));
    assert_eq!(display.calls(), ["set transform \"normal\"", "unset transform"]);
    assert!(!display.note());
    assert_eq!(restarted.leftover_trial().await, None);
}

#[tokio::test]
async fn a_killed_app_does_not_offer_to_overwrite_an_edit() {
    let display = Display::plain(LONG);
    try_import(&display, ROTATED).await;
    fs::write(display.0.path("config.toml"), "# mine\n").unwrap();
    assert_eq!(display.0.another_session().leftover_trial().await, None);
    assert!(!display.note());
}

#[tokio::test]
async fn a_file_edited_during_the_countdown_is_not_overwritten() {
    let display = Display::new(SHORT, "scale = 2.0\n", json!({}));
    let events = display.0.session.trial_events();
    try_import(&display, "transform = \"90\"\nscale = 1.5\n").await;
    let edited = display.0.read("config.toml") + "# mine\n";
    fs::write(display.0.path("config.toml"), &edited).unwrap();
    let TrialEnd::Failed(error) = end(events).await else { panic!() };
    assert_eq!(error.code, MessageCode::UndoFileChanged);
    assert_eq!(display.0.read("config.toml"), edited);
    // At least the display is as it was, for now.
    assert_eq!(display.calls(), ["set scale 2.0", "set transform \"normal\""]);
    assert!(display.note());
}

#[tokio::test]
async fn an_import_without_display_changes_has_no_countdown() {
    let display = Display::new(LONG, ROTATED, json!({}));
    assert!(matches!(import(&display, ROTATED).await.unwrap(), TrialStart::Saved(_)));
    assert!(display.calls().is_empty() && !display.note());
}

#[tokio::test]
async fn an_import_goes_back_when_the_display_can_not_be_set() {
    let display = Display::new(LONG, ROTATED, json!({}));
    let before = display.text();
    // All attempts for the display, and then it works again.
    display.0.fake.accept_overrides(5);
    assert!(import(&display, "").await.is_err());
    assert_eq!((display.0.read("config.toml"), display.text()), (MAIN.into(), before));
    assert!(!display.note());
    assert_eq!(display.0.session.undo().await.unwrap_err().code, MessageCode::NothingToUndo);
}

/// Takes back the last save, which changes a display.
async fn undone(display: &Display) -> Trial {
    match display.0.session.undo().await.unwrap() {
        TrialStart::Trial(trial) => trial,
        TrialStart::Saved(_) => panic!("undone without a trial"),
    }
}

/// A session in which the display was rotated and kept so.
async fn kept_rotation(trial: Duration) -> Display {
    let display = Display::plain(trial);
    display.0.follow_everything();
    let trial = display.try_value("transform", json!("90")).await;
    display.0.session.keep_trial(trial.id).await.unwrap();
    display
}

#[tokio::test]
async fn undoing_a_kept_rotation_needs_the_countdown() {
    let display = kept_rotation(SHORT).await;
    let (rotated, own) = (display.text(), display.saved());
    assert!(own.contains("transform"));
    for _ in 0..2 {
        let events = display.0.session.trial_events();
        assert_eq!(undone(&display).await.subject, TrialSubject::Undo);
        assert!(display.note() && !display.0.path("umbriel-settings/output.toml").exists());
        assert!(matches!(end(events).await, TrialEnd::TimedOut));
        assert_eq!((display.text(), display.saved()), (rotated.clone(), own.clone()));
        assert!(!display.note());
    }
    let state = display.0.session.load().await.unwrap();
    assert!(matches!(state.undo, Some(UndoLabel::Settings(_))));
}

#[tokio::test]
async fn going_back_from_an_undo_shows_the_display_as_it_was() {
    // Nothing sets the rotation in the file as it is now, so going back has to set it.
    let display = Display::new(LONG, "transform = \"90\"\n", json!({}));
    let before = display.text();
    let TrialStart::Trial(trial) = display.start("transform", Action::Reset).await.unwrap() else { panic!() };
    display.0.session.keep_trial(trial.id).await.unwrap();
    let trial = undone(&display).await;
    assert_eq!(display.text(), before);
    let calls = display.calls().len();
    display.0.session.revert_trial(trial.id).await.unwrap();
    assert!(!display.text().contains("transform"));
    assert_eq!(display.calls()[calls..], ["set transform \"normal\"", "unset transform"]);
}

#[tokio::test]
async fn keeping_an_undo() {
    let display = Display::plain(LONG);
    display.0.follow_everything();
    display.0.save(gap(5)).await.unwrap();
    let trial = display.try_value("transform", json!("90")).await;
    display.0.session.keep_trial(trial.id).await.unwrap();
    let trial = undone(&display).await;
    let state = display.0.session.keep_trial(trial.id).await.unwrap().state.unwrap();
    assert_eq!(state.undo, Some(UndoLabel::Settings(gap(5).into_iter().map(|change| change.path).collect())));
    assert!(!display.note());
    let state = common::saved(display.0.session.undo().await.unwrap()).state.unwrap();
    assert_eq!(state.undo, None);
}

#[tokio::test]
async fn undoing_a_display_that_is_not_connected_saves_at_once() {
    let display = Display::plain(LONG);
    let change = change(&["output", "Other", "transform"], Action::Set(json!("90")));
    common::saved(display.0.session.start_trial(change).await.unwrap());
    common::saved(display.0.session.undo().await.unwrap());
}

#[tokio::test]
async fn a_killed_app_during_an_undo() {
    let display = kept_rotation(LONG).await;
    let own = display.saved();
    undone(&display).await;
    let restarted = display.0.another_session();
    assert_eq!(restarted.leftover_trial().await, Some(TrialSubject::Undo));
    restarted.clear_leftover().await.unwrap();
    assert_eq!(display.saved(), own);
    assert!(!display.note());
}

#[tokio::test]
async fn old_notes_still_work() {
    let display = Display::new(LONG, "", json!({"output": {NAME: {"scale": 1.5}}}));
    let path = json!(["output", NAME, "scale"]);
    let value = json!({"kind": "value", "path": path, "tried": "1.5", "earlier": null, "live": null});
    let file = json!({"path": display.0.path("general.toml"), "before": display.text() + "scale = 2.0\n", "after": display.text()});
    let reset = json!({"kind": "reset", "path": path, "old": 2.0, "files": [file]});
    for note in [value, reset] {
        fs::create_dir_all(display.0.home.path().join("state")).unwrap();
        fs::write(display.0.home.path().join("state/trial.json"), note.to_string()).unwrap();
        let session = display.0.another_session();
        assert_eq!(session.leftover_trial().await, Some(TrialSubject::Setting(setting("scale", Action::Reset).path)));
        session.clear_leftover().await.unwrap();
    }
    assert!(display.text().contains("scale = 2.0"));
}

const FIRST: &str = "Acme Vista 27 A1";
const SECOND: &str = "Nova Office 24 B2";

/// Two displays that are on and one that is off. general.toml sets the scale of the first.
fn three(trial: Duration, overrides: Value) -> Setup {
    let setup = Setup::with_trials_of(trial, |fake| fake.reply("outputs --json", OUTPUTS, "", 0));
    let first = json!({"scale": 1.5});
    let dump =
        json!({"base": {"output": {FIRST: first}}, "effective": {"output": {FIRST: first}}, "runtime_overrides": overrides});
    setup.fake.script("config dump", &format!("cat <<'END'\n{dump}\nEND\n"));
    setup.fake.accept_overrides(0);
    fs::write(setup.path("general.toml"), format!("[output.\"{FIRST}\"]\nscale = 1.5\n")).unwrap();
    setup
}

fn of(name: &str, key: &str, value: Value) -> Change {
    let action = if value.is_null() { Action::Reset } else { Action::Set(value) };
    change(&["output", name, key], action)
}

fn both() -> DisplayTrial {
    let changes = vec![
        of(FIRST, "scale", json!(2.0)),
        of(FIRST, "position", json!([1200, 0])),
        of(SECOND, "transform", json!("270")),
    ];
    DisplayTrial { changes, places: vec![] }
}

async fn try_displays(setup: &Setup, trial: DisplayTrial) -> Trial {
    match setup.session.try_displays(trial).await.unwrap() {
        TrialStart::Trial(trial) => trial,
        TrialStart::Saved(_) => panic!("saved without a trial"),
    }
}

/// A `config set output` call as JSON.
fn table(call: &str) -> Value {
    let text = call.strip_prefix("set output ").unwrap_or_else(|| panic!("not a table: {call}"));
    let table: toml_edit::DocumentMut = format!("t = {text}").parse().unwrap();
    umbriel_settings_lib::config_tree::value_json(table["t"].as_value().unwrap())
}

#[tokio::test]
async fn several_displays_are_tried_in_one_step() {
    let setup = three(LONG, json!({}));
    let before = setup.read("general.toml");
    let trial = try_displays(&setup, both()).await;
    assert_eq!(trial.subject, TrialSubject::Displays);
    let calls = setup.fake.overrides();
    assert_eq!(calls.len(), 1);
    let expected = json!({FIRST: {"scale": 2.0, "position": [1200, 0]}, SECOND: {"transform": "270"}});
    assert_eq!(table(&calls[0]), expected);
    assert_eq!((setup.read("general.toml"), setup.read("config.toml")), (before, MAIN.into()));
    assert!(!setup.path("umbriel-settings").exists());
}

#[tokio::test]
async fn keep_saves_all_displays_as_one_step() {
    let setup = three(LONG, json!({}));
    let trial = try_displays(&setup, both()).await;
    let state = setup.session.keep_trial(trial.id).await.unwrap().state.unwrap();
    assert!(setup.read("general.toml").contains("scale = 2.0"));
    let own = setup.read("umbriel-settings/output.toml");
    assert!(own.contains("position = [1200, 0]") && own.contains("transform = \"270\""), "{own}");
    let calls = setup.fake.overrides();
    let cleared: Vec<_> = calls[1..].iter().map(|call| call.replace('"', "")).collect();
    let names = [format!("{FIRST}.scale"), format!("{FIRST}.position"), format!("{SECOND}.transform")];
    assert_eq!(cleared, names.map(|name| format!("unset output.{name}")));
    let paths = both().changes.into_iter().map(|change| change.path).collect();
    assert_eq!(state.undo, Some(UndoLabel::Settings(paths)));
    assert!(!setup.home.path().join("state/trial.json").exists());
}

#[tokio::test]
async fn time_up_brings_all_displays_back() {
    let setup = three(SHORT, json!({"output": {FIRST: {"position": [7, 7]}, SECOND: {"tearing": true}}}));
    let events = setup.session.trial_events();
    try_displays(&setup, both()).await;
    assert!(matches!(end(events).await, TrialEnd::TimedOut));
    let calls = setup.fake.overrides();
    // The old look in one step. The first display had an earlier temporary position, which stays.
    let old = json!({FIRST: {"scale": 1.5, "position": [7, 7]}, SECOND: {"transform": "90"}});
    assert_eq!(table(&calls[1]), old);
    let cleared: Vec<_> = calls[2..].iter().map(|call| call.replace('"', "")).collect();
    assert_eq!(cleared, [format!("unset output.{FIRST}.scale"), format!("unset output.{SECOND}.transform")]);
}

#[tokio::test]
async fn a_refused_display_value_leaves_nothing_behind() {
    let setup = three(LONG, json!({}));
    let mut trial = both();
    trial.changes[0] = of(FIRST, "scale", json!("big"));
    let error = setup.session.try_displays(trial).await.unwrap_err();
    assert_eq!(error.code, MessageCode::SaveBadValue);
    assert_eq!(setup.fake.overrides().len(), 0);
    assert!(!setup.home.path().join("state/trial.json").exists());
    try_displays(&setup, both()).await;
}

#[tokio::test]
async fn only_what_the_page_collects_can_be_tried_together() {
    let setup = three(LONG, json!({}));
    let trial = DisplayTrial { changes: vec![of(FIRST, "vrr", json!("always"))], places: vec![] };
    assert!(setup.session.try_displays(trial).await.is_err());
    assert_eq!(setup.fake.overrides().len(), 0);
}

#[tokio::test]
async fn the_last_displays_cannot_be_turned_off_together() {
    let setup = three(LONG, json!({}));
    let mut changes = vec![of(FIRST, "enabled", json!(false)), of(SECOND, "enabled", json!(false))];
    let trial = DisplayTrial { changes: changes.clone(), places: vec![] };
    assert_eq!(setup.session.try_displays(trial).await.unwrap_err().code, MessageCode::LastDisplay);
    assert_eq!(setup.fake.overrides().len(), 0);
    // Fine when the third one takes over.
    changes.push(of("eDP-1", "enabled", json!(true)));
    try_displays(&setup, DisplayTrial { changes, places: vec![] }).await;
}

#[tokio::test]
async fn a_killed_app_offers_to_bring_the_displays_back() {
    let setup = three(LONG, json!({}));
    try_displays(&setup, both()).await;
    let session = setup.another_session();
    let used = json!({"output": {FIRST: {"scale": 2.0, "position": [1200, 0]}, SECOND: {"transform": "270"}}});
    let dump = json!({"base": {}, "effective": {}, "runtime_overrides": used});
    setup.fake.script("config dump", &format!("cat <<'END'\n{dump}\nEND\n"));
    assert_eq!(session.leftover_trial().await, Some(TrialSubject::Displays));
    session.clear_leftover().await.unwrap();
    let old = json!({FIRST: {"scale": 1.5, "position": [1200, 240]}, SECOND: {"transform": "90"}});
    assert_eq!(table(&setup.fake.overrides()[1]), old);
    assert_eq!(session.leftover_trial().await, None);
}

#[tokio::test]
async fn a_restarted_umbriel_leaves_nothing_to_offer() {
    let setup = three(LONG, json!({}));
    try_displays(&setup, both()).await;
    assert_eq!(setup.another_session().leftover_trial().await, None);
    assert!(!setup.home.path().join("state/trial.json").exists());
}

#[tokio::test]
async fn a_display_unplugged_during_the_trial() {
    let setup = three(LONG, json!({}));
    let trial = try_displays(&setup, both()).await;
    setup.fake.set_reply("outputs --json", "[]", "", 0);
    setup.session.revert_trial(trial.id).await.unwrap();
    assert_eq!(setup.fake.overrides().len(), 5);
}

#[tokio::test]
async fn a_reset_is_tried_as_what_umbriel_would_use() {
    let setup = three(LONG, json!({}));
    fs::write(setup.path("general.toml"), format!("[output.\"{FIRST}\"]\nposition = [1200, 240]\nscale = 1.5\n")).unwrap();
    let changes = ["position", "scale", "mode"].map(|key| of(FIRST, key, Value::Null)).to_vec();
    let trial = DisplayTrial { changes, places: vec![(FIRST.into(), [0, 0])] };
    let trial = try_displays(&setup, trial).await;
    let expected = json!({FIRST: {"position": [0, 0], "scale": 1.0, "mode": "3840x2160@143.999"}});
    assert_eq!(table(&setup.fake.overrides()[0]), expected);
    setup.session.keep_trial(trial.id).await.unwrap();
    let text = setup.read("general.toml");
    assert!(!text.contains("position") && !text.contains("scale"), "{text}");
}

#[tokio::test]
async fn automatic_displays_are_tried_where_they_will_be() {
    let setup = three(LONG, json!({}));
    let config = format!("[output.\"{FIRST}\"]\nposition = [1200, 240]\n");
    fs::write(setup.path("general.toml"), &config).unwrap();
    let places = vec![(FIRST.into(), [0, 0]), (SECOND.into(), [2560, 0])];
    let trial = DisplayTrial { changes: vec![of(FIRST, "position", Value::Null)], places };
    let trial = try_displays(&setup, trial).await;
    let expected = json!({FIRST: {"position": [0, 0]}, SECOND: {"position": [2560, 0]}});
    assert_eq!(table(&setup.fake.overrides()[0]), expected);
    setup.session.keep_trial(trial.id).await.unwrap();
    // Both temporary positions are gone, and only the reset is saved.
    assert_eq!(setup.fake.overrides().len(), 3);
    assert!(!setup.read("general.toml").contains("position"));
}

#[tokio::test]
async fn a_display_that_was_off_goes_off_again() {
    let setup = three(LONG, json!({}));
    let changes = vec![of("eDP-1", "enabled", json!(true)), of("eDP-1", "position", json!([3760, 0]))];
    let trial = try_displays(&setup, DisplayTrial { changes, places: vec![] }).await;
    setup.session.revert_trial(trial.id).await.unwrap();
    let calls = setup.fake.overrides();
    assert_eq!(table(&calls[1])["eDP-1"]["enabled"], json!(false));
    assert_eq!(calls.len(), 4);
}
