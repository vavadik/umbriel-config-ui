use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Output as Finished;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::process::Command;
use ts_rs::TS;

use crate::actions::{ActionInfo, parse_completions, parse_help};
use crate::editor::dotted;
use crate::message::{AppMessage, MessageCode};
use crate::schema::Schema;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Diagnostic {
    pub severity: String,
    pub message: String,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Validation {
    pub path: String,
    /// False for warnings too, so it doesn't mean the config is unusable.
    pub valid: bool,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Dump {
    pub base: Value,
    pub effective: Value,
    /// Set with `umbriel config set`.
    #[serde(default)]
    pub runtime_overrides: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Output {
    pub name: String,
    /// "make model serial", which a config section can have as its name. None when the display says nothing.
    pub config_name: Option<String>,
    pub enabled: bool,
    pub transform: String,
    #[serde(default)]
    pub position: Position,
    #[serde(default = "one")]
    pub scale: f64,
    /// Null when the display can't change its refresh rate.
    #[serde(default)]
    pub adaptive_sync: Option<bool>,
    #[serde(default)]
    pub hdr_active: bool,
    #[serde(default)]
    pub modes: Vec<Mode>,
    #[serde(default)]
    pub make: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub serial: Option<String>,
}

/// Its top left corner on the desktop.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

fn one() -> f64 {
    1.0
}

/// A connected display.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Display {
    pub name: String,
    pub config_name: Option<String>,
    /// "make model serial", which Umbriel accepts as a name too. Empty when the display says nothing.
    pub description: String,
    /// Make and model, or the port.
    pub label: String,
    /// As the config writes them, such as `2560x1440@143.912`.
    pub modes: Vec<String>,
    /// The one in use, or the one it prefers.
    pub mode: Option<String>,
    /// What it uses when nothing sets one.
    pub preferred_mode: Option<String>,
    pub enabled: bool,
    pub position: [i32; 2],
    pub scale: f64,
    pub transform: String,
    pub hdr_active: bool,
    /// None when Umbriel doesn't say.
    pub can_hdr: Option<bool>,
    pub can_vrr: bool,
}

/// An open window, for writing rules about it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct OpenWindow {
    pub id: String,
    pub app_id: Option<String>,
    pub title: Option<String>,
    pub xdg_tag: Option<String>,
    /// The connector of its display.
    pub output: Option<String>,
    pub content_type: Option<String>,
    /// Its app named a parent window for it.
    pub dialog: bool,
    pub focused: bool,
    pub floating: bool,
    pub fullscreen: bool,
    pub maximized: bool,
    pub maximized_to_edges: bool,
    pub pinned: bool,
    pub scratchpad: bool,
}

impl From<&Value> for OpenWindow {
    /// Umbriel may leave out what doesn't apply.
    fn from(window: &Value) -> Self {
        let text = |key: &str| window[key].as_str().map(str::to_string);
        let is = |key: &str| window[key].as_bool().unwrap_or(false);
        let has = |key: &str| window[key].as_str().is_some_and(|text| !text.is_empty());
        Self {
            id: text("id").unwrap_or_default(),
            app_id: text("app_id"),
            title: text("title"),
            xdg_tag: text("xdg_tag"),
            output: text("output"),
            content_type: text("content_type"),
            dialog: has("parent"),
            focused: is("focused"),
            floating: is("floating"),
            fullscreen: is("fullscreen"),
            maximized: is("maximized"),
            maximized_to_edges: is("maximized_to_edges"),
            pinned: is("pinned"),
            scratchpad: has("scratchpad"),
        }
    }
}

impl From<&Output> for Display {
    fn from(output: &Output) -> Self {
        let parts = [&output.make, &output.model, &output.serial];
        let parts = parts.map(|part| part.as_deref().filter(|part| !part.is_empty()));
        let is_known = parts.iter().any(Option::is_some);
        let mut modes: Vec<String> = output.modes.iter().map(Mode::text).collect();
        modes.dedup();
        let description = if is_known { parts.map(|part| part.unwrap_or("Unknown")).join(" ") } else { String::new() };
        let label = [&output.make, &output.model].into_iter().flatten().filter(|part| !part.is_empty());
        let label = label.map(String::as_str).collect::<Vec<_>>().join(" ");
        let preferred_mode = output.modes.iter().find(|mode| mode.preferred).map(Mode::text);
        let current = output.modes.iter().find(|mode| mode.current).map(Mode::text);
        Self {
            name: output.name.clone(),
            config_name: output.config_name.clone(),
            description,
            label: if label.is_empty() { output.name.clone() } else { label },
            modes,
            mode: current.or_else(|| preferred_mode.clone()),
            preferred_mode,
            enabled: output.enabled,
            position: [output.position.x, output.position.y],
            // Umbriel keeps it with less precision: 1.1 arrives as 1.100000023841858.
            scale: (output.scale * 1e5).round() / 1e5,
            transform: output.transform.clone(),
            hdr_active: output.hdr_active,
            can_hdr: None,
            can_vrr: output.adaptive_sync.is_some(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
    pub current: bool,
    pub preferred: bool,
}

impl Mode {
    pub fn text(&self) -> String {
        let Self { width, height, refresh_mhz, .. } = self;
        let size = format!("{width}x{height}");
        if *refresh_mhz == 0 { size } else { format!("{size}@{}", f64::from(*refresh_mhz) / 1000.0) }
    }
}

/// Runs the `umbriel` command.
#[derive(Debug, Clone)]
pub struct UmbrielCli {
    program: PathBuf,
    timeout: Duration,
    /// The whole environment for the command, instead of the app's own.
    env: Option<Vec<(String, String)>>,
}

impl UmbrielCli {
    pub fn new(program: impl Into<PathBuf>, timeout: Duration) -> Self {
        Self { program: program.into(), timeout, env: None }
    }

    /// Talks to another Umbriel than the one the app runs in.
    pub fn with_env(self, env: Vec<(String, String)>) -> Self {
        Self { env: Some(env), ..self }
    }

    pub async fn schema(&self) -> Result<Schema, AppMessage> {
        let args = ["config", "schema", "--json"];
        let output = self.run(&args).await?;
        if !output.status.success() {
            return Err(failure(&args, &output));
        }
        parse(&args, &output)
    }

    pub async fn validate(&self) -> Result<Validation, AppMessage> {
        // Exits with 1 whenever it reports a problem, so only the output says whether it worked.
        let args = ["config", "validate", "--json"];
        let output = self.run(&args).await?;
        parse(&args, &output)
    }

    /// Checks another file than the one Umbriel uses.
    pub async fn validate_file(&self, path: &Path) -> Result<Validation, AppMessage> {
        let path = path.display().to_string();
        let args = ["config", "validate", "--json", "-c", &path];
        let output = self.run(&args).await?;
        parse(&args, &output)
    }

    pub async fn dump(&self) -> Result<Dump, AppMessage> {
        let args = ["config", "dump"];
        let output = self.run(&args).await?;
        if !output.status.success() {
            return Err(failure(&args, &output));
        }
        parse(&args, &output)
    }

    pub async fn outputs(&self) -> Result<Vec<Output>, AppMessage> {
        let args = ["outputs", "--json"];
        let output = self.run(&args).await?;
        if !output.status.success() {
            return Err(failure(&args, &output));
        }
        parse(&args, &output)
    }

    /// The connected displays with what they can do.
    pub async fn displays(&self) -> Result<Vec<Display>, AppMessage> {
        let (outputs, colors) = tokio::join!(self.outputs(), self.text(&["color", "--json"]));
        let colors: Value = colors.ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        let can_hdr = |name: &str| {
            let color = colors.as_array()?.iter().find(|color| color["name"] == name)?;
            Some(color["supported_transfer_functions"].as_array()?.iter().any(|function| function == "PQ"))
        };
        let displays = outputs?;
        Ok(displays.iter().map(|output| Display { can_hdr: can_hdr(&output.name), ..output.into() }).collect())
    }

    pub async fn windows(&self) -> Result<Vec<OpenWindow>, AppMessage> {
        let args = ["windows", "--json"];
        let output = self.run(&args).await?;
        if !output.status.success() {
            return Err(failure(&args, &output));
        }
        let windows: Vec<Value> = parse(&args, &output)?;
        Ok(windows.iter().map(OpenWindow::from).collect())
    }

    pub async fn actions(&self) -> Result<Vec<ActionInfo>, AppMessage> {
        let help = self.text(&["msg", "--help"]).await.unwrap_or_default();
        let actions = parse_help(&help);
        if !actions.is_empty() {
            return Ok(actions);
        }
        Ok(parse_completions(&self.text(&["complete", "--", "msg", ""]).await?))
    }

    /// What can follow these words of an action. The last word may be empty.
    pub async fn suggest_arguments(&self, words: &[String]) -> Result<Vec<String>, AppMessage> {
        let args: Vec<_> = ["complete", "--", "msg"].into_iter().chain(words.iter().map(String::as_str)).collect();
        let text = self.text(&args).await?;
        Ok(parse_completions(&text).into_iter().map(|word| word.name).collect())
    }

    async fn text(&self, args: &[&str]) -> Result<String, AppMessage> {
        let output = self.run(args).await?;
        if !output.status.success() {
            return Err(failure(args, &output));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// Changes a setting until Umbriel stops. `value` is TOML.
    pub async fn set_override(&self, path: &[String], value: &str) -> Result<(), AppMessage> {
        let args = ["config", "set", &dotted(path), value];
        let output = self.run(&args).await?;
        if output.status.success() { Ok(()) } else { Err(failure(&args, &output)) }
    }

    /// Drops a value set with `config set`. It is fine if there is none.
    pub async fn clear_override(&self, path: &[String]) -> Result<(), AppMessage> {
        let args = ["config", "unset", &dotted(path)];
        let output = self.run(&args).await?;
        let missing = String::from_utf8_lossy(&output.stderr).contains("no runtime override");
        if output.status.success() || missing { Ok(()) } else { Err(failure(&args, &output)) }
    }

    async fn run(&self, args: &[&str]) -> Result<Finished, AppMessage> {
        let mut command = Command::new(&self.program);
        command.args(args).kill_on_drop(true);
        if let Some(env) = &self.env {
            command.env_clear().envs(env.iter().cloned());
        }
        let command = command.output();
        let joined = args.join(" ");
        match tokio::time::timeout(self.timeout, command).await {
            Err(_) => Err(AppMessage::new(MessageCode::UmbrielTimedOut, [("command", &joined)])),
            Ok(Err(error)) if error.kind() == ErrorKind::NotFound => {
                Err(AppMessage::new(MessageCode::UmbrielNotInstalled, []))
            }
            Ok(Err(error)) => {
                Err(AppMessage::new(MessageCode::UmbrielFailed, [("command", &joined), ("detail", &error.to_string())]))
            }
            Ok(Ok(output)) => Ok(output),
        }
    }
}

fn failure(args: &[&str], output: &Finished) -> AppMessage {
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("umbriel socket") {
        return AppMessage::new(MessageCode::UmbrielNotRunning, []);
    }
    // Printed when the compositor doesn't answer within the command's own limit of two seconds.
    if stderr.contains("malformed response") {
        return AppMessage::new(MessageCode::UmbrielTimedOut, [("command", &args.join(" "))]);
    }
    AppMessage::new(MessageCode::UmbrielFailed, [("command", &args.join(" ")), ("detail", stderr.trim())])
}

fn parse<T: DeserializeOwned>(args: &[&str], output: &Finished) -> Result<T, AppMessage> {
    serde_json::from_slice(&output.stdout).map_err(|error| {
        AppMessage::new(MessageCode::UmbrielBadOutput, [("command", &args.join(" ")), ("detail", &error.to_string())])
    })
}
