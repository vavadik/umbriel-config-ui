pub mod config_tree;
pub mod message;
pub mod schema;
pub mod umbriel;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin, so a second launch stops before doing anything else.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .run(tauri::generate_context!())
        .expect("failed to start Umbriel Settings");
}
