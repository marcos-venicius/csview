//! Multi-column sorting (FR-27, FR-29): rows in the order of a list of
//! criteria, each a column, a direction and how its values compare.
//!
//! Each row gets a small key per criterion as it is read, so that sorting
//! never reads the file again: a number or a date becomes 64 bits that sort
//! as it does; a text becomes its place among the column's distinct texts,
//! which are sorted once. Values of the column's type come first, then
//! those that are not (as text), then the blanks, in either direction.
//! Rows that tie on every criterion keep the file's order.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering as Atomic};

use super::collate::Collation;
use super::dialect::Encoding;
use super::filter::folded;
use super::types::{DateTime, date, number_value, trimmed};

/// Which way a criterion sorts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// A to Z, smallest first, earliest first.
    Ascending,
    /// Z to A, largest first, latest first.
    Descending,
}

/// One criterion of a sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Criterion {
    /// The column, from 0.
    pub column: usize,
    /// Which way.
    pub direction: Direction,
    /// How the column's values compare.
    pub collation: Collation,
}

/// Where a value goes, whatever the direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    /// A value of the column's type: a number, a date, or any text.
    Typed,
    /// A value that is not of the column's type, compared as text.
    Other,
    /// A blank cell.
    Blank,
}

/// The keys of one criterion, a row at a time.
#[derive(Debug)]
struct Keys {
    criterion: Criterion,
    classes: Vec<Class>,
    /// For a typed number or date, its value; for a text, the number of its
    /// distinct text, replaced by the text's place once they are sorted.
    values: Vec<u64>,
    /// Every distinct text, with its number.
    texts: HashMap<Box<[u8]>, u64>,
}

impl Keys {
    fn new(criterion: Criterion) -> Self {
        Self {
            criterion,
            classes: Vec::new(),
            values: Vec::new(),
            texts: HashMap::new(),
        }
    }

    fn observe(&mut self, cell: &[u8]) {
        if trimmed(cell).is_empty() {
            self.classes.push(Class::Blank);
            self.values.push(0);
            return;
        }
        let typed = match self.criterion.collation {
            Collation::Text => None,
            Collation::Number(separators) => number_value(cell, separators).map(number_key),
            Collation::Date(order) => date(cell, order).map(date_key),
        };
        if let Some(value) = typed {
            self.classes.push(Class::Typed);
            self.values.push(value);
            return;
        }
        let next = u64::try_from(self.texts.len()).unwrap_or(u64::MAX);
        let id = *self.texts.entry(cell.into()).or_insert(next);
        self.classes.push(match self.criterion.collation {
            Collation::Text => Class::Typed,
            Collation::Number(_) | Collation::Date(_) => Class::Other,
        });
        self.values.push(id);
    }

    /// Replaces each text's number with its place among the texts, compared
    /// ignoring case and accents, then as written.
    fn rank_texts(&mut self, encoding: Encoding) {
        let mut texts: Vec<(String, String, u64)> = std::mem::take(&mut self.texts)
            .into_iter()
            .map(|(bytes, id)| {
                let text = encoding.decode(&bytes);
                (folded(&text).into_owned(), text, id)
            })
            .collect();
        texts.sort_unstable();
        let mut places = vec![0; texts.len()];
        for (place, (_, _, id)) in texts.iter().enumerate() {
            places[usize::try_from(*id).unwrap_or_default()] = place as u64;
        }
        let typed_text = self.criterion.collation == Collation::Text;
        for (class, value) in self.classes.iter().zip(&mut self.values) {
            let text = *class == Class::Other || (typed_text && *class == Class::Typed);
            if text {
                *value = places[usize::try_from(*value).unwrap_or_default()];
            }
        }
    }

    /// Row `position`'s place in this criterion's order, as one key: its
    /// class, then its value the criterion's way.
    fn entry(&self, position: usize) -> (Class, u64) {
        let class = self.classes[position];
        let value = match (class, self.criterion.direction) {
            (Class::Blank, _) => 0,
            (_, Direction::Ascending) => self.values[position],
            (_, Direction::Descending) => !self.values[position],
        };
        (class, value)
    }

    fn compare(&self, a: usize, b: usize) -> Ordering {
        let class = self.classes[a];
        class.cmp(&self.classes[b]).then_with(|| {
            if class == Class::Blank {
                return Ordering::Equal;
            }
            let order = self.values[a].cmp(&self.values[b]);
            match self.criterion.direction {
                Direction::Ascending => order,
                Direction::Descending => order.reverse(),
            }
        })
    }
}

/// 64 bits that sort as `value` does.
fn number_key(value: f64) -> u64 {
    let bits = value.to_bits();
    if bits >> 63 == 1 {
        !bits
    } else {
        bits | 1 << 63
    }
}

/// 64 bits that sort as `value` does: year, month, day and seconds, from
/// the most significant byte down.
fn date_key(value: DateTime) -> u64 {
    let [year_high, year_low] = value.year.to_be_bytes();
    let [s1, s2, s3, s4] = value.seconds.to_be_bytes();
    u64::from_be_bytes([year_high, year_low, value.month, value.day, s1, s2, s3, s4])
}

/// Collects the keys of the rows to sort, then sorts them.
#[derive(Debug)]
pub struct Sorter {
    keys: Vec<Keys>,
    rows: Vec<u32>,
}

impl Sorter {
    /// A sorter by `criteria`, in priority order, that has seen no row.
    #[must_use]
    pub fn new(criteria: &[Criterion]) -> Self {
        Self {
            keys: criteria.iter().copied().map(Keys::new).collect(),
            rows: Vec::new(),
        }
    }

    /// Takes row `row` into the sort, its cells as `cell` gives them by
    /// column. Rows come in the file's order.
    pub fn observe<'a>(&mut self, row: usize, cell: impl Fn(usize) -> &'a [u8]) {
        self.rows.push(u32::try_from(row).unwrap_or(u32::MAX));
        for keys in &mut self.keys {
            keys.observe(cell(keys.criterion.column));
        }
    }

    /// The rows taken in, in the criteria's order, their cells written in
    /// `encoding`. When `cancel` is set the order is left unfinished, and
    /// the sort ends sooner.
    #[must_use]
    pub fn finish(mut self, encoding: Encoding, cancel: &AtomicBool) -> Vec<u32> {
        for keys in &mut self.keys {
            keys.rank_texts(encoding);
        }
        // The first criterion's keys sit next to each row, so that most
        // comparisons never look further; the position breaks every tie, so
        // an unstable sort keeps the file's order.
        let (first, rest) = match self.keys.split_first() {
            Some((first, rest)) => (Some(first), rest),
            None => (None, &[][..]),
        };
        let mut entries: Vec<(Class, u64, u32)> = (0..self.rows.len())
            .map(|position| {
                let (class, value) = first.map_or((Class::Blank, 0), |keys| keys.entry(position));
                (class, value, u32::try_from(position).unwrap_or(u32::MAX))
            })
            .collect();
        entries.sort_unstable_by(|a, b| {
            if cancel.load(Atomic::Relaxed) {
                return Ordering::Equal;
            }
            (a.0, a.1)
                .cmp(&(b.0, b.1))
                .then_with(|| {
                    let (a, b) = (a.2 as usize, b.2 as usize);
                    rest.iter()
                        .map(|keys| keys.compare(a, b))
                        .find(|order| order.is_ne())
                        .unwrap_or(Ordering::Equal)
                })
                .then(a.2.cmp(&b.2))
        });
        entries
            .into_iter()
            .map(|(_, _, position)| self.rows[position as usize])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{AMERICAN, BRAZILIAN, DayOrder};

    const UTF8: Encoding = Encoding::Utf8 { bom: false };

    const fn by(column: usize, direction: Direction, collation: Collation) -> Criterion {
        Criterion {
            column,
            direction,
            collation,
        }
    }

    /// The rows of `table` (one string per row, fields split by `;`) in
    /// the order `criteria` puts them, each as its first field.
    fn sorted(table: &[&str], criteria: &[Criterion]) -> Vec<String> {
        let rows: Vec<Vec<&str>> = table.iter().map(|row| row.split(';').collect()).collect();
        let mut sorter = Sorter::new(criteria);
        for (row, fields) in rows.iter().enumerate() {
            sorter.observe(row, |column| {
                fields.get(column).copied().unwrap_or_default().as_bytes()
            });
        }
        sorter
            .finish(UTF8, &AtomicBool::new(false))
            .into_iter()
            .map(|row| rows[row as usize][0].to_owned())
            .collect()
    }

    use Direction::{Ascending, Descending};

    #[test]
    fn text_ignores_case_and_accents_then_goes_as_written() {
        let table = ["b", "Á", "a", "B", "á", "A", "c", "São", "Sao"];
        assert_eq!(
            sorted(&table, &[by(0, Ascending, Collation::Text)]),
            ["A", "a", "Á", "á", "B", "b", "c", "Sao", "São"]
        );
        assert_eq!(
            sorted(&table, &[by(0, Descending, Collation::Text)]),
            ["São", "Sao", "c", "b", "B", "á", "Á", "a", "A"]
        );
    }

    #[test]
    fn blanks_go_last_either_way() {
        let table = ["b", "", "a", " ", "c"];
        assert_eq!(
            sorted(&table, &[by(0, Ascending, Collation::Text)]),
            ["a", "b", "c", "", " "]
        );
        assert_eq!(
            sorted(&table, &[by(0, Descending, Collation::Text)]),
            ["c", "b", "a", "", " "]
        );
    }

    #[test]
    fn numbers_by_value_then_other_values_then_blanks() {
        let table = ["10", "n/d", "9", "", "-2,5", "1.000", "x", "-0", "0"];
        let number = Collation::Number(BRAZILIAN);
        assert_eq!(
            sorted(&table, &[by(0, Ascending, number)]),
            ["-2,5", "-0", "0", "9", "10", "1.000", "n/d", "x", ""]
        );
        assert_eq!(
            sorted(&table, &[by(0, Descending, number)]),
            ["1.000", "10", "9", "0", "-0", "-2,5", "x", "n/d", ""]
        );
        assert_eq!(
            sorted(
                &["1,000", "2.5", "10"],
                &[by(0, Ascending, Collation::Number(AMERICAN))]
            ),
            ["2.5", "10", "1,000"]
        );
    }

    #[test]
    fn number_keys_sort_as_numbers() {
        let values = [
            f64::NEG_INFINITY,
            -1e300,
            -2.5,
            -1.0,
            -0.5,
            0.0,
            0.5,
            1.0,
            3.0,
            1e300,
            f64::INFINITY,
        ];
        let keys: Vec<u64> = values.iter().map(|&value| number_key(value)).collect();
        assert!(keys.is_sorted(), "{keys:x?}");
        assert!(number_key(-0.0) < number_key(0.0));
    }

    #[test]
    fn dates_in_time() {
        let table = [
            "02/01/2024",
            "n/d",
            "01/02/2024 10:00",
            "2023-12-31",
            "01/02/2024",
            "",
            "01/02/2024 09:59:59",
        ];
        let date = Collation::Date(DayOrder::DayFirst);
        assert_eq!(
            sorted(&table, &[by(0, Ascending, date)]),
            [
                "2023-12-31",
                "02/01/2024",
                "01/02/2024",
                "01/02/2024 09:59:59",
                "01/02/2024 10:00",
                "n/d",
                ""
            ]
        );
        assert_eq!(
            sorted(
                &["02/01/2024", "01/02/2024"],
                &[by(0, Ascending, Collation::Date(DayOrder::MonthFirst))]
            ),
            ["01/02/2024", "02/01/2024"]
        );
    }

    #[test]
    fn date_keys_sort_as_dates() {
        let at = |year, month, day, seconds| {
            date_key(DateTime {
                year,
                month,
                day,
                seconds,
            })
        };
        let keys = [
            at(1999, 12, 31, 86_399),
            at(2000, 1, 1, 0),
            at(2000, 1, 1, 1),
            at(2000, 1, 2, 0),
            at(2000, 2, 1, 0),
            at(2001, 1, 1, 0),
        ];
        assert!(keys.is_sorted(), "{keys:x?}");
    }

    #[test]
    fn later_criteria_decide_ties_and_the_file_decides_the_rest() {
        let table = ["1;SP;b", "2;RJ;a", "3;SP;a", "4;RJ;b", "5;SP;a", "6;RJ;"];
        let state = |direction| by(1, direction, Collation::Text);
        let name = |direction| by(2, direction, Collation::Text);
        assert_eq!(
            sorted(&table, &[state(Ascending), name(Ascending)]),
            ["2", "4", "6", "3", "5", "1"]
        );
        assert_eq!(
            sorted(&table, &[state(Descending), name(Descending)]),
            ["1", "3", "5", "4", "2", "6"]
        );
        assert_eq!(
            sorted(&table, &[name(Ascending), state(Descending)]),
            ["3", "5", "2", "1", "4", "6"]
        );
        assert_eq!(sorted(&table, &[]), ["1", "2", "3", "4", "5", "6"]);
    }

    #[test]
    fn a_column_past_the_row_is_blank() {
        let table = ["1;b", "2", "3;a"];
        assert_eq!(
            sorted(&table, &[by(1, Ascending, Collation::Text)]),
            ["3", "1", "2"]
        );
    }

    #[test]
    fn decodes_texts_before_comparing_them() {
        let mut sorter = Sorter::new(&[by(0, Ascending, Collation::Text)]);
        for (row, cell) in [&b"Sb"[..], b"S\xe3", b"Sa"].iter().enumerate() {
            sorter.observe(row, |_| cell);
        }
        // "Sã" folds to "sa", which ties with "Sa" and then goes after it.
        assert_eq!(
            sorter.finish(Encoding::Windows1252, &AtomicBool::new(false)),
            [2, 1, 0]
        );
    }

    #[test]
    fn rows_keep_their_numbers() {
        let mut sorter = Sorter::new(&[by(0, Ascending, Collation::Text)]);
        sorter.observe(7, |_| b"b");
        sorter.observe(40, |_| b"a");
        assert_eq!(sorter.finish(UTF8, &AtomicBool::new(false)), [40, 7]);
    }

    #[test]
    fn a_cancelled_sort_ends_with_every_row() {
        let mut sorter = Sorter::new(&[by(0, Ascending, Collation::Text)]);
        for row in 0..100 {
            sorter.observe(row, |_| if row % 2 == 0 { b"b" } else { b"a" });
        }
        let order = sorter.finish(UTF8, &AtomicBool::new(true));
        assert_eq!(
            order,
            (0..100).collect::<Vec<u32>>(),
            "left in the file's order"
        );
    }
}
