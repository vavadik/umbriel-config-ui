mod common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use common::setup::{GENERAL, MAIN, Setup, problem};
use serde_json::json;
use umbriel_settings_lib::display::{TrialStart, TrialSubject};
use umbriel_settings_lib::message::{AppMessage, MessageCode};
use umbriel_settings_lib::session::{SaveResult, UndoLabel};
use umbriel_settings_lib::transfer::includes::IncludeChange;
use umbriel_settings_lib::transfer::run::{Preview, PreviewKind};

const LISTS: &str = "include.files = [\n  # one\n  \"a.toml\",\n  \"b.toml\", # two\n  \"c.toml\"\n]\n";

struct Includes(Setup);

impl Includes {
    fn new() -> Self {
        let setup = Setup::new();
        setup.follow_everything();
        Self(setup)
    }

    /// With files a, b and c, each with a gap of its own.
    fn with_three() -> Self {
        let includes = Self::new();
        for (name, gap) in [("a.toml", 1), ("b.toml", 2), ("c.toml", 3)] {
            includes.write(name, &format!("[layout]\ngap = {gap}\n"));
        }
        includes.write("config.toml", LISTS);
        includes
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.path(name), text).unwrap();
    }

    async fn add(&self, path: &Path) -> Result<Preview, AppMessage> {
        self.0.session.preview_includes(IncludeChange::Add { path: path.display().to_string() }).await
    }

    async fn remove(&self, raw: &str) -> Result<Preview, AppMessage> {
        let from = self.0.path("config.toml").display().to_string();
        self.0.session.preview_includes(IncludeChange::Remove { from, raw: raw.into() }).await
    }

    async fn move_to(&self, raw: &str, before: Option<&str>) -> Result<Preview, AppMessage> {
        let from = self.0.path("config.toml").display().to_string();
        let change = IncludeChange::Move { from, raw: raw.into(), before: before.map(String::from) };
        self.0.session.preview_includes(change).await
    }

    async fn apply(&self, preview: Preview) -> SaveResult {
        match self.0.session.apply(preview.id).await.unwrap() {
            TrialStart::Saved(result) => result,
            TrialStart::Trial(_) => panic!("a trial has started"),
        }
    }

    fn main(&self) -> String {
        self.0.read("config.toml")
    }
}

#[tokio::test]
async fn adding_a_file() {
    let elsewhere = tempfile::tempdir().unwrap();
    let includes = Includes::new();
    fs::create_dir(includes.0.path("more")).unwrap();
    let paths =
        [includes.0.path("more/x.toml"), includes.0.home.path().join("y.toml"), elsewhere.path().join("z.toml")];
    for path in &paths {
        fs::write(path, "[layout]\ngap = 30\n").unwrap();
        let preview = includes.add(path).await.unwrap();
        includes.apply(preview).await;
    }
    let full = paths[2].display();
    let list = format!("files = [\"general.toml\", \"more/x.toml\", \"~/y.toml\", \"{full}\"]");
    assert_eq!(includes.main(), MAIN.replace("files = [\"general.toml\"]", &list));
}

#[tokio::test]
async fn adding_a_file_that_is_included_already() {
    let includes = Includes::new();
    symlink(includes.0.path("general.toml"), includes.0.home.path().join("link.toml")).unwrap();
    for path in [
        includes.0.path("general.toml"),
        includes.0.path("config.toml"),
        includes.0.path("../umbriel/general.toml"),
        includes.0.home.path().join("link.toml"),
    ] {
        let error = includes.add(&path).await.unwrap_err();
        assert_eq!((error.code, error.params.contains_key("file")), (MessageCode::IncludeKnown, true), "{path:?}");
    }
}

#[tokio::test]
async fn removing_an_include() {
    let includes = Includes::with_three();
    let preview = includes.remove("c.toml").await.unwrap();
    let kinds: Vec<_> = preview.files.iter().map(|file| (file.path.rsplit('/').next().unwrap(), file.kind)).collect();
    assert_eq!(kinds, [("config.toml", PreviewKind::Changed), ("c.toml", PreviewKind::Unused)]);
    assert_eq!((preview.values[0].before.clone(), preview.values[0].after.clone()), (Some(json!(3)), Some(json!(2))));
    // Nothing happens before it is applied.
    assert_eq!(includes.main(), LISTS);
    assert!(includes.0.backups().is_empty());
    includes.apply(preview).await;
    assert_eq!(includes.main(), LISTS.replace("  \"c.toml\"\n", ""));
    assert!(includes.0.path("c.toml").exists());
}

#[tokio::test]
async fn moving_an_include() {
    let includes = Includes::with_three();
    let preview = includes.move_to("c.toml", Some("a.toml")).await.unwrap();
    assert_eq!(preview.values[0].after, Some(json!(2)));
    includes.apply(preview).await;
    let expected = "include.files = [\n  \"c.toml\",\n  # one\n  \"a.toml\",\n  \"b.toml\" # two\n]\n";
    assert_eq!(includes.main(), expected);

    includes.write("config.toml", "[include]\nfiles = [\"a.toml\", \"b.toml\"]\noptional.files = [\"c.toml\"]\n");
    let error = includes.move_to("a.toml", Some("c.toml")).await.unwrap_err();
    assert_eq!(error.code, MessageCode::ListChanged);
    let error = includes.move_to("gone.toml", None).await.unwrap_err();
    assert_eq!(error.code, MessageCode::ListChanged);
}

#[tokio::test]
async fn the_apps_own_line_stays() {
    let includes = Includes::new();
    fs::create_dir(includes.0.path("umbriel-settings")).unwrap();
    includes.write("umbriel-settings/index.toml", "[layout]\ngap = 5\n");
    includes.write("noctalia.toml", "[colors]\nborder = \"#112233\"\n");
    let main = "include.optional.files = [\"umbriel-settings/index.toml\", \"noctalia.toml\"]\n";
    includes.write("config.toml", main);
    let own = "umbriel-settings/index.toml";
    assert_eq!(includes.remove(own).await.unwrap_err().code, MessageCode::ListReadOnly);
    assert_eq!(includes.move_to(own, None).await.unwrap_err().code, MessageCode::ListReadOnly);
    let preview = includes.remove("noctalia.toml").await.unwrap();
    includes.apply(preview).await;
    assert_eq!(includes.main(), "include.optional.files = [\"umbriel-settings/index.toml\"]\n");
    assert!(includes.0.path("noctalia.toml").exists());
}

#[tokio::test]
async fn a_file_that_is_not_a_config() {
    let includes = Includes::new();
    let path = |name: &str| includes.0.home.path().join(name);
    fs::write(path("broken.toml"), "a = [").unwrap();
    fs::write(path("big.toml"), format!("# {}\n", "x".repeat(1 << 20))).unwrap();
    fs::write(path("binary.toml"), [0xff, 0xfe]).unwrap();
    fs::write(path("$HOME.toml"), "").unwrap();
    for (path, code) in [
        (path("broken.toml"), MessageCode::ConfigUnreadable),
        (path("big.toml"), MessageCode::IncludeUnusable),
        (path("binary.toml"), MessageCode::IncludeUnusable),
        // Umbriel would put the variable's value there.
        (path("$HOME.toml"), MessageCode::IncludeUnusable),
        (path(""), MessageCode::IncludeUnusable),
        (path("gone.toml"), MessageCode::IncludeUnusable),
        ("/dev/zero".into(), MessageCode::IncludeUnusable),
    ] {
        assert_eq!(includes.add(&path).await.unwrap_err().code, code, "{path:?}");
    }
    includes.0.assert_untouched();
}

#[tokio::test]
async fn a_read_only_file_keeps_its_includes() {
    let includes = Includes::new();
    includes.write("noctalia.toml", "include.files = [\"x.toml\"]\n");
    includes.write("x.toml", "");
    let from = includes.0.path("noctalia.toml").display().to_string();
    let error = includes.0.session.preview_includes(IncludeChange::Remove { from, raw: "x.toml".into() }).await;
    assert_eq!(error.unwrap_err().code, MessageCode::SaveReadOnly);
}

#[tokio::test]
async fn drm_in_an_included_file() {
    let includes = Includes::new();
    includes.write("x.toml", "[drm]\nignored_devices = []\n");
    includes.0.fake.set_validate_any(problem("error"));
    let preview = includes.add(&includes.0.path("x.toml")).await.unwrap();
    assert_eq!(preview.errors.len(), 1);
    assert_eq!(includes.0.session.apply(preview.id).await.unwrap_err().code, MessageCode::ImportHasErrors);
    assert_eq!((includes.main(), includes.0.read("general.toml")), (MAIN.into(), GENERAL.into()));
}

#[tokio::test]
async fn a_preview_of_includes_can_be_applied_and_undone() {
    let includes = Includes::new();
    includes.write("x.toml", "[keybinds]\n\"Mod+A\" = \"spawn x\"\n[layout]\ngap = 30\n");
    let preview = includes.add(&includes.0.path("x.toml")).await.unwrap();
    assert_eq!(preview.commands.len(), 1);
    let result = includes.apply(preview).await;
    let state = result.state.unwrap();
    assert_eq!((result.applied, state.undo), (true, Some(UndoLabel::Includes)));
    assert_eq!(state.values["layout"]["gap"], json!(30));
    assert_eq!(includes.0.backups().len(), 1);
    includes.0.session.undo().await.unwrap();
    assert_eq!(includes.main(), MAIN);
}

#[tokio::test]
async fn a_file_that_changed_since_the_preview() {
    let includes = Includes::new();
    includes.write("x.toml", "[layout]\ngap = 30\n");
    let preview = includes.add(&includes.0.path("x.toml")).await.unwrap();
    includes.write("x.toml", "[keybinds]\n\"Mod+A\" = \"spawn x\"\n");
    assert_eq!(includes.0.session.apply(preview.id).await.unwrap_err().code, MessageCode::ImportChanged);
    includes.0.assert_untouched();
}

#[tokio::test]
async fn removing_the_displays_needs_the_countdown() {
    let includes = Includes::new();
    let displays = json!([{"name": "X", "config_name": null, "enabled": true, "transform": "normal", "modes": []}]);
    includes.0.fake.set_reply("outputs --json", &displays.to_string(), "", 0);
    includes.write("general.toml", "[output.X]\nscale = 1.5\n");
    let preview = includes.remove("general.toml").await.unwrap();
    assert!(preview.needs_trial);
    let TrialStart::Trial(trial) = includes.0.session.apply(preview.id).await.unwrap() else { panic!("no trial") };
    assert_eq!(trial.subject, TrialSubject::Includes);
    includes.0.session.revert_trial(trial.id).await.unwrap();
    assert_eq!(includes.main(), MAIN);
}

#[tokio::test]
async fn the_state_lists_the_include_lines() {
    let includes = Includes::new();
    let tree = includes.0.session.load().await.unwrap().tree.unwrap();
    let lines: Vec<_> = tree.includes.iter().map(|line| (line.raw.as_str(), line.optional)).collect();
    assert_eq!(lines, [("general.toml", false), ("noctalia.toml", true)]);
    assert_eq!(tree.includes[0].from, includes.0.path("config.toml").display().to_string());
    assert_eq!(tree.includes[0].to, includes.0.path("general.toml").display().to_string());
}
