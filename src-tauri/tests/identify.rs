use serde_json::json;
use umbriel_settings_lib::identify::{labels, style};
use umbriel_settings_lib::umbriel::Display;

fn display(name: &str, label: &str, position: [i32; 2], enabled: bool) -> Display {
    Display {
        name: name.into(),
        config_name: None,
        description: String::new(),
        label: label.into(),
        modes: Vec::new(),
        mode: None,
        preferred_mode: None,
        enabled,
        position,
        scale: 1.0,
        transform: "normal".into(),
        hdr_active: false,
        can_hdr: None,
        can_vrr: false,
    }
}

#[test]
fn monitors_are_matched_by_their_place() {
    let displays = [
        display("DP-1", "Acme Vista 27", [0, 0], true),
        display("HDMI-A-1", "Nova Office 24", [-1200, 40], true),
        display("eDP-1", "eDP-1", [2560, 0], true),
    ];
    let found = labels(&[[-1200, 40], [2560, 0], [0, 0], [9, 9]], &displays);
    let expected = json!(["Nova Office 24\nHDMI-A-1", "eDP-1", "Acme Vista 27\nDP-1", null]);
    assert_eq!(json!(found), expected);
}

#[test]
fn mirrored_displays_share_a_label() {
    let displays = [display("DP-1", "Vista", [0, 0], true), display("DP-2", "DP-2", [0, 0], true)];
    let both = Some("Vista\nDP-1\n\nDP-2".to_string());
    assert_eq!(labels(&[[0, 0], [0, 0]], &displays), [both.clone(), both]);
}

#[test]
fn a_display_that_is_off_has_no_label() {
    let displays = [display("DP-1", "Vista", [0, 0], true), display("DP-2", "Office", [0, 0], false)];
    assert_eq!(labels(&[[0, 0]], &displays), [Some("Vista\nDP-1".to_string())]);
}

#[test]
fn colors_lose_the_opacity_gtk_does_not_know() {
    let css = style("#AABBCCDD", "#112233FF");
    assert!(css.contains("background: #AABBCC;") && css.contains("color: #112233;"), "{css}");
    // Anything else could change the style of the whole app.
    assert!(!style("red; } * { color: red", "#112233FF").contains("red"));
}
