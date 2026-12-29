//! Compares shortcuts. `src/lib/chord.ts` does the same, and both are tested with the same pairs.

/// Whether both mean the same keys. `mod_key` is what `Mod` stands for.
pub fn same_chord(a: &str, b: &str, mod_key: &str) -> bool {
    a == b || plain(a, mod_key).is_some_and(|a| Some(a) == plain(b, mod_key))
}

/// The submap, the modifiers and the key. None for something Umbriel wouldn't accept.
fn plain(text: &str, mod_key: &str) -> Option<(String, Vec<String>, String)> {
    let (submap, keys) = match text.strip_prefix("submap[") {
        Some(rest) => {
            let (submap, keys) = rest.split_once(']')?;
            (submap, keys.strip_prefix(',').unwrap_or(keys))
        }
        None => ("", text),
    };
    let mut names: Vec<&str> = keys.split('+').collect();
    if names.iter().any(|name| name.is_empty() || name.contains([' ', ','])) {
        return None;
    }
    let last = names.pop()?;
    let real = |name: &str| modifier(name).map(|name| if name == "Mod" { mod_key } else { name }.to_string());
    if let Some(alone) = real(last) {
        return names.is_empty().then(|| (submap.into(), Vec::new(), alone.to_lowercase()));
    }
    let mut modifiers = names.into_iter().map(real).collect::<Option<Vec<_>>>()?;
    modifiers.sort();
    modifiers.dedup();
    Some((submap.into(), modifiers, last.to_lowercase()))
}

fn modifier(name: &str) -> Option<&'static str> {
    Some(match name.to_lowercase().as_str() {
        "mod" => "Mod",
        "ctrl" | "control" => "Ctrl",
        "alt" => "Alt",
        "shift" => "Shift",
        "super" | "logo" | "win" => "Super",
        _ => return None,
    })
}
