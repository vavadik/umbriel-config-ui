use std::fs;

use umbriel_settings_lib::message::MessageCode;
use umbriel_settings_lib::settings::{AppSettings, SmoothScrolling, load, save, settings_path, smooth_scrolling};

#[test]
fn smooth_scrolling_is_off_without_a_file() {
    let folder = tempfile::tempdir().unwrap();
    assert!(!load(&folder.path().join("none.json")).smooth_scrolling);
}

#[test]
fn a_saved_choice_is_read_back() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("new/folder/settings.json");
    save(&path, &AppSettings { smooth_scrolling: true }).unwrap();
    assert!(load(&path).smooth_scrolling);
    save(&path, &AppSettings { smooth_scrolling: false }).unwrap();
    assert!(!load(&path).smooth_scrolling);
}

#[test]
fn a_damaged_file_means_defaults() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    for text in ["", "{", "[]", "{}", r#"{"later_option": 1}"#] {
        fs::write(&path, text).unwrap();
        assert_eq!(load(&path), AppSettings::default(), "{text}");
    }
}

#[test]
fn failing_to_save_says_where() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("file"), "").unwrap();
    let error = save(&folder.path().join("file/settings.json"), &AppSettings::default()).unwrap_err();
    assert_eq!(error.code, MessageCode::SettingsNotSaved);
    assert!(error.params["file"].ends_with("file/settings.json"));
}

#[test]
fn settings_live_beside_the_umbriel_folder() {
    let path = |config: &str| {
        let env = |name: &str| match name {
            "XDG_CONFIG_HOME" => Some(config.to_string()),
            "HOME" => Some("/home/me".to_string()),
            _ => None,
        };
        settings_path(&env).unwrap().display().to_string()
    };
    assert_eq!(path("/cfg"), "/cfg/umbriel-settings/settings.json");
    assert_eq!(path(""), "/home/me/.config/umbriel-settings/settings.json");
}

#[test]
fn the_saved_choice_applies_at_start() {
    for saved in [true, false] {
        let expected = SmoothScrolling { saved, active: saved, fixed: false };
        assert_eq!(smooth_scrolling(saved, None, false), expected);
        // After a restart from inside the app, the variable is left over from the old choice.
        assert_eq!(smooth_scrolling(saved, Some("1"), true), expected);
    }
}

#[test]
fn a_variable_set_by_the_user_wins() {
    assert_eq!(smooth_scrolling(false, Some("1"), false), SmoothScrolling { saved: false, active: true, fixed: true });
    assert_eq!(smooth_scrolling(true, Some("0"), false), SmoothScrolling { saved: true, active: false, fixed: true });
}
