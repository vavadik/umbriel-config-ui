use umbriel_settings_lib::editor::{EditError, remove_named, rename};

const TEXT: &str = r#"# Shaders
[effects.preset.a] # first
kind = "window"

[[effects.preset.a.passes]]
shader = "one"

[effects.preset.ab]
kind = "border"

[effects]
preset.c.kind = "window"

[output.DP-1]
scale = 1.0

[keybinds]
"Mod+K" = "window-close" # why
"Mod+J" = { action = "overview-toggle" }
"#;

fn path(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|key| key.to_string()).collect()
}

#[test]
fn renaming_changes_every_place() {
    let result = rename(TEXT, &path(&["effects", "preset", "a"]), "z").unwrap();
    assert_eq!(result, TEXT.replace("preset.a]", "preset.z]").replace("preset.a.passes", "preset.z.passes"));
    let result = rename(TEXT, &path(&["effects", "preset", "c"]), "z").unwrap();
    assert_eq!(result, TEXT.replace("preset.c.kind", "preset.z.kind"));
}

#[test]
fn names_are_quoted_when_needed() {
    let monitor = path(&["output", "DP-1"]);
    let result = rename(TEXT, &monitor, "Dell U27.5 X").unwrap();
    assert_eq!(result, TEXT.replace("[output.DP-1]", "[output.\"Dell U27.5 X\"]"));
    assert_eq!(rename(&result, &path(&["output", "Dell U27.5 X"]), "DP-1").unwrap(), TEXT);
}

#[test]
fn renaming_to_a_taken_name_is_refused() {
    assert_eq!(rename(TEXT, &path(&["keybinds", "Mod+K"]), "Mod+J"), Err(EditError::Unexpected));
}

#[test]
fn renaming_a_keybind_keeps_its_value_and_comment() {
    let result = rename(TEXT, &path(&["keybinds", "Mod+K"]), "Mod+L").unwrap();
    assert_eq!(result, TEXT.replace("Mod+K", "Mod+L"));
}

#[test]
fn names_inside_braces_can_be_renamed() {
    let text = "environment = { A = \"1\", B = \"2\" }\n";
    assert_eq!(rename(text, &path(&["environment", "B"]), "C").unwrap(), text.replace('B', "C"));
}

#[test]
fn removing_a_named_table_removes_everything_below_it() {
    let result = remove_named(TEXT, &path(&["effects", "preset", "a"])).unwrap();
    assert_eq!(result, &TEXT[TEXT.find("[effects.preset.ab]").unwrap()..]);
    let result = remove_named(TEXT, &path(&["effects", "preset", "c"])).unwrap();
    assert_eq!(result, TEXT.replace("preset.c.kind = \"window\"\n", ""));
}

#[test]
fn removing_a_plain_name_removes_its_line() {
    let result = remove_named(TEXT, &path(&["keybinds", "Mod+K"])).unwrap();
    assert_eq!(result, TEXT.replace("\"Mod+K\" = \"window-close\" # why\n", ""));
    let result = remove_named(TEXT, &path(&["keybinds", "Mod+J"])).unwrap();
    assert_eq!(result, TEXT.replace("\"Mod+J\" = { action = \"overview-toggle\" }\n", ""));
}

#[test]
fn removing_a_name_that_is_not_there_changes_nothing() {
    assert_eq!(remove_named(TEXT, &path(&["output", "HDMI-A-1"])).unwrap(), TEXT);
}
