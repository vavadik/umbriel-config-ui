//! Lets the user pick a file with the desktop's own dialog.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{FileChooserAction, FileChooserNative, ResponseType};
use tokio::sync::oneshot;

/// None when the user cancels. `current` is where the dialog starts, if it exists.
pub async fn choose(window: tauri::WebviewWindow, title: String, current: Option<String>) -> Option<String> {
    let (sender, receiver) = oneshot::channel();
    let parent = window.clone();
    let show = move || {
        let dialog = FileChooserNative::new(
            Some(&title),
            parent.gtk_window().ok().as_ref(),
            FileChooserAction::Open,
            None,
            None,
        );
        dialog.set_modal(true);
        if let Some(current) = current.filter(|path| path.starts_with('/')) {
            dialog.set_filename(current);
        }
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
