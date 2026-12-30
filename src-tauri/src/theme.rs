use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::subscribe::subscribe;

/// The part of Umbriel's theme that the app uses. Colours are `#RRGGBBAA`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Theme {
    pub background: String,
    pub text_primary: String,
    pub text_muted: String,
    pub accent_primary: String,
    pub accent_secondary: String,
    pub warning: String,
    pub error: String,
    pub corner_radius: u32,
}

pub fn parse_theme_event(line: &str) -> Option<Theme> {
    #[derive(Deserialize)]
    struct Event {
        event: String,
        data: Theme,
    }
    let event: Event = serde_json::from_str(line).ok()?;
    (event.event == "theme").then_some(event.data)
}

/// Follows Umbriel's colours for as long as the app runs. Umbriel sends the current ones first.
pub async fn watch_theme(program: PathBuf, first_retry: Duration, on_theme: impl Fn(Theme) + Send + 'static) {
    let on_line = move |line: &str| parse_theme_event(line).map(&on_theme).is_some();
    subscribe(program, "theme", first_retry, on_line).await;
}
