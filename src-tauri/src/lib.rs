pub mod config_tree;
pub mod message;
pub mod schema;
pub mod state;
pub mod umbriel;

use std::time::Duration;

use tauri::Manager;

use message::AppMessage;
use state::{ConfigState, load_state};
use umbriel::UmbrielCli;

const UMBRIEL: &str = "umbriel";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);

#[tauri::command]
async fn load_config() -> Result<ConfigState, AppMessage> {
    let cli = UmbrielCli::new(UMBRIEL, COMMAND_TIMEOUT);
    load_state(&cli, &|name| std::env::var(name).ok()).await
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
        .invoke_handler(tauri::generate_handler![load_config])
        .run(tauri::generate_context!())
        .expect("failed to start Umbriel Settings");
}
