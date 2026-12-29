//! Runs with a limit on file sizes, which fails like a full disk. The limit counts for the whole
//! process, so this is the only test here.

mod common;

use std::fs;

use common::setup::{Setup, VALIDATE, validation};
use serde_json::json;
use umbriel_settings_lib::message::MessageCode;
use umbriel_settings_lib::save::{FileChange, write};

const LIMIT: usize = 100_000;

#[tokio::test]
async fn a_full_disk_leaves_no_half_written_files() {
    // The big files have to be there before the limit counts.
    let big = format!("# {}\n", "x".repeat(LIMIT));
    let packaged = tempfile::NamedTempFile::new().unwrap();
    fs::write(packaged.path(), &big).unwrap();
    let setup = Setup::with(|fake| fake.reply(VALIDATE, &validation(packaged.path(), json!([])), "", 0));
    let config = setup.path("config.toml");
    fs::remove_file(&config).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let change = |name: &str, before: &str, after: &str| {
        let path = folder.path().join(name);
        fs::write(&path, before).unwrap();
        FileChange { path, before: Some(before.into()), after: Some(after.into()) }
    };
    let changes = [change("a", "old", "new"), change("b", &big, "new"), change("c", "old", &big)];

    // Without this, a write over the limit ends the process.
    unsafe { libc::signal(libc::SIGXFSZ, libc::SIG_IGN) };
    let limit = libc::rlimit { rlim_cur: LIMIT as u64, rlim_max: libc::RLIM_INFINITY };
    assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_FSIZE, &limit) }, 0);

    // Trying again gives the same answer, because nothing was left behind.
    for _ in 0..2 {
        assert_eq!(setup.session.create_config().await.unwrap_err().code, MessageCode::SaveWriteFailed);
        let names: Vec<_> = fs::read_dir(setup.path("")).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(names, ["general.toml"]);
    }

    // "c" fails, and so does putting "b" back, but "a" still gets its old text.
    let error = write(&changes, None).unwrap_err();
    assert_eq!(error.code, MessageCode::SaveWriteFailedPartly);
    assert!(error.params["file"].ends_with("/b"));
    assert_eq!(fs::read_to_string(folder.path().join("a")).unwrap(), "old");
}
