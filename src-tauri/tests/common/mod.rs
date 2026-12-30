#![allow(dead_code)]

pub mod setup;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tempfile::TempDir;
use umbriel_settings_lib::display::TrialStart;
use umbriel_settings_lib::session::SaveResult;
use umbriel_settings_lib::umbriel::UmbrielCli;

/// The result of something that needed no countdown.
pub fn saved(start: TrialStart) -> SaveResult {
    match start {
        TrialStart::Saved(result) => result,
        TrialStart::Trial(trial) => panic!("counts down for {:?}", trial.subject),
    }
}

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
        self.set_reply(args, stdout, stderr, exit);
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

    pub fn staged_path(&self, name: &str) -> PathBuf {
        self.dir.path().join("staged").join(name)
    }

    /// Answers `config dump` from the files in a config folder, for numbers written as
    /// `key = 1`. Each setting is a section, a key and its default.
    pub fn follow(self, folder: &Path, settings: &[(&str, &str, i64)]) -> Self {
        let mut script = format!("cd '{}'\nprintf '{{\"base\":{{'\n", folder.display());
        for (index, (section, key, default)) in settings.iter().enumerate() {
            let comma = if index > 0 { "," } else { "" };
            script += &format!(
                "value=$(cat umbriel-settings/*.toml general.toml config.toml 2>/dev/null | sed -n 's/^{key} = \\([0-9]*\\).*/\\1/p' | tail -1)\n\
                 printf '{comma}\"{section}\":{{\"{key}\":%s}}' \"${{value:-{default}}}\"\n"
            );
        }
        script += "printf '},\"effective\":{}}'\n";
        fs::write(self.file("config dump", "run"), script).unwrap();
        self
    }

    pub fn set_reply(&self, args: &str, stdout: &str, stderr: &str, exit: i32) {
        fs::write(self.file(args, "out"), stdout).unwrap();
        fs::write(self.file(args, "err"), stderr).unwrap();
        fs::write(self.file(args, "exit"), exit.to_string()).unwrap();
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

    /// Accepts every `config set` and `config unset`, after this many failures.
    pub fn accept_overrides(&self, failures: usize) {
        fs::write(self.dir.path().join("overrides"), failures.to_string()).unwrap();
    }

    /// Every `config set` and `config unset` so far, without the word `config`.
    pub fn overrides(&self) -> Vec<String> {
        let calls = fs::read_to_string(self.dir.path().join("calls")).unwrap_or_default();
        let calls = calls.lines().filter_map(|call| call.strip_prefix("config "));
        calls.filter(|call| call.starts_with("set") || call.starts_with("unset")).map(String::from).collect()
    }

    /// Keeps a copy of the file as it is at the next temporary change.
    pub fn copy_at_unset(&self, file: &Path) {
        fs::write(self.dir.path().join("watched"), file.display().to_string()).unwrap();
    }

    pub fn copied(&self) -> String {
        fs::read_to_string(self.dir.path().join("copied")).unwrap()
    }

    /// Answers with a shell script.
    pub fn script(&self, args: &str, script: &str) {
        fs::write(self.file(args, "run"), script).unwrap();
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
