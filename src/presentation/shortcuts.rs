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

/// Every shortcut that works so far, in the order the help lists them
/// (REQUIREMENTS.md, section 12). A shortcut joins the table in the change
/// that makes it work, so that neither the help nor `--help` promises one
/// that does nothing yet.
pub const SHORTCUTS: &[Shortcut] = &[
    shortcut("move", &["↑ ↓ ← →"]),
    shortcut("jump", &["Ctrl+↑ ↓ ← →"]),
    shortcut("page", &["PgUp", "PgDn"]),
    shortcut("first_last", &["Ctrl+Home", "Ctrl+End"]),
    shortcut("right_left", &["Tab", "Shift+Tab"]),
    shortcut("extend", &["Shift+↑ ↓ ← →"]),
    shortcut("select_row", &["Shift+Space"]),
    shortcut("select_column", &["Ctrl+Space"]),
    shortcut("select_all", &["Ctrl+A"]),
    shortcut("clear_selection", &["Esc"]),
    shortcut("copy", &["Ctrl+C"]),
    shortcut("open", &["Ctrl+O"]),
    shortcut("new_tab", &["Ctrl+T"]),
    shortcut("close_tab", &["Ctrl+W"]),
    shortcut("next_tab", &["Ctrl+Tab"]),
    shortcut("previous_tab", &["Ctrl+Shift+Tab"]),
    shortcut("find", &["Ctrl+F"]),
    shortcut("find_step", &["Enter", "Shift+Enter"]),
    shortcut("go_to_row", &["Ctrl+G"]),
    shortcut("zoom_in", &["Ctrl++", "Ctrl+="]),
    shortcut("zoom_out", &["Ctrl+-"]),
    shortcut("zoom_reset", &["Ctrl+0"]),
    shortcut("column_menu", &["Alt+↓"]),
    shortcut("clear_filters", &["Ctrl+Shift+L"]),
    shortcut("settings", &["Ctrl+,"]),
    shortcut("help", &["F1"]),
];

/// The table as the page reads it: a JSON list of `[action, keys]` pairs,
/// in the table's order, which an object would not keep.
#[must_use]
pub fn json() -> String {
    let table: Vec<(&str, &[&str])> = SHORTCUTS
        .iter()
        .map(|shortcut| (shortcut.id, shortcut.keys))
        .collect();
    serde_json::to_string(&table).unwrap_or_default()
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
    fn the_page_gets_every_action_in_order() {
        let table: Vec<(String, Vec<String>)> = serde_json::from_str(&json()).unwrap();
        let ids: Vec<&str> = table.iter().map(|(id, _)| id.as_str()).collect();
        let expected: Vec<&str> = SHORTCUTS.iter().map(|shortcut| shortcut.id).collect();
        assert_eq!(ids, expected);
        assert_eq!(table[0], ("move".to_owned(), vec!["↑ ↓ ← →".to_owned()]));
        assert_eq!(
            table[2],
            (
                "page".to_owned(),
                vec!["PgUp".to_owned(), "PgDn".to_owned()]
            )
        );
    }
}
