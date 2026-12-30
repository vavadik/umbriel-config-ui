mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use common::SCHEMA;
use common::setup::{GENERAL, MAIN, Setup, VALIDATE, change, gap, problem, radius, validation};
use serde_json::{Value, json};
use umbriel_settings_lib::message::MessageCode;
use umbriel_settings_lib::save::Action;
use umbriel_settings_lib::session::UndoLabel;

#[tokio::test]
async fn a_save_writes_the_file_and_returns_the_new_state() {
    let setup = Setup::new();
    let state = setup.session.load().await.unwrap();
    assert!(state.can_save);
    assert_eq!(state.undo, None);
    let result = setup.save(radius(20)).await.unwrap();
    assert!(result.applied);
    assert_eq!(result.state.as_ref().unwrap().values["appearance"]["corner_radius"], 20);
    assert_eq!(
        result.state.unwrap().undo,
        Some(UndoLabel::Settings(vec![vec!["appearance".into(), "corner_radius".into()]]))
    );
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
        let result = common::saved(setup.session.undo().await.unwrap());
        assert!(result.applied);
        assert_eq!(result.state.as_ref().unwrap().values["appearance"]["corner_radius"], expected);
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
    assert!(result.state.unwrap().undo.is_some());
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
    assert_eq!(result.state.unwrap().undo, None);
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

#[tokio::test]
async fn a_save_counts_even_when_the_settings_cannot_be_read_afterwards() {
    let setup = Setup::new();
    setup.session.load().await.unwrap();
    setup.unreadable_while("grep -q '= 20' general.toml");
    let result = setup.save(radius(20)).await.unwrap();
    assert!(result.applied && result.state.is_none());
    assert_eq!(setup.read("general.toml"), GENERAL.replace("= 10", "= 20"));
    // Nothing is loaded now, so any event may matter.
    assert!(setup.session.changed_on_disk().await);
}

#[tokio::test]
async fn an_undo_counts_even_when_the_settings_cannot_be_read_afterwards() {
    let setup = Setup::new();
    setup.save(radius(20)).await.unwrap();
    setup.save(radius(21)).await.unwrap();
    setup.unreadable_while("grep -q '= 20' general.toml");
    assert!(common::saved(setup.session.undo().await.unwrap()).applied);
    assert_eq!(setup.read("general.toml"), GENERAL.replace("= 10", "= 20"));
}

#[tokio::test]
async fn old_settings_of_the_app_never_come_back_by_themselves() {
    let setup = Setup::new();
    let write = |name: &str, text: &str| fs::write(setup.path("umbriel-settings").join(name), text).unwrap();
    fs::create_dir(setup.path("umbriel-settings")).unwrap();
    write("index.toml", "include.files = [\"appearance.toml\"]\n");
    write("appearance.toml", "[appearance]\nborder_width = 9\n");
    let error = setup.save(gap(1)).await.unwrap_err();
    assert_eq!(error.code, MessageCode::SaveOldSettings);
    assert!(error.params["file"].ends_with("umbriel-settings/appearance.toml"));
    assert_eq!(setup.read("config.toml"), MAIN);
    assert!(!setup.path("umbriel-settings/layout.toml").exists());

    // The setting being saved may be there already.
    write("appearance.toml", "");
    write("layout.toml", "[layout]\ngap = 3\n");
    assert!(setup.save(gap(1)).await.unwrap().applied);
}

#[tokio::test]
async fn an_unreadable_file_of_the_app_is_not_replaced() {
    let setup = Setup::new();
    fs::create_dir(setup.path("umbriel-settings")).unwrap();
    let file = setup.path("umbriel-settings/layout.toml");
    fs::write(&file, b"# caf\xe9\n").unwrap();
    let error = setup.save(gap(1)).await.unwrap_err();
    assert_eq!(error.code, MessageCode::ConfigUnreadable);
    assert_eq!(fs::read(&file).unwrap(), b"# caf\xe9\n");
}

#[tokio::test]
async fn copies_are_private() {
    let setup = Setup::new();
    setup.save(radius(20)).await.unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let backup = setup.backups().remove(0);
    assert_eq!(mode(&backup), 0o700);
    for copy in fs::read_dir(&backup).unwrap() {
        assert_eq!(mode(&copy.unwrap().path()), 0o600);
    }
    assert_eq!(mode(&setup.fake.staged_path(".umbriel-settings-staged-general.toml")), 0o600);
}
