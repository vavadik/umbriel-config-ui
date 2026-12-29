#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tempfile::TempDir;
use umbriel_settings_lib::umbriel::UmbrielCli;

pub const SCHEMA: &str = include_str!("../fixtures/schema.json");
pub const NO_SOCKET: &str = "error: cannot find umbriel socket (is the compositor running?)\n";

/// A stand-in `umbriel` command that answers exact argument strings.
pub struct FakeUmbriel {
    dir: TempDir,
}

impl FakeUmbriel {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        // A link, because running a script right after writing it can fail with "text file busy".
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/umbriel");
        symlink(script, dir.path().join("umbriel")).unwrap();
        Self { dir }
    }

    fn file(&self, args: &str, extension: &str) -> PathBuf {
        let name = args.replace([' ', '/'], "_");
        self.dir.path().join(format!("{name}.{extension}"))
    }

    pub fn reply(self, args: &str, stdout: &str, stderr: &str, exit: i32) -> Self {
        fs::write(self.file(args, "out"), stdout).unwrap();
        fs::write(self.file(args, "err"), stderr).unwrap();
        fs::write(self.file(args, "exit"), exit.to_string()).unwrap();
        self
    }

    /// Answers `config validate -c` for any file. `{dir}` stands for that file's folder.
    pub fn reply_validate_any(self, diagnostics: serde_json::Value) -> Self {
        self.set_validate_any(diagnostics);
        self
    }

    pub fn set_validate_any(&self, diagnostics: serde_json::Value) {
        let reply = serde_json::json!({"path": "", "valid": false, "diagnostics": diagnostics});
        fs::write(self.file("validate_any", "out"), reply.to_string()).unwrap();
    }

    /// The staged main file as Umbriel saw it, or another file next to it.
    pub fn staged(&self, name: Option<&str>) -> String {
        let main = fs::read_to_string(self.dir.path().join("staged_main")).unwrap();
        fs::read_to_string(self.dir.path().join("staged").join(name.unwrap_or(main.trim()))).unwrap()
    }

    pub fn hang(self, args: &str) -> Self {
        fs::write(self.file(args, "hang"), "").unwrap();
        self
    }

    /// Prints `lines`, then ends or stays open like a real subscription.
    pub fn stream(self, args: &str, lines: &[&str], then_exit: bool) -> Self {
        fs::write(self.file(args, "stream"), lines.join("\n") + "\n").unwrap();
        if then_exit {
            fs::write(self.file(args, "ends"), "").unwrap();
        }
        self
    }

    pub fn calls(&self) -> usize {
        fs::read_to_string(self.dir.path().join("calls")).unwrap_or_default().lines().count()
    }

    pub fn path(&self) -> PathBuf {
        self.dir.path().join("umbriel")
    }

    pub fn hanging_pid(&self) -> u32 {
        let text = fs::read_to_string(self.dir.path().join("pid")).unwrap();
        text.trim().parse().unwrap()
    }

    /// Waits for the last hanging or streaming command to end.
    pub async fn assert_stopped(&self) {
        let process = format!("/proc/{}", self.hanging_pid());
        for _ in 0..100 {
            if !Path::new(&process).exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the command is still running");
    }

    pub fn cli(&self) -> UmbrielCli {
        UmbrielCli::new(self.path(), Duration::from_secs(5))
    }
}
