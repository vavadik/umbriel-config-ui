mod common;

use std::fs;

use common::SCHEMA;
use common::setup::{MAIN, Setup};
use serde_json::{Value, json};
use umbriel_settings_lib::message::MessageCode;
use umbriel_settings_lib::request::{EntryRef, ListChange, Request};
use umbriel_settings_lib::save::{Action, Change};
use umbriel_settings_lib::session::{SaveResult, UndoLabel};

const RULES: &str = "# First\n[[window_rule]]\nmatch.title = \"a\"\nopacity = 0.5\n\n\
                     [[window_rule]]\nmatch.title = \"b\"\n\n# Last\n[[window_rule]]\nmatch.title = \"c\"\n";
const MORE: &str = "[[window_rule]]\nmatch.title = \"d\"\n";
const NOCTALIA: &str = "[[window_rule]]\nmatch.title = \"n\"\n";

/// Rules in an included file, in Noctalia's file and in the main file. The stand-in Umbriel
/// reads them back.
struct Lists(Setup);

impl Lists {
    fn new() -> Self {
        Self::with_rules(RULES)
    }

    fn with_rules(rules: &str) -> Self {
        let setup = Setup::new();
        fs::write(setup.path("general.toml"), rules).unwrap();
        fs::write(setup.path("noctalia.toml"), NOCTALIA).unwrap();
        fs::write(setup.path("config.toml"), format!("{MAIN}\n{MORE}")).unwrap();
        let lists = Self(setup);
        lists.follow_files();
        lists
    }

    /// Answers `config dump` with the titles found in the files, in merge order.
    fn follow_files(&self) {
        self.0.fake.script(
            "config dump",
            &format!(
                "cd '{}'\nprintf '{{\"base\":{{\"window_rule\":['\n\
                 python3 - <<'END'\n\
                 import glob, json, tomllib\n\
                 files = ['general.toml'] + (glob.glob('umbriel-settings/window_rule.toml') if 'umbriel-settings' in open('config.toml').read() else []) + ['noctalia.toml', 'config.toml']\n\
                 rules = [rule for file in files for rule in tomllib.load(open(file, 'rb')).get('window_rule', [])]\n\
                 print(','.join(map(json.dumps, rules)))\n\
                 END\n\
                 printf ']}},\"effective\":{{}}}}'\n",
                self.0.path("").display()
            ),
        );
    }

    async fn entry(&self, title: &str) -> EntryRef {
        let state = self.0.session.load().await.unwrap();
        let entries = state.tree.unwrap().entries;
        let entry = entries.into_iter().find(|entry| entry.value["match"]["title"] == title).unwrap();
        EntryRef { file: entry.file, list: entry.list, index: entry.index, was: entry.value }
    }

    async fn save(&self, change: ListChange) -> Result<SaveResult, MessageCode> {
        self.0.session.save(Request::List(change)).await.map_err(|error| error.code)
    }

    async fn edit(&self, title: &str, field: &str, action: Action) -> Result<SaveResult, MessageCode> {
        let changes = vec![Change { path: field.split('.').map(String::from).collect(), action }];
        self.save(ListChange::Edit { entry: self.entry(title).await, changes }).await
    }

    async fn move_beside(&self, title: &str, beside: &str, below: bool) -> Result<SaveResult, MessageCode> {
        let change = ListChange::Move { entry: self.entry(title).await, beside: self.entry(beside).await, below };
        self.save(change).await
    }

    fn assert_untouched(&self) {
        assert_eq!(self.0.read("general.toml"), RULES);
        assert_eq!(self.0.read("noctalia.toml"), NOCTALIA);
        assert_eq!(self.0.read("config.toml"), format!("{MAIN}\n{MORE}"));
        assert!(!self.0.path("umbriel-settings").exists());
    }
}

fn add(value: Value, after: Option<EntryRef>) -> ListChange {
    ListChange::Add { list: vec!["window_rule".into()], value, after }
}

#[tokio::test]
async fn editing_an_entry_changes_only_its_file() {
    let lists = Lists::new();
    let result = lists.edit("a", "opacity", Action::Set(json!(1))).await.unwrap();
    assert!(result.applied);
    assert_eq!(lists.0.read("general.toml"), RULES.replace("0.5", "1.0"));
    assert_eq!(result.state.unwrap().undo, Some(UndoLabel::Settings(vec![vec!["window_rule".into()]])));
    lists.edit("a", "opacity", Action::Reset).await.unwrap();
    assert_eq!(lists.0.read("general.toml"), RULES.replace("opacity = 0.5\n", ""));
}

#[tokio::test]
async fn several_fields_are_one_change() {
    let lists = Lists::new();
    fs::write(lists.0.path("general.toml"), "[[workspace]]\nname = \"web\"\n").unwrap();
    let state = lists.0.session.load().await.unwrap();
    let entry = state.tree.unwrap().entries.into_iter().find(|entry| entry.list == ["workspace"]).unwrap();
    let entry = EntryRef { file: entry.file, list: entry.list, index: 0, was: entry.value };
    // The stand-in dump knows no workspaces, so the list would count as different.
    lists.0.fake.set_reply("config dump", "", "", 0);
    lists.0.fake.script("config dump", "printf '{\"base\":{\"workspace\":[{\"name\":\"web\"}]},\"effective\":{}}'");
    lists.0.session.load().await.unwrap();
    let change = |key: &str, action| Change { path: vec![key.into()], action };
    let changes = vec![change("name", Action::Reset), change("index", Action::Set(json!(2)))];
    lists.save(ListChange::Edit { entry, changes }).await.unwrap();
    assert_eq!(lists.0.read("general.toml"), "[[workspace]]\nindex = 2\n");
}

#[tokio::test]
async fn an_entry_that_changed_meanwhile_is_not_touched() {
    let lists = Lists::new();
    let mut entry = lists.entry("b").await;
    entry.index = 0;
    assert_eq!(lists.save(ListChange::Remove { entry }).await.err(), Some(MessageCode::ListChanged));
    let mut entry = lists.entry("c").await;
    entry.index = 3;
    assert_eq!(lists.save(ListChange::Remove { entry }).await.err(), Some(MessageCode::ListChanged));
    lists.assert_untouched();
}

#[tokio::test]
async fn two_equal_entries_are_told_apart_by_position() {
    let same = "# one\n[[window_rule]]\nmatch.title = \"a\"\n\n# two\n[[window_rule]]\nmatch.title = \"a\"\n";
    let lists = Lists::with_rules(same);
    let mut entry = lists.entry("a").await;
    entry.index = 1;
    assert!(lists.save(ListChange::Remove { entry }).await.unwrap().applied);
    assert_eq!(lists.0.read("general.toml"), "# one\n[[window_rule]]\nmatch.title = \"a\"\n");
}

#[tokio::test]
async fn new_entries_go_into_the_apps_folder() {
    let lists = Lists::new();
    let value = json!({ "blur": true, "match": { "title": "x" }, "opacity": 1 });
    assert!(lists.save(add(value, None)).await.unwrap().applied);
    let expected = "[[window_rule]]\nmatch.title = \"x\"\nblur = true\nopacity = 1.0\n";
    assert_eq!(lists.0.read("umbriel-settings/window_rule.toml"), expected);
    assert!(lists.0.read("umbriel-settings/index.toml").contains("window_rule.toml"));
    assert!(lists.0.read("config.toml").contains("umbriel-settings/index.toml"));
    assert!(lists.save(add(json!({ "match": { "title": "y" } }), None)).await.unwrap().applied);
    let expected = format!("{expected}\n[[window_rule]]\nmatch.title = \"y\"\n");
    assert_eq!(lists.0.read("umbriel-settings/window_rule.toml"), expected);
}

#[tokio::test]
async fn an_old_file_of_the_app_is_not_brought_back() {
    let lists = Lists::new();
    fs::create_dir(lists.0.path("umbriel-settings")).unwrap();
    fs::write(lists.0.path("umbriel-settings/window_rule.toml"), MORE).unwrap();
    let result = lists.save(add(json!({ "blur": true }), None)).await;
    assert_eq!(result.err(), Some(MessageCode::SaveOldSettings));
}

#[tokio::test]
async fn a_copy_goes_right_below_the_original() {
    let lists = Lists::new();
    let entry = lists.entry("a").await;
    assert!(lists.save(add(json!({ "match": { "title": "a2" } }), Some(entry))).await.unwrap().applied);
    let expected = RULES.replacen("0.5\n\n", "0.5\n\n[[window_rule]]\nmatch.title = \"a2\"\n\n", 1);
    assert_eq!(lists.0.read("general.toml"), expected);
}

#[tokio::test]
async fn a_copy_of_a_read_only_entry_goes_into_the_apps_folder() {
    let lists = Lists::new();
    let entry = lists.entry("n").await;
    assert!(lists.save(add(json!({ "match": { "title": "n2" } }), Some(entry))).await.unwrap().applied);
    assert_eq!(lists.0.read("noctalia.toml"), NOCTALIA);
    assert!(lists.0.read("umbriel-settings/window_rule.toml").contains("n2"));
}

#[tokio::test]
async fn moving_within_a_file_changes_one_file() {
    let lists = Lists::new();
    assert!(lists.move_beside("a", "b", true).await.unwrap().applied);
    let titles = |text: String| {
        text.lines().filter_map(|line| line.strip_prefix("match.title = ")).map(String::from).collect::<Vec<_>>()
    };
    assert_eq!(titles(lists.0.read("general.toml")), ["\"b\"", "\"a\"", "\"c\""]);
    lists.move_beside("c", "b", false).await.unwrap();
    assert_eq!(titles(lists.0.read("general.toml")), ["\"c\"", "\"b\"", "\"a\""]);
    assert_eq!(lists.0.read("config.toml"), format!("{MAIN}\n{MORE}"));
}

#[tokio::test]
async fn moving_beside_an_entry_of_another_file_moves_it_there() {
    let lists = Lists::new();
    assert!(lists.move_beside("c", "d", false).await.unwrap().applied);
    assert!(!lists.0.read("general.toml").contains("# Last"));
    let expected = format!("{MAIN}\n# Last\n[[window_rule]]\nmatch.title = \"c\"\n\n{MORE}");
    assert_eq!(lists.0.read("config.toml"), expected);
}

#[tokio::test]
async fn nothing_is_written_to_noctalia() {
    let lists = Lists::new();
    let refused = Some(MessageCode::ListReadOnly);
    assert_eq!(lists.edit("n", "blur", Action::Set(json!(true))).await.err(), refused);
    let entry = lists.entry("n").await;
    assert_eq!(lists.save(ListChange::Remove { entry }).await.err(), refused);
    assert_eq!(lists.move_beside("n", "a", false).await.err(), refused);
    assert_eq!(lists.move_beside("a", "n", false).await.err(), refused);
    lists.assert_untouched();
}

#[tokio::test]
async fn a_list_that_umbriel_sees_differently_is_read_only() {
    let lists = Lists::new();
    lists.0.fake.script("config dump", "printf '{\"base\":{\"window_rule\":[]},\"effective\":{}}'");
    let result = lists.edit("a", "blur", Action::Set(json!(true))).await;
    assert_eq!(result.err(), Some(MessageCode::ListReadOnly));
    lists.assert_untouched();
}

#[tokio::test]
async fn lists_the_editor_cannot_change_say_so() {
    let lists = Lists::with_rules("window_rule = [{ match = { title = \"a\" } }]\n");
    let result = lists.edit("a", "blur", Action::Set(json!(true))).await;
    assert_eq!(result.err(), Some(MessageCode::SaveListInline));
    let split = "[[window_rule]]\nblur = true\n\n[appearance]\n\n[window_rule.match]\ntitle = \"a\"\n";
    let lists = Lists::with_rules(split);
    let result = lists.edit("a", "blur", Action::Set(json!(false))).await;
    assert_eq!(result.err(), Some(MessageCode::SaveEntrySplit));
}

#[tokio::test]
async fn unknown_fields_are_refused() {
    let lists = Lists::new();
    let unknown = Some(MessageCode::RuleFieldUnknown);
    assert_eq!(lists.edit("a", "nope", Action::Set(json!(1))).await.err(), unknown);
    assert_eq!(lists.edit("a", "match", Action::Set(json!({}))).await.err(), unknown);
    assert_eq!(lists.save(add(json!({ "match": { "nope": 1 } }), None)).await.err(), unknown);
    let bad = lists.save(add(json!({ "opacity": "x" }), None)).await;
    assert_eq!(bad.err(), Some(MessageCode::SaveBadValue));
    let change = ListChange::Add { list: vec!["layout".into()], value: json!({}), after: None };
    assert_eq!(lists.save(change).await.err(), unknown);
    lists.assert_untouched();
}

#[tokio::test]
async fn a_refused_entry_changes_nothing() {
    let lists = Lists::new();
    lists
        .0
        .fake
        .set_validate_any(json!([{ "severity": "error", "message": "m", "file": null, "line": 1, "column": 1 }]));
    let result = lists.save(add(json!({ "blur": true }), None)).await;
    assert_eq!(result.err(), Some(MessageCode::SaveRejected));
    lists.assert_untouched();
}

#[tokio::test]
async fn undo_puts_a_deleted_entry_back() {
    let lists = Lists::new();
    let entry = lists.entry("a").await;
    assert!(lists.save(ListChange::Remove { entry }).await.unwrap().applied);
    assert!(!lists.0.read("general.toml").contains("# First"));
    assert!(common::saved(lists.0.session.undo().await.unwrap()).applied);
    lists.assert_untouched();
}

#[tokio::test]
async fn the_result_is_confirmed_by_the_list() {
    let lists = Lists::new();
    let entry = lists.entry("b").await;
    // From now on Umbriel keeps using what it has.
    let rules = json!([{ "match": { "title": "a" }, "opacity": 0.5 }, { "match": { "title": "b" } },
        { "match": { "title": "c" } }, { "match": { "title": "n" } }, { "match": { "title": "d" } }]);
    let dump = json!({ "base": { "window_rule": rules }, "effective": {} });
    lists.0.fake.script("config dump", &format!("cat <<'END'\n{dump}\nEND\n"));
    assert!(!lists.save(ListChange::Remove { entry }).await.unwrap().applied);
}

#[test]
fn the_schema_knows_the_fields_of_lists() {
    let schema: umbriel_settings_lib::schema::Schema = serde_json::from_str(SCHEMA).unwrap();
    let path = |keys: &[&str]| keys.iter().map(|key| key.to_string()).collect::<Vec<_>>();
    let found = |list: &[&str], field: &[&str]| {
        schema.find_in_list(&path(list), &path(field)).map(|option| option.path.clone())
    };
    assert_eq!(found(&["window_rule"], &["match", "app_id"]).as_deref(), Some("window_rule[].match.app_id"));
    assert_eq!(found(&["input", "device"], &["name"]).as_deref(), Some("input.device[].name"));
    let pass = found(&["effects", "preset", "a.b", "passes"], &["shader"]);
    assert_eq!(pass.as_deref(), Some("effects.preset.<name>.passes[].shader"));
    assert_eq!(found(&["layout"], &["gap"]), None);
    assert_eq!(found(&["window_rule"], &["nope"]), None);
}

#[tokio::test]
async fn a_copy_is_added_even_when_the_original_is_gone() {
    let lists = Lists::new();
    let original = lists.entry("b").await;
    lists.save(ListChange::Remove { entry: original.clone() }).await.unwrap();
    lists.save(add(json!({ "match": { "title": "new" } }), Some(original))).await.unwrap();
    assert!(lists.0.read("umbriel-settings/window_rule.toml").contains("\"new\""));
}

#[tokio::test]
async fn a_warning_about_a_rule_that_moves_is_not_a_new_one() {
    let lists = Lists::new();
    let warning = |indexes: &[u32]| -> Value {
        let about = |index: &u32| json!({ "severity": "warning", "message": format!("invalid regex in window_rule[{index}].match.title"), "file": null, "line": 1, "column": 1 });
        indexes.iter().map(about).collect()
    };
    lists.0.diagnostics(warning(&[1]));
    let entry = lists.entry("a").await;
    lists.0.fake.set_validate_any(warning(&[0, 2]));
    assert_eq!(lists.save(ListChange::Remove { entry: entry.clone() }).await.err(), Some(MessageCode::SaveRejected));
    lists.0.fake.set_validate_any(warning(&[0]));
    assert!(lists.save(ListChange::Remove { entry }).await.unwrap().applied);
}
