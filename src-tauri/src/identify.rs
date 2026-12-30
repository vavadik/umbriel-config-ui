//! Shows each display's name on it for a moment.

use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{Align, CssProvider, Justification, Label, STYLE_PROVIDER_PRIORITY_APPLICATION, Window, WindowType, gdk, glib};

use crate::theme::Theme;
use crate::umbriel::Display;

pub const DURATION: Duration = Duration::from_secs(3);
/// Umbriel's own colours, until it sends others.
const BACKGROUND: &str = "#7AA3FF";
const TEXT: &str = "#141419";

/// What to show on each monitor. GTK doesn't know their ports, so only the place tells which is which.
pub fn labels(monitors: &[[i32; 2]], displays: &[Display]) -> Vec<Option<String>> {
    let name = |display: &Display| match display.label == display.name {
        true => display.name.clone(),
        false => format!("{}\n{}", display.label, display.name),
    };
    let label = |place: &[i32; 2]| {
        let here = displays.iter().filter(|display| display.enabled && display.position == *place);
        here.map(name).collect::<Vec<_>>().join("\n\n")
    };
    monitors.iter().map(|place| Some(label(place)).filter(|label| !label.is_empty())).collect()
}

/// GTK doesn't read colours with opacity.
pub fn style(background: &str, text: &str) -> String {
    let plain = |color: &str, standard: &str| {
        let is_color = color.starts_with('#') && color.len() >= 7 && color[1..].chars().all(|c| c.is_ascii_hexdigit());
        if is_color { color[..7].to_string() } else { standard.to_string() }
    };
    let (background, text) = (plain(background, BACKGROUND), plain(text, TEXT));
    format!(
        "window {{ background: transparent; }}
         label {{ background: {background}; color: {text}; font-size: 48px; font-weight: bold; padding: 36px 56px; border-radius: 24px; }}"
    )
}

/// Has to run on the main thread.
pub fn show(displays: &[Display], theme: Option<&Theme>) {
    let Some(display) = gdk::Display::default() else { return };
    let screen = display.default_screen();
    let count = display.n_monitors();
    let places: Vec<_> = (0..count)
        .map(|index| display.monitor(index).map(|monitor| monitor.geometry()).map_or([i32::MIN; 2], |at| [at.x(), at.y()]))
        .collect();
    let provider = CssProvider::new();
    let css = theme.map_or_else(|| style("", ""), |theme| style(&theme.accent_primary, &theme.background));
    if provider.load_from_data(css.as_bytes()).is_err() {
        return;
    }

    let windows: Vec<Window> = labels(&places, displays)
        .into_iter()
        .zip(0..)
        .filter_map(|(text, monitor)| {
            let text = text?;
            let window = Window::new(WindowType::Toplevel);
            window.set_title(&text.replace('\n', " "));
            window.set_decorated(false);
            window.set_skip_taskbar_hint(true);
            window.set_app_paintable(true);
            window.set_visual(screen.rgba_visual().as_ref());
            let label = Label::new(Some(&text));
            label.set_halign(Align::Center);
            label.set_valign(Align::Center);
            label.set_justify(Justification::Center);
            // Only for these two, so the app itself keeps its style.
            window.style_context().add_provider(&provider, STYLE_PROVIDER_PRIORITY_APPLICATION);
            label.style_context().add_provider(&provider, STYLE_PROVIDER_PRIORITY_APPLICATION);
            window.add(&label);
            window.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::KEY_PRESS_MASK);
            window.fullscreen_on_monitor(&screen, monitor);
            Some(window)
        })
        .collect();

    let windows = Rc::new(windows);
    for window in windows.iter() {
        let all = Rc::downgrade(&windows);
        let close = move || {
            if let Some(windows) = all.upgrade() {
                windows.iter().for_each(|window| window.hide());
            }
            glib::Propagation::Stop
        };
        window.connect_button_press_event({
            let close = close.clone();
            move |_, _| close()
        });
        window.connect_key_press_event(move |_, _| close());
        window.show_all();
    }
    // Also keeps them alive until then.
    glib::timeout_add_local_once(DURATION, move || {
        for window in windows.iter() {
            // SAFETY: nothing uses the window after this.
            unsafe { window.destroy() };
        }
    });
}
