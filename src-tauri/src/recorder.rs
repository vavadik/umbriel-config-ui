//! Records a shortcut. The page can't do this itself: Umbriel keeps the keys of its own keybinds,
//! unless a window asks for all of them.

/// Keys in the names of the config, such as `Super` and `Comma`.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyPress {
    pub key: String,
    /// Also for keys like AltGr, which can't be part of a shortcut.
    pub is_modifier: bool,
    /// Held before this key was pressed or released.
    pub modifiers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// The held modifiers.
    Waiting(Vec<String>),
    /// The finished shortcut.
    Done(String),
    Cancelled,
}

const MODIFIERS: [&str; 4] = ["Super", "Ctrl", "Alt", "Shift"];

/// Turns presses and releases into a shortcut.
#[derive(Debug, Default)]
pub struct Recording {
    held: Vec<String>,
    /// More than one modifier was held, so letting go of the last one means nothing.
    had_several: bool,
}

impl Recording {
    pub fn press(&mut self, key: KeyPress) -> Step {
        let is_known = MODIFIERS.contains(&key.key.as_str());
        if key.is_modifier || is_known {
            if is_known && !self.held.contains(&key.key) {
                self.held.push(key.key);
            }
            self.had_several |= self.held.len() > 1;
            return self.waiting();
        }
        let modifiers = in_order(|name| self.held.iter().chain(&key.modifiers).any(|held| held == name));
        if modifiers.is_empty() && key.key == "Escape" {
            return Step::Cancelled;
        }
        Step::Done([modifiers, vec![key.key]].concat().join("+"))
    }

    pub fn release(&mut self, key: KeyPress) -> Step {
        let count = self.held.len();
        self.held.retain(|held| *held != key.key);
        if self.held.is_empty() && count == 1 && !std::mem::take(&mut self.had_several) {
            return Step::Done(key.key);
        }
        self.waiting()
    }

    fn waiting(&self) -> Step {
        Step::Waiting(in_order(|name| self.held.iter().any(|held| held == name)))
    }
}

fn in_order(is_held: impl Fn(&str) -> bool) -> Vec<String> {
    MODIFIERS.into_iter().filter(|name| is_held(name)).map(str::to_string).collect()
}

/// The symbol's name in Umbriel's config, from GTK's name for it.
pub fn key_name(symbol: u32, name: &str) -> String {
    match name {
        "Super_L" | "Super_R" => "Super".into(),
        "Control_L" | "Control_R" => "Ctrl".into(),
        // With Shift held, some layouts give the second one.
        "Alt_L" | "Alt_R" | "Meta_L" | "Meta_R" => "Alt".into(),
        "Shift_L" | "Shift_R" => "Shift".into(),
        // GTK leaves out the start of the names of media keys.
        _ if (0x1008_0000..0x1009_0000).contains(&symbol) && !name.starts_with("XF86") => format!("XF86{name}"),
        // Umbriel ignores case. `K` and `Comma` are easier to read.
        _ => name[..1].to_ascii_uppercase() + &name[1..],
    }
}

#[cfg(target_os = "linux")]
pub use keyboard::{start, stop};

#[cfg(target_os = "linux")]
mod keyboard {
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    use gtk::gdk::{EventKey, GrabStatus, Keymap, ModifierType, Seat, SeatCapabilities, keys::Key};
    use gtk::glib::{self, Propagation, SignalHandlerId};
    use gtk::prelude::*;
    use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
    use tokio::sync::oneshot;

    use super::{KeyPress, Recording, Step, key_name};
    use crate::message::{AppMessage, MessageCode};

    /// A page that stopped working must not keep the keyboard.
    const LONGEST: Duration = Duration::from_secs(30);

    struct Active {
        id: u32,
        app: AppHandle,
        window: gtk::ApplicationWindow,
        seat: Seat,
        handlers: Vec<SignalHandlerId>,
        recording: Recording,
    }

    // GTK objects only live on the main thread.
    thread_local! {
        static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
        static COUNT: Cell<u32> = const { Cell::new(0) };
    }

    /// Takes the keyboard. The events `recording-step` and `recording-ended` tell what happens.
    pub async fn start(window: WebviewWindow) -> Result<(), AppMessage> {
        let refused = || AppMessage::new(MessageCode::RecordingRefused, []);
        let (sender, receiver) = oneshot::channel();
        let app = window.app_handle().clone();
        let begin = {
            let window = window.clone();
            move || {
                let _ = sender.send(window.gtk_window().ok().and_then(|window| begin(app, window)));
            }
        };
        window.run_on_main_thread(begin).map_err(|_| refused())?;
        receiver.await.ok().flatten().ok_or_else(refused)
    }

    /// Gives the keyboard back. Does nothing when nothing is being recorded.
    pub fn stop(app: &AppHandle) {
        let _ = app.run_on_main_thread(|| end(None));
    }

    fn begin(app: AppHandle, window: gtk::ApplicationWindow) -> Option<()> {
        end(None);
        let surface = window.window()?;
        let seat = surface.display().default_seat()?;
        // While this lasts, GTK asks the compositor to send it every shortcut.
        let status = seat.grab(&surface, SeatCapabilities::KEYBOARD, true, None, None, None);
        if status != GrabStatus::Success {
            return None;
        }
        // Stopping the events keeps them from the page.
        let handlers = vec![
            window.connect_key_press_event(|_, event| handle(event, Recording::press)),
            window.connect_key_release_event(|_, event| handle(event, Recording::release)),
            window.connect_focus_out_event(|_, _| {
                end(None);
                Propagation::Proceed
            }),
            window.connect_unmap(|_| end(None)),
        ];
        let id = COUNT.get() + 1;
        COUNT.set(id);
        ACTIVE.set(Some(Active { id, app, window, seat, handlers, recording: Recording::default() }));
        glib::timeout_add_local_once(LONGEST, move || {
            if ACTIVE.with_borrow(|active| active.as_ref().is_some_and(|active| active.id == id)) {
                end(None);
            }
        });
        Some(())
    }

    fn end(chord: Option<String>) {
        // Taken first, because giving the keyboard back can cause events that end up here again.
        let Some(active) = ACTIVE.take() else { return };
        for handler in active.handlers {
            active.window.disconnect(handler);
        }
        active.seat.ungrab();
        let _ = active.app.emit("recording-ended", chord);
    }

    fn handle(event: &EventKey, change: fn(&mut Recording, KeyPress) -> Step) -> Propagation {
        let Some(key) = key_press(event) else { return Propagation::Stop };
        let step = ACTIVE.with_borrow_mut(|active| {
            let active = active.as_mut()?;
            let step = change(&mut active.recording, key);
            if let Step::Waiting(held) = &step {
                let _ = active.app.emit("recording-step", held);
            }
            Some(step)
        });
        match step {
            Some(Step::Done(chord)) => end(Some(chord)),
            Some(Step::Cancelled) => end(None),
            _ => {}
        }
        Propagation::Stop
    }

    fn key_press(event: &EventKey) -> Option<KeyPress> {
        let key = symbol(event);
        let name = key.name()?;
        let state = event.state();
        let held = [
            (ModifierType::SUPER_MASK | ModifierType::MOD4_MASK, "Super"),
            (ModifierType::CONTROL_MASK, "Ctrl"),
            (ModifierType::MOD1_MASK, "Alt"),
            (ModifierType::SHIFT_MASK, "Shift"),
        ];
        let modifiers = held.iter().filter(|(mask, _)| state.intersects(*mask)).map(|(_, name)| name.to_string());
        Some(KeyPress { key: key_name(*key, &name), is_modifier: event.is_modifier(), modifiers: modifiers.collect() })
    }

    /// The symbol without Shift, chosen like Umbriel's `rawShortcutKeysym`: one that no Latin
    /// keyboard has is replaced with that of another layout.
    fn symbol(event: &EventKey) -> Key {
        let keymap = event.window().and_then(|window| Keymap::for_display(&window.display()));
        let entries = keymap.map(|keymap| keymap.entries_for_keycode(event.hardware_keycode().into()));
        let mut plain: Vec<_> = entries.into_iter().flatten().filter(|(key, _)| key.level() == 0).collect();
        plain.sort_by_key(|(key, _)| (key.group() != i32::from(event.group()), key.group()));
        let mut symbols = plain.into_iter().map(|(_, symbol)| Key::from(symbol));
        let Some(active) = symbols.next() else { return event.keyval() };
        let is_foreign = active.to_unicode().is_some_and(|letter| !letter.is_ascii());
        let latin = |key: &Key| key.to_unicode().is_some_and(|letter| (' '..='~').contains(&letter));
        if is_foreign { symbols.find(latin).unwrap_or(active) } else { active }
    }
}
