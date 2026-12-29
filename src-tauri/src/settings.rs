//! The app's own settings, kept apart from the Umbriel config.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::message::{AppMessage, MessageCode};

/// Stops WebKit from sharing graphics memory with the window, which limits it to about 60 frames
/// per second. Without it, scrolling follows the display but costs more CPU. "0" counts as unset.
const WEBKIT_VARIABLE: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
/// Tells the app after a restart that it set the variable itself, and not the user.
const SET_BY_APP: &str = "UMBRIEL_SETTINGS_SET_RENDERER";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub smooth_scrolling: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SmoothScrolling {
    pub saved: bool,
    /// What this run uses. Differs from `saved` until the app restarts.
    pub active: bool,
    /// The user started the app with the variable, so the saved choice has no effect.
    pub fixed: bool,
}

pub fn settings_path(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name: &str| env(name).filter(|value| !value.is_empty());
    let folder = set("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| set("HOME").map(|home| Path::new(&home).join(".config")))?;
    Some(folder.join("umbriel-settings/settings.json"))
}

/// A missing or damaged file means defaults, so it can never keep the app from starting.
pub fn load(path: &Path) -> AppSettings {
    let text = fs::read_to_string(path).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save(path: &Path, settings: &AppSettings) -> Result<(), AppMessage> {
    let text = serde_json::to_string_pretty(settings).expect("settings are plain data") + "\n";
    let folder = path.parent().unwrap_or(Path::new(""));
    fs::create_dir_all(folder).and_then(|()| fs::write(path, text)).map_err(|error| {
        AppMessage::new(
            MessageCode::SettingsNotSaved,
            [("file", &path.display().to_string()), ("detail", &error.to_string())],
        )
    })
}

pub fn smooth_scrolling(saved: bool, variable: Option<&str>, set_by_app: bool) -> SmoothScrolling {
    match variable.filter(|_| !set_by_app) {
        Some(value) => SmoothScrolling { saved, active: value != "0", fixed: true },
        None => SmoothScrolling { saved, active: saved, fixed: false },
    }
}

/// Must run before anything else in the program: WebKit reads the variable only when it starts.
pub fn apply_at_start() -> SmoothScrolling {
    let env = |name: &str| std::env::var(name).ok();
    let saved = settings_path(&env).is_some_and(|path| load(&path).smooth_scrolling);
    let scrolling = smooth_scrolling(saved, env(WEBKIT_VARIABLE).as_deref(), env(SET_BY_APP).is_some());
    if !scrolling.fixed {
        // SAFETY: no other thread is running yet that could read the environment.
        unsafe {
            if scrolling.active {
                std::env::set_var(WEBKIT_VARIABLE, "1");
                std::env::set_var(SET_BY_APP, "1");
            } else {
                std::env::remove_var(WEBKIT_VARIABLE);
                std::env::remove_var(SET_BY_APP);
            }
        }
    }
    scrolling
}
