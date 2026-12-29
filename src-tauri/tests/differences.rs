use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};
use umbriel_settings_lib::config_tree::{LoadedConfig, Text, load_config_with};
use umbriel_settings_lib::transfer::{differences, values_of};

/// A config that is only in memory.
fn config(files: &[(&str, &str)]) -> LoadedConfig {
    let replaced: BTreeMap<_, _> = files.iter().map(|(name, text)| (Path::new(*name), Text::Is(text))).collect();
    load_config_with(Path::new("/nowhere/config.toml"), &|_| None, &replaced).unwrap()
}

fn found(before: &LoadedConfig, after: &LoadedConfig) -> Vec<(String, Option<Value>, Option<Value>)> {
    let (values, _) = differences(Some(before), after);
    values.into_iter().map(|value| (value.path.join(" "), value.before, value.after)).collect()
}

#[test]
fn the_last_file_decides_a_value() {
    let config = config(&[
        ("/nowhere/config.toml", "include.files = [\"a.toml\"]\n[layout]\ngap = 2\n"),
        ("/nowhere/a.toml", "[layout]\ngap = 1\n[output.\"A.1\"]\nscale = 1.5\n"),
    ]);
    let values: Vec<_> = values_of(&config).into_iter().map(|(path, value)| (path.join(" "), value)).collect();
    assert_eq!(values, [("layout gap".to_string(), json!(2)), ("output A.1 scale".to_string(), json!(1.5))]);
}

#[test]
fn only_real_differences_count() {
    let before = config(&[
        ("/nowhere/config.toml", "include.files = [\"a.toml\"]\n[layout]\ngap = 2\nold = true\n"),
        ("/nowhere/a.toml", "[appearance]\nwidth = 1\n"),
    ]);
    // The width moved to another file and is written differently.
    let after = config(&[("/nowhere/config.toml", "[layout]\ngap = 3\nnew = \"x\"\n[appearance]\nwidth = 1.0\n")]);
    let expected = [
        ("layout gap", Some(json!(2)), Some(json!(3))),
        ("layout new", None, Some(json!("x"))),
        ("layout old", Some(json!(true)), None),
    ];
    assert_eq!(found(&before, &after), expected.map(|(path, before, after)| (path.to_string(), before, after)));
    assert_eq!(differences(None, &after).0.len(), 3);
}

#[test]
fn equal_list_entries_are_counted() {
    let rule = |id: &str| format!("[[window_rule]]\nmatch.app_id = \"{id}\"\n");
    let before = config(&[("/nowhere/config.toml", &[rule("a"), rule("a"), rule("b")].concat())]);
    let after = config(&[("/nowhere/config.toml", &[rule("c"), rule("a")].concat())]);
    let (values, lists) = differences(Some(&before), &after);
    assert!(values.is_empty());
    assert_eq!(lists.len(), 1);
    let id = |id: &str| json!({"match": {"app_id": id}});
    assert_eq!((&lists[0].added, &lists[0].removed), (&vec![id("c")], &vec![id("a"), id("b")]));
    // Another order can matter, because the last matching rule wins.
    let turned = config(&[("/nowhere/config.toml", &[rule("a"), rule("c")].concat())]);
    let (_, lists) = differences(Some(&after), &turned);
    assert!(lists[0].added.is_empty() && lists[0].removed.is_empty() && lists[0].reordered);
    assert!(differences(Some(&after), &after).1.is_empty());
}
