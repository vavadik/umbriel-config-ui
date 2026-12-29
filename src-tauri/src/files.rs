//! Lets the user pick a file with the desktop's own dialog, and opens files in other apps.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{FileChooserAction, FileChooserNative, ResponseType, gio};
use tokio::sync::oneshot;

/// None when the user cancels. `current` is where the dialog starts, if it exists.
pub async fn choose(window: tauri::WebviewWindow, title: String, current: Option<String>) -> Option<String> {
    ask(window, title, FileChooserAction::Open, move |dialog| {
        if let Some(current) = current.filter(|path| path.starts_with('/')) {
            dialog.set_filename(current);
        }
    })
    .await
}

/// Where to save a file. The dialog asks before it gives back one that exists.
pub async fn choose_target(window: tauri::WebviewWindow, title: String, name: String) -> Option<String> {
    ask(window, title, FileChooserAction::Save, move |dialog| {
        dialog.set_do_overwrite_confirmation(true);
        dialog.set_current_name(&name);
    })
    .await
}

/// Opens a file in the app that the desktop uses for it.
pub async fn open(window: tauri::WebviewWindow, path: String) -> Result<(), String> {
    let (sender, receiver) = oneshot::channel();
    let launch = move || {
        let uri = gio::File::for_path(path).uri();
        let result = gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>);
        let _ = sender.send(result.map_err(|error| error.message().to_string()));
    };
    window.run_on_main_thread(launch).map_err(|error| error.to_string())?;
    receiver.await.unwrap_or_else(|error| Err(error.to_string()))
}

async fn ask(
    window: tauri::WebviewWindow,
    title: String,
    action: FileChooserAction,
    prepare: impl FnOnce(&FileChooserNative) + Send + 'static,
) -> Option<String> {
    let (sender, receiver) = oneshot::channel();
    let parent = window.clone();
    let show = move || {
        let dialog = FileChooserNative::new(Some(&title), parent.gtk_window().ok().as_ref(), action, None, None);
        dialog.set_modal(true);
        prepare(&dialog);
        // GTK doesn't keep the dialog alive by itself.
        let answer = Rc::new(RefCell::new(Some((sender, dialog.clone()))));
        dialog.connect_response(move |dialog, response| {
            let Some((sender, _alive)) = answer.borrow_mut().take() else { return };
            let file = dialog.filename().filter(|_| response == ResponseType::Accept);
            let _ = sender.send(file.map(|file| file.display().to_string()));
        });
        dialog.show();
    };
    window.run_on_main_thread(show).ok()?;
    receiver.await.ok()?
}
