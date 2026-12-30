mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use common::setup::{GENERAL, MAIN, Setup, gap, problem};
use serde_json::json;
use time::OffsetDateTime;
use umbriel_settings_lib::archive::{self, Archive, FORMAT, Manifest};
use umbriel_settings_lib::backup;
use umbriel_settings_lib::config_tree::load_config;
use umbriel_settings_lib::display::TrialStart;
use umbriel_settings_lib::export::ExportChoice;
use umbriel_settings_lib::message::{AppMessage, MessageCode};
use umbriel_settings_lib::session::{SaveResult, UndoLabel};
use umbriel_settings_lib::transfer::run::{ImportChoice, Preview, PreviewKind, Source};

const NEW: &str = "[layout]\ngap = 30\n";

struct Import(Setup);

impl Import {
    fn new() -> Self {
        let setup = Setup::new();
        setup.follow_everything();
        Self(setup)
    }

    fn archive(&self, files: &[(&str, &str)]) -> Source {
        let manifest = Manifest {
            format: FORMAT,
            app_version: "0.1.0".into(),
            umbriel_version: "1".into(),
            created: "2026-12-29T18-00-00Z".into(),
            left_out: Vec::new(),
        };
        let files = files.iter().map(|(name, text)| (name.to_string(), text.to_string())).collect();
        let path = self.0.home.path().join("export.tar.gz");
        archive::write(&path, &Archive { manifest, files }).unwrap();
        Source::File { path: path.display().to_string() }
    }

    async fn preview(&self, files: &[(&str, &str)]) -> Preview {
        self.preview_of(self.archive(files), replace()).await.unwrap()
    }

    async fn needs_trial(&self, main: &str) -> Result<bool, AppMessage> {
        let choice = ImportChoice::Replace { displays: true };
        Ok(self.preview_of(self.archive(&[("config.toml", main)]), choice).await?.needs_trial)
    }

    async fn preview_of(&self, source: Source, choice: ImportChoice) -> Result<Preview, AppMessage> {
        let offer = self.0.session.open_source(source).await.unwrap();
        self.0.session.preview(offer.id, choice).await
    }

    async fn apply(&self, preview: &Preview) -> Result<SaveResult, AppMessage> {
        match self.0.session.apply(preview.id).await? {
            TrialStart::Saved(result) => Ok(result),
            TrialStart::Trial(_) => panic!("a trial has started"),
        }
    }

    async fn import(&self, files: &[(&str, &str)]) -> SaveResult {
        self.apply(&self.preview(files).await).await.unwrap()
    }

    /// Everything in the config folder, also hidden files.
    fn files(&self) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        let mut folders = vec![self.0.path("")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let name = path.strip_prefix(self.0.path("")).unwrap().display().to_string();
                    found.insert(name, fs::read_to_string(&path).unwrap());
                }
            }
        }
        found
    }

    fn newest_backup(&self) -> BTreeMap<PathBuf, String> {
        let folder = self.0.home.path().join("state/backups");
        backup::read(&folder, &backup::list(&folder)[0].id).unwrap()
    }
}

fn replace() -> ImportChoice {
    ImportChoice::Replace { displays: false }
}

fn keybind(action: &str) -> String {
    format!("[keybinds]\n\"Mod+A\" = \"{action}\"\n")
}

#[tokio::test]
async fn a_preview_changes_nothing() {
    let import = Import::new();
    let main = "include.files = [\"a/b/new.toml\"]\n[layout]\ngap = 30\n";
    let preview = import.preview(&[("config.toml", main), ("a/b/new.toml", "[appearance]\ncorner_radius = 3\n")]).await;
    let kinds: Vec<_> = preview.files.iter().map(|file| (file.path.rsplit('/').next().unwrap(), file.kind)).collect();
    let expected = [
        ("new.toml", PreviewKind::Created),
        ("config.toml", PreviewKind::Changed),
        ("general.toml", PreviewKind::Unused),
    ];
    assert_eq!(kinds, expected);
    assert_eq!(preview.values.len(), 2);
    import.0.assert_untouched();
    assert_eq!(import.files().len(), 2);
    assert!(!import.0.path("a").exists());
    assert!(import.0.backups().is_empty());
}

#[tokio::test]
async fn import_then_undo_gives_every_byte_back() {
    let import = Import::new();
    import.0.save(gap(20)).await.unwrap();
    let before = import.files();
    let result = import.import(&[("config.toml", NEW), ("unused.txt", "x")]).await;
    assert!(result.applied);
    let state = result.state.unwrap();
    assert_eq!((state.undo, &state.values["layout"]["gap"]), (Some(UndoLabel::Import), &json!(30)));
    let after = import.files();
    assert_eq!(after.keys().collect::<Vec<_>>(), ["config.toml", "general.toml"]);
    let state = common::saved(import.0.session.undo().await.unwrap()).state.unwrap();
    assert_eq!(state.undo, Some(UndoLabel::Settings(vec![vec!["layout".into(), "gap".into()]])));
    assert_eq!(import.files(), before);
}

#[tokio::test]
async fn every_import_makes_a_backup() {
    let import = Import::new();
    import.0.save(gap(20)).await.unwrap();
    assert_eq!(import.0.backups().len(), 1);
    import.import(&[("config.toml", NEW)]).await;
    assert_eq!(import.newest_backup()[&import.0.path("general.toml")], GENERAL);
    assert!(import.newest_backup()[&import.0.path("umbriel-settings/layout.toml")].contains("20"));
    import.import(&[("config.toml", "[layout]\ngap = 31\n")]).await;
    assert_eq!(import.0.backups().len(), 3);
    assert_eq!(import.newest_backup()[&import.0.path("config.toml")], NEW);
}

#[tokio::test]
async fn overwritten_files_are_backed_up_too() {
    let import = Import::new();
    fs::write(import.0.path("more.toml"), "# mine\n").unwrap();
    import.import(&[("config.toml", "include.files = [\"more.toml\"]\n"), ("more.toml", NEW)]).await;
    assert_eq!(import.newest_backup()[&import.0.path("more.toml")], "# mine\n");
}

#[tokio::test]
async fn restoring_the_oldest_of_21_works() {
    let import = Import::new();
    let folder = import.0.home.path().join("state/backups");
    let config = load_config(&import.0.path("config.toml"), &|_| None).unwrap();
    for hour in 0..21 {
        let time = OffsetDateTime::UNIX_EPOCH + Duration::from_secs(hour * 3600);
        let texts = BTreeMap::from([(config.root.clone(), format!("[layout]\ngap = {hour}\n"))]);
        backup::create(&folder, &texts, time).unwrap();
    }
    // The second, because the first one is never removed.
    let list = import.0.session.backups().await;
    let id = list[19].id.clone();
    let preview = import.preview_of(Source::Backup { id: id.clone() }, replace()).await.unwrap();
    let result = import.apply(&preview).await.unwrap();
    assert_eq!(import.0.read("config.toml"), "[layout]\ngap = 1\n");
    assert_eq!(result.state.unwrap().undo, Some(UndoLabel::Restore));
    assert!(!import.0.session.backups().await.iter().any(|backup| backup.id == id));
}

#[tokio::test]
async fn a_change_after_the_preview_stops_it() {
    let import = Import::new();
    let preview = import.preview(&[("config.toml", NEW)]).await;
    fs::write(import.0.path("general.toml"), "# edited\n").unwrap();
    let error = import.apply(&preview).await.unwrap_err();
    assert_eq!(error.code, MessageCode::ImportChanged);
    assert_eq!(import.0.read("config.toml"), MAIN);
    assert!(import.0.backups().is_empty());
    // The interface hasn't seen the edit yet.
    assert!(import.0.session.changed_on_disk().await);
    let preview = import.preview(&[("config.toml", NEW)]).await;
    import.apply(&preview).await.unwrap();
    // Each preview is good for one time.
    assert_eq!(import.apply(&preview).await.unwrap_err().code, MessageCode::ImportOver);
}

#[tokio::test]
async fn an_edited_display_is_noticed_even_when_its_file_is_not_written() {
    let import = Import::new();
    import.0.fake.set_reply("outputs --json", "[]", "", 0);
    let main = MAIN.replace("general.toml", "general.toml\", \"screens.toml");
    fs::write(import.0.path("config.toml"), main).unwrap();
    fs::write(import.0.path("screens.toml"), "[output.X]\nscale = 1.0\n").unwrap();
    let preview = import.preview(&[("config.toml", NEW)]).await;
    fs::write(import.0.path("screens.toml"), "[output.X]\nscale = 2.0\n").unwrap();
    // The interface follows the files by itself.
    import.0.session.load().await.unwrap();
    assert_eq!(import.apply(&preview).await.unwrap_err().code, MessageCode::ImportChanged);
    let preview = import.preview(&[("config.toml", NEW)]).await;
    import.apply(&preview).await.unwrap();
    assert!(import.0.read("umbriel-settings/output.toml").contains("scale = 2.0"));
}

#[tokio::test]
async fn a_config_that_works_again_is_compared_again() {
    let import = Import::new();
    import.0.fake.set_reply("outputs --json", "[]", "", 0);
    import.0.fake.script("config dump", "echo '{\"base\":{},\"effective\":{}}'\n");
    let main = MAIN.replace("general.toml", "general.toml\", \"screens.toml");
    fs::write(import.0.path("config.toml"), main).unwrap();
    fs::write(import.0.path("screens.toml"), "[broken").unwrap();
    let preview = import.preview(&[("config.toml", NEW)]).await;
    fs::write(import.0.path("screens.toml"), "[output.X]\nscale = 2.0\n").unwrap();
    assert_eq!(import.apply(&preview).await.unwrap_err().code, MessageCode::ImportChanged);
}

#[tokio::test]
async fn a_file_with_strange_bytes_can_be_restored() {
    let import = Import::new();
    import.0.save(gap(20)).await.unwrap();
    import.0.session.undo().await.unwrap();
    import.0.fake.script("config dump", "echo '{\"base\":{},\"effective\":{}}'\n");
    let strange = b"# caf\xe9\n[layout]\ngap = 1\n";
    fs::write(import.0.path("general.toml"), strange).unwrap();
    import.0.diagnostics(problem("error"));
    let id = import.0.session.backups().await[0].id.clone();
    let choice = ImportChoice::Replace { displays: false };
    let preview = import.preview_of(Source::Backup { id }, choice).await.unwrap();
    import.apply(&preview).await.unwrap();
    import.0.assert_untouched();
    let backups = import.0.backups();
    let mut copies = backups.iter().flat_map(|backup| fs::read_dir(backup).unwrap());
    assert!(copies.any(|copy| fs::read(copy.unwrap().path()).unwrap() == strange));
}

#[tokio::test]
async fn errors_block_and_warnings_do_not() {
    let import = Import::new();
    import.0.fake.set_validate_any(problem("error"));
    let preview = import.preview(&[("config.toml", NEW)]).await;
    assert_eq!((preview.errors.len(), preview.warnings.len()), (1, 0));
    assert_eq!(import.apply(&preview).await.unwrap_err().code, MessageCode::ImportHasErrors);
    import.0.assert_untouched();
    import.0.fake.set_validate_any(problem("warning"));
    let preview = import.preview(&[("config.toml", NEW)]).await;
    assert_eq!((preview.errors.len(), preview.warnings.len()), (0, 1));
    import.apply(&preview).await.unwrap();
}

#[tokio::test]
async fn a_config_that_can_not_be_read_can_be_restored() {
    let import = Import::new();
    import.0.save(gap(20)).await.unwrap();
    let used = json!({"base": {"output": {"X": {"scale": 1.5, "mode": null}}, "keybinds": {}}, "effective": {}});
    import.0.fake.script("config dump", &format!("cat <<'END'\n{used}\nEND\n"));
    fs::write(import.0.path("config.toml"), "[broken").unwrap();
    import.0.diagnostics(problem("error"));
    // The error that is there now is no excuse for one in the import.
    import.0.fake.set_validate_any(problem("error"));
    assert_eq!(import.preview(&[("config.toml", NEW)]).await.errors.len(), 1);
    import.0.fake.set_validate_any(json!([]));
    let id = import.0.session.backups().await[0].id.clone();
    let source = || Source::Backup { id: id.clone() };
    // What Umbriel still uses is all that is known about the displays.
    let preview = import.preview_of(source(), ImportChoice::Replace { displays: false }).await.unwrap();
    let scale = preview.values.iter().find(|value| value.path == ["output", "X", "scale"]).unwrap();
    assert_eq!(scale.after, Some(json!(1.5)));
    assert!(!preview.values.iter().any(|value| value.path.last().unwrap() == "mode"));

    import.0.fake.set_reply("outputs --json", "[]", "", 0);
    let preview = import.preview_of(source(), ImportChoice::Replace { displays: true }).await.unwrap();
    import.apply(&preview).await.unwrap();
    assert_eq!(import.0.read("config.toml"), MAIN);
    assert_eq!(import.newest_backup()[&import.0.path("config.toml")], "[broken");
}

#[tokio::test]
async fn the_backup_of_a_broken_config_has_its_good_files_too() {
    let import = Import::new();
    import.0.save(gap(20)).await.unwrap();
    import.0.session.undo().await.unwrap();
    import.0.fake.script("config dump", "echo '{\"base\":{},\"effective\":{}}'\n");
    fs::write(import.0.path("general.toml"), "[broken").unwrap();
    import.0.diagnostics(problem("error"));
    let id = import.0.session.backups().await[0].id.clone();
    import.0.fake.set_reply("outputs --json", "[]", "", 0);
    let preview = import.preview_of(Source::Backup { id }, ImportChoice::Replace { displays: true }).await.unwrap();
    import.apply(&preview).await.unwrap();
    let backup = import.newest_backup();
    assert_eq!(backup[&import.0.path("general.toml")], "[broken");
    assert_eq!(backup[&import.0.path("config.toml")], MAIN);
}

#[tokio::test]
async fn import_works_without_a_user_config() {
    let import = Import::new();
    let packaged = import.0.home.path().join("packaged/config.toml");
    fs::create_dir_all(packaged.parent().unwrap()).unwrap();
    fs::write(&packaged, "[layout]\ngap = 1\n").unwrap();
    fs::remove_dir_all(import.0.path("")).unwrap();
    let reply = common::setup::validation(&packaged, json!([]));
    import.0.fake.set_reply(common::setup::VALIDATE, &reply, "", 0);
    import.0.fake.script("config dump", "echo '{\"base\":{\"layout\":{\"gap\":1}},\"effective\":{}}'\n");
    let offer = import.0.session.open_source(import.archive(&[("config.toml", NEW)])).await.unwrap();
    assert!(!offer.can_add);
    let preview = import.0.session.preview(offer.id, replace()).await.unwrap();
    assert!(!import.0.path("").exists());
    assert_eq!(preview.values[0].before, Some(json!(1)));
    import.apply(&preview).await.unwrap();
    assert_eq!(import.0.read("config.toml"), NEW);
    assert_eq!(fs::read_to_string(&packaged).unwrap(), "[layout]\ngap = 1\n");
}

#[tokio::test]
async fn a_new_shader_is_there_while_checking() {
    let import = Import::new();
    let main = "[effects.preset.a]\nkind = \"window\"\nshader = \"shaders/deep/a.frag\"\n";
    let preview = import.preview(&[("config.toml", main), ("shaders/deep/a.frag", "void")]).await;
    assert_eq!(fs::read_to_string(import.0.fake.staged_path("shaders/deep/a.frag")).unwrap(), "void");
    assert!(!import.0.path("shaders").exists());
    import.apply(&preview).await.unwrap();
    assert_eq!(import.0.read("shaders/deep/a.frag"), "void");
}

#[tokio::test]
async fn new_commands_are_listed() {
    let import = Import::new();
    fs::write(import.0.path("general.toml"), keybind("spawn a")).unwrap();
    assert!(import.preview(&[("config.toml", &keybind("spawn a"))]).await.commands.is_empty());
    let commands = import.preview(&[("config.toml", &keybind("spawn b"))]).await.commands;
    assert_eq!(commands.iter().map(|command| command.text.as_str()).collect::<Vec<_>>(), ["spawn b"]);
}

#[tokio::test]
async fn new_commands_in_edges_are_listed() {
    let edge = "[hot_edges.left]\naction = \"spawn a\"\n";
    let commands = Import::new().preview(&[("config.toml", edge)]).await.commands;
    assert_eq!(commands.iter().map(|command| command.path.join(".")).collect::<Vec<_>>(), ["hot_edges.left.action"]);
}

#[tokio::test]
async fn no_keybinds_is_noticed() {
    let import = Import::new();
    assert!(!import.preview(&[("config.toml", NEW)]).await.no_keybinds);
    fs::write(import.0.path("general.toml"), keybind("spawn a")).unwrap();
    assert!(import.preview(&[("config.toml", NEW)]).await.no_keybinds);
    assert!(!import.preview(&[("config.toml", &keybind("spawn b"))]).await.no_keybinds);
}

#[tokio::test]
async fn a_keybind_that_is_turned_off_is_none() {
    let import = Import::new();
    fs::write(import.0.path("general.toml"), keybind("unbind")).unwrap();
    assert!(!import.preview(&[("config.toml", NEW)]).await.no_keybinds);
    fs::write(import.0.path("general.toml"), keybind("spawn a")).unwrap();
    assert!(import.preview(&[("config.toml", &keybind("unbind"))]).await.no_keybinds);
}

#[tokio::test]
async fn adding_keeps_the_rest() {
    let import = Import::new();
    let offer = import.0.session.open_source(import.archive(&[("config.toml", NEW)])).await.unwrap();
    assert_eq!((offer.can_add, offer.sections), (true, vec!["layout".to_string()]));
    let choice = ImportChoice::Add { sections: vec!["layout".into()] };
    let preview = import.0.session.preview(offer.id, choice).await.unwrap();
    let state = import.apply(&preview).await.unwrap().state.unwrap();
    assert_eq!((&state.values["layout"]["gap"], import.0.read("general.toml")), (&json!(30), GENERAL.into()));
}

const SCREEN: &str = "[output.X]\nscale = 1.5\n";

fn screens(import: &Import, others: &[&str]) {
    let output =
        |name: &&str| json!({"name": name, "config_name": null, "enabled": true, "transform": "normal", "modes": []});
    let outputs: Vec<_> = ["X"].iter().chain(others).map(output).collect();
    import.0.fake.set_reply("outputs --json", &json!(outputs).to_string(), "", 0);
}

#[tokio::test]
async fn a_changed_display_needs_the_countdown() {
    let import = Import::new();
    screens(&import, &[]);
    assert!(import.needs_trial(SCREEN).await.unwrap());
    // Today's displays stay.
    assert!(!import.preview(&[("config.toml", SCREEN)]).await.needs_trial);
    // This one isn't connected.
    assert!(!import.needs_trial("[output.Y]\nscale = 1.5\n").await.unwrap());
    // This changes nothing that could go wrong.
    assert!(!import.needs_trial("[output.X]\nvrr = \"on\"\n").await.unwrap());
}

#[tokio::test]
async fn one_display_has_to_stay_on() {
    let import = Import::new();
    let off = "[output.X]\nenabled = false\n";
    screens(&import, &["Y"]);
    assert!(import.needs_trial(off).await.unwrap());
    screens(&import, &[]);
    assert_eq!(import.needs_trial(off).await.unwrap_err().code, MessageCode::LastDisplay);
}

#[tokio::test]
async fn an_export_can_be_imported() {
    let import = Import::new();
    fs::write(import.0.path("general.toml"), "[environment]\nTOKEN = \"hunter2\"\nB = \"b\"\n").unwrap();
    let offer = import.0.session.export_offer().await.unwrap();
    let token = offer.mentions.iter().position(|mention| mention.text == "hunter2").unwrap() as u32;
    // The choice counts for what was shown, whatever happened to the files since.
    fs::write(import.0.path("general.toml"), "[environment]\nA = \"a\"\nTOKEN = \"hunter2\"\n").unwrap();
    let target = import.0.home.path().join("out.tar.gz");
    let choice = ExportChoice { outside: Vec::new(), leave_out: vec![token] };
    assert!(import.0.session.export(choice, target.clone()).await.unwrap().is_empty());
    let archive = archive::read(&target).unwrap();
    assert_eq!(archive.files["general.toml"], "[environment]\nB = \"b\"\n");
    assert_eq!(archive.manifest.left_out, ["environment.TOKEN"]);
    assert!(!archive.manifest.umbriel_version.is_empty());
}
