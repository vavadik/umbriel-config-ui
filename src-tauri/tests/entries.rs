use serde_json::json;
use toml_edit::{Document, Value};
use umbriel_settings_lib::editor::{
    Edit, EditError, EntryAt, edit_entry, entry_text, insert_entry, new_entry, remove_entry,
};

const RULES: &str = r#"# My rules

# Browser goes
# to the second workspace
[[window_rule]] # browser
match.app_id = "^browser$"
# keep it wide
default_scrolling_extent = 1.0 # full

[[window_rule]]
opacity = 0.9
[window_rule.match]
app_id = "notes"

# Not about the next line

[appearance]
corner_radius = 10

[[window_rule]]
match.title = 'Player'"#; // no newline at the end

fn path(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|key| key.to_string()).collect()
}

fn at(list: &[&str], index: usize) -> EntryAt {
    EntryAt { list: path(list), index }
}

fn rule(index: usize) -> EntryAt {
    at(&["window_rule"], index)
}

fn set(keys: &[&str], value: impl Into<Value>) -> Edit {
    Edit::Set { path: path(keys), value: value.into() }
}

fn remove(keys: &[&str]) -> Edit {
    Edit::Remove { path: path(keys) }
}

fn count(text: &str) -> usize {
    Document::parse(text).unwrap()["window_rule"].as_array_of_tables().unwrap().len()
}

#[test]
fn an_entry_includes_the_comment_above_it() {
    let text = entry_text(RULES, &rule(0)).unwrap();
    assert!(text.starts_with("# Browser goes\n# to the second"), "{text}");
    assert!(text.ends_with("# full\n"), "{text}");
}

#[test]
fn an_entry_includes_its_sub_tables() {
    let text = entry_text(RULES, &rule(1)).unwrap();
    assert!(text.starts_with("[[window_rule]]\nopacity"), "{text}");
    assert!(text.ends_with("app_id = \"notes\"\n"), "{text}");
}

#[test]
fn changing_a_field_changes_only_that_value() {
    let result = edit_entry(RULES, &rule(0), &[set(&["default_scrolling_extent"], 0.5)]).unwrap();
    assert_eq!(result, RULES.replace("= 1.0 #", "= 0.5 #"));
    let result = edit_entry(RULES, &rule(2), &[set(&["match", "title"], "Radio")]).unwrap();
    assert_eq!(result, RULES.replace("'Player'", "\"Radio\""));
}

#[test]
fn a_new_field_goes_before_the_sub_tables() {
    let result = edit_entry(RULES, &rule(1), &[set(&["blur"], true)]).unwrap();
    assert_eq!(result, RULES.replace("opacity = 0.9\n", "opacity = 0.9\nblur = true\n"));
}

#[test]
fn a_new_condition_follows_the_style_of_the_entry() {
    let edits = [set(&["match", "title"], "x")];
    let result = edit_entry(RULES, &rule(0), &edits).unwrap();
    assert_eq!(result, RULES.replace("^browser$\"\n", "^browser$\"\nmatch.title = \"x\"\n"));
    let result = edit_entry(RULES, &rule(1), &edits).unwrap();
    assert_eq!(result, RULES.replace("\"notes\"\n", "\"notes\"\ntitle = \"x\"\n"));
}

#[test]
fn an_empty_entry_can_be_filled() {
    let result = edit_entry("[[window_rule]]", &rule(0), &[set(&["match", "title"], "x"), set(&["blur"], true)]);
    assert_eq!(result.unwrap(), "[[window_rule]]\nmatch.title = \"x\"\nblur = true\n");
}

#[test]
fn removing_the_last_condition_removes_the_empty_table() {
    let result = edit_entry(RULES, &rule(1), &[remove(&["match", "app_id"])]).unwrap();
    assert_eq!(result, RULES.replace("[window_rule.match]\napp_id = \"notes\"\n", ""));
    let inline = "[[window_rule]]\nmatch = { title = \"x\" }\nblur = true\n";
    let result = edit_entry(inline, &rule(0), &[remove(&["match", "title"])]).unwrap();
    assert_eq!(result, "[[window_rule]]\nblur = true\n");
}

#[test]
fn removing_an_entry_removes_exactly_its_text() {
    for index in 0..3 {
        let entry = entry_text(RULES, &rule(index)).unwrap();
        let result = remove_entry(RULES, &rule(index)).unwrap();
        let expected = if index == 2 {
            RULES.replace(&format!("\n{}", entry.trim_end()), "")
        } else {
            RULES.replace(&format!("{entry}\n"), "")
        };
        assert_eq!(result, expected);
        assert_eq!(count(&result), 2);
    }
}

#[test]
fn removing_the_only_entry_leaves_no_empty_list() {
    let text = "[[window_rule]]\nblur = true\n\n[appearance]\ncorner_radius = 1\n";
    assert_eq!(remove_entry(text, &rule(0)).unwrap(), "[appearance]\ncorner_radius = 1\n");
    assert_eq!(remove_entry("[[window_rule]]\nblur = true\n", &rule(0)).unwrap(), "");
}

#[test]
fn inserting_at_the_end_handles_a_missing_newline() {
    let result = insert_entry(RULES, &rule(3), "[[window_rule]]\nblur = true\n").unwrap();
    assert_eq!(result, format!("{RULES}\n\n[[window_rule]]\nblur = true\n"));
    assert_eq!(count(&result), 4);
}

#[test]
fn inserting_into_a_file_without_the_list_appends_it() {
    let entry = "[[window_rule]]\nblur = true\n";
    let result = insert_entry("[appearance]\ncorner_radius = 1\n", &rule(0), entry).unwrap();
    assert_eq!(result, "[appearance]\ncorner_radius = 1\n\n[[window_rule]]\nblur = true\n");
    assert_eq!(insert_entry("", &rule(0), entry).unwrap(), entry);
}

#[test]
fn moving_there_and_back_restores_the_text() {
    let entry = entry_text(RULES, &rule(0)).unwrap();
    let there = insert_entry(&remove_entry(RULES, &rule(0)).unwrap(), &rule(1), &entry).unwrap();
    assert_ne!(there, RULES);
    assert_eq!(entry_text(&there, &rule(1)).unwrap(), entry);
    let back = insert_entry(&remove_entry(&there, &rule(1)).unwrap(), &rule(0), &entry).unwrap();
    assert_eq!(back, RULES);
}

#[test]
fn a_split_entry_is_refused() {
    let text = "[[scratchpad]]\nname = \"a\"\n\n[appearance]\ncorner_radius = 1\n\n[scratchpad.size]\nx = 1\n";
    let pad = at(&["scratchpad"], 0);
    assert_eq!(entry_text(text, &pad), Err(EditError::Split));
    assert_eq!(remove_entry(text, &pad), Err(EditError::Split));
    assert_eq!(edit_entry(text, &pad, &[set(&["name"], "b")]), Err(EditError::Split));
    assert_eq!(insert_entry(text, &pad, "[[scratchpad]]\nname = \"b\"\n"), Err(EditError::Split));
}

#[test]
fn a_list_on_one_line_is_refused() {
    for text in ["window_rule = [{ opacity = 0.5 }]\n", "window_rule = []\n"] {
        assert_eq!(entry_text(text, &rule(0)), Err(EditError::Inline));
        assert_eq!(remove_entry(text, &rule(0)), Err(EditError::Inline));
        assert_eq!(edit_entry(text, &rule(0), &[set(&["blur"], true)]), Err(EditError::Inline));
        assert_eq!(insert_entry(text, &rule(0), "[[window_rule]]\nblur = true\n"), Err(EditError::Inline));
    }
}

#[test]
fn an_entry_that_is_not_there_is_refused() {
    assert_eq!(entry_text(RULES, &rule(3)), Err(EditError::Unexpected));
    assert_eq!(entry_text("", &rule(0)), Err(EditError::Unexpected));
}

#[test]
fn passes_of_a_preset_are_a_list_too() {
    let text = "[effects.preset.other]\nkind = \"window\"\n[[effects.preset.other.passes]]\nshader = \"a\"\n\n\
                [effects.preset.\"my.preset\"]\nkind = \"window\"\n[[effects.preset.\"my.preset\".passes]]\nshader = \"a\"\n";
    let pass = at(&["effects", "preset", "my.preset", "passes"], 0);
    let (first, second) = text.split_at(text.find("\n\n").unwrap());
    let result = edit_entry(text, &pass, &[set(&["shader"], "b")]).unwrap();
    assert_eq!(result, format!("{first}{}", second.replace("\"a\"", "\"b\"")));
    let entry = new_entry(&pass.list, &json!({ "shader": "c" })).unwrap();
    assert_eq!(entry, "[[effects.preset.\"my.preset\".passes]]\nshader = \"c\"\n");
    let result = insert_entry(text, &at(&["effects", "preset", "my.preset", "passes"], 1), &entry).unwrap();
    assert_eq!(result, format!("{text}\n{entry}"));
}

#[test]
fn line_endings_are_kept() {
    let text = RULES.replace('\n', "\r\n");
    let only_crlf = |text: &str| !text.replace("\r\n", "").contains('\n');
    assert!(only_crlf(&edit_entry(&text, &rule(1), &[set(&["blur"], true)]).unwrap()));
    assert!(only_crlf(&remove_entry(&text, &rule(1)).unwrap()));
    assert!(only_crlf(&insert_entry(&text, &rule(3), "[[window_rule]]\nblur = true\n").unwrap()));
}

#[test]
fn a_new_entry_starts_with_what_identifies_it() {
    let value = json!({ "blur": true, "match": { "app_id": ["a", "b"] }, "default_workspace": 2 });
    let entry = new_entry(&path(&["window_rule"]), &value).unwrap();
    assert_eq!(entry, "[[window_rule]]\nmatch.app_id = [\"a\", \"b\"]\nblur = true\ndefault_workspace = 2\n");
    assert_eq!(new_entry(&path(&["window_rule"]), &json!({ "blur": null })), Err(EditError::Unexpected));
}
