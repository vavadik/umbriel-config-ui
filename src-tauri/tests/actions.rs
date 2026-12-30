mod common;

use std::collections::BTreeSet;

use common::FakeUmbriel;
use umbriel_settings_lib::actions::{ActionInfo, parse_completions, parse_help};

const HELP: &str = include_str!("fixtures/msg-help.txt");

fn named<'a>(actions: &'a [ActionInfo], name: &str) -> &'a ActionInfo {
    actions.iter().find(|action| action.name == name).unwrap_or_else(|| panic!("no {name}"))
}

#[test]
fn the_help_text_gives_every_action() {
    let actions = parse_help(HELP);
    assert_eq!(actions.len(), 212);
    let groups: BTreeSet<_> = actions.iter().map(|action| action.group.as_deref().unwrap()).collect();
    assert_eq!(groups.len(), 10);
    assert_eq!(actions[0].group.as_deref(), Some("Apps"));
    assert_eq!(actions.last().unwrap().group.as_deref(), Some("System"));
    assert_eq!(named(&actions, "spawn").description, "Run a command with a launch activation token");
    assert!(actions.iter().all(|action| !action.description.is_empty()));
}

#[test]
fn arguments_are_separate_from_the_name() {
    let actions = parse_help(HELP);
    let arguments = |name: &str| named(&actions, name).arguments.clone();
    assert_eq!(arguments("spawn"), "<cmd...>");
    assert_eq!(arguments("window-close"), "[<window-id>]");
    assert_eq!(arguments("overview-close"), "");
}

#[test]
fn option_lines_are_not_actions() {
    let is_name =
        |text: &str| text.starts_with(|c: char| c.is_ascii_lowercase()) && !text.contains(char::is_whitespace);
    assert!(parse_help(HELP).iter().all(|action| is_name(&action.name)));
}

#[tokio::test]
async fn unreadable_help_falls_back_to_completions() {
    assert!(parse_help("Something else entirely.\nIn two lines.\n").is_empty());
    let actions = parse_completions("window-close\tClose it\nnew-one\n");
    assert_eq!((actions[0].name.as_str(), actions[0].description.as_str()), ("window-close", "Close it"));
    assert_eq!((actions[1].name.as_str(), &actions[1].group), ("new-one", &None));

    let fake = FakeUmbriel::new().reply("msg --help", "?", "", 0).reply("complete -- msg ", "a\tB\n", "", 0);
    let actions = fake.cli().actions().await.unwrap();
    assert_eq!(actions.len(), 1);
}

#[tokio::test]
async fn suggestions_are_passed_as_words() {
    let fake = FakeUmbriel::new().reply("complete -- msg scratchpad-toggle ", "notes\tscratchpad\nmusic\n", "", 0);
    let words = ["scratchpad-toggle".to_string(), String::new()];
    assert_eq!(fake.cli().suggest_arguments(&words).await.unwrap(), ["notes", "music"]);
}
