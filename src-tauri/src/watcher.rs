//! Notices when config files change outside the app.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use notify_debouncer_mini::notify::RecursiveMode;
use notify_debouncer_mini::{DebounceEventResult, new_debouncer};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::session::Session;

const QUIET: Duration = Duration::from_millis(300);

/// Stops watching when dropped.
pub struct Watcher(JoinHandle<()>);

impl Drop for Watcher {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub fn watch(session: Arc<Session>, on_change: impl Fn() + Send + 'static) -> Watcher {
    Watcher(tokio::spawn(async move {
        let (sender, mut events) = mpsc::unbounded_channel();
        // Which files changed doesn't matter: the texts are compared, so the app's own writes
        // and missed events make no difference.
        let handler = move |_: DebounceEventResult| {
            let _ = sender.send(());
        };
        // Without a watcher the Reload button still works.
        let Ok(mut debouncer) = new_debouncer(QUIET, handler) else { return };
        let mut watched = BTreeSet::<PathBuf>::new();
        loop {
            let folders = session.folders().await;
            for old in watched.difference(&folders) {
                let _ = debouncer.watcher().unwatch(old);
            }
            // Again for the known ones, because a folder may have been deleted and made again.
            watched = folders
                .into_iter()
                .filter(|folder| debouncer.watcher().watch(folder, RecursiveMode::NonRecursive).is_ok())
                .collect();
            tokio::select! {
                () = session.loaded() => {}
                event = events.recv() => {
                    if event.is_none() {
                        return;
                    }
                    if session.changed_on_disk().await {
                        on_change();
                    }
                }
            }
        }
    }))
}
