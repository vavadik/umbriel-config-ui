//! Follows what Umbriel tells about itself while it runs.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::umbriel::{Display, Output};

const LONGEST_RETRY: Duration = Duration::from_secs(30);

/// Calls back for each line about a topic, reconnecting when Umbriel restarts. `on_line` says
/// whether the line was understood. Umbriel sends the current state first.
pub async fn subscribe(
    program: PathBuf,
    topic: &str,
    first_retry: Duration,
    on_line: impl Fn(&str) -> bool + Send + 'static,
) {
    let mut retry = first_retry;
    loop {
        let mut command = Command::new(&program);
        command
            .args(["subscribe", topic])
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
                if on_line(&line) {
                    retry = first_retry;
                }
            }
            let _ = child.kill().await;
        }
        tokio::time::sleep(retry).await;
        retry = (retry * 2).min(LONGEST_RETRY);
    }
}

/// Follows the displays: plugged in, turned off, moved. The first call is about the current state.
pub async fn watch_displays(program: PathBuf, first_retry: Duration, on_change: impl Fn() + Send + 'static) {
    #[derive(Deserialize)]
    struct Event {
        event: String,
        data: Vec<Output>,
    }
    let last = Mutex::new(None);
    let on_line = move |line: &str| {
        let event = serde_json::from_str::<Event>(line).ok().filter(|event| event.event == "outputs");
        let Some(Event { data, .. }) = event else { return false };
        // Umbriel also tells about every change of the workspace or the focus.
        let displays: Vec<_> = data.iter().map(Display::from).collect();
        if last.lock().unwrap().replace(displays.clone()) != Some(displays) {
            on_change();
        }
        true
    };
    subscribe(program, "outputs", first_retry, on_line).await;
}

/// `kill_on_drop` isn't enough: Tauri ends the process without dropping running tasks.
/// Linux sends the signal when the thread that started the command ends. If that ever happens
/// while the app is still running, `subscribe` reconnects.
fn stop_with_app(command: &mut Command) {
    // SAFETY: prctl is a plain system call, which is allowed between fork and exec.
    unsafe {
        command.pre_exec(|| match libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) {
            -1 => Err(std::io::Error::last_os_error()),
            _ => Ok(()),
        });
    }
}
