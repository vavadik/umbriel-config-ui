mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use common::SCHEMA;
use serde_json::Value;
use tempfile::TempDir;
use umbriel_settings_lib::chord::same_chord;
use umbriel_settings_lib::config_tree::load_config;
use umbriel_settings_lib::message::MessageCode;
use umbriel_settings_lib::transfer::Planned;
use umbriel_settings_lib::transfer::merge::plan_merge;
use umbriel_settings_lib::transfer::replace::load_new;

struct Folder(TempDir);

const MAIN: &str = "[include]\nfiles = [\"general.toml\"]\noptional.files = [\"noctalia.toml\"]\n";

impl Folder {
    fn new(files: &[(&str, &str)]) -> Self {
        let folder = Self(tempfile::tempdir().unwrap());
        for (name, text) in [("config.toml", MAIN), ("general.toml", "")].iter().chain(files) {
            let path = folder.path(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        folder
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn merge_files(&self, files: &[(&str, &str)], sections: &[&str]) -> Planned {
        let env = |_: &str| None;
        let now = load_config(&self.path("config.toml"), &env).unwrap();
        let files: BTreeMap<_, _> = files.iter().map(|(name, text)| (self.path(name), text.to_string())).collect();
        let imported = load_new(&self.path("config.toml"), &files, &env).unwrap();
        let sections: Vec<_> = sections.iter().map(|section| section.to_string()).collect();
        plan_merge(&now, &imported, &files, &sections, &serde_json::from_str(SCHEMA).unwrap(), &env).unwrap()
    }

    fn merge(&self, text: &str, sections: &[&str]) -> Planned {
        self.merge_files(&[("config.toml", text)], sections)
    }

    fn texts(&self, planned: &Planned) -> BTreeMap<String, String> {
        let name = |path: &PathBuf| path.strip_prefix(self.0.path()).unwrap().display().to_string();
        planned.changes.iter().map(|change| (name(&change.path), change.after.clone().unwrap())).collect()
    }
}

#[test]
fn both_languages_agree_on_shortcuts() {
    let pairs: Value = serde_json::from_str(include_str!("fixtures/chords.json")).unwrap();
    for (key, expected) in [("same", true), ("different", false)] {
        for pair in pairs[key].as_array().unwrap() {
            let (a, b) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
            assert_eq!(same_chord(a, b, "Super"), expected, "{a} {b}");
        }
    }
    assert!(same_chord("Mod+A", "Alt+A", "Alt") && !same_chord("Mod+A", "Super+A", "Alt"));
}

#[test]
fn a_setting_is_saved_where_it_is_set() {
    let folder = Folder::new(&[("general.toml", "[layout]\n# Between windows\ngap = 7 # seven\n")]);
    let planned = folder.merge("[layout]\ngap = 9\n[appearance]\ncorner_radius = 3\n", &["layout", "appearance"]);
    let texts = folder.texts(&planned);
    assert_eq!(texts["general.toml"], "[layout]\n# Between windows\ngap = 9 # seven\n");
    assert_eq!(texts["umbriel-settings/appearance.toml"], "[appearance]\ncorner_radius = 3\n");
    assert_eq!(texts["umbriel-settings/index.toml"].matches("appearance.toml").count(), 1);
    assert!(planned.skipped.is_empty());
    assert_eq!(planned.after.tree.origins.len(), 2);
}

#[test]
fn only_chosen_sections_change() {
    let folder = Folder::new(&[]);
    let rules =
        "[layout]\ngap = 9\n[appearance]\ncorner_radius = 3\n[[window_rule]]\nopacity = 0.5\nmatch.app_id = \"a\"\n";
    let texts = folder.texts(&folder.merge(rules, &["layout"]));
    let names: Vec<_> = texts.keys().map(String::as_str).collect();
    assert_eq!(names, ["config.toml", "umbriel-settings/index.toml", "umbriel-settings/layout.toml"]);
    assert!(folder.merge(rules, &[]).changes.is_empty());
}

#[test]
fn old_files_of_the_app_do_not_come_back() {
    // Left over from before, and not included by anything.
    let folder = Folder::new(&[("umbriel-settings/layout.toml", "[layout]\nmin_size = 5\n")]);
    let planned = folder.merge("[layout]\ngap = 9\n", &["layout"]);
    assert_eq!(folder.texts(&planned)["umbriel-settings/layout.toml"], "[layout]\ngap = 9\n");
    let change = planned.changes.iter().find(|change| change.path.ends_with("layout.toml")).unwrap();
    assert_eq!(change.before.as_deref(), Some("[layout]\nmin_size = 5\n"));
}

fn rule(id: &str) -> String {
    format!("[[window_rule]]\nmatch.app_id = \"{id}\"\nopacity = 0.5\n")
}

#[test]
fn rules_are_added_after_mine_once() {
    let folder = Folder::new(&[("general.toml", &rule("mine"))]);
    let planned = folder.merge(&[rule("b"), rule("mine"), rule("a")].join("\n"), &["window_rule"]);
    let texts = folder.texts(&planned);
    assert!(!texts.contains_key("general.toml"));
    let added = &texts["umbriel-settings/window_rule.toml"];
    assert_eq!(added.matches("[[window_rule]]").count(), 2);
    assert!(added.find("\"b\"").unwrap() < added.find("\"a\"").unwrap());
}

#[test]
fn a_name_is_replaced_as_a_whole() {
    let mine = "[effects.preset.glow]\nkind = \"window\"\nspeed = 2.0\n\n[[effects.preset.glow.passes]]\nshader = \"old.frag\"\n\n[effects.preset.other]\nkind = \"border\"\n";
    let folder = Folder::new(&[("general.toml", mine)]);
    let planned = folder.merge(
        "[effects.preset.glow]\nkind = \"border\"\n[[effects.preset.glow.passes]]\nshader = \"~/new.frag\"\n",
        &["effects"],
    );
    let texts = folder.texts(&planned);
    let text = &texts["general.toml"];
    assert!(!text.contains("speed") && !text.contains("old.frag"), "{text}");
    assert!(text.contains("~/new.frag") && text.contains("[effects.preset.other]"), "{text}");
    assert!(planned.skipped.is_empty(), "{:?}", planned.skipped);
}

#[test]
fn a_shader_comes_along_and_mine_stays() {
    let mine = "[effects.preset.mine]\nkind = \"window\"\nshader = \"shaders/a.frag\"\n";
    let folder = Folder::new(&[("shaders/a.frag", "mine"), ("shaders/same.frag", "same")]);
    fs::write(folder.path("config.toml"), format!("{MAIN}{mine}")).unwrap();
    let theirs = "[effects.preset.a]\nkind = \"window\"\nshader = \"shaders/a.frag\"\n[effects.preset.b]\nkind = \"window\"\nshader = \"shaders/b.frag\"\n[effects.preset.c]\nkind = \"window\"\nshader = \"shaders/same.frag\"\n";
    let files =
        [("config.toml", theirs), ("shaders/a.frag", "a"), ("shaders/b.frag", "b"), ("shaders/same.frag", "same")];
    let planned = folder.merge_files(&files, &["effects"]);
    let texts = folder.texts(&planned);
    assert_eq!((texts["shaders/a-2.frag"].as_str(), texts["shaders/b.frag"].as_str()), ("a", "b"));
    assert!(!texts.contains_key("shaders/a.frag") && !texts.contains_key("shaders/same.frag"));
    // Beside the presets that are there already.
    for line in ["\"shaders/a-2.frag\"", "\"shaders/b.frag\"", "\"shaders/same.frag\""] {
        assert!(texts["config.toml"].contains(line), "{}", texts["config.toml"]);
    }
}

#[test]
fn scratchpads_and_workspaces_have_no_twins() {
    let mine = "# Mine\n[[scratchpad]]\nname = \"term\"\nsticky = true\n\n[[workspace]]\nindex = 2\n";
    let folder = Folder::new(&[("general.toml", mine)]);
    let theirs = "[[scratchpad]]\nname = \"term\"\nspawn_when_empty = \"kitty\"\n[[scratchpad]]\nname = \"mail\"\n[[workspace]]\nindex = 2\nlayout.gap = 3\n";
    let planned = folder.merge(theirs, &["scratchpad", "workspace"]);
    assert!(planned.skipped.is_empty(), "{:?}", planned.skipped);
    let texts = folder.texts(&planned);
    let text = &texts["general.toml"];
    assert!(text.contains("# Mine") && text.contains("kitty") && text.contains("gap = 3"), "{text}");
    assert!(!text.contains("sticky") && text.matches("[[").count() == 2, "{text}");
    assert!(texts["umbriel-settings/scratchpad.toml"].contains("mail"));
}

#[test]
fn another_spelling_is_the_same_shortcut() {
    let mine = "[keybinds]\n\"Ctrl+B\" = \"window-close\"\n\"Mod+K\" = { action = \"spawn a\", repeat = false }\n";
    let folder = Folder::new(&[("general.toml", mine)]);
    let theirs = "[keybinds]\n\"Control+B\" = \"overview-toggle\"\n\"Super+K\" = \"spawn b\"\n\"Mod+N\" = { action = \"spawn c\", repeat = false }\n";
    let texts = folder.texts(&folder.merge(theirs, &["keybinds"]));
    let text = &texts["general.toml"];
    assert!(text.contains("\"Ctrl+B\" = \"overview-toggle\"") && !text.contains("Control"), "{text}");
    assert!(text.contains("\"Mod+K\" = \"spawn b\"") && !text.contains("Super"), "{text}");
}

#[test]
fn what_can_not_change_is_skipped_and_the_rest_is_saved() {
    let folder = Folder::new(&[
        ("general.toml", "[keybinds]\n\"Mod+A\" = \"spawn a\"\n\"Mod+Z\" = \"spawn z\"\n"),
        ("noctalia.toml", "[keybinds]\n\"Mod+N\" = \"spawn n\"\n"),
    ]);
    let theirs = "[keybinds]\n\"Mod+A\" = \"spawn 1\"\n\"Mod+N\" = \"spawn 2\"\n\"Mod+Z\" = \"spawn 3\"\n[layout]\nfrom_the_future = 1\n[[layout.x]]\ny = 1\n";
    let planned = folder.merge(theirs, &["keybinds", "layout"]);
    let expected = "[keybinds]\n\"Mod+A\" = \"spawn 1\"\n\"Mod+Z\" = \"spawn 3\"\n";
    assert_eq!(folder.texts(&planned), BTreeMap::from([("general.toml".into(), expected.into())]));
    let skipped: Vec<_> = planned.skipped.iter().map(|skipped| (skipped.path.join("."), skipped.reason.code)).collect();
    let expected = [
        ("keybinds.Mod+N".to_string(), MessageCode::SaveReadOnly),
        ("layout.from_the_future".to_string(), MessageCode::SaveUnknownSetting),
        ("layout.x".to_string(), MessageCode::RuleFieldUnknown),
    ];
    assert_eq!(skipped, expected);
}
