use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use ts_rs::TS;

const LONGEST_RETRY: Duration = Duration::from_secs(30);

/// The part of Umbriel's theme that the app uses. Colours are `#RRGGBBAA`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Theme {
    pub background: String,
    pub text_primary: String,
    pub text_muted: String,
    pub accent_primary: String,
    pub accent_secondary: String,
    pub warning: String,
    pub error: String,
    pub corner_radius: u32,
}

pub fn parse_theme_event(line: &str) -> Option<Theme> {
    #[derive(Deserialize)]
    struct Event {
        event: String,
        data: Theme,
    }
    let event: Event = serde_json::from_str(line).ok()?;
    (event.event == "theme").then_some(event.data)
}

/// Follows Umbriel's colours for as long as the app runs, reconnecting when Umbriel restarts.
/// Umbriel sends the current colours as soon as it accepts the subscription.
pub async fn watch_theme(program: PathBuf, first_retry: Duration, on_theme: impl Fn(Theme) + Send + 'static) {
    let mut retry = first_retry;
    loop {
        let mut command = Command::new(&program);
        command
            .args(["subscribe", "theme"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        stop_with_app(&mut command);
        if let Ok(mut child) = command.spawn()
            && let Some(output) = child.stdout.take()
        {
            let mut lines = BufReader::new(output).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(theme) = parse_theme_event(&line) {
                    retry = first_retry;
                    on_theme(theme);
                }
            }
            let _ = child.kill().await;
        }
        tokio::time::sleep(retry).await;
        retry = (retry * 2).min(LONGEST_RETRY);
    }
}

/// `kill_on_drop` isn't enough: Tauri ends the process without dropping running tasks.
/// Linux sends the signal when the thread that started the command ends. If that ever happens
/// while the app is still running, `watch_theme` reconnects.
fn stop_with_app(command: &mut Command) {
    // SAFETY: prctl is a plain system call, which is allowed between fork and exec.
    unsafe {
        command.pre_exec(|| match libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) {
            -1 => Err(std::io::Error::last_os_error()),
            _ => Ok(()),
        });
    }
}
