use umbriel_settings_lib::recorder::{KeyPress, Recording, Step, key_name};

fn key(name: &str, modifiers: &[&str]) -> KeyPress {
    let is_modifier = ["Super", "Shift", "Ctrl", "Alt", "ISO_Level3_Shift"].contains(&name);
    KeyPress { key: name.into(), is_modifier, modifiers: modifiers.iter().map(|name| name.to_string()).collect() }
}

fn done(chord: &str) -> Step {
    Step::Done(chord.into())
}

fn waiting(held: &[&str]) -> Step {
    Step::Waiting(held.iter().map(|name| name.to_string()).collect())
}

#[test]
fn a_modifier_and_a_key() {
    let mut recording = Recording::default();
    assert_eq!(recording.press(key("Super", &[])), waiting(&["Super"]));
    assert_eq!(recording.press(key("K", &["Super"])), done("Super+K"));
}

#[test]
fn modifiers_have_one_order() {
    let mut recording = Recording::default();
    recording.press(key("Shift", &[]));
    assert_eq!(recording.press(key("Ctrl", &["Shift"])), waiting(&["Ctrl", "Shift"]));
    assert_eq!(recording.press(key("1", &["Shift", "Ctrl"])), done("Ctrl+Shift+1"));
}

#[test]
fn a_modifier_held_since_before_counts() {
    assert_eq!(Recording::default().press(key("K", &["Alt"])), done("Alt+K"));
}

#[test]
fn a_modifier_alone() {
    let mut recording = Recording::default();
    recording.press(key("Super", &[]));
    assert_eq!(recording.release(key("Super", &["Super"])), done("Super"));
}

#[test]
fn two_modifiers_without_a_key_mean_nothing() {
    let mut recording = Recording::default();
    recording.press(key("Super", &[]));
    recording.press(key("Shift", &["Super"]));
    assert_eq!(recording.release(key("Super", &["Super", "Shift"])), waiting(&["Shift"]));
    assert_eq!(recording.release(key("Shift", &["Shift"])), waiting(&[]));
    // It starts again after that.
    recording.press(key("Alt", &[]));
    assert_eq!(recording.release(key("Alt", &["Alt"])), done("Alt"));
}

#[test]
fn keys_without_modifiers() {
    assert_eq!(Recording::default().press(key("XF86AudioMute", &[])), done("XF86AudioMute"));
    assert_eq!(Recording::default().press(key("ISO_Level3_Shift", &[])), waiting(&[]));
}

#[test]
fn escape_alone_cancels() {
    assert_eq!(Recording::default().press(key("Escape", &[])), Step::Cancelled);
    let mut recording = Recording::default();
    recording.press(key("Super", &[]));
    assert_eq!(recording.press(key("Escape", &["Super"])), done("Super+Escape"));
}

#[test]
fn a_release_of_a_key_pressed_before_is_ignored() {
    let mut recording = Recording::default();
    assert_eq!(recording.release(key("Return", &[])), waiting(&[]));
    assert_eq!(recording.release(key("Alt", &["Alt"])), waiting(&[]));
}

#[test]
fn keys_have_the_names_umbriel_knows() {
    let names = [
        (0xffeb, "Super_L", "Super"),
        (0xffe4, "Control_R", "Ctrl"),
        (0x6b, "k", "K"),
        (0x2c, "comma", "Comma"),
        (0xff51, "Left", "Left"),
        // GTK leaves out the start of these.
        (0x1008ff12, "AudioMute", "XF86AudioMute"),
    ];
    for (symbol, gtk, umbriel) in names {
        assert_eq!(key_name(symbol, gtk), umbriel);
    }
}
