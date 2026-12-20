//! The distinct values of a column and how many cells hold each, for the
//! filter by values (FR-22). Past [`MAX_VALUES`] the list is given up: the
//! filter by condition is the way then.

use std::collections::HashMap;

use super::collate::{Collation, compare};
use super::dialect::Encoding;
use super::types::trimmed;

/// The most distinct values the filter by values lists.
pub const MAX_VALUES: usize = 10_000;

/// A column's values, counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueCounts {
    /// Each value as written and how many cells hold it, in the column's
    /// order (see [`compare`]). Empty when there are too many.
    pub values: Vec<(String, usize)>,
    /// How many cells are blank.
    pub blanks: usize,
    /// Whether the column has more than [`MAX_VALUES`] values.
    pub too_many: bool,
}

/// Counts values one cell at a time.
#[derive(Debug, Clone, Default)]
pub struct ValueCounter {
    counts: HashMap<String, usize>,
    blanks: usize,
    too_many: bool,
}

impl ValueCounter {
    /// A counter that has seen no cell.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Counts one cell, written in `encoding`.
    pub fn observe(&mut self, cell: &[u8], encoding: Encoding) {
        if trimmed(cell).is_empty() {
            self.blanks += 1;
            return;
        }
        if self.too_many {
            return;
        }
        let value = encoding.decode(cell);
        if let Some(count) = self.counts.get_mut(&value) {
            *count += 1;
        } else if self.counts.len() == MAX_VALUES {
            self.too_many = true;
            self.counts = HashMap::new();
        } else {
            self.counts.insert(value, 1);
        }
    }

    /// Whether there are too many values to list: counting further changes
    /// nothing but the blanks.
    #[must_use]
    pub const fn is_too_many(&self) -> bool {
        self.too_many
    }

    /// The counts, values in `collation`'s order.
    #[must_use]
    pub fn finish(self, collation: Collation) -> ValueCounts {
        let mut values: Vec<(String, usize)> = self.counts.into_iter().collect();
        values.sort_by(|(a, _), (b, _)| compare(collation, a, b));
        ValueCounts {
            values,
            blanks: self.blanks,
            too_many: self.too_many,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::BRAZILIAN;

    const UTF8: Encoding = Encoding::Utf8 { bom: false };

    fn counted(cells: &[&str], collation: Collation) -> ValueCounts {
        let mut counter = ValueCounter::new();
        for cell in cells {
            counter.observe(cell.as_bytes(), UTF8);
        }
        counter.finish(collation)
    }

    #[test]
    fn counts_each_value_as_written() {
        let counts = counted(&["SP", "RJ", "SP", "", " ", "sp", "SP"], Collation::Text);
        assert_eq!(
            counts,
            ValueCounts {
                values: vec![
                    ("RJ".to_owned(), 1),
                    ("SP".to_owned(), 3),
                    ("sp".to_owned(), 1)
                ],
                blanks: 2,
                too_many: false,
            }
        );
    }

    #[test]
    fn in_the_column_order() {
        let counts = counted(&["10", "9", "x", "1.000"], Collation::Number(BRAZILIAN));
        let values: Vec<&str> = counts
            .values
            .iter()
            .map(|(value, _)| value.as_str())
            .collect();
        assert_eq!(values, ["9", "10", "1.000", "x"]);
    }

    #[test]
    fn decodes_the_cells() {
        let mut counter = ValueCounter::new();
        counter.observe(b"S\xe3o", Encoding::Windows1252);
        assert_eq!(
            counter.finish(Collation::Text).values,
            [("São".to_owned(), 1)]
        );
    }

    #[test]
    fn gives_up_past_the_limit() {
        let mut counter = ValueCounter::new();
        for i in 0..MAX_VALUES {
            counter.observe(i.to_string().as_bytes(), UTF8);
        }
        counter.observe(b"0", UTF8);
        assert!(!counter.is_too_many(), "a value seen again is no new one");
        assert_eq!(
            counter.clone().finish(Collation::Text).values.len(),
            MAX_VALUES
        );
        counter.observe(b"new", UTF8);
        assert!(counter.is_too_many());
        counter.observe(b"", UTF8);
        counter.observe(b"0", UTF8);
        assert_eq!(
            counter.finish(Collation::Text),
            ValueCounts {
                values: vec![],
                blanks: 1,
                too_many: true
            }
        );
    }
}
