pub mod backup;
pub mod config_tree;
pub mod editor;
pub mod message;
pub mod save;
pub mod schema;
pub mod settings;
pub mod state;
pub mod theme;
pub mod umbriel;

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State};

use message::{AppMessage, MessageCode};
use settings::{AppSettings, SmoothScrolling};
use state::{ConfigState, load_state};
use theme::{Theme, watch_theme};
use umbriel::UmbrielCli;

const UMBRIEL: &str = "umbriel";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);

#[tauri::command]
async fn load_config() -> Result<ConfigState, AppMessage> {
    let cli = UmbrielCli::new(UMBRIEL, COMMAND_TIMEOUT);
    Ok(load_state(&cli, &|name| std::env::var(name).ok()).await?.state)
}

/// The latest colours, for a window that loads after they arrived.
#[derive(Default)]
struct CurrentTheme(Mutex<Option<Theme>>);

#[tauri::command]
fn current_theme(theme: State<CurrentTheme>) -> Option<Theme> {
    theme.0.lock().unwrap().clone()
}

fn follow_theme(app: AppHandle) {
    let program = PathBuf::from(UMBRIEL);
    tauri::async_runtime::spawn(watch_theme(program, Duration::from_secs(1), move |theme| {
        *app.state::<CurrentTheme>().0.lock().unwrap() = Some(theme.clone());
        let _ = app.emit("theme-changed", theme);
    }));
}

struct CurrentScrolling(Mutex<SmoothScrolling>);

#[tauri::command]
fn smooth_scrolling(current: State<CurrentScrolling>) -> SmoothScrolling {
    *current.0.lock().unwrap()
}

/// Takes effect after a restart.
#[tauri::command]
fn set_smooth_scrolling(on: bool, current: State<CurrentScrolling>) -> Result<SmoothScrolling, AppMessage> {
    let path = settings::settings_path(&|name| std::env::var(name).ok()).ok_or_else(|| {
        AppMessage::new(MessageCode::SettingsNotSaved, [("file", "settings.json"), ("detail", "HOME is not set")])
    })?;
    settings::save(&path, &AppSettings { smooth_scrolling: on })?;
    let mut scrolling = current.0.lock().unwrap();
    scrolling.saved = on;
    Ok(*scrolling)
}

#[tauri::command]
fn restart(app: AppHandle) {
    app.request_restart();
}

pub fn run() {
    let scrolling = settings::apply_at_start();
    tauri::Builder::default()
        // Must be the first plugin, so a second launch stops before doing anything else.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .manage(CurrentTheme::default())
        .manage(CurrentScrolling(Mutex::new(scrolling)))
        .setup(|app| {
            follow_theme(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_config,
            current_theme,
            smooth_scrolling,
            set_smooth_scrolling,
            restart
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Umbriel Settings");
}
