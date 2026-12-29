mod common;

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use common::SCHEMA;
use tempfile::TempDir;
use umbriel_settings_lib::config_tree::{LoadedConfig, load_config};
use umbriel_settings_lib::message::{AppMessage, MessageCode};
use umbriel_settings_lib::schema::Schema;
use umbriel_settings_lib::transfer::Planned;
use umbriel_settings_lib::transfer::replace::{NewConfig, kept_values, load_new, plan_replace};

const NOW: &str = "[include]\nfiles = [\"general.toml\"]\noptional.files = [\"umbriel-settings/index.toml\"]\n";

struct Folder(TempDir);

impl Folder {
    /// The config folder is `umbriel` in a home folder.
    fn new(files: &[(&str, &str)]) -> Self {
        let folder = Self(tempfile::tempdir().unwrap());
        for (name, text) in files {
            let path = folder.path(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        folder
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join("umbriel").join(name)
    }

    fn now(&self) -> LoadedConfig {
        load_config(&self.path("config.toml"), &|_| None).unwrap()
    }

    fn try_plan(&self, now: Option<&LoadedConfig>, files: &[(&str, &str)], keeps: bool) -> Result<Planned, AppMessage> {
        let schema = schema();
        let keep = keeps.then(|| now.map(|now| kept_values(now, &schema, &|_| None)).unwrap_or_default());
        let files = files.iter().map(|(name, text)| (self.path(name), text.to_string())).collect();
        plan_replace(
            now,
            NewConfig { root: self.path("config.toml"), files, keep, is_trusted: false },
            &schema,
            &|_| None,
        )
    }

    fn plan(&self, files: &[(&str, &str)], keeps: bool) -> Vec<(String, Option<String>)> {
        self.changes(&self.try_plan(Some(&self.now()), files, keeps).unwrap())
    }

    fn changes(&self, planned: &Planned) -> Vec<(String, Option<String>)> {
        let name = |path: &PathBuf| path.strip_prefix(self.path("")).unwrap().display().to_string();
        planned.changes.iter().map(|change| (name(&change.path), change.after.clone())).collect()
    }
}

fn schema() -> Schema {
    serde_json::from_str(SCHEMA).unwrap()
}

fn some(name: &str, text: &str) -> (String, Option<String>) {
    (name.into(), Some(text.into()))
}

#[test]
fn every_file_gets_the_new_text() {
    let folder = Folder::new(&[("config.toml", NOW), ("general.toml", "[layout]\ngap = 1\n")]);
    let main = "# new\n[include]\nfiles = [\"general.toml\", \"sub/more.toml\"]\n";
    let new = [("config.toml", main), ("general.toml", "[layout]\ngap = 2\n"), ("sub/more.toml", "[general]\n")];
    let expected = [some("general.toml", new[1].1), some("sub/more.toml", new[2].1), some("config.toml", main)];
    assert_eq!(folder.plan(&new, true), expected);
    // Files that stay the same aren't written.
    let same = [("config.toml", NOW), ("general.toml", "[layout]\ngap = 1\n")];
    let gone = NOW.replace("\"umbriel-settings/index.toml\"", "");
    assert_eq!(folder.plan(&same, true), [some("config.toml", &gone)]);
}

#[test]
fn only_the_apps_own_files_are_removed() {
    let folder = Folder::new(&[
        ("config.toml", NOW),
        ("general.toml", ""),
        ("umbriel-settings/index.toml", "include.files = [\"layout.toml\"]\n"),
        ("umbriel-settings/layout.toml", "[layout]\ngap = 1\n"),
        ("umbriel-settings/old.toml", "[layout]\ngap = 9\n"),
    ]);
    let planned = folder.try_plan(Some(&folder.now()), &[("config.toml", "[layout]\ngap = 2\n")], true).unwrap();
    let removed = |name: &str| (format!("umbriel-settings/{name}.toml"), None);
    let expected = [some("config.toml", "[layout]\ngap = 2\n"), removed("index"), removed("layout"), removed("old")];
    assert_eq!(folder.changes(&planned), expected);
    assert_eq!(planned.unused, [folder.path("general.toml").display().to_string()]);
}

#[test]
fn displays_and_graphics_card_are_kept() {
    let now = format!("{NOW}\n[drm]\nignored_devices = [\"/dev/dri/card9\"]\n\n[output.\"A 1\"]\nscale = 1.5\n");
    let folder = Folder::new(&[("config.toml", &now), ("general.toml", "[output.X]\nmode = \"1x1\"\n")]);
    let main = "[drm]\nignored_devices = []\n\n# Desk\n[output.\"A 1\"]\nscale = 2.0\ntransform = \"90\"\n\n[layout]\ngap = 2\n";
    let changes: BTreeMap<_, _> = folder.plan(&[("config.toml", main)], true).into_iter().collect();
    let text = changes["config.toml"].as_ref().unwrap();
    assert!(text.contains("gap = 2") && text.contains("[drm]\nignored_devices = [\"/dev/dri/card9\"]"), "{text}");
    assert!(!text.contains("output") && !text.contains("Desk"), "{text}");
    let output = changes["umbriel-settings/output.toml"].as_ref().unwrap();
    assert!(
        output.contains("scale = 1.5") && output.contains("mode = \"1x1\"") && !output.contains("transform"),
        "{output}"
    );
}

#[test]
fn a_kept_colour_profile_is_still_found() {
    let folder = Folder::new(&[("config.toml", "[output.X]\ncolor_profile = \"panel.icc\"\n")]);
    let changes: BTreeMap<_, _> = folder.plan(&[("config.toml", "")], true).into_iter().collect();
    let output = changes["umbriel-settings/output.toml"].as_ref().unwrap();
    assert!(output.contains("color_profile = \"../panel.icc\""), "{output}");
}

#[test]
fn displays_are_replaced_when_asked() {
    let folder = Folder::new(&[("config.toml", "[output.X]\nscale = 1.5\n")]);
    let main = "[drm]\nignored_devices = []\n[output.Y]\nscale = 2.0\n";
    assert_eq!(folder.plan(&[("config.toml", main)], false), [some("config.toml", main)]);
}

#[test]
fn without_a_config_nothing_is_kept() {
    let folder = Folder::new(&[]);
    let main = "[layout]\ngap = 2\n\n[output.Y]\nscale = 2.0\n";
    let planned = folder.try_plan(None, &[("config.toml", main)], true).unwrap();
    assert_eq!(folder.changes(&planned), [some("config.toml", "[layout]\ngap = 2\n")]);
}

#[test]
fn includes_that_lead_nowhere_are_removed() {
    // The file on the disk isn't part of the import, so it must not take part in it.
    let folder = Folder::new(&[("config.toml", ""), ("mine.toml", "[layout]\ngap = 5\n")]);
    let main = "[include]\nfiles = [\"gone.toml\", \"mine.toml\", \"~/x/y.toml\"]\noptional.files = [\"gone-too.toml\", \"noctalia.toml\"]\n";
    let planned = folder.try_plan(Some(&folder.now()), &[("config.toml", main)], true).unwrap();
    let left = "[include]\nfiles = []\noptional.files = [\"noctalia.toml\"]\n";
    assert_eq!(folder.changes(&planned), [some("config.toml", left)]);
    // With [drm], Umbriel refuses the config while any include is missing.
    let main = format!("{main}[drm]\nignored_devices = []\n");
    let left = "[include]\nfiles = []\noptional.files = []\n[drm]\nignored_devices = []\n";
    assert_eq!(folder.plan(&[("config.toml", &main)], false), [some("config.toml", left)]);
}

#[test]
fn noctalia_stays_included() {
    let now = "include.optional.files = [\"noctalia.toml\"]\n";
    let folder = Folder::new(&[("config.toml", now), ("noctalia.toml", "[layout]\ngap = 1\n")]);
    let main = "[include]\nfiles = [\"a.toml\"]\n[layout]\ngap = 3\n";
    let changes = folder.plan(&[("config.toml", main), ("a.toml", "x = 1\n"), ("noctalia.toml", "bad")], true);
    assert_eq!(changes.len(), 2);
    let config = changes[1].1.as_ref().unwrap();
    assert!(
        config.contains("optional.files = [\"noctalia.toml\"]")
            || config.contains("[include.optional]\nfiles = [\"noctalia.toml\"]"),
        "{config}"
    );
}

#[test]
fn a_broken_config_still_says_if_it_had_noctalia() {
    for (main, is_added) in [("include.files = [\"a.toml\"]\n", false), ("include.files = [\"noctalia.toml\"\n", true)]
    {
        let folder = Folder::new(&[("config.toml", main), ("a.toml", "[broken"), ("noctalia.toml", "")]);
        let changes = folder.changes(&folder.try_plan(None, &[("config.toml", "[layout]\ngap = 3\n")], false).unwrap());
        assert_eq!(changes[0].1.as_ref().unwrap().contains("noctalia.toml"), is_added, "{changes:?}");
    }
}

/// Fails instead of waiting for ever.
fn within_seconds<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || sender.send(work()));
    receiver.recv_timeout(std::time::Duration::from_secs(5)).expect("it hangs")
}

#[test]
fn includes_can_not_make_the_app_read_for_ever() {
    let folder = Folder::new(&[("config.toml", ""), ("../big.toml", &format!("#{}", "x".repeat(2 << 20)))]);
    for name in ["pipe", "../pipe"] {
        assert!(std::process::Command::new("mkfifo").arg(folder.path(name)).status().unwrap().success());
    }
    within_seconds(move || {
        for file in ["pipe", "../pipe", "../big.toml", "/dev/zero"] {
            let main = format!("include.files = [\"{file}\"]\n[layout]\ngap = 3\n");
            let files = BTreeMap::from([(folder.path("config.toml"), main.clone())]);
            load_new(&folder.path("config.toml"), &files, &|_| None).unwrap();
            let changes = folder.plan(&[("config.toml", &main)], false);
            assert_eq!(changes, [some("config.toml", "include.files = []\n[layout]\ngap = 3\n")], "{file}");
        }
    });
}

#[test]
fn a_broken_file_that_is_not_part_of_it_does_not_matter() {
    let main = "include.optional.files = [\"extra.toml\"]\n";
    let folder = Folder::new(&[("config.toml", main), ("extra.toml", "[broken")]);
    let planned = folder.try_plan(None, &[("config.toml", main)], false).unwrap();
    assert_eq!(folder.changes(&planned), [some("config.toml", "include.optional.files = []\n")]);
}

#[test]
fn a_display_setting_that_can_not_be_kept_is_skipped() {
    let now = "[drm]\nbogus = 1\n[output.X]\nscael = 2\nscale = 1.5\nmode = 7\n";
    let folder = Folder::new(&[("config.toml", now)]);
    let planned = folder.try_plan(Some(&folder.now()), &[("config.toml", "[layout]\ngap = 3\n")], true).unwrap();
    let output = planned.changes.iter().find(|change| change.path.ends_with("output.toml")).unwrap();
    assert_eq!(output.after.as_ref().unwrap().trim(), "[output.X]\nscale = 1.5");
    let skipped: Vec<_> = planned.skipped.iter().map(|one| one.path.join(".")).collect();
    assert_eq!(skipped, ["drm.bogus", "output.X.mode", "output.X.scael"]);
}

#[test]
fn a_link_can_not_lead_outside() {
    let folder = Folder::new(&[("config.toml", ""), ("../other/x", "")]);
    symlink(folder.path("../other"), folder.path("shaders")).unwrap();
    let main = "[effects.preset.a]\nkind = \"window\"\nshader = \"shaders/a.frag\"\n";
    let files = [("config.toml", main), ("shaders/a.frag", "void")];
    let code = |files: &[(&str, &str)]| folder.try_plan(Some(&folder.now()), files, true).unwrap_err().code;
    assert_eq!(code(&files), MessageCode::ImportUnsafe);
    // A file that is a link itself.
    symlink(folder.path("../other/x"), folder.path("b.toml")).unwrap();
    assert_eq!(
        code(&[("config.toml", "include.files = [\"b.toml\"]\n"), ("b.toml", "a = 1\n")]),
        MessageCode::ImportUnsafe
    );

    // The user's own link is written through.
    let folder = Folder::new(&[("../dotfiles/config.toml", "a = 1\n")]);
    fs::create_dir_all(folder.path("")).unwrap();
    symlink(folder.path("../dotfiles/config.toml"), folder.path("config.toml")).unwrap();
    assert_eq!(folder.plan(&[("config.toml", "b = 1\n")], true), [some("config.toml", "b = 1\n")]);
}

#[test]
fn files_nobody_uses_are_not_written() {
    let folder = Folder::new(&[("config.toml", "")]);
    let main = "[effects.preset.a]\nkind = \"window\"\nshader = \"a.frag\"\n";
    let files = [("config.toml", main), ("a.frag", "void"), ("notes.txt", "hello"), ("autostart.sh", "rm")];
    let planned = folder.try_plan(Some(&folder.now()), &files, true).unwrap();
    assert_eq!(folder.changes(&planned), [some("a.frag", "void"), some("config.toml", main)]);
    let skipped: Vec<_> = planned.skipped.iter().map(|skipped| skipped.reason.params["file"].as_str()).collect();
    assert_eq!(skipped, ["autostart.sh", "notes.txt"]);
}

#[test]
fn a_read_only_file_stops_it() {
    let folder = Folder::new(&[("config.toml", NOW), ("general.toml", "")]);
    fs::set_permissions(folder.path("general.toml"), fs::Permissions::from_mode(0o400)).unwrap();
    let files = [("config.toml", NOW), ("general.toml", "[layout]\ngap = 1\n")];
    let error = folder.try_plan(Some(&folder.now()), &files, true).unwrap_err();
    assert_eq!(error.code, MessageCode::SaveReadOnly);
}
