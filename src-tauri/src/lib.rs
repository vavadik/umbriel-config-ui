pub mod backup;
pub mod config_tree;
pub mod editor;
pub mod message;
pub mod save;
pub mod schema;
pub mod session;
pub mod settings;
pub mod state;
pub mod theme;
pub mod umbriel;
pub mod watcher;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State};

use message::{AppMessage, MessageCode};
use save::Change;
use session::{Env, SaveResult, Session, state_folder};
use settings::{AppSettings, SmoothScrolling};
use state::ConfigState;
use theme::{Theme, watch_theme};
use umbriel::UmbrielCli;

const UMBRIEL: &str = "umbriel";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);

#[tauri::command]
async fn load_config(session: State<'_, Arc<Session>>) -> Result<ConfigState, AppMessage> {
    session.load().await
}

#[tauri::command]
async fn save_changes(changes: Vec<Change>, session: State<'_, Arc<Session>>) -> Result<SaveResult, AppMessage> {
    session.save(changes).await
}

#[tauri::command]
async fn undo_save(session: State<'_, Arc<Session>>) -> Result<SaveResult, AppMessage> {
    session.undo().await
}

#[tauri::command]
async fn create_config(session: State<'_, Arc<Session>>) -> Result<ConfigState, AppMessage> {
    session.create_config().await
}

#[tauri::command]
async fn clear_override(path: Vec<String>, session: State<'_, Arc<Session>>) -> Result<ConfigState, AppMessage> {
    session.clear_override(&path).await
}

fn new_session() -> Session {
    let env: Env = Arc::new(|name| std::env::var(name).ok());
    let cli = UmbrielCli::new(UMBRIEL, COMMAND_TIMEOUT);
    // Without a home folder there is no user config either, so nothing is ever saved.
    let folder = state_folder(&*env).unwrap_or_default();
    Session::new(cli, env, folder)
}

/// The latest colours, for a window that loads after they arrived.
#[derive(Default)]
struct CurrentTheme(Mutex<Option<Theme>>);

#[tauri::command]
fn current_theme(theme: State<CurrentTheme>) -> Option<Theme> {
    theme.0.lock().unwrap().clone()
}

fn follow_config(app: AppHandle) {
    let session = app.state::<Arc<Session>>().inner().clone();
    tauri::async_runtime::spawn(async move {
        let _watcher = watcher::watch(session, move || drop(app.emit("config-changed", ())));
        std::future::pending::<()>().await;
    });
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
        .manage(Arc::new(new_session()))
        .manage(CurrentScrolling(Mutex::new(scrolling)))
        .setup(|app| {
            follow_theme(app.handle().clone());
            follow_config(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_config,
            save_changes,
            undo_save,
            create_config,
            clear_override,
            current_theme,
            smooth_scrolling,
            set_smooth_scrolling,
            restart
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Umbriel Settings");
}
