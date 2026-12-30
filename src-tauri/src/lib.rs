pub mod actions;
pub mod archive;
pub mod backup;
pub mod chord;
pub mod config_tree;
pub mod display;
pub mod editor;
pub mod export;
#[cfg(target_os = "linux")]
mod files;
#[cfg(target_os = "linux")]
pub mod identify;
pub mod mentions;
pub mod message;
pub mod recorder;
pub mod request;
pub mod save;
pub mod schema;
pub mod session;
pub mod settings;
pub mod state;
pub mod subscribe;
pub mod theme;
pub mod transfer;
pub mod umbriel;
pub mod watcher;

use crate::actions::ActionInfo;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

use backup::BackupInfo;
use display::{DisplayTrial, TrialStart, TrialSubject};
use export::{ExportChoice, ExportOffer, StillThere};
use message::{AppMessage, MessageCode};
use request::Request;
use save::Change;
use session::{Env, SaveResult, Session, state_folder};
use settings::{AppSettings, SmoothScrolling};
use state::ConfigState;
use subscribe::watch_displays;
use theme::{Theme, watch_theme};
use transfer::includes::IncludeChange;
use transfer::run::{ImportChoice, ImportOffer, Preview, Source};
use umbriel::{Display, OpenWindow, UmbrielCli};

const UMBRIEL: &str = "umbriel";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);
/// Taking back an import has to wait until Umbriel has read the old files.
const EXIT_TIMEOUT: Duration = Duration::from_secs(6);

#[tauri::command]
async fn load_config(session: State<'_, Arc<Session>>) -> Result<ConfigState, AppMessage> {
    session.load().await
}

#[tauri::command]
async fn save_changes(request: Request, session: State<'_, Arc<Session>>) -> Result<SaveResult, AppMessage> {
    session.save(request).await
}

#[tauri::command]
async fn undo_save(session: State<'_, Arc<Session>>) -> Result<TrialStart, AppMessage> {
    session.undo().await
}

#[tauri::command]
async fn create_config(session: State<'_, Arc<Session>>) -> Result<ConfigState, AppMessage> {
    session.create_config().await
}

#[tauri::command]
async fn clear_override(path: Vec<String>, session: State<'_, Arc<Session>>) -> Result<TrialStart, AppMessage> {
    session.clear_override(&path).await
}

#[tauri::command]
async fn start_trial(change: Change, session: State<'_, Arc<Session>>) -> Result<TrialStart, AppMessage> {
    session.start_trial(change).await
}

#[tauri::command]
async fn try_displays(trial: DisplayTrial, session: State<'_, Arc<Session>>) -> Result<TrialStart, AppMessage> {
    session.try_displays(trial).await
}

#[tauri::command]
async fn keep_trial(id: u32, session: State<'_, Arc<Session>>) -> Result<SaveResult, AppMessage> {
    session.keep_trial(id).await
}

#[tauri::command]
async fn revert_trial(id: u32, session: State<'_, Arc<Session>>) -> Result<ConfigState, AppMessage> {
    session.revert_trial(id).await
}

/// What a killed app was still trying.
#[tauri::command]
async fn leftover_trial(session: State<'_, Arc<Session>>) -> Result<Option<TrialSubject>, ()> {
    Ok(session.leftover_trial().await)
}

#[tauri::command]
async fn clear_leftover(session: State<'_, Arc<Session>>) -> Result<ConfigState, AppMessage> {
    session.clear_leftover().await
}

#[tauri::command]
async fn forget_leftover(session: State<'_, Arc<Session>>) -> Result<(), ()> {
    session.forget_leftover().await;
    Ok(())
}

/// The connected displays, also those that are turned off.
#[tauri::command]
async fn list_displays(session: State<'_, Arc<Session>>) -> Result<Vec<Display>, AppMessage> {
    session.displays().await
}

/// Shows on each display which one it is.
#[tauri::command]
async fn identify_displays(app: AppHandle, session: State<'_, Arc<Session>>) -> Result<(), AppMessage> {
    let displays = session.displays().await?;
    let theme = app.state::<CurrentTheme>().0.lock().unwrap().clone();
    let _ = app.run_on_main_thread(move || identify::show(&displays, theme.as_ref()));
    Ok(())
}

#[tauri::command]
async fn list_actions(session: State<'_, Arc<Session>>) -> Result<Vec<ActionInfo>, AppMessage> {
    session.actions().await
}

#[tauri::command]
async fn suggest_arguments(session: State<'_, Arc<Session>>, words: Vec<String>) -> Result<Vec<String>, AppMessage> {
    session.suggest_arguments(&words).await
}

#[tauri::command]
async fn list_windows(session: State<'_, Arc<Session>>) -> Result<Vec<OpenWindow>, AppMessage> {
    session.windows().await
}

/// Sends `recording-step` with the held modifiers, and `recording-ended` with the shortcut or null.
#[tauri::command]
async fn start_recording(window: tauri::WebviewWindow) -> Result<(), AppMessage> {
    recorder::start(window).await
}

#[tauri::command]
fn stop_recording(app: AppHandle) {
    recorder::stop(&app);
}

/// None when the user cancels.
#[tauri::command]
async fn choose_file(window: tauri::WebviewWindow, title: String, current: Option<String>) -> Option<String> {
    files::choose(window, title, current).await
}

/// None when the user cancels.
#[tauri::command]
async fn choose_export_target(window: tauri::WebviewWindow, title: String, name: String) -> Option<String> {
    files::choose_target(window, title, name).await
}

/// Only files of the config, whatever the page asks for.
#[tauri::command]
async fn open_file(
    window: tauri::WebviewWindow,
    path: String,
    session: State<'_, Arc<Session>>,
) -> Result<(), AppMessage> {
    let failed = |detail: &str| AppMessage::new(MessageCode::OpenFailed, [("file", &*path), ("detail", detail)]);
    if !session.is_config_file(&path).await {
        return Err(failed("it isn't part of the config"));
    }
    files::open(window, path.clone()).await.map_err(|detail| failed(&detail))
}

#[tauri::command]
async fn export_offer(session: State<'_, Arc<Session>>) -> Result<ExportOffer, AppMessage> {
    session.export_offer().await
}

/// Gives back where values that were left out are still written.
#[tauri::command]
async fn export_config(
    choice: ExportChoice,
    target: PathBuf,
    session: State<'_, Arc<Session>>,
) -> Result<Vec<StillThere>, AppMessage> {
    session.export(choice, target).await
}

#[tauri::command]
async fn list_backups(session: State<'_, Arc<Session>>) -> Result<Vec<BackupInfo>, ()> {
    Ok(session.backups().await)
}

#[tauri::command]
async fn open_source(source: Source, session: State<'_, Arc<Session>>) -> Result<ImportOffer, AppMessage> {
    session.open_source(source).await
}

#[tauri::command]
async fn preview_import(
    offer: u32,
    choice: ImportChoice,
    session: State<'_, Arc<Session>>,
) -> Result<Preview, AppMessage> {
    session.preview(offer, choice).await
}

#[tauri::command]
async fn preview_includes(change: IncludeChange, session: State<'_, Arc<Session>>) -> Result<Preview, AppMessage> {
    session.preview_includes(change).await
}

#[tauri::command]
async fn apply_import(preview: u32, session: State<'_, Arc<Session>>) -> Result<TrialStart, AppMessage> {
    session.apply(preview).await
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

fn follow_trials(app: AppHandle) {
    let mut events = app.state::<Arc<Session>>().trial_events();
    tauri::async_runtime::spawn(async move {
        while let Ok(event) = events.recv().await {
            let _ = app.emit("trial-ended", event);
        }
    });
}

fn follow_displays(app: AppHandle) {
    let on_change = move || drop(app.emit("displays-changed", ()));
    tauri::async_runtime::spawn(watch_displays(PathBuf::from(UMBRIEL), Duration::from_secs(1), on_change));
}

/// A display setting that nobody kept must not outlive the app.
fn end_trial(app: &AppHandle) {
    let session = app.state::<Arc<Session>>().inner().clone();
    tauri::async_runtime::block_on(async move {
        let _ = tokio::time::timeout(EXIT_TIMEOUT, session.end_trial()).await;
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
            follow_trials(app.handle().clone());
            follow_displays(app.handle().clone());
            Ok(())
        })
        // A page that loads again has forgotten what it was recording.
        .on_page_load(|webview, _| recorder::stop(webview.app_handle()))
        .invoke_handler(tauri::generate_handler![
            load_config,
            save_changes,
            undo_save,
            create_config,
            clear_override,
            start_trial,
            try_displays,
            keep_trial,
            revert_trial,
            leftover_trial,
            clear_leftover,
            forget_leftover,
            current_theme,
            list_displays,
            identify_displays,
            list_windows,
            list_actions,
            suggest_arguments,
            start_recording,
            stop_recording,
            choose_file,
            choose_export_target,
            open_file,
            export_offer,
            export_config,
            list_backups,
            open_source,
            preview_import,
            preview_includes,
            apply_import,
            smooth_scrolling,
            set_smooth_scrolling,
            restart
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Umbriel Settings")
        .run(|app, event| {
            if let RunEvent::ExitRequested { .. } = event {
                end_trial(app);
            }
        });
}
