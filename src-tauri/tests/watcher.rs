mod common;

use std::fs;
use std::os::unix::fs::symlink;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::setup::{GENERAL, Setup, VALIDATE, gap, radius, validation};
use serde_json::json;
use umbriel_settings_lib::watcher::{Watcher, watch};

struct Watched {
    seen: Arc<AtomicUsize>,
    _watcher: Watcher,
}

impl Watched {
    async fn new(setup: &Setup) -> Self {
        setup.session.load().await.unwrap();
        let seen = Arc::new(AtomicUsize::new(0));
        let count = seen.clone();
        let _watcher = watch(setup.session.clone(), move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        // Long enough for the folders to be watched.
        tokio::time::sleep(Duration::from_millis(100)).await;
        Self { seen, _watcher }
    }

    async fn noticed(&self) -> bool {
        for _ in 0..40 {
            if self.seen.load(Ordering::SeqCst) > 0 {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    }

    async fn stays_quiet(&self) -> bool {
        tokio::time::sleep(Duration::from_secs(1)).await;
        self.seen.load(Ordering::SeqCst) == 0
    }
}

#[tokio::test]
async fn an_outside_edit_is_noticed() {
    let setup = Setup::new();
    let watched = Watched::new(&setup).await;
    fs::write(setup.path("general.toml"), GENERAL.replace("10", "11")).unwrap();
    assert!(watched.noticed().await);
}

#[tokio::test]
async fn an_edit_behind_a_link_is_noticed() {
    let setup = Setup::new();
    let elsewhere = setup.home.path().join("dotfiles");
    fs::create_dir(&elsewhere).unwrap();
    fs::rename(setup.path("general.toml"), elsewhere.join("general.toml")).unwrap();
    symlink(elsewhere.join("general.toml"), setup.path("general.toml")).unwrap();
    let watched = Watched::new(&setup).await;
    fs::write(elsewhere.join("general.toml"), GENERAL.replace("10", "11")).unwrap();
    assert!(watched.noticed().await);
}

#[tokio::test]
async fn a_missing_optional_file_that_appears_is_noticed() {
    let setup = Setup::new();
    let watched = Watched::new(&setup).await;
    fs::write(setup.path("noctalia.toml"), "").unwrap();
    assert!(watched.noticed().await);
}

#[tokio::test]
async fn repairing_an_unreadable_file_is_noticed() {
    let setup = Setup::new();
    fs::write(setup.path("general.toml"), "[broken").unwrap();
    let watched = Watched::new(&setup).await;
    fs::write(setup.path("general.toml"), GENERAL).unwrap();
    assert!(watched.noticed().await);
}

#[tokio::test]
async fn a_first_config_is_noticed() {
    let packaged = tempfile::NamedTempFile::new().unwrap();
    let setup = Setup::with(|fake| fake.reply(VALIDATE, &validation(packaged.path(), json!([])), "", 0));
    fs::remove_dir_all(setup.path("")).unwrap();
    let watched = Watched::new(&setup).await;
    fs::create_dir_all(setup.path("")).unwrap();
    fs::write(setup.path("config.toml"), "").unwrap();
    assert!(watched.noticed().await);
}

#[tokio::test]
async fn our_own_saves_and_staged_copies_are_not() {
    let setup = Setup::new();
    let watched = Watched::new(&setup).await;
    setup.save(radius(20)).await.unwrap();
    setup.save(gap(3)).await.unwrap();
    setup.session.undo().await.unwrap();
    setup.fake.set_validate_any(common::setup::problem("warning"));
    setup.save(gap(4)).await.unwrap_err();
    assert!(watched.stays_quiet().await);
    // The folder made by the app is watched now.
    setup.fake.set_validate_any(json!([]));
    setup.save(gap(5)).await.unwrap();
    fs::write(setup.path("umbriel-settings/layout.toml"), "[layout]\ngap = 6\n").unwrap();
    assert!(watched.noticed().await);
}
