mod common;

use std::time::{Duration, Instant};

use common::{FakeUmbriel, NO_SOCKET, SCHEMA};
use serde_json::json;
use umbriel_settings_lib::message::MessageCode;
use umbriel_settings_lib::umbriel::UmbrielCli;

#[tokio::test]
async fn schema_parses_the_saved_copy() {
    let fake = FakeUmbriel::new().reply("config schema --json", SCHEMA, "", 0);
    let schema = fake.cli().schema().await.unwrap();

    assert_eq!(schema.version, "1.1.0");
    assert_eq!(schema.options.len(), 799);
    let border = schema.options.iter().find(|o| o.path == "appearance.border_width").unwrap();
    assert_eq!(border.kind, "int");
    assert_eq!((border.min, border.max), (Some(0.0), Some(100.0)));
    assert_eq!(border.default, Some(json!(2)));
}

#[tokio::test]
async fn schema_keeps_unknown_types() {
    let reply = r#"{"version":"9","revision":null,"options":[{"path":"a.b","type":"quaternion","new_field":1}]}"#;
    let fake = FakeUmbriel::new().reply("config schema --json", reply, "", 0);
    let schema = fake.cli().schema().await.unwrap();

    assert_eq!(schema.options[0].kind, "quaternion");
}

#[tokio::test]
async fn validate_reads_json_despite_exit_1() {
    let reply = r#"{"diagnostics":[{"column":5,"file":"/c/config.toml","line":4,"message":"unknown key a","severity":"warning"}],"path":"/c/config.toml","valid":false}"#;
    let fake = FakeUmbriel::new().reply("config validate --json", reply, "", 1);
    let validation = fake.cli().validate().await.unwrap();

    assert!(!validation.valid);
    assert_eq!(validation.diagnostics.len(), 1);
    assert_eq!(validation.diagnostics[0].line, Some(4));
}

#[tokio::test]
async fn dump_without_compositor() {
    let stale = "error: cannot connect to umbriel socket (is the compositor running?)\n";
    for stderr in [NO_SOCKET, stale] {
        let fake = FakeUmbriel::new().reply("config dump", "", stderr, 1);
        let error = fake.cli().dump().await.unwrap_err();
        assert_eq!(error.code, MessageCode::UmbrielNotRunning);
    }
}

#[tokio::test]
async fn missing_program() {
    let cli = UmbrielCli::new("/nonexistent/umbriel", Duration::from_secs(1));
    assert_eq!(cli.schema().await.unwrap_err().code, MessageCode::UmbrielNotInstalled);
}

#[tokio::test]
async fn hanging_command_is_stopped() {
    let fake = FakeUmbriel::new().hang("config dump");
    let cli = UmbrielCli::new(fake.path(), Duration::from_millis(200));
    let started = Instant::now();
    let error = cli.dump().await.unwrap_err();

    assert_eq!(error.code, MessageCode::UmbrielTimedOut);
    assert!(started.elapsed() < Duration::from_secs(1));
    fake.assert_stopped().await;
}

#[tokio::test]
async fn invalid_json() {
    let fake = FakeUmbriel::new().reply("config schema --json", "not json", "", 0);
    let error = fake.cli().schema().await.unwrap_err();

    assert_eq!(error.code, MessageCode::UmbrielBadOutput);
    assert_eq!(error.params["command"], "config schema --json");
}

#[tokio::test]
async fn other_failures_keep_the_reason() {
    let fake = FakeUmbriel::new().reply("config dump", "", "error: something odd\n", 2);
    let error = fake.cli().dump().await.unwrap_err();

    assert_eq!(error.code, MessageCode::UmbrielFailed);
    assert_eq!(error.params["detail"], "error: something odd");
}

#[tokio::test]
async fn compositor_that_does_not_answer() {
    // The command gives up on its own after two seconds, with this text.
    let fake = FakeUmbriel::new().reply("config dump", "", "error: malformed response\n", 1);
    assert_eq!(fake.cli().dump().await.unwrap_err().code, MessageCode::UmbrielTimedOut);
}

#[tokio::test]
async fn windows_are_listed_without_what_umbriel_leaves_out() {
    let fake = FakeUmbriel::new();
    let windows = r#"[
        {"id": "1", "app_id": "a", "title": "T", "parent": "", "scratchpad": "", "floating": true, "w": 5},
        {"id": "2", "parent": "1", "scratchpad": "notes", "xdg_tag": null}
    ]"#;
    fake.set_reply("windows --json", windows, "", 0);
    let windows = serde_json::to_value(fake.cli().windows().await.unwrap()).unwrap();
    assert_eq!(windows[0]["app_id"], "a");
    assert_eq!(windows[0]["floating"], true);
    assert_eq!((&windows[0]["dialog"], &windows[0]["scratchpad"]), (&false.into(), &false.into()));
    assert_eq!((&windows[1]["dialog"], &windows[1]["scratchpad"]), (&true.into(), &true.into()));
    assert_eq!(windows[1]["app_id"], serde_json::Value::Null);
}
