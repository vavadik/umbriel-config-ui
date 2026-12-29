pub mod config_tree;
pub mod message;
pub mod schema;
pub mod state;
pub mod theme;
pub mod umbriel;

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State};

use message::AppMessage;
use state::{ConfigState, load_state};
use theme::{Theme, watch_theme};
use umbriel::UmbrielCli;

const UMBRIEL: &str = "umbriel";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);

#[tauri::command]
async fn load_config() -> Result<ConfigState, AppMessage> {
    let cli = UmbrielCli::new(UMBRIEL, COMMAND_TIMEOUT);
    load_state(&cli, &|name| std::env::var(name).ok()).await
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

pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin, so a second launch stops before doing anything else.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .manage(CurrentTheme::default())
        .setup(|app| {
            follow_theme(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![load_config, current_theme])
        .run(tauri::generate_context!())
        .expect("failed to start Umbriel Settings");
}
