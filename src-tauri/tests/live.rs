//! Runs against the installed Umbriel, in a private copy without a screen.
//! Start with `pnpm test:umbriel`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;
use umbriel_settings_lib::actions::{ActionInfo, parse_completions, parse_help};
use umbriel_settings_lib::display::{DisplayTrial, TrialEnd, TrialStart};
use umbriel_settings_lib::export::ExportChoice;
use umbriel_settings_lib::message::MessageCode;
use umbriel_settings_lib::request::{EntryRef, ListChange, NameChange, Request};
use umbriel_settings_lib::save::{Action, Change, is_risky};
use umbriel_settings_lib::session::{SaveResult, Session};
use umbriel_settings_lib::state::ConfigState;
use umbriel_settings_lib::transfer::includes::IncludeChange;
use umbriel_settings_lib::transfer::run::{ImportChoice, Source};
use umbriel_settings_lib::umbriel::{Display, UmbrielCli};

const MAIN: &str = "[include]\nfiles = [\"general.toml\"]\n";
const GENERAL: &str = "[layout]\n# Between windows\ngap = 7\n\n[output.\"HEADLESS-1\"]\nvrr = \"disabled\"\n";

/// The result of something that needed no countdown.
fn saved(start: TrialStart) -> SaveResult {
    match start {
        TrialStart::Saved(result) => result,
        TrialStart::Trial(trial) => panic!("counts down for {:?}", trial.subject),
    }
}

struct Umbriel {
    process: Child,
    env: Vec<(String, String)>,
    home: TempDir,
    cli: UmbrielCli,
    session: Arc<Session>,
}

impl Drop for Umbriel {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Umbriel {
    async fn start(general: &str) -> Self {
        Self::start_with(&[("config.toml", MAIN), ("general.toml", general)]).await
    }

    async fn start_with(files: &[(&str, &str)]) -> Self {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join(".config/umbriel");
        fs::create_dir_all(&folder).unwrap();
        for (name, text) in files {
            let path = folder.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let runtime = home.path().join("run");
        fs::create_dir(&runtime).unwrap();
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();

        let socket = runtime.join("umbriel-wayland-0.sock");
        let env: Vec<(String, String)> = [
            ("PATH", "/usr/bin"),
            ("HOME", home.path().to_str().unwrap()),
            ("XDG_RUNTIME_DIR", runtime.to_str().unwrap()),
            // Without this, Umbriel replaces the environment of the user's session.
            ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent"),
            ("WLR_BACKENDS", "headless"),
            ("WLR_LIBINPUT_NO_DEVICES", "1"),
            ("UMBRIEL_SOCKET", socket.to_str().unwrap()),
        ]
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .into();
        let process = spawn(&env);

        let cli = UmbrielCli::new("umbriel", Duration::from_secs(5)).with_env(env.clone());
        let known = env.clone();
        let lookup =
            Arc::new(move |name: &str| known.iter().find(|(other, _)| other == name).map(|(_, value)| value.clone()));
        let session = Session::new(cli.clone(), lookup, home.path().join("state")).trials_of(Duration::from_secs(1));
        let umbriel = Self { process, env, cli, session: Arc::new(session), home };
        umbriel.wait().await;
        umbriel
    }

    async fn wait(&self) {
        for _ in 0..100 {
            if self.cli.dump().await.is_ok() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("Umbriel did not start");
    }

    /// Like a crash: it has no time to put anything away.
    async fn restart(&mut self) {
        self.process.kill().unwrap();
        self.process.wait().unwrap();
        self.process = spawn(&self.env);
        self.wait().await;
    }

    fn add_display(&self, name: &str, size: &str) {
        let mut command = Command::new("umbriel");
        command.env_clear().envs(self.env.iter().cloned()).args(["output-create", name, size]);
        assert!(command.output().unwrap().status.success(), "{name}");
    }

    /// The displays once they have settled.
    async fn displays(&self) -> Vec<Display> {
        tokio::time::sleep(Duration::from_millis(500)).await;
        self.cli.displays().await.unwrap()
    }

    async fn places(&self) -> Vec<[i32; 2]> {
        self.displays().await.iter().map(|display| display.position).collect()
    }

    async fn try_displays(&self, changes: Vec<Change>) -> u32 {
        match self.session.try_displays(DisplayTrial { changes, places: Vec::new() }).await.unwrap() {
            TrialStart::Trial(trial) => trial.id,
            TrialStart::Saved(_) => panic!("saved without a trial"),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.home.path().join(".config/umbriel").join(name)
    }

    async fn used(&self, path: &str) -> Value {
        self.cli.dump().await.unwrap().effective.pointer(path).cloned().unwrap_or_default()
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    /// Saves it and checks that Umbriel took it without complaints.
    async fn change(&self, request: Request) -> ConfigState {
        let result = self.session.save(request.clone()).await.unwrap_or_else(|error| panic!("{request:?}: {error:?}"));
        assert!(result.applied, "{request:?}");
        let state = result.state.unwrap();
        assert_eq!(state.diagnostics, [], "{request:?}");
        state
    }

    async fn refusal(&self, request: Request) -> MessageCode {
        self.session.save(request).await.unwrap_err().code
    }

    async fn rotation(&self) -> String {
        // Umbriel applies a change a moment after it accepts it.
        tokio::time::sleep(Duration::from_millis(500)).await;
        self.cli.outputs().await.unwrap()[0].transform.clone()
    }

    async fn try_rotation(&self, action: Action) -> u32 {
        let change = change("output/HEADLESS-1/transform", action);
        match self.session.start_trial(change).await.unwrap() {
            TrialStart::Trial(trial) => trial.id,
            TrialStart::Saved(_) => panic!("saved without a trial"),
        }
    }
}

fn spawn(env: &[(String, String)]) -> Child {
    let mut command = Command::new("umbriel");
    command.env_clear().envs(env.iter().filter(|(name, _)| name != "UMBRIEL_SOCKET").cloned());
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap()
}

fn change(path: &str, action: Action) -> Change {
    Change { path: path.split('/').map(String::from).collect(), action }
}

fn set(path: &str, value: Value) -> Vec<Change> {
    vec![change(path, Action::Set(value))]
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_saved_value_is_used_by_umbriel() {
    let umbriel = Umbriel::start(GENERAL).await;
    assert!(umbriel.session.save(set("layout/gap", json!(21))).await.unwrap().applied);
    assert_eq!(umbriel.used("/layout/gap").await, 21);
    assert_eq!(fs::read_to_string(umbriel.path("general.toml")).unwrap(), GENERAL.replace("= 7", "= 21"));
    // Three files: the setting, the index and the include in config.toml.
    assert!(umbriel.session.save(set("appearance/border_width", json!(6))).await.unwrap().applied);
    assert_eq!(umbriel.used("/appearance/border_width").await, 6);
    assert!(umbriel.path("umbriel-settings/appearance.toml").exists());
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_bad_value_is_refused_by_umbriel() {
    let umbriel = Umbriel::start(GENERAL).await;
    let error = umbriel.session.save(set("layout/gap", json!(99999))).await.unwrap_err();
    assert_eq!(error.code, MessageCode::SaveRejected);
    assert!(error.params["detail"].contains("out of range"), "{error:?}");
    assert!(error.params["file"].ends_with("/general.toml"), "{error:?}");
    assert_eq!(fs::read_to_string(umbriel.path("general.toml")).unwrap(), GENERAL);
    assert_eq!(umbriel.used("/layout/gap").await, 7);
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn undo_is_used_by_umbriel() {
    let umbriel = Umbriel::start(GENERAL).await;
    let before = umbriel.used("/appearance/border_width").await;
    umbriel.session.save(set("appearance/border_width", json!(6))).await.unwrap();
    umbriel.session.save(set("layout/gap", json!(21))).await.unwrap();
    assert!(saved(umbriel.session.undo().await.unwrap()).applied);
    assert_eq!(umbriel.used("/layout/gap").await, 7);
    assert!(saved(umbriel.session.undo().await.unwrap()).applied);
    assert_eq!(umbriel.used("/appearance/border_width").await, before);
    assert_eq!(fs::read_to_string(umbriel.path("config.toml")).unwrap(), MAIN);
    assert!(!umbriel.path("umbriel-settings").exists());
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn rotation_really_goes_back() {
    let umbriel = Umbriel::start(GENERAL).await;
    let mut events = umbriel.session.trial_events();
    umbriel.try_rotation(Action::Set(json!("90"))).await;
    assert_eq!(umbriel.rotation().await, "90");
    assert!(matches!(events.recv().await.unwrap().end, TrialEnd::TimedOut));
    assert_eq!(umbriel.rotation().await, "normal");
    assert_eq!(umbriel.cli.dump().await.unwrap().runtime_overrides, json!({}));
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_kept_rotation_can_be_undone() {
    let umbriel = Umbriel::start(GENERAL).await;
    let id = umbriel.try_rotation(Action::Set(json!("90"))).await;
    assert!(umbriel.session.keep_trial(id).await.unwrap().applied);
    assert_eq!(umbriel.rotation().await, "90");
    umbriel.session.undo().await.unwrap();
    assert_eq!(umbriel.rotation().await, "normal");
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn an_undone_rotation_comes_back_without_an_answer() {
    let umbriel = Umbriel::start(GENERAL).await;
    let id = umbriel.try_rotation(Action::Set(json!("90"))).await;
    umbriel.session.keep_trial(id).await.unwrap();
    let kept = umbriel.read("general.toml");
    let mut events = umbriel.session.trial_events();
    assert!(matches!(umbriel.session.undo().await.unwrap(), TrialStart::Trial(_)));
    assert_eq!(umbriel.rotation().await, "normal");
    assert!(matches!(events.recv().await.unwrap().end, TrialEnd::TimedOut));
    assert_eq!(umbriel.rotation().await, "90");
    assert_eq!(umbriel.read("general.toml"), kept);
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn resetting_a_rotation_really_goes_back() {
    let umbriel = Umbriel::start(&format!("{GENERAL}transform = \"90\"\n")).await;
    assert_eq!(umbriel.rotation().await, "90");
    let id = umbriel.try_rotation(Action::Reset).await;
    umbriel.session.keep_trial(id).await.unwrap();
    assert_eq!(umbriel.rotation().await, "normal");
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn every_plain_setting_accepts_its_own_default() {
    let umbriel = Umbriel::start(GENERAL).await;
    let schema = umbriel.session.load().await.unwrap().schema;
    let mut sections = BTreeMap::<String, Vec<Change>>::new();
    for option in schema.options {
        let is_plain = !option.path.contains(['<', '[']) && !option.path.starts_with("include.");
        let is_value = !matches!(option.kind.as_str(), "table" | "map" | "array_of_tables");
        if let Some(default) = option.default.filter(|default| is_plain && is_value && !default.is_null()) {
            let change = change(&option.path.replace('.', "/"), Action::Set(default));
            assert!(!is_risky(&change.path));
            sections.entry(change.path[0].clone()).or_default().push(change);
        }
    }
    assert!(sections.len() > 10);
    for (section, changes) in sections {
        let result = umbriel.session.save(changes).await.unwrap_or_else(|error| panic!("{section}: {error:?}"));
        assert_eq!(result.state.unwrap().diagnostics, [], "{section}");
    }
}

fn add(list: &str, value: Value, after: Option<EntryRef>) -> Request {
    Request::List(ListChange::Add { list: list.split('/').map(String::from).collect(), value, after })
}

fn entry(state: &ConfigState, list: &str, at: usize) -> EntryRef {
    let mut entries = state.tree.as_ref().unwrap().entries.iter().filter(|entry| entry.list.join("/") == list);
    let entry = entries.nth(at).unwrap();
    EntryRef { file: entry.file.clone(), list: entry.list.clone(), index: entry.index, was: entry.value.clone() }
}

fn bind(chord: &str) -> Vec<String> {
    vec!["keybinds".into(), chord.into()]
}

fn add_bind(chord: &str, value: Value) -> Request {
    Request::Name(NameChange::Add { path: bind(chord), value })
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn list_changes_are_used_by_umbriel() {
    let rules = "# Games\n[[window_rule]]\nmatch.app_id = \"game\"\nblur = false\n";
    let main = "[include]\nfiles = [\"general.toml\"]\n\n[[window_rule]]\nmatch.title = \"last\"\nopacity = 0.5\n";
    let umbriel = Umbriel::start_with(&[("config.toml", main), ("general.toml", rules)]).await;
    let state = umbriel.session.load().await.unwrap();

    let change = change("opacity", Action::Set(json!(0.75)));
    let first = entry(&state, "window_rule", 0);
    let state = umbriel.change(Request::List(ListChange::Edit { entry: first, changes: vec![change] })).await;
    let first = json!({ "match": { "app_id": "game" }, "blur": false, "opacity": 0.75 });
    let last = json!({ "match": { "title": "last" }, "opacity": 0.5 });
    assert_eq!(umbriel.used("/window_rule").await, json!([first, last]));

    let state = umbriel.change(add("window_rule", first.clone(), Some(entry(&state, "window_rule", 0)))).await;
    assert_eq!(umbriel.used("/window_rule").await, json!([first, first, last]));

    let (from, beside) = (entry(&state, "window_rule", 0), entry(&state, "window_rule", 2));
    let state = umbriel.change(Request::List(ListChange::Move { entry: from, beside, below: true })).await;
    assert_eq!(umbriel.used("/window_rule").await, json!([first, last, first]));
    assert!(umbriel.read("config.toml").contains("# Games"));

    umbriel.change(Request::List(ListChange::Remove { entry: entry(&state, "window_rule", 0) })).await;
    assert_eq!(umbriel.used("/window_rule").await, json!([last, first]));

    for _ in 0..4 {
        assert!(saved(umbriel.session.undo().await.unwrap()).applied);
    }
    assert_eq!((umbriel.read("config.toml"), umbriel.read("general.toml")), (main.into(), rules.into()));
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn every_list_accepts_a_minimal_entry() {
    let umbriel = Umbriel::start(GENERAL).await;
    // The same fields as LIST_KINDS in src/lib/entries.ts.
    let entries = [
        ("window_rule", json!({})),
        ("layer_rule", json!({})),
        ("security_context_rule", json!({ "allow_globals": ["wl_shm"] })),
        ("scratchpad", json!({ "name": "notes" })),
        ("workspace", json!({ "name": "mail" })),
        ("workspace", json!({ "index": 3 })),
        ("input/device", json!({ "name": "mouse" })),
    ];
    for (list, value) in entries {
        umbriel.change(add(list, value, None)).await;
    }
    let shader = umbriel.path("a.glsl");
    // Without a screen, Umbriel only checks that it is there.
    fs::write(&shader, "void main() {}\n").unwrap();
    let preset = json!({ "kind": "window", "passes": [{ "shader": shader }] });
    let path = ["effects", "preset", "tint"].map(String::from).to_vec();
    umbriel.change(Request::Name(NameChange::Add { path, value: preset })).await;
    umbriel.change(add("effects/preset/tint/passes", json!({ "shader": shader }), None)).await;
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn broken_entries_are_refused() {
    let umbriel = Umbriel::start(&format!("{GENERAL}\n[[workspace]]\nname = \"mail\"\n")).await;
    let before = umbriel.read("general.toml");
    let broken = [
        ("scratchpad", json!({ "layout": { "gap": 1 } })),
        ("workspace", json!({ "name": "mail" })),
        ("window_rule", json!({ "match": { "app_id": "[" }, "blur": false })),
    ];
    for (list, value) in broken {
        assert_eq!(umbriel.refusal(add(list, value, None)).await, MessageCode::SaveRejected, "{list}");
    }
    assert_eq!((umbriel.read("config.toml"), umbriel.read("general.toml")), (MAIN.into(), before));
    assert!(!umbriel.path("umbriel-settings").exists());
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn keybind_changes_are_used_by_umbriel() {
    let umbriel = Umbriel::start(GENERAL).await;
    umbriel.change(add_bind("Mod+K", json!("window-close"))).await;
    assert_eq!(umbriel.used("/keybinds").await, json!({ "Mod+K": "window-close" }));
    umbriel.change(Request::Name(NameChange::Rename { path: bind("Mod+K"), to: "Mod+Shift+K".into() })).await;
    let table = json!({ "action": "window-close", "repeat": false });
    umbriel.change(set("keybinds/Mod+Shift+K", table.clone()).into()).await;
    assert_eq!(umbriel.used("/keybinds").await, json!({ "Mod+Shift+K": table }));
    umbriel.change(Request::Name(NameChange::Remove { path: bind("Mod+Shift+K") })).await;
    assert_eq!(umbriel.used("/keybinds/Mod+Shift+K").await, Value::Null);
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_noctalia_keybind_is_really_turned_off() {
    let main = "[include]\nfiles = [\"noctalia.toml\"]\n";
    let noctalia = "[keybinds]\n\"Mod+V\" = \"overview-toggle\"\n";
    let umbriel = Umbriel::start_with(&[("config.toml", main), ("noctalia.toml", noctalia)]).await;
    let remove = || Request::Name(NameChange::Remove { path: bind("Mod+V") });
    umbriel.change(remove()).await;
    assert_eq!(umbriel.used("/keybinds/Mod+V").await, "unbind");
    // Without that line it works again, and the keys can also get something else to do.
    umbriel.change(remove()).await;
    assert_eq!(umbriel.used("/keybinds/Mod+V").await, "overview-toggle");
    umbriel.change(remove()).await;
    umbriel.change(add_bind("Mod+V", json!("window-close"))).await;
    assert_eq!(umbriel.used("/keybinds/Mod+V").await, "window-close");
    assert_eq!(umbriel.read("noctalia.toml"), noctalia);
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn the_same_chord_twice_is_refused() {
    let umbriel = Umbriel::start(GENERAL).await;
    umbriel.change(add_bind("Ctrl+B", json!("window-close"))).await;
    let again = add_bind("Control+B", json!("overview-toggle"));
    assert_eq!(umbriel.refusal(again).await, MessageCode::SaveRejected);
}

/// The output of a command that only prints something.
fn printed(args: &[&str]) -> String {
    String::from_utf8(Command::new("umbriel").args(args).output().unwrap().stdout).unwrap()
}

fn names(actions: &[ActionInfo]) -> BTreeSet<&str> {
    actions.iter().map(|action| action.name.as_str()).collect()
}

#[test]
#[ignore = "needs Umbriel"]
fn help_and_completions_name_the_same_actions() {
    let help = parse_help(&printed(&["msg", "--help"]));
    let completions = parse_completions(&printed(&["complete", "--", "msg", ""]));
    assert!(help.len() > 100, "{}", help.len());
    assert_eq!(names(&help), names(&completions));
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn every_action_without_arguments_is_accepted() {
    let help = parse_help(&printed(&["msg", "--help"]));
    let is_plain = |action: &&ActionInfo| action.arguments.is_empty() || action.arguments.starts_with('[');
    let actions: Vec<_> = help.iter().filter(is_plain).collect();
    assert!(actions.len() > 80, "{}", actions.len());
    let lines =
        actions.iter().enumerate().map(|(index, action)| format!("\"submap[s{index}],A\" = \"{}\"\n", action.name));
    let umbriel = Umbriel::start(&format!("{GENERAL}\n[keybinds]\n{}", lines.collect::<String>())).await;
    let state = umbriel.session.load().await.unwrap();
    assert_eq!(state.diagnostics, []);
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_rule_with_a_warning_does_not_block_the_others() {
    let rules = "[[window_rule]]\nmatch.app_id = \"^a$\"\nopacity = 0.9\n\n\
                 [[window_rule]]\nmatch.app_id = \"^b$\"\nno_such_setting = 1\n";
    let umbriel = Umbriel::start(rules).await;
    let state = umbriel.session.load().await.unwrap();
    assert_eq!(state.diagnostics.len(), 1, "{:?}", state.diagnostics);
    let first = Request::List(ListChange::Remove { entry: entry(&state, "window_rule", 0) });
    let state = umbriel.session.save(first).await.unwrap().state.unwrap();
    assert!(state.diagnostics[0].message.contains("window_rule[0]"), "{:?}", state.diagnostics);
}

/// Opens an export or a backup, and applies it.
async fn take_over(umbriel: &Umbriel, source: Source, choice: ImportChoice) -> TrialStart {
    let session = &umbriel.session;
    let offer = session.open_source(source).await.unwrap();
    let preview = session.preview(offer.id, choice).await.unwrap();
    assert!(preview.errors.is_empty() && preview.warnings.is_empty(), "{:?} {:?}", preview.errors, preview.warnings);
    session.apply(preview.id).await.unwrap()
}

/// The same for something that is no risk for a display.
async fn take_over_now(umbriel: &Umbriel, source: Source, choice: ImportChoice) -> ConfigState {
    let TrialStart::Saved(result) = take_over(umbriel, source, choice).await else { panic!("a trial has started") };
    assert!(result.applied);
    let state = result.state.unwrap();
    assert_eq!(state.diagnostics, []);
    state
}

/// Exports the config of a new Umbriel that has these files.
async fn exported(files: &[(&str, &str)]) -> (Umbriel, Source) {
    let umbriel = Umbriel::start_with(files).await;
    umbriel.session.export_offer().await.unwrap();
    let target = umbriel.home.path().join("export.tar.gz");
    umbriel.session.export(ExportChoice::default(), target.clone()).await.unwrap();
    (umbriel, Source::File { path: target.display().to_string() })
}

const SHADER: &str = include_str!("fixtures/tint.frag");
const RICH: &str = r##"
[layout]
gap = 13

[keybinds]
"Mod+B" = "spawn foot"
"Mod+N" = "window-close"

[effects.preset.tint]
kind = "window"
shader = "shaders/tint.frag"

[[window_rule]]
match.app_id = "foot"
opacity = 0.5

[output."HEADLESS-1"]
transform = "90"
"##;

fn without_displays(mut values: Value) -> Value {
    for key in ["output", "drm"] {
        values.as_object_mut().unwrap().remove(key);
    }
    values
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn an_export_works_on_another_computer() {
    let files = [("config.toml", MAIN), ("general.toml", RICH), ("shaders/tint.frag", SHADER)];
    let ((one, source), other) = tokio::join!(exported(&files), Umbriel::start_with(&[]));
    assert!(!other.path("config.toml").exists());
    take_over_now(&other, source, ImportChoice::Replace { displays: false }).await;
    assert_eq!(other.read("shaders/tint.frag"), SHADER);
    let (one, other) = (one.cli.dump().await.unwrap().base, other.cli.dump().await.unwrap().base);
    assert_eq!(one["layout"]["gap"], 13);
    assert_eq!(without_displays(one), without_displays(other));
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn replace_and_undo_are_used_by_umbriel() {
    let files = [("config.toml", "[layout]\ngap = 13\n[keybinds]\n\"Mod+B\" = \"spawn foot\"\n")];
    let ((_one, source), other) = tokio::join!(exported(&files), Umbriel::start(GENERAL));
    let before = other.cli.dump().await.unwrap().base;
    take_over_now(&other, source, ImportChoice::Replace { displays: false }).await;
    assert_eq!(other.used("/layout/gap").await, 13);
    assert_eq!(other.used("/keybinds/Mod+B").await, "spawn foot");
    assert!(saved(other.session.undo().await.unwrap()).applied);
    assert_eq!(other.cli.dump().await.unwrap().base, before);
    assert_eq!((other.read("config.toml"), other.read("general.toml")), (MAIN.into(), GENERAL.into()));
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn added_settings_are_used_by_umbriel() {
    let files = [("config.toml", MAIN), ("general.toml", RICH), ("shaders/tint.frag", SHADER)];
    let mine = "[layout]\ngap = 7\n[keybinds]\n\"Super+B\" = \"window-close\"\n";
    let ((_one, source), other) = tokio::join!(exported(&files), Umbriel::start(mine));
    let sections = ["layout", "keybinds", "effects", "window_rule"].map(String::from).into();
    take_over_now(&other, source, ImportChoice::Add { sections }).await;
    assert_eq!(other.used("/layout/gap").await, 13);
    assert_eq!(other.used("/keybinds").await, json!({"Super+B": "spawn foot", "Mod+N": "window-close"}));
    assert_eq!(other.used("/window_rule/0/match/app_id").await, "foot");
    assert_eq!(other.used("/effects/preset/tint/kind").await, "window");
    assert_eq!(other.rotation().await, "normal");
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn an_import_that_rotates_the_display_goes_back() {
    let files = [("config.toml", "[output.\"HEADLESS-1\"]\ntransform = \"90\"\n")];
    let ((_one, source), other) = tokio::join!(exported(&files), Umbriel::start(GENERAL));
    let mut events = other.session.trial_events();
    let start = take_over(&other, source, ImportChoice::Replace { displays: true }).await;
    assert!(matches!(start, TrialStart::Trial(_)));
    assert_eq!(other.rotation().await, "90");
    assert!(matches!(events.recv().await.unwrap().end, TrialEnd::TimedOut));
    assert_eq!(other.rotation().await, "normal");
    assert_eq!((other.read("config.toml"), other.read("general.toml")), (MAIN.into(), GENERAL.into()));
    assert_eq!(other.cli.dump().await.unwrap().runtime_overrides, json!({}));
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_broken_config_can_be_restored() {
    let umbriel = Umbriel::start(GENERAL).await;
    umbriel.session.save(set("layout/gap", json!(21))).await.unwrap();
    fs::write(umbriel.path("config.toml"), "[broken").unwrap();
    assert!(!umbriel.session.load().await.unwrap().can_save);
    let id = umbriel.session.backups().await[0].id.clone();
    let state = take_over_now(&umbriel, Source::Backup { id }, ImportChoice::Replace { displays: true }).await;
    assert!(state.can_save);
    assert_eq!((umbriel.read("config.toml"), umbriel.read("general.toml")), (MAIN.into(), GENERAL.into()));
    assert_eq!(umbriel.used("/layout/gap").await, 7);
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn every_action_setting_runs_commands() {
    let schema = Umbriel::start(GENERAL).await.session.load().await.unwrap().schema;
    let actions = schema.options.iter().filter(|option| option.format.as_deref() == Some("action"));
    let paths: Vec<_> =
        (1..).zip(actions).map(|(at, option)| option.path.replace("<name>", &format!("Mod+F{at}"))).collect();
    assert!(paths.len() > 10);
    let line = |path: &str, action: &str| {
        let keys: Vec<_> = path.split('.').map(|key| format!("\"{key}\"")).collect();
        format!("{} = \"{action}\"\n", keys.join("."))
    };
    let mut config: String = paths.iter().map(|path| line(path, "spawn true")).collect();
    // These need something to do when the keys are pressed, too.
    for keybind in paths.iter().filter_map(|path| path.strip_suffix(".release")) {
        config += &line(&format!("{keybind}.action"), "window-close");
    }
    let umbriel = Umbriel::start_with(&[("config.toml", &config)]).await;
    assert_eq!(umbriel.session.load().await.unwrap().diagnostics, []);
    let mentions = umbriel.session.export_offer().await.unwrap().mentions;
    let found: BTreeSet<_> = mentions.iter().map(|mention| mention.path.join(".")).collect();
    for path in paths {
        let shown = match path.strip_prefix("keybinds.") {
            Some(rest) => format!("keybinds.{}", rest.split('.').next().unwrap()),
            None => path,
        };
        assert!(found.contains(&shown), "{shown} is not in {found:?}");
    }
}

/// Previews it, applies it and checks that Umbriel has no complaints.
async fn change_includes(umbriel: &Umbriel, change: IncludeChange) -> ConfigState {
    let preview = umbriel.session.preview_includes(change).await.unwrap();
    assert!(preview.errors.is_empty() && preview.warnings.is_empty(), "{:?} {:?}", preview.errors, preview.warnings);
    let result = saved(umbriel.session.apply(preview.id).await.unwrap());
    assert!(result.applied);
    let state = result.state.unwrap();
    assert_eq!(state.diagnostics, []);
    state
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn included_files_are_used_by_umbriel() {
    let umbriel = Umbriel::start(GENERAL).await;
    fs::write(umbriel.path("wide.toml"), "[layout]\ngap = 30\n").unwrap();
    let from = umbriel.path("config.toml").display().to_string();
    let effect = "/usr/share/umbriel/effects/window/scanlines/effect.toml";
    for path in [umbriel.path("wide.toml").display().to_string(), effect.into()] {
        change_includes(&umbriel, IncludeChange::Add { path }).await;
    }
    assert_eq!(umbriel.used("/layout/gap").await, 30);
    assert_eq!(umbriel.used("/effects/preset/scanlines/kind").await, "window");
    let (raw, before) = ("wide.toml".into(), Some("general.toml".into()));
    change_includes(&umbriel, IncludeChange::Move { from: from.clone(), raw, before }).await;
    assert_eq!(umbriel.used("/layout/gap").await, 7);
    change_includes(&umbriel, IncludeChange::Remove { from, raw: effect.into() }).await;
    assert_eq!(umbriel.used("/effects/preset/scanlines").await, Value::Null);
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_drawn_curve_is_used_by_umbriel() {
    let umbriel = Umbriel::start(GENERAL).await;
    let curve = json!([0.2, -1.0, 0.0, 2.0]);
    let path = ["animation", "beziers", "drawn"].map(String::from).into();
    umbriel.change(Request::Name(NameChange::Add { path, value: curve.clone() })).await;
    umbriel.change(set("animation/curve", json!("drawn")).into()).await;
    assert_eq!(umbriel.used("/animation/beziers/drawn").await, curve);
    assert_eq!(umbriel.used("/animation/curve").await, "drawn");
}

const SIDE_BY_SIDE: &str = "[output.\"HEADLESS-1\"]\nmode = \"1280x720\"\nposition = [0, 0]\n\n[output.\"TEST-2\"]\nposition = [1280, 0]\n";

fn swapped() -> Vec<Change> {
    vec![
        change("output/HEADLESS-1/position", Action::Set(json!([800, 0]))),
        change("output/TEST-2/position", Action::Set(json!([0, 0]))),
    ]
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn two_displays_swap_places() {
    let mut umbriel = Umbriel::start(SIDE_BY_SIDE).await;
    umbriel.add_display("TEST-2", "800x600");
    assert_eq!(umbriel.places().await, [[0, 0], [1280, 0]]);
    let id = umbriel.try_displays(swapped()).await;
    assert_eq!(umbriel.places().await, [[800, 0], [0, 0]]);
    assert!(umbriel.session.keep_trial(id).await.unwrap().applied);
    umbriel.restart().await;
    umbriel.add_display("TEST-2", "800x600");
    assert_eq!(umbriel.places().await, [[800, 0], [0, 0]]);
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_restart_during_the_countdown() {
    let mut umbriel = Umbriel::start(SIDE_BY_SIDE).await;
    umbriel.add_display("TEST-2", "800x600");
    umbriel.displays().await;
    umbriel.try_displays(swapped()).await;
    assert_eq!(umbriel.places().await, [[800, 0], [0, 0]]);
    umbriel.restart().await;
    umbriel.add_display("TEST-2", "800x600");
    assert_eq!(umbriel.places().await, [[0, 0], [1280, 0]]);
    assert_eq!(umbriel.read("general.toml"), SIDE_BY_SIDE);
}

/// The page works out the same, and its tests read the same file.
fn layout() -> Value {
    serde_json::from_str(include_str!("fixtures/display-layout.json")).unwrap()
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn automatic_places_match() {
    for case in layout()["automatic"].as_array().unwrap() {
        let names = ["HEADLESS-1", "TEST-2", "TEST-3"];
        let sections = names.iter().zip(case["placed"].as_array().unwrap()).map(|(name, place)| {
            let position = if place.is_null() { String::new() } else { format!("position = {place}\n") };
            let mode = if *name == "HEADLESS-1" { "mode = \"1280x720\"\n" } else { "" };
            format!("[output.\"{name}\"]\n{mode}{position}\n")
        });
        let umbriel = Umbriel::start(&sections.collect::<String>()).await;
        umbriel.add_display("TEST-2", "800x600");
        umbriel.add_display("TEST-3", "640x480");
        assert_eq!(json!(umbriel.places().await), case["result"], "{case}");
    }
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn sizes_match() {
    let umbriel = Umbriel::start(GENERAL).await;
    umbriel.add_display("TEST-2", "640x480");
    for case in layout()["sizes"].as_array().unwrap() {
        let value = format!(
            "{{ mode = {}, scale = {}, transform = {}, position = [0, 0] }}",
            case["mode"], case["scale"], case["transform"]
        );
        umbriel.cli.set_override(&["output".into(), "HEADLESS-1".into()], &value).await.unwrap();
        // An automatic neighbor starts where this display ends.
        let places = umbriel.places().await;
        assert_eq!(json!(places[1]), json!([case["width"], 0]), "{case}");
    }
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn rotation_goes_back() {
    let umbriel = Umbriel::start(GENERAL).await;
    let mut events = umbriel.session.trial_events();
    umbriel.try_displays(set("output/HEADLESS-1/transform", json!("90"))).await;
    assert_eq!(umbriel.rotation().await, "90");
    assert!(matches!(events.recv().await.unwrap().end, TrialEnd::TimedOut));
    assert_eq!(umbriel.rotation().await, "normal");
    assert_eq!(umbriel.read("general.toml"), GENERAL);
}

#[tokio::test]
#[ignore = "needs Umbriel"]
async fn a_layout_stays_the_same_when_it_is_kept() {
    let placed = "[output.\"HEADLESS-1\"]\nmode = \"1280x720\"\n\n[output.\"TEST-2\"]\nposition = [0, 0]\n";
    let umbriel = Umbriel::start(placed).await;
    umbriel.add_display("TEST-2", "800x600");
    assert_eq!(umbriel.places().await, [[800, 0], [0, 0]]);
    let places = vec![("HEADLESS-1".into(), [0, 0]), ("TEST-2".into(), [1280, 0])];
    let changes = vec![change("output/TEST-2/position", Action::Reset)];
    let TrialStart::Trial(trial) = umbriel.session.try_displays(DisplayTrial { changes, places }).await.unwrap() else {
        panic!("saved without a trial");
    };
    assert_eq!(umbriel.places().await, [[0, 0], [1280, 0]]);
    umbriel.session.keep_trial(trial.id).await.unwrap();
    assert_eq!(umbriel.places().await, [[0, 0], [1280, 0]]);
    assert_eq!(umbriel.cli.dump().await.unwrap().runtime_overrides, json!({}));
}
