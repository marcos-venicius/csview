//! The keyboard shortcuts, in one place (FR-58): they feed `--help`, the
//! page's tooltips and its key handling, and the help panel.

use serde::Serialize;

/// Where a shortcut works, which the help groups them by. A key may do one
/// thing in the grid and another in the find bar, but never clash with a
/// shortcut that works anywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Context {
    /// Anywhere in the window.
    Window,
    /// While the grid has the keyboard.
    Grid,
    /// While a cell is being edited.
    Editing,
    /// In the edit bar, above the grid.
    EditBar,
    /// In the find bar.
    Find,
}

/// One action and the keys that trigger it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    /// The action's name. Its text is the translation key `action.<id>`.
    pub id: &'static str,
    /// The key combinations, any of which triggers the action. Modifiers
    /// come first, joined with `+`.
    pub keys: &'static [&'static str],
    /// Where they work.
    pub context: Context,
}

const fn shortcut(id: &'static str, keys: &'static [&'static str]) -> Shortcut {
    Shortcut {
        id,
        keys,
        context: Context::Window,
    }
}

const fn on(context: Context, id: &'static str, keys: &'static [&'static str]) -> Shortcut {
    Shortcut { id, keys, context }
}

/// Every shortcut that works so far, in the order the help lists them
/// (REQUIREMENTS.md, section 12). A shortcut joins the table in the change
/// that makes it work, so that neither the help nor `--help` promises one
/// that does nothing yet.
pub const SHORTCUTS: &[Shortcut] = &[
    on(Context::Grid, "move", &["↑ ↓ ← →"]),
    on(Context::Grid, "jump", &["Ctrl+↑ ↓ ← →"]),
    on(Context::Grid, "page", &["PgUp", "PgDn"]),
    on(Context::Grid, "first_last", &["Ctrl+Home", "Ctrl+End"]),
    on(Context::Grid, "right_left", &["Tab", "Shift+Tab"]),
    on(Context::Grid, "extend", &["Shift+↑ ↓ ← →"]),
    on(Context::Grid, "select_row", &["Shift+Space"]),
    on(Context::Grid, "select_column", &["Ctrl+Space"]),
    on(Context::Grid, "select_all", &["Ctrl+A"]),
    on(Context::Grid, "clear_selection", &["Esc"]),
    on(Context::Grid, "copy", &["Ctrl+C"]),
    on(Context::Grid, "cut", &["Ctrl+X"]),
    on(Context::Grid, "paste", &["Ctrl+V"]),
    on(Context::Grid, "insert_rows", &["Ctrl+Alt+="]),
    on(Context::Grid, "delete_rows", &["Ctrl+Alt+-"]),
    on(Context::Grid, "duplicate_rows", &["Ctrl+D"]),
    on(Context::Grid, "edit", &["F2", "Enter"]),
    on(Context::Grid, "clear_cells", &["Delete", "Backspace"]),
    on(Context::Grid, "column_menu", &["Alt+↓"]),
    on(Context::Editing, "write_cell", &["Enter", "Tab"]),
    on(Context::Editing, "line_break", &["Alt+Enter", "Ctrl+Enter"]),
    on(Context::Editing, "cancel_edit", &["Esc"]),
    on(Context::EditBar, "apply_bar", &["Shift+Enter"]),
    on(Context::EditBar, "bar_line_break", &["Enter"]),
    on(Context::Find, "find_step", &["Enter", "Shift+Enter"]),
    shortcut("undo", &["Ctrl+Z"]),
    shortcut("redo", &["Ctrl+Shift+Z", "Ctrl+Y"]),
    shortcut("new_file", &["Ctrl+N"]),
    shortcut("open", &["Ctrl+O"]),
    shortcut("save", &["Ctrl+S"]),
    shortcut("save_as", &["Ctrl+Shift+S"]),
    shortcut("reload", &["Ctrl+R"]),
    shortcut("new_tab", &["Ctrl+T"]),
    shortcut("close_tab", &["Ctrl+W"]),
    shortcut("next_tab", &["Ctrl+Tab"]),
    shortcut("previous_tab", &["Ctrl+Shift+Tab"]),
    shortcut("find", &["Ctrl+F"]),
    shortcut("go_to_row", &["Ctrl+G"]),
    shortcut("zoom_in", &["Ctrl++", "Ctrl+="]),
    shortcut("zoom_out", &["Ctrl+-"]),
    shortcut("zoom_reset", &["Ctrl+0"]),
    shortcut("clear_filters", &["Ctrl+Shift+L"]),
    shortcut("settings", &["Ctrl+,"]),
    shortcut("help", &["F1"]),
];

/// The table as the page reads it: a JSON list of `[action, keys, context]`,
/// in the table's order, which an object would not keep.
#[must_use]
pub fn json() -> String {
    let table: Vec<(&str, &[&str], Context)> = SHORTCUTS
        .iter()
        .map(|shortcut| (shortcut.id, shortcut.keys, shortcut.context))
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
    fn keys_are_unique_where_they_work() {
        for (index, first) in SHORTCUTS.iter().enumerate() {
            for second in &SHORTCUTS[index + 1..] {
                let apart = first.context != second.context
                    && first.context != Context::Window
                    && second.context != Context::Window;
                for keys in first.keys {
                    assert!(
                        apart || !second.keys.contains(keys),
                        "{keys} is bound to {} and {}",
                        first.id,
                        second.id
                    );
                }
            }
        }
    }

    #[test]
    fn enter_edits_in_the_grid_and_steps_in_the_find_bar() {
        let enter = |id| {
            SHORTCUTS
                .iter()
                .find(|shortcut| shortcut.id == id)
                .map(|shortcut| (shortcut.context, shortcut.keys.contains(&"Enter")))
        };
        assert_eq!(enter("edit"), Some((Context::Grid, true)));
        assert_eq!(enter("find_step"), Some((Context::Find, true)));
        assert_eq!(enter("undo"), Some((Context::Window, false)));
        assert_eq!(enter("line_break"), Some((Context::Editing, false)));
    }

    #[test]
    fn the_page_gets_every_action_in_order() {
        let table: Vec<(String, Vec<String>, String)> = serde_json::from_str(&json()).unwrap();
        let ids: Vec<&str> = table.iter().map(|(id, _, _)| id.as_str()).collect();
        let expected: Vec<&str> = SHORTCUTS.iter().map(|shortcut| shortcut.id).collect();
        assert_eq!(ids, expected);
        let entry = |id: &str, keys: &[&str], context: &str| {
            (
                id.to_owned(),
                keys.iter().map(|&key| key.to_owned()).collect::<Vec<_>>(),
                context.to_owned(),
            )
        };
        assert_eq!(table[0], entry("move", &["↑ ↓ ← →"], "grid"));
        assert_eq!(table[2], entry("page", &["PgUp", "PgDn"], "grid"));
        let find = |id: &str| table.iter().find(|row| row.0 == id).cloned();
        assert_eq!(
            find("line_break"),
            Some(entry("line_break", &["Alt+Enter", "Ctrl+Enter"], "editing"))
        );
        assert_eq!(
            find("apply_bar"),
            Some(entry("apply_bar", &["Shift+Enter"], "edit-bar"))
        );
        assert_eq!(
            find("find_step"),
            Some(entry("find_step", &["Enter", "Shift+Enter"], "find"))
        );
        assert_eq!(find("help"), Some(entry("help", &["F1"], "window")));
        assert_eq!(find("save"), Some(entry("save", &["Ctrl+S"], "window")));
        assert_eq!(
            find("save_as"),
            Some(entry("save_as", &["Ctrl+Shift+S"], "window"))
        );
    }

    #[test]
    fn each_context_is_listed_together() {
        let mut seen: Vec<Context> = Vec::new();
        for shortcut in SHORTCUTS {
            if seen.last() != Some(&shortcut.context) {
                assert!(
                    !seen.contains(&shortcut.context),
                    "{} is apart from the rest of its context",
                    shortcut.id
                );
                seen.push(shortcut.context);
            }
        }
    }
}
