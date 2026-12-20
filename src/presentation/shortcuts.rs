//! The keyboard shortcuts, in one place (FR-58): they feed `--help`, the
//! page's tooltips and its key handling, and the help panel.

/// One action and the keys that trigger it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    /// The action's name. Its text is the translation key `action.<id>`.
    pub id: &'static str,
    /// The key combinations, any of which triggers the action. Modifiers
    /// come first, joined with `+`.
    pub keys: &'static [&'static str],
}

const fn shortcut(id: &'static str, keys: &'static [&'static str]) -> Shortcut {
    Shortcut { id, keys }
}

/// Every shortcut, in the order the help lists them (REQUIREMENTS.md,
/// section 12).
pub const SHORTCUTS: &[Shortcut] = &[
    shortcut("move", &["↑ ↓ ← →"]),
    shortcut("jump", &["Ctrl+↑ ↓ ← →"]),
    shortcut("extend", &["Shift+↑ ↓ ← →"]),
    shortcut("page", &["PgUp", "PgDn"]),
    shortcut("first_last", &["Ctrl+Home", "Ctrl+End"]),
    shortcut("right_left", &["Tab", "Shift+Tab"]),
    shortcut("edit", &["Enter", "F2"]),
    shortcut("cancel", &["Esc"]),
    shortcut("clear", &["Delete"]),
    shortcut("copy", &["Ctrl+C"]),
    shortcut("cut", &["Ctrl+X"]),
    shortcut("paste", &["Ctrl+V"]),
    shortcut("undo", &["Ctrl+Z"]),
    shortcut("redo", &["Ctrl+Shift+Z", "Ctrl+Y"]),
    shortcut("select_row", &["Shift+Space"]),
    shortcut("select_column", &["Ctrl+Space"]),
    shortcut("select_all", &["Ctrl+A"]),
    shortcut("insert", &["Ctrl+Alt+="]),
    shortcut("delete", &["Ctrl+Alt+-"]),
    shortcut("column_menu", &["Alt+↓"]),
    shortcut("find", &["Ctrl+F"]),
    shortcut("goto", &["Ctrl+G"]),
    shortcut("save", &["Ctrl+S"]),
    shortcut("save_as", &["Ctrl+Shift+S"]),
    shortcut("open", &["Ctrl+O"]),
    shortcut("reload", &["Ctrl+R"]),
    shortcut("new_tab", &["Ctrl+T"]),
    shortcut("close_tab", &["Ctrl+W"]),
    shortcut("next_tab", &["Ctrl+Tab"]),
    shortcut("previous_tab", &["Ctrl+Shift+Tab"]),
    shortcut("zoom_in", &["Ctrl++"]),
    shortcut("zoom_out", &["Ctrl+-"]),
    shortcut("zoom_reset", &["Ctrl+0"]),
    shortcut("settings", &["Ctrl+,"]),
    shortcut("help", &["F1"]),
];

/// The table as the page reads it: a JSON object of action to keys.
#[must_use]
pub fn json() -> String {
    let table: serde_json::Map<String, serde_json::Value> = SHORTCUTS
        .iter()
        .map(|shortcut| (shortcut.id.to_owned(), shortcut.keys.into()))
        .collect();
    serde_json::Value::Object(table).to_string()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn ids_are_unique_and_every_action_has_keys() {
        let ids: HashSet<_> = SHORTCUTS.iter().map(|shortcut| shortcut.id).collect();
        assert_eq!(ids.len(), SHORTCUTS.len());
        assert!(SHORTCUTS.iter().all(|shortcut| !shortcut.keys.is_empty()));
    }

    #[test]
    fn keys_are_unique_across_actions() {
        let mut seen = HashSet::new();
        for keys in SHORTCUTS.iter().flat_map(|shortcut| shortcut.keys) {
            assert!(seen.insert(keys), "{keys} is bound twice");
        }
    }

    #[test]
    fn the_page_gets_every_action() {
        let table: serde_json::Value = serde_json::from_str(&json()).unwrap();
        assert_eq!(table["open"], serde_json::json!(["Ctrl+O"]));
        assert_eq!(table["redo"], serde_json::json!(["Ctrl+Shift+Z", "Ctrl+Y"]));
        assert_eq!(
            table.as_object().map(serde_json::Map::len),
            Some(SHORTCUTS.len())
        );
    }
}
