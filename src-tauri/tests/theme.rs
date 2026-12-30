mod common;

use std::time::Duration;

use common::FakeUmbriel;
use serde_json::json;
use tokio::sync::mpsc;
use umbriel_settings_lib::subscribe::watch_displays;
use umbriel_settings_lib::theme::{parse_theme_event, watch_theme};

const EVENT: &str = r##"{"data":{"accent_primary":"#7AA3FFFF","accent_secondary":"#F5C96BFF","backdrop":"#000000FF","background":"#141419FF","border":{"focused":"#7AA3FFFF"},"corner_radius":10,"error":"#FF6B6BFF","text_muted":"#8A8A92FF","text_primary":"#E8E8EAFF","warning":"#F5C96BFF"},"event":"theme"}"##;

#[test]
fn parses_a_real_event() {
    let theme = parse_theme_event(EVENT).unwrap();
    assert_eq!(theme.accent_primary, "#7AA3FFFF");
    assert_eq!(theme.background, "#141419FF");
    assert_eq!(theme.corner_radius, 10);
}

#[test]
fn ignores_other_lines() {
    for line in ["", "not json", r#"{"event":"overview","data":{"open":true}}"#, r##"{"event":"theme","data":{"background":"#000000FF"}}"##] {
        assert!(parse_theme_event(line).is_none(), "{line}");
    }
    assert!(parse_theme_event(&EVENT.replace("\"theme\"", "\"other\"")).is_none());
}

async fn receive(fake: &FakeUmbriel, count: usize) -> usize {
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let watcher = tokio::spawn(watch_theme(fake.path(), Duration::from_millis(10), move |theme| {
        let _ = sender.send(theme);
    }));
    let mut received = 0;
    while received < count {
        match tokio::time::timeout(Duration::from_secs(1), receiver.recv()).await {
            Ok(Some(_)) => received += 1,
            _ => break,
        }
    }
    watcher.abort();
    received
}

#[tokio::test]
async fn reconnects_after_the_stream_ends() {
    let fake = FakeUmbriel::new().stream("subscribe theme", &["noise", EVENT], true);
    assert_eq!(receive(&fake, 2).await, 2);
    assert!(fake.calls() >= 2);
}

#[tokio::test]
async fn delivers_updates_while_the_stream_stays_open() {
    let fake = FakeUmbriel::new().stream("subscribe theme", &[EVENT, EVENT], false);
    assert_eq!(receive(&fake, 2).await, 2);
    assert_eq!(fake.calls(), 1);
}

#[tokio::test]
async fn changed_displays_are_announced() {
    let event = |scale: f64, workspace: &str| {
        let output = json!({"name": "DP-1", "config_name": null, "enabled": true, "transform": "normal", "scale": scale, "active_workspace": workspace});
        json!({"event": "outputs", "data": [output]}).to_string()
    };
    let lines = [event(1.0, "a"), "noise".into(), event(1.0, "b"), event(2.0, "b")];
    let lines = lines.each_ref().map(String::as_str);
    let fake = FakeUmbriel::new().stream("subscribe outputs", &lines, true);
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let on_change = move || sender.send(()).unwrap_or_default();
    let watcher = tokio::spawn(watch_displays(fake.path(), Duration::from_millis(50), on_change));
    // The third one comes from a second subscription.
    for _ in 0..3 {
        tokio::time::timeout(Duration::from_secs(1), receiver.recv()).await.unwrap().unwrap();
    }
    watcher.abort();
    assert_eq!(fake.calls(), 2);
}

const APP_STAND_IN: &str = "UMBRIEL_SETTINGS_TEST_PROGRAM";

/// Does nothing on its own. The next test runs it in a process that can exit.
#[tokio::test]
async fn app_that_exits_while_watching() {
    let Ok(program) = std::env::var(APP_STAND_IN) else { return };
    watch_theme(program.into(), Duration::from_secs(1), |_| std::process::exit(0)).await;
}

#[tokio::test]
async fn closing_the_app_stops_the_subscription() {
    let fake = FakeUmbriel::new().stream("subscribe theme", &[EVENT], false);
    let status = tokio::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "app_that_exits_while_watching"])
        .env(APP_STAND_IN, fake.path())
        .status();
    assert!(status.await.unwrap().success());
    fake.assert_stopped().await;
}
