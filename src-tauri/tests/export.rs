use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;
use umbriel_settings_lib::config_tree::{LoadedConfig, load_config};
use umbriel_settings_lib::export::{ExportChoice, ExportContent, ExportFileKind, ExportOffer, collect, offer};
use umbriel_settings_lib::mentions::MentionKind;
use umbriel_settings_lib::schema::Schema;

const MAIN: &str = "# mine\n[include]\nfiles = [\"general.toml\"]\noptional.files = [\"noctalia.toml\"]\n";

struct Home(TempDir);

impl Home {
    fn new(files: &[(&str, &str)]) -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        for (name, text) in [(".config/umbriel/config.toml", MAIN)].iter().chain(files) {
            let path = home.0.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        home
    }

    fn path(&self, name: &str) -> String {
        self.0.path().join(name).display().to_string()
    }

    fn env(&self) -> impl Fn(&str) -> Option<String> + use<> {
        let home = self.0.path().display().to_string();
        move |name| (name == "HOME").then(|| home.clone())
    }

    fn config(&self) -> LoadedConfig {
        load_config(&PathBuf::from(self.path(".config/umbriel/config.toml")), &self.env()).unwrap()
    }

    fn offer(&self) -> ExportOffer {
        offer(&self.config(), &schema(), &self.env())
    }

    fn collect(&self, choice: &ExportChoice) -> ExportContent {
        collect(&self.config(), &schema(), &self.env(), choice).unwrap()
    }

    /// Everything but the values at these paths.
    fn without(&self, paths: &[&[&str]]) -> ExportContent {
        let mentions = self.offer().mentions;
        let is_chosen = |path: &[String]| paths.iter().any(|other| path == *other);
        let leave_out = (0..).zip(&mentions).filter(|(_, mention)| is_chosen(&mention.path)).map(|(index, _)| index);
        let leave_out: Vec<u32> = leave_out.collect();
        assert_eq!(leave_out.len(), paths.len());
        self.collect(&ExportChoice { outside: Vec::new(), leave_out })
    }
}

fn schema() -> Schema {
    serde_json::from_str(include_str!("fixtures/schema.json")).unwrap()
}

fn kinds(offer: &ExportOffer) -> BTreeMap<&str, ExportFileKind> {
    offer.files.iter().map(|file| (file.name.as_str(), file.kind)).collect()
}

#[test]
fn files_are_exported_byte_for_byte() {
    let general = "[layout]\r\n# Between windows\r\ngap = 7 # seven\r\n";
    let home = Home::new(&[
        (".config/umbriel/general.toml", "[include]\nfiles = [\"sub/more.toml\"]\n"),
        (".config/umbriel/sub/more.toml", general),
    ]);
    let content = home.collect(&ExportChoice::default());
    let names: Vec<_> = content.files.keys().map(String::as_str).collect();
    assert_eq!(names, ["config.toml", "general.toml", "sub/more.toml"]);
    assert_eq!((content.files["config.toml"].as_str(), content.files["sub/more.toml"].as_str()), (MAIN, general));
    assert_eq!(content.still_there, []);
}

#[test]
fn an_include_line_never_shows_the_home_folder() {
    let home = Home::new(&[(".config/umbriel/general.toml", "")]);
    let main = format!("[include]\nfiles = [\"{}\"]\n", home.path(".config/umbriel/general.toml"));
    fs::write(home.path(".config/umbriel/config.toml"), main).unwrap();
    assert_eq!(home.collect(&ExportChoice::default()).files["config.toml"], "[include]\nfiles = [\"general.toml\"]\n");
}

#[test]
fn noctalia_is_never_exported() {
    let noctalia = "[keybinds]\n\"Mod+Q\" = \"spawn noctalia\"\n";
    let home = Home::new(&[(".config/umbriel/general.toml", ""), (".config/umbriel/noctalia.toml", noctalia)]);
    let offer = home.offer();
    assert!(!kinds(&offer).contains_key("noctalia.toml"));
    assert_eq!(offer.mentions, []);
    let content = home.collect(&ExportChoice::default());
    assert!(!content.files.contains_key("noctalia.toml"));
    assert_eq!(content.files["config.toml"], MAIN);
}

#[test]
fn outside_files_need_a_choice() {
    let general = "[include]\nfiles = [\"~/shared/rules.toml\", \"~/other/rules.toml\"]\n";
    let home = Home::new(&[
        (".config/umbriel/general.toml", general),
        ("shared/rules.toml", "[layout]\ngap = 1\n"),
        ("other/rules.toml", "[layout]\ngap = 2\n"),
    ]);
    let outside: Vec<_> = home.offer().files.into_iter().filter(|file| file.kind == ExportFileKind::Outside).collect();
    assert_eq!(outside.len(), 2);
    assert!(outside.iter().all(|file| !file.included));
    assert_eq!(home.collect(&ExportChoice::default()).files.len(), 2);

    let choice = ExportChoice { outside: outside.into_iter().map(|file| file.path).collect(), leave_out: Vec::new() };
    let content = home.collect(&choice);
    assert_eq!(content.files["imported/rules.toml"], "[layout]\ngap = 1\n");
    assert_eq!(content.files["imported/rules-2.toml"], "[layout]\ngap = 2\n");
    let lines = "[include]\nfiles = [\"imported/rules.toml\", \"imported/rules-2.toml\"]\n";
    assert_eq!(content.files["general.toml"], lines);
}

#[test]
fn an_outside_file_keeps_its_own_includes() {
    let home = Home::new(&[
        (".config/umbriel/general.toml", "[include]\nfiles = [\"~/shared/all.toml\", \"mine.toml\"]\n"),
        (".config/umbriel/mine.toml", ""),
        ("shared/all.toml", "[include]\nfiles = [\"parts/a.toml\", \"~/.config/umbriel/last.toml\"]\n"),
        ("shared/parts/a.toml", "[layout]\ngap = 1\n"),
        (".config/umbriel/last.toml", ""),
    ]);
    let outside = vec![home.path("shared/all.toml"), home.path("shared/parts/a.toml")];
    let content = home.collect(&ExportChoice { outside, leave_out: Vec::new() });
    assert_eq!(content.files["imported/all.toml"], "[include]\nfiles = [\"a.toml\", \"../last.toml\"]\n");
    assert_eq!(content.files["imported/a.toml"], "[layout]\ngap = 1\n");
    assert!(content.files.contains_key("last.toml"));
}

#[test]
fn named_files_inside_the_folder_are_exported() {
    let preset = |name: &str, path: &str| format!("[effects.preset.{name}]\nkind = \"window\"\nshader = \"{path}\"\n");
    let passes = "[[effects.preset.e.passes]]\nshader = \"shaders/pass.frag\"\n";
    let general = [
        preset("a", "shaders/glow.frag"),
        preset("b", "~/elsewhere.frag"),
        preset("c", "shaders/binary"),
        preset("d", "shaders/big.frag"),
        passes.into(),
        "[output.X]\ncolor_profile = \"edid\"\n".into(),
    ];
    let home = Home::new(&[
        (".config/umbriel/general.toml", &general.concat()),
        (".config/umbriel/shaders/glow.frag", "void main() {}"),
        (".config/umbriel/shaders/pass.frag", "pass"),
        (".config/umbriel/shaders/big.frag", &"x".repeat(1024 * 1024 + 1)),
        ("elsewhere.frag", ""),
    ]);
    fs::write(home.path(".config/umbriel/shaders/binary"), [0xff, 0xfe, 0]).unwrap();
    let offer = home.offer();
    let kinds = kinds(&offer);
    assert_eq!(kinds["shaders/glow.frag"], ExportFileKind::Named);
    assert_eq!(kinds["shaders/pass.frag"], ExportFileKind::Named);
    for name in ["elsewhere.frag", "shaders/binary", "shaders/big.frag"] {
        assert_eq!(kinds[name], ExportFileKind::Unusable, "{name}");
    }
    assert_eq!(offer.files.len(), 7);
    let content = home.collect(&ExportChoice::default());
    assert_eq!(content.files["shaders/glow.frag"], "void main() {}");
    assert_eq!(content.files.len(), 4);
}

const COMMANDS: &str = r#"[keybinds]
"Mod+Q" = "window-close"
"Mod+T" = "spawn kitty"
"Mod+U" = { action = "overview-toggle", release = "spawn-floating mixer" }
"Mod+S" = "screenshot --pipe x"

[hot_corners.top_left]
action = "spawn a"

[hot_corners.top_right]
action = "overview-toggle"

[general]
autostart = [
  "bar", # the bar
  "agent --token",
]

[events]
lid_close = "systemctl suspend"

[[scratchpad]]
name = "term"
spawn_when_empty = "kitty"
size = 0.5

[environment]
EDITOR = "vi"
"#;

#[test]
fn every_command_is_found() {
    let home = Home::new(&[(".config/umbriel/general.toml", COMMANDS)]);
    let mentions = home.offer().mentions;
    let found: BTreeMap<_, _> =
        mentions.iter().map(|mention| (mention.path.join(" "), (mention.kind, mention.text.as_str()))).collect();
    let command = |text| (MentionKind::Command, text);
    let expected = [
        ("keybinds Mod+T", command("spawn kitty")),
        ("keybinds Mod+U", command("spawn-floating mixer")),
        ("keybinds Mod+S", command("screenshot --pipe x")),
        ("hot_corners top_left action", command("spawn a")),
        ("general autostart", command("bar\nagent --token")),
        ("events lid_close", command("systemctl suspend")),
        ("scratchpad", command("kitty")),
        ("environment EDITOR", (MentionKind::Environment, "vi")),
    ];
    assert_eq!(found, expected.map(|(path, mention)| (path.to_string(), mention)).into());
    let scratchpad = mentions.iter().find(|mention| mention.path == ["scratchpad"]).unwrap();
    assert_eq!(scratchpad.entry.as_ref().unwrap().field, ["spawn_when_empty"]);
}

/// The value of a setting in a file of its own.
fn setting(path: &str, value: &str) -> String {
    let keys: Vec<_> = path.split('.').map(|key| serde_json::to_string(key).unwrap()).collect();
    format!("{} = {}\n", keys.join("."), serde_json::to_string(value).unwrap())
}

#[test]
fn every_action_in_the_schema_is_looked_at() {
    let schema = schema();
    let actions: Vec<_> = schema.options.iter().filter(|option| option.format.as_deref() == Some("action")).collect();
    assert!(actions.iter().any(|option| option.path == "hot_edges.left.action"));
    for option in actions {
        let path = option.path.replace("<name>", "A");
        let mentions = Home::new(&[(".config/umbriel/general.toml", &setting(&path, "spawn x"))]).offer().mentions;
        let shown = if path.starts_with("keybinds") { "keybinds.A" } else { &path };
        let found: Vec<_> = mentions.iter().map(|one| (one.kind, one.path.join("."), one.text.as_str())).collect();
        assert_eq!(found, [(MentionKind::Command, shown.to_string(), "spawn x")]);
        let harmless = setting(&path, "overview-toggle");
        assert_eq!(Home::new(&[(".config/umbriel/general.toml", &harmless)]).offer().mentions, [], "{path}");
    }
}

#[test]
fn an_action_the_schema_has_but_this_app_does_not_know() {
    let mut schema = schema();
    let mut action = schema.find(&["hot_edges", "left", "action"].map(String::from)).unwrap().clone();
    action.path = "new_thing.go".into();
    schema.options.push(action.clone());
    let mut list = schema.find(&["scratchpad".to_string()]).unwrap().clone();
    list.path = "button".into();
    schema.options.push(list);
    action.path = "button[].press".into();
    schema.options.push(action);
    let text = "[new_thing]\ngo = \"spawn a\"\n[[button]]\n[[button]]\npress = \"spawn b\"\n";
    let home = Home::new(&[(".config/umbriel/general.toml", text)]);
    let found = offer(&home.config(), &schema, &home.env()).mentions;
    assert_eq!(found.len(), 2);
    let entry = found.iter().find(|mention| mention.path == ["button"]).unwrap().entry.as_ref().unwrap();
    assert_eq!((entry.index, &entry.field), (1, &vec!["press".to_string()]));
    assert!(found.iter().any(|mention| mention.path == ["new_thing", "go"] && mention.text == "spawn a"));
}

#[test]
fn a_keybind_field_this_app_does_not_know() {
    let mut schema = schema();
    let mut action = schema.find(&["keybinds", "Mod+A", "release"].map(String::from)).unwrap().clone();
    action.path = "keybinds.<name>.hold".into();
    schema.options.push(action);
    let text = "[keybinds]\n\"Mod+A\" = { action = \"overview-toggle\", hold = \"spawn a\" }\n";
    let home = Home::new(&[(".config/umbriel/general.toml", text)]);
    let found = offer(&home.config(), &schema, &home.env()).mentions;
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].path.join("."), found[0].text.as_str()), ("keybinds.Mod+A".into(), "spawn a"));
}

#[test]
fn leaving_out_an_edge_action() {
    let text = "[hot_edges.left]\nenabled = true\naction = \"spawn a\"\n";
    let content = Home::new(&[(".config/umbriel/general.toml", text)]).without(&[&["hot_edges", "left", "action"]]);
    assert_eq!(content.files["general.toml"], "[hot_edges.left]\nenabled = true\n");
}

#[test]
fn quotes_do_not_hide_a_command() {
    // Umbriel reads all of these as commands.
    let actions = [
        r#""spawn" a"#,
        r#"sp"aw"n a"#,
        r"sp\awn a",
        r#"screenshot-all "--pipe" a"#,
        "'spawn-floating' a",
        "\tspawn\ta",
    ];
    for action in actions {
        let text = format!("[keybinds]\n\"Mod+A\" = {}\n", serde_json::to_string(action).unwrap());
        let mentions = Home::new(&[(".config/umbriel/general.toml", &text)]).offer().mentions;
        assert_eq!(mentions.iter().map(|one| one.text.as_str()).collect::<Vec<_>>(), [action]);
    }
    let text = "[keybinds]\n\"Mod+A\" = 'workspace-rename \"My spawn\"'\n";
    assert_eq!(Home::new(&[(".config/umbriel/general.toml", text)]).offer().mentions, []);
}

#[test]
fn a_left_out_value_is_gone_from_every_file() {
    let secret = "[environment]\nTOKEN = \"second-secret\" # mine\nEDITOR = \"vi\"\n";
    let home = Home::new(&[
        (".config/umbriel/general.toml", secret),
        (".config/umbriel/config.toml", &format!("{MAIN}\n[environment]\nTOKEN = \"second\"\n")),
    ]);
    let mentions = home.offer().mentions;
    assert_eq!(mentions.len(), 2);
    let token = mentions.iter().find(|mention| mention.path[1] == "TOKEN").unwrap();
    assert_eq!(token.text, "second-secret\nsecond");
    let content = home.without(&[&["environment", "TOKEN"]]);
    assert_eq!(content.files["general.toml"], "[environment]\nEDITOR = \"vi\"\n");
    assert_eq!(content.files["config.toml"], format!("{MAIN}\n[environment]\n"));
    assert_eq!(content.still_there, []);
}

#[test]
fn a_left_out_command_is_gone() {
    let home = Home::new(&[(".config/umbriel/general.toml", COMMANDS)]);
    let content = home.without(&[&["keybinds", "Mod+U"], &["general", "autostart"], &["scratchpad"]]);
    let autostart = "autostart = [\n  \"bar\", # the bar\n  \"agent --token\",\n]\n";
    let expected = COMMANDS
        .replace("\"Mod+U\" = { action = \"overview-toggle\", release = \"spawn-floating mixer\" }\n", "")
        .replace(autostart, "")
        .replace("spawn_when_empty = \"kitty\"\n", "");
    assert_eq!(content.files["general.toml"], expected);
}

#[test]
fn a_value_is_also_found_as_the_file_writes_it() {
    let general = r#"# old: C:\\se\"cret and pass\u0077ord
[environment]
A = "C:\\se\"cret"
B = "pass\u0077ord"
"#;
    let home = Home::new(&[(".config/umbriel/general.toml", general)]);
    let content = home.without(&[&["environment", "A"]]);
    assert_eq!(content.still_there.len(), 1);
    assert_eq!(content.still_there[0].line, 1);
    assert_eq!(home.without(&[&["environment", "B"]]).still_there.len(), 1);
}

#[test]
fn a_value_that_is_still_there_is_reported() {
    let general = "# old: hidden-secret\n[environment]\nTOKEN = \"hidden-secret\"\nX = \"ab\"\n# ab\n";
    let home = Home::new(&[(".config/umbriel/general.toml", general)]);
    let content = home.without(&[&["environment", "TOKEN"], &["environment", "X"]]);
    let places: Vec<_> = content.still_there.iter().map(|place| (place.file.as_str(), place.line)).collect();
    assert_eq!(places, [("general.toml", 1)]);
}
