//! What a keybind or hot corner can do. Umbriel has no JSON for this, so it comes from its help text.

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ActionInfo {
    pub name: String,
    pub group: Option<String>,
    /// Their form, such as `<name> [--create]`. Empty when the action takes none.
    pub arguments: String,
    pub description: String,
}

/// Reads `umbriel msg --help`. Empty when it looks different than expected.
pub fn parse_help(text: &str) -> Vec<ActionInfo> {
    let mut group = None;
    let mut actions = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        if !line.starts_with(' ') {
            // Sentences aren't headings.
            group = Some(line.trim()).filter(|line| !line.ends_with([':', '.', ']'])).map(str::to_string);
            continue;
        }
        let Some(line) = line.strip_prefix("  ").filter(|line| line.starts_with(|c: char| c.is_ascii_lowercase()))
        else {
            continue;
        };
        let Some((usage, description)) = line.split_once("  ") else { continue };
        let (name, arguments) = usage.split_once(' ').unwrap_or((usage, ""));
        actions.push(ActionInfo {
            name: name.to_string(),
            group: group.clone(),
            arguments: arguments.trim().to_string(),
            description: description.trim().to_string(),
        });
    }
    actions
}

/// Reads `name<TAB>description` lines, which `umbriel complete` prints.
pub fn parse_completions(text: &str) -> Vec<ActionInfo> {
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    lines
        .map(|line| {
            let (name, description) = line.split_once('\t').unwrap_or((line, ""));
            ActionInfo {
                name: name.to_string(),
                group: None,
                arguments: String::new(),
                description: description.to_string(),
            }
        })
        .collect()
}
