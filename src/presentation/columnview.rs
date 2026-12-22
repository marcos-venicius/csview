//! How the user set the columns up to be seen, which changes nothing in the
//! file (FR-40 to FR-42): their widths, the columns hidden, and whether the
//! first one is frozen. Columns are kept by key, so that what was set
//! follows them as they move (FR-39); everything outside names them by
//! position, through `keys`, the key of the column at each position.

use std::collections::{BTreeMap, BTreeSet};

/// The narrowest a column is set to, in pixels at 100%.
pub const MIN_WIDTH: u32 = 24;

/// The widest a column is set to, in pixels at 100%.
pub const MAX_WIDTH: u32 = 2000;

/// The widths, hidden columns and frozen column the user set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnView {
    /// Widths set, in pixels at 100%, by key.
    widths: BTreeMap<usize, u32>,
    /// The keys of the columns hidden.
    hidden: BTreeSet<usize>,
    /// Whether the first column stays on screen as the grid scrolls.
    frozen: bool,
    /// Counts the changes, so that the page hears of each.
    revision: u64,
}

impl ColumnView {
    /// Counts the changes.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether the first column is frozen.
    #[must_use]
    pub const fn frozen(&self) -> bool {
        self.frozen
    }

    /// Freezes the first column, or lets it go.
    pub fn freeze(&mut self, frozen: bool) {
        if self.frozen != frozen {
            self.frozen = frozen;
            self.revision += 1;
        }
    }

    /// The width set for the column with key `key`, if any.
    #[must_use]
    pub fn width(&self, key: usize) -> Option<u32> {
        self.widths.get(&key).copied()
    }

    /// Whether the column with key `key` is hidden.
    #[must_use]
    pub fn is_hidden(&self, key: usize) -> bool {
        self.hidden.contains(&key)
    }

    /// Sets the width of each column of `widths`, by position, kept between
    /// [`MIN_WIDTH`] and [`MAX_WIDTH`]; positions past `keys` are left out.
    pub fn set_widths(&mut self, keys: &[usize], widths: &[(usize, u32)]) {
        for &(position, width) in widths {
            if let Some(&key) = keys.get(position) {
                self.widths.insert(key, width.clamp(MIN_WIDTH, MAX_WIDTH));
                self.revision += 1;
            }
        }
    }

    /// Hides the `count` columns from `first`, and says whether it did: not
    /// when that would leave no column shown.
    pub fn hide(&mut self, keys: &[usize], first: usize, count: usize) -> bool {
        let chosen: Vec<usize> = keys.iter().skip(first).take(count).copied().collect();
        let left = keys
            .iter()
            .filter(|key| !self.hidden.contains(key) && !chosen.contains(key))
            .count();
        if chosen.is_empty() || left == 0 {
            return false;
        }
        self.hidden.extend(chosen);
        self.revision += 1;
        true
    }

    /// Shows again the `count` columns from `first`.
    pub fn show(&mut self, keys: &[usize], first: usize, count: usize) {
        for key in keys.iter().skip(first).take(count) {
            self.hidden.remove(key);
        }
        self.revision += 1;
    }

    /// Shows every column again.
    pub fn show_all(&mut self) {
        self.hidden.clear();
        self.revision += 1;
    }

    /// The positions of the columns hidden, in order.
    #[must_use]
    pub fn hidden(&self, keys: &[usize]) -> Vec<usize> {
        (0..keys.len())
            .filter(|&position| self.hidden.contains(&keys[position]))
            .collect()
    }

    /// The same, for a file read again in the order its columns had, where
    /// a column's key is now its position: `position` tells where each key
    /// was, if its column was still there.
    #[must_use]
    pub fn carried(&self, position: impl Fn(usize) -> Option<usize>) -> Self {
        Self {
            widths: self
                .widths
                .iter()
                .filter_map(|(&key, &width)| Some((position(key)?, width)))
                .collect(),
            hidden: self
                .hidden
                .iter()
                .filter_map(|&key| position(key))
                .collect(),
            frozen: self.frozen,
            revision: self.revision + 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_set_at_first() {
        let view = ColumnView::default();
        assert_eq!(view.width(0), None);
        assert!(!view.is_hidden(0));
        assert!(!view.frozen());
        assert_eq!(view.revision(), 0);
        assert_eq!(view.hidden(&[0, 1]), Vec::<usize>::new());
    }

    #[test]
    fn widths_are_kept_by_key_within_bounds() {
        let mut view = ColumnView::default();
        let keys = [5, 3, 9];
        view.set_widths(&keys, &[(0, 120), (2, 1), (1, 99_999), (3, 50)]);
        assert_eq!(view.width(5), Some(120));
        assert_eq!(view.width(9), Some(MIN_WIDTH));
        assert_eq!(view.width(3), Some(MAX_WIDTH));
        assert_eq!(view.width(0), None, "a position past the columns");
        assert_eq!(view.revision(), 3, "each width set is a change");
        view.set_widths(&keys, &[(0, MIN_WIDTH), (1, MAX_WIDTH)]);
        assert_eq!(view.width(5), Some(MIN_WIDTH));
        assert_eq!(view.width(3), Some(MAX_WIDTH));
    }

    #[test]
    fn columns_hidden_and_shown_again() {
        let mut view = ColumnView::default();
        let keys = [5, 3, 9, 7];
        assert!(view.hide(&keys, 1, 2));
        assert_eq!(view.hidden(&keys), [1, 2]);
        assert!(view.is_hidden(3) && view.is_hidden(9));
        assert_eq!(view.revision(), 1);
        // The same columns, moved: still hidden.
        assert_eq!(view.hidden(&[9, 5, 7, 3]), [0, 3]);
        view.show(&keys, 2, 1);
        assert_eq!(view.hidden(&keys), [1]);
        assert_eq!(view.revision(), 2);
        assert!(view.hide(&keys, 3, 5), "as many as there are");
        view.show_all();
        assert_eq!(view.hidden(&keys), Vec::<usize>::new());
        assert_eq!(view.revision(), 4);
    }

    #[test]
    fn the_last_column_shown_is_not_hidden() {
        let mut view = ColumnView::default();
        let keys = [0, 1, 2];
        assert!(!view.hide(&keys, 0, 3), "every column");
        assert!(view.hide(&keys, 0, 2));
        assert!(!view.hide(&keys, 2, 1), "the one left");
        assert!(view.hide(&keys, 1, 1), "one already hidden");
        assert!(!view.hide(&keys, 3, 1), "none there");
        assert_eq!(view.hidden(&keys), [0, 1]);
        assert_eq!(view.revision(), 2);
    }

    #[test]
    fn freezing_is_told_only_when_it_changes() {
        let mut view = ColumnView::default();
        view.freeze(false);
        assert_eq!(view.revision(), 0);
        view.freeze(true);
        assert!(view.frozen());
        assert_eq!(view.revision(), 1);
        view.freeze(true);
        assert_eq!(view.revision(), 1);
        view.freeze(false);
        assert!(!view.frozen());
        assert_eq!(view.revision(), 2);
    }

    #[test]
    fn carried_over_to_a_file_read_again() {
        let mut view = ColumnView::default();
        let keys = [2, 0, 1 << 62];
        view.set_widths(&keys, &[(0, 80), (2, 90)]);
        view.hide(&keys, 1, 2);
        view.freeze(true);
        // Key 2 was first; key 0 is gone; the column added was third.
        let carried = view.carried(|key| match key {
            2 => Some(0),
            0 => None,
            _ => Some(2),
        });
        assert_eq!(carried.width(0), Some(80));
        assert_eq!(carried.width(2), Some(90));
        assert_eq!(carried.hidden(&[0, 1, 2]), [2]);
        assert!(carried.frozen());
        assert!(carried.revision() > view.revision());
    }
}
