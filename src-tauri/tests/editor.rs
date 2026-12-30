use toml_edit::{DocumentMut, Value};
use umbriel_settings_lib::editor::{Edit, EditError, add_include, apply, is_set, move_include, remove_include, rename_includes};

const CONFIG: &str = r#"# My config
[include]
files = [
  "general.toml", # first
]
optional.files = ["noctalia.toml"] # last

# How windows look
[appearance]
# Not too round
corner_radius = 10 # ten
blur.enabled = true

[input.keyboard]
layout = 'us,de'

[output."Dell U27.5 X"] # desk
scale = 1.0
position = [0, 0]
"#;

const APP_INDEX: &str = "umbriel-settings/index.toml";

fn path(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|key| key.to_string()).collect()
}

fn set(text: &str, keys: &[&str], value: impl Into<Value>) -> Result<String, EditError> {
    apply(text, &[Edit::Set { path: path(keys), value: value.into() }])
}

fn remove(text: &str, keys: &[&str]) -> Result<String, EditError> {
    apply(text, &[Edit::Remove { path: path(keys) }])
}

#[test]
fn replacing_a_value_changes_only_that_value() {
    let expected = CONFIG.replace("= 10 #", "= 12 #");
    assert_eq!(set(CONFIG, &["appearance", "corner_radius"], 12).unwrap(), expected);
    let expected = CONFIG.replace("enabled = true", "enabled = false");
    assert_eq!(set(CONFIG, &["appearance", "blur", "enabled"], false).unwrap(), expected);
    let expected = CONFIG.replace("scale = 1.0", "scale = 1.5");
    assert_eq!(set(CONFIG, &["output", "Dell U27.5 X", "scale"], 1.5).unwrap(), expected);
}

#[test]
fn a_new_key_joins_its_existing_table() {
    let expected = CONFIG.replace("blur.enabled = true\n", "blur.enabled = true\nborder_width = 2\n");
    assert_eq!(set(CONFIG, &["appearance", "border_width"], 2).unwrap(), expected);
    let expected = CONFIG.replace("blur.enabled = true\n", "blur.enabled = true\nblur.radius = 3\n");
    assert_eq!(set(CONFIG, &["appearance", "blur", "radius"], 3).unwrap(), expected);
    assert_eq!(set("[a] # note\n\n[b]\n", &["a", "x"], 1).unwrap(), "[a] # note\nx = 1\n\n[b]\n");
    assert_eq!(set("[a]\nx = 1", &["a", "y"], 2).unwrap(), "[a]\nx = 1\ny = 2\n");
}

#[test]
fn a_new_key_joins_a_table_known_only_by_its_children() {
    let text = "[input]\nx = 1\n[input.mouse.deep]\ny = 1\n";
    let result = set(text, &["input", "mouse", "speed"], 2).unwrap();
    assert_eq!(result, format!("{text}\n[input.mouse]\nspeed = 2\n"));
}

#[test]
fn a_new_key_joins_an_inline_table() {
    let text = "[input]\nmouse = { speed = 1 } # fast\n";
    let expected = "[input]\nmouse = { speed = 1, accel = 2 } # fast\n";
    assert_eq!(set(text, &["input", "mouse", "accel"], 2).unwrap(), expected);
    let expected = "[input]\nmouse = { speed = 3 } # fast\n";
    assert_eq!(set(text, &["input", "mouse", "speed"], 3).unwrap(), expected);
}

#[test]
fn a_new_table_is_added_with_quoted_names() {
    let result = set("", &["output", "Dell U27.5 X", "scale"], 1.5).unwrap();
    assert_eq!(result, "[output.\"Dell U27.5 X\"]\nscale = 1.5\n");
}

#[test]
fn removing_a_value_keeps_the_comment_lines_above_it() {
    let expected = CONFIG.replace("corner_radius = 10 # ten\n", "");
    assert_eq!(remove(CONFIG, &["appearance", "corner_radius"]).unwrap(), expected);
    let text = "a = [\n  1,\n  2,\n]\nb = { x = 1, y = 2 }\n";
    assert_eq!(remove(text, &["a"]).unwrap(), "b = { x = 1, y = 2 }\n");
    assert!(!is_set(&remove(text, &["b", "x"]).unwrap(), &path(&["b", "x"])));
}

#[test]
fn removing_the_last_key_keeps_comments() {
    assert_eq!(remove("[a]\n# note\nb = 1\n", &["a", "b"]).unwrap(), "[a]\n# note\n");
}

#[test]
fn removing_a_missing_key_changes_nothing() {
    assert_eq!(remove(CONFIG, &["appearance", "nope"]).unwrap(), CONFIG);
    assert_eq!(remove(CONFIG, &["nope", "nope"]).unwrap(), CONFIG);
}

#[test]
fn edits_are_refused_when_a_parent_is_a_plain_value() {
    let result = set(CONFIG, &["appearance", "corner_radius", "x"], 1);
    assert_eq!(result, Err(EditError::NotATable(path(&["appearance", "corner_radius"]))));
}

#[test]
fn a_table_is_not_replaced_by_a_plain_value() {
    let keys = ["input", "keyboard"];
    assert_eq!(set(CONFIG, &keys, 1), Err(EditError::NotATable(path(&keys))));
    let keys = ["appearance", "blur"];
    assert_eq!(set(CONFIG, &keys, 1), Err(EditError::NotATable(path(&keys))));
    assert_eq!(remove(CONFIG, &keys), Err(EditError::NotATable(path(&keys))));
}

#[test]
fn an_array_with_comments_inside_is_not_replaced() {
    let list = || Value::Array(["x"].into_iter().collect());
    assert_eq!(set(CONFIG, &["include", "files"], list()), Err(EditError::LosesComment));
    assert_eq!(remove(CONFIG, &["include", "files"]), Err(EditError::LosesComment));
    // A "#" inside a string is no comment.
    assert!(set("a = ['#fff']\n", &["a"], list()).is_ok());
}

#[test]
fn an_include_goes_before_noctalia() {
    let expected = CONFIG.replace("[\"noctalia.toml\"]", "[\"umbriel-settings/index.toml\", \"noctalia.toml\"]");
    assert_eq!(add_include(CONFIG, true, APP_INDEX, Some("noctalia.toml")).unwrap(), expected);
    let expected = CONFIG.replace("[\"noctalia.toml\"]", "[\"noctalia.toml\", \"x.toml\"]");
    assert_eq!(add_include(CONFIG, true, "x.toml", None).unwrap(), expected);
}

#[test]
fn an_include_joins_a_list_with_one_entry_per_line() {
    let expected = CONFIG.replace("  \"general.toml\", # first\n", "  \"general.toml\",\n  \"x.toml\", # first\n");
    assert_eq!(add_include(CONFIG, false, "x.toml", None).unwrap(), expected);
    let text = "include.files = [\n    \"a\",\n    \"noctalia.toml\",\n]\n";
    let expected = "include.files = [\n    \"a\",\n    \"x.toml\",\n    \"noctalia.toml\",\n]\n";
    assert_eq!(add_include(text, false, "x.toml", Some("noctalia.toml")).unwrap(), expected);
}

#[test]
fn an_include_is_created_when_there_is_none() {
    for text in ["a = 1\n", "", "[include]\nfiles = []\n", "[include.optional]\nfiles = []\n"] {
        let result = add_include(text, true, APP_INDEX, Some("noctalia.toml")).unwrap();
        let document: DocumentMut = result.parse().unwrap();
        let files = document["include"]["optional"]["files"].as_array().unwrap();
        assert_eq!(files.iter().map(|file| file.as_str().unwrap()).collect::<Vec<_>>(), [APP_INDEX], "{result}");
    }
}

#[test]
fn adding_an_include_twice_changes_nothing() {
    let once = add_include(CONFIG, true, APP_INDEX, Some("noctalia.toml")).unwrap();
    assert_eq!(add_include(&once, true, APP_INDEX, Some("noctalia.toml")).unwrap(), once);
}

#[test]
fn includes_can_be_renamed() {
    let result = rename_includes(CONFIG, &|name| (name == "general.toml").then(|| ".staged.toml".into())).unwrap();
    assert_eq!(result, CONFIG.replace("general.toml", ".staged.toml"));
}

#[test]
fn an_include_can_be_removed() {
    let gone = |text: &str, raw: &str| remove_include(text, raw).unwrap();
    assert_eq!(gone(CONFIG, "general.toml"), CONFIG.replace("  \"general.toml\", # first\n", ""));
    assert_eq!(gone(CONFIG, "noctalia.toml"), CONFIG.replace("[\"noctalia.toml\"]", "[]"));
    assert_eq!(gone(CONFIG, "other.toml"), CONFIG);
    let line = "include.files = [\"a\", \"b\", \"c\"] # all\n";
    assert_eq!(gone(line, "a"), "include.files = [\"b\", \"c\"] # all\n");
    assert_eq!(gone(line, "b"), "include.files = [\"a\", \"c\"] # all\n");
    assert_eq!(gone(line, "c"), "include.files = [\"a\", \"b\"] # all\n");
    let lines = "include.files = [\n  # one\n  \"a\",\n  # two\n  \"b\" # , end\n]\n";
    assert_eq!(gone(lines, "b"), "include.files = [\n  # one\n  \"a\",\n  # two\n]\n");
    let both = "include.files = [\"a\"]\ninclude.optional.files = [\"a\", \"b\"]\n";
    assert_eq!(gone(both, "a"), "include.files = []\ninclude.optional.files = [\"b\"]\n");
}

#[test]
fn windows_line_endings_survive() {
    let text = CONFIG.replace('\n', "\r\n");
    let expected = text.replace("= 10 #", "= 12 #");
    assert_eq!(set(&text, &["appearance", "corner_radius"], 12).unwrap(), expected);
    let result = set(&text, &["appearance", "border_width"], 2).unwrap();
    assert_eq!(result.matches('\n').count(), result.matches("\r\n").count());
    assert_eq!(remove(&text, &["appearance", "corner_radius"]).unwrap(), text.replace("corner_radius = 10 # ten\r\n", ""));
}

#[test]
fn text_that_is_not_toml_is_refused() {
    assert!(matches!(set("[a", &["a", "b"], 1), Err(EditError::Invalid(_))));
}

#[test]
fn an_include_can_be_moved() {
    let moved = |text: &str, raw: &str, before: Option<&str>| move_include(text, raw, before).unwrap();
    let line = "include.files = [\"a\", \"b\", \"c\"] # all\n";
    assert_eq!(moved(line, "a", None), "include.files = [\"b\", \"c\", \"a\"] # all\n");
    assert_eq!(moved(line, "c", Some("a")), "include.files = [\"c\", \"a\", \"b\"] # all\n");
    assert_eq!(moved(line, "a", Some("b")), line);
    let lines = "include.optional.files = [ # mine\n  # one\n  \"a\", # A\n  # two\n  \"b\" # B\n  # end\n]\n";
    let expected = "include.optional.files = [ # mine\n  # two\n  \"b\", # B\n  # one\n  \"a\" # A\n  # end\n]\n";
    assert_eq!(moved(lines, "a", None), expected);
    assert_eq!(moved(expected, "a", Some("b")), lines);
    let comma = "include.files = [\n  \"a\",\n  \"b\",\n]\n";
    assert_eq!(moved(comma, "b", Some("a")), "include.files = [\n  \"b\",\n  \"a\",\n]\n");
}

#[test]
fn an_include_that_can_not_be_moved() {
    let text = "include.files = [\"a\", \"b\"]\ninclude.optional.files = [\"c\"]\n";
    for (raw, before) in [("x", None), ("a", Some("x")), ("a", Some("c"))] {
        assert_eq!(move_include(text, raw, before), Err(EditError::Unexpected), "{raw}");
    }
    // It isn't clear which file the comment is about.
    let mixed = "include.files = [\"a\", # first\n  \"b\"]\n";
    assert_eq!(move_include(mixed, "a", None), Err(EditError::LosesComment));
}
