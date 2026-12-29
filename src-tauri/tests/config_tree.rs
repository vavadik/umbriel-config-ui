use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use serde_json::json;
use tempfile::TempDir;
use umbriel_settings_lib::config_tree::{ConfigTree, FileOwner, Text, load_config, load_config_with};
use umbriel_settings_lib::message::{AppMessage, MessageCode};

/// A temporary config folder. `config.toml` is the entry point.
struct Folder {
    dir: TempDir,
    env: HashMap<String, String>,
}

impl Folder {
    fn new() -> Self {
        Self { dir: tempfile::tempdir().unwrap(), env: HashMap::new() }
    }

    fn file(self, name: &str, text: &str) -> Self {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        self
    }

    fn env(mut self, name: &str, value: String) -> Self {
        self.env.insert(name.into(), value);
        self
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn try_load(&self) -> Result<ConfigTree, AppMessage> {
        load_config(&self.path("config.toml"), &|name| self.env.get(name).cloned()).map(|config| config.tree)
    }

    fn load(&self) -> ConfigTree {
        self.try_load().unwrap()
    }

    /// `file:line` of the place that sets a value, with the folder left out.
    fn origin(&self, path: &[&str]) -> Option<String> {
        let tree = self.load();
        let origin = tree.origins.iter().find(|o| o.path == path)?;
        Some(format!("{}:{}", self.short(&origin.file), origin.line))
    }

    /// `file:line` and app_id of each window rule, in order.
    fn rules(&self) -> Vec<String> {
        let rules = self.load().entries.into_iter().filter(|e| e.list == ["window_rule"]);
        rules
            .map(|e| {
                let id = e.value["match"]["app_id"].as_str().unwrap().to_string();
                format!("{}:{} {id}", self.short(&e.file), e.line)
            })
            .collect()
    }

    fn short(&self, file: &str) -> String {
        file.strip_prefix(&format!("{}/", self.dir.path().display())).unwrap_or(file).into()
    }
}

fn include(files: &[&str]) -> String {
    format!("[include]\nfiles = {files:?}\n")
}

fn rule(id: &str) -> String {
    format!("[[window_rule]]\nmatch.app_id = \"{id}\"\n")
}

#[test]
fn last_file_wins() {
    let folder = Folder::new()
        .file("config.toml", &include(&["a.toml", "b.toml"]))
        .file("a.toml", "[layout]\ngap = 1\n")
        .file("b.toml", "\n[layout]\ngap = 2\n");
    assert_eq!(folder.origin(&["layout", "gap"]).unwrap(), "b.toml:3");
}

#[test]
fn including_file_wins() {
    let folder = Folder::new()
        .file("config.toml", &format!("{}[layout]\ngap = 3\n", include(&["a.toml"])))
        .file("a.toml", "[layout]\ngap = 1\n");
    assert_eq!(folder.origin(&["layout", "gap"]).unwrap(), "config.toml:4");
}

#[test]
fn optional_loads_after_required() {
    let folder = Folder::new()
        .file("config.toml", "[include.optional]\nfiles = [\"b.toml\"]\n[include]\nfiles = [\"a.toml\"]\n")
        .file("a.toml", "[layout]\ngap = 1\n")
        .file("b.toml", "[layout]\ngap = 2\n");
    assert_eq!(folder.origin(&["layout", "gap"]).unwrap(), "b.toml:2");
}

#[test]
fn tables_merge_by_key() {
    let folder = Folder::new()
        .file("config.toml", &include(&["a.toml", "b.toml"]))
        .file("a.toml", "[appearance]\nborder_width = 1\n")
        .file("b.toml", "[appearance]\ncorner_radius = 2\n");
    assert_eq!(folder.origin(&["appearance", "border_width"]).unwrap(), "a.toml:2");
    assert_eq!(folder.origin(&["appearance", "corner_radius"]).unwrap(), "b.toml:2");
}

#[test]
fn plain_arrays_are_replaced() {
    let folder = Folder::new()
        .file("config.toml", &include(&["a.toml", "b.toml"]))
        .file("a.toml", "[layout]\nextent_presets = [0.3]\n")
        .file("b.toml", "[layout]\nextent_presets = [\n  0.5,\n]\n");
    let origins = folder.load().origins;
    assert_eq!(origins.len(), 1);
    assert_eq!(folder.origin(&["layout", "extent_presets"]).unwrap(), "b.toml:2");
}

#[test]
fn list_entries_accumulate() {
    let folder = Folder::new()
        .file("config.toml", &format!("{}{}", include(&["a.toml", "b.toml"]), rule("main")))
        .file("a.toml", &format!("{}\n{}", rule("a1"), rule("a2")))
        .file("b.toml", "window_rule = [{ match = { app_id = \"b\" } }]\n");
    assert_eq!(folder.rules(), ["a.toml:1 a1", "a.toml:4 a2", "b.toml:1 b", "config.toml:3 main"]);
}

#[test]
fn empty_array_clears_earlier() {
    let folder = Folder::new()
        .file("config.toml", &include(&["a.toml", "b.toml", "c.toml"]))
        .file("a.toml", &rule("a"))
        .file("b.toml", "window_rule = []\n")
        .file("c.toml", &rule("c"));
    assert_eq!(folder.rules(), ["c.toml:1 c"]);
}

#[test]
fn clearing_inside_a_nested_include() {
    // b.toml is merged with c.toml before it meets a.toml, so c.toml's [] never sees rule A.
    let folder = Folder::new()
        .file("config.toml", &include(&["a.toml", "b.toml"]))
        .file("a.toml", &rule("A"))
        .file("b.toml", &format!("{}{}", include(&["c.toml"]), rule("B")))
        .file("c.toml", "window_rule = []\n");
    assert_eq!(folder.rules(), ["a.toml:1 A", "b.toml:3 B"]);
}

#[test]
fn scalar_replaces_table_and_back() {
    let folder = Folder::new()
        .file("config.toml", &include(&["a.toml", "b.toml"]))
        .file("a.toml", "[x]\ny = 1\n[p]\nq = 1\n")
        .file("b.toml", "x = 5\np.q.r = 2\n");
    assert_eq!(folder.origin(&["x", "y"]), None);
    assert_eq!(folder.origin(&["x"]).unwrap(), "b.toml:1");
    assert_eq!(folder.origin(&["p", "q"]), None);
    assert_eq!(folder.origin(&["p", "q", "r"]).unwrap(), "b.toml:2");
}

#[test]
fn quoted_names_stay_whole() {
    let folder = Folder::new().file("config.toml", "[output.\"Dell U27.5 X\"]\nscale = 1\n");
    assert_eq!(folder.origin(&["output", "Dell U27.5 X", "scale"]).unwrap(), "config.toml:2");
}

#[test]
fn dotted_keys() {
    let folder = Folder::new().file("config.toml", "[[window_rule]]\nmatch.app_id = \"x\"\nblur = true\n");
    let entries = folder.load().entries;
    assert_eq!(entries[0].value, json!({"match": {"app_id": "x"}, "blur": true}));
}

#[test]
fn nested_list() {
    let folder = Folder::new().file("config.toml", "[input]\n[[input.device]]\nname = \"mouse\"\n");
    let entries = folder.load().entries;
    assert_eq!(entries[0].list, ["input", "device"]);
    assert_eq!(entries[0].line, 2);
}

#[test]
fn paths_expand() {
    let folder = Folder::new()
        .file("config.toml", &include(&["~/home.toml", "$DIR/one.toml", "${DIR}/two.toml"]))
        .file("h/home.toml", "a = 1\n")
        .file("d/one.toml", "b = 1\n")
        .file("d/two.toml", "c = 1\n");
    let (home, dir) = (folder.path("h"), folder.path("d"));
    let folder = folder.env("HOME", home.display().to_string()).env("DIR", dir.display().to_string());
    assert_eq!(folder.load().origins.len(), 3);
}

#[test]
fn relative_to_including_file() {
    let folder = Folder::new()
        .file("config.toml", &include(&["sub/index.toml"]))
        .file("sub/index.toml", &include(&["x.toml", "../y.toml"]))
        .file("sub/x.toml", "a = 1\n")
        .file("y.toml", "b = 1\n");
    assert_eq!(folder.origin(&["a"]).unwrap(), "sub/x.toml:1");
    assert_eq!(folder.origin(&["b"]).unwrap(), "y.toml:1");
}

#[test]
fn files_are_listed_in_the_order_they_apply() {
    let folder = Folder::new()
        .file(
            "config.toml",
            "[include]\nfiles = [\"a.toml\"]\n[include.optional]\nfiles = [\"umbriel-settings/index.toml\", \"noctalia.toml\"]\n",
        )
        .file("a.toml", "")
        .file("umbriel-settings/index.toml", "");
    let files = folder.load().files;
    let seen: Vec<_> = files.iter().map(|f| (folder.short(&f.path), f.owner, f.optional, f.exists)).collect();
    assert_eq!(
        seen,
        [
            ("a.toml".to_string(), FileOwner::User, false, true),
            ("umbriel-settings/index.toml".to_string(), FileOwner::App, true, true),
            ("noctalia.toml".to_string(), FileOwner::Noctalia, true, false),
            ("config.toml".to_string(), FileOwner::User, false, true),
        ]
    );
}

#[test]
fn repeated_file_loads_once() {
    let folder = Folder::new()
        .file("config.toml", &include(&["a.toml", "a.toml", "b.toml"]))
        .file("a.toml", &rule("a"))
        .file("b.toml", &format!("{}{}", include(&["config.toml", "a.toml"]), rule("b")));
    assert_eq!(folder.rules(), ["a.toml:1 a", "b.toml:3 b"]);
}

#[test]
fn symlinked_file() {
    let folder = Folder::new().file("dotfiles/real.toml", &include(&["a.toml"])).file("a.toml", "x = 1\n");
    symlink(folder.path("dotfiles/real.toml"), folder.path("config.toml")).unwrap();
    assert_eq!(folder.origin(&["x"]).unwrap(), "a.toml:1");
}

#[test]
fn author_shaped_config() {
    let rules: String = (1..=11).map(|n| format!("# About app {n}.\n{}\n", rule(&format!("^app{n}$")))).collect();
    let folder = Folder::new()
        .file(
            "config.toml",
            "# Entry point.\n[include]\nfiles = [\n  \"general.toml\",\n  \"input.toml\",\n  \"output.toml\",\n  \"window-rules.toml\",\n  \"keybinds.toml\",\n  \"scratchpad.toml\",\n]\n\n[include.optional]\nfiles = []\n",
        )
        .file("general.toml", "# Look.\n[appearance]\ncorner_radius = 10 # 0-100\n")
        .file("input.toml", "[input.keyboard]\nlayout = \"us,de\"\n")
        .file("output.toml", "[output.DP-1]\nposition = [0, 0]\n")
        .file("window-rules.toml", &rules)
        .file("keybinds.toml", "[keybinds]\n\"Mod+Tab\" = { action = \"overview-toggle\", repeat = false }\n\"Mod+T\" = \"spawn term\"\n")
        .file("scratchpad.toml", &format!("[[scratchpad]]\nname = \"term\"\n\n{}", rule("^pad$")));
    let rules = folder.rules();
    assert_eq!(rules.len(), 12);
    assert_eq!(rules[0], "window-rules.toml:2 ^app1$");
    assert_eq!(rules[11], "scratchpad.toml:4 ^pad$");
    assert_eq!(folder.origin(&["keybinds", "Mod+Tab", "action"]).unwrap(), "keybinds.toml:2");
    assert_eq!(folder.load().files.len(), 7);
}

#[test]
fn unparsable_file() {
    let folder = Folder::new().file("config.toml", &include(&["a.toml"])).file("a.toml", "[layout\n");
    let error = folder.try_load().unwrap_err();
    assert_eq!(error.code, MessageCode::ConfigUnreadable);
    assert_eq!(folder.short(&error.params["file"]), "a.toml");
    assert!(!error.params["detail"].is_empty());
}

#[test]
fn an_origin_names_the_other_files_that_a_reset_would_change() {
    let folder = Folder::new()
        .file("config.toml", &(include(&["noctalia.toml", "a.toml", "b.toml"]) + "[layout]\ngap = 3\n"))
        .file("noctalia.toml", "[layout]\ngap = 0\n")
        .file("a.toml", "layout.gap = 1\n")
        .file("b.toml", "[layout]\nother = 2\n");
    let tree = folder.load();
    let origin = tree.origins.iter().find(|origin| origin.path == ["layout", "gap"]).unwrap();
    // Noctalia's file is never changed.
    assert_eq!(origin.also_in, [folder.path("a.toml").display().to_string()]);
}

#[test]
fn empty_tables_are_listed_because_they_have_no_origin() {
    let folder = Folder::new()
        .file("config.toml", &(include(&["a.toml"]) + "[output.DP-1]\n[output.DP-2]\nscale = 1\n"))
        .file("a.toml", "[effects]\npreset.a = {}\n[output.DP-1]\n");
    let tree = folder.load();
    let mut empty: Vec<_> = tree.empty_tables.iter().map(|table| (table.path.join("/"), table.line)).collect();
    empty.sort();
    assert_eq!(empty, [("effects/preset/a".into(), 2), ("output/DP-1".into(), 3), ("output/DP-1".to_string(), 3)]);
    assert!(tree.origins.iter().all(|origin| origin.path != ["output", "DP-1"]));
}

#[test]
fn a_config_can_exist_only_in_memory() {
    let folder = Folder::new().file("config.toml", "a = 1\n").file("old.toml", "b = 1\n");
    let main = "include.files = [\"old.toml\", \"new/x.toml\"]\n";
    let paths = ["config.toml", "old.toml", "new/x.toml"].map(|name| folder.path(name));
    let texts = [Text::Is(main), Text::Missing, Text::Is("c = 1\n")];
    let replaced = paths.iter().map(PathBuf::as_path).zip(texts).collect();
    let config = load_config_with(&paths[0], &|_| None, &replaced).unwrap();
    let names: Vec<_> = config.tree.origins.iter().map(|origin| origin.path.join(".")).collect();
    assert_eq!(names, ["c"]);
    let files: Vec<_> = config.tree.files.iter().map(|file| (file.exists, file.read_only)).collect();
    assert_eq!(files, [(false, None), (true, None), (true, None)]);
    assert!(!config.texts.contains_key(&paths[1]));
}
