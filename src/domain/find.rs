//! Find (FR-31): which cells hold what the user looks for, and the way from
//! one match to the next, cell by cell, in the order the rows are shown.

use std::sync::Arc;

use super::dialect::Encoding;
use super::filter::{CellTest, FilterError, Rule, TextTest};

/// What to look for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    /// The text, or the regular expression.
    pub text: String,
    /// Whether `text` is a regular expression.
    pub regex: bool,
    /// Whether case and accents count (FR-23, FR-31).
    pub sensitive: bool,
}

/// A query made ready to run on many cells.
#[derive(Debug, Clone)]
pub struct Finder {
    /// For raw cells, in the file's encoding.
    raw: CellTest,
    /// For cells already decoded.
    decoded: CellTest,
    /// The columns not looked in, hidden (FR-42), in order.
    hidden: Arc<[usize]>,
}

impl Finder {
    /// Makes `query` ready to run on cells written in `encoding`; `None`
    /// when there is nothing to look for.
    ///
    /// # Errors
    ///
    /// When the regular expression is not valid: what is wrong with it.
    pub fn new(query: Query, encoding: Encoding) -> Result<Option<Self>, String> {
        if query.text.is_empty() {
            return Ok(None);
        }
        let rule = if query.regex {
            Rule::Regex {
                pattern: query.text,
                sensitive: query.sensitive,
            }
        } else {
            Rule::Text {
                test: TextTest::Contains,
                text: query.text,
                sensitive: query.sensitive,
            }
        };
        let made = CellTest::new(rule.clone(), encoding)
            .and_then(|test| Ok((test, CellTest::new(rule, Encoding::Utf8 { bom: false })?)));
        match made {
            Ok((raw, decoded)) => Ok(Some(Self {
                raw,
                decoded,
                hidden: Arc::default(),
            })),
            Err(FilterError::Regex { reason, .. }) => Err(reason),
        }
    }

    /// The same, not looking in the columns `hidden`, in order (FR-42).
    #[must_use]
    pub fn hiding(self, hidden: Arc<[usize]>) -> Self {
        Self { hidden, ..self }
    }

    /// Whether the column `column` is looked in.
    fn looks_in(&self, column: usize) -> bool {
        self.hidden.binary_search(&column).is_err()
    }

    /// The columns, from 0, whose cells in `cells` hold a match.
    pub fn columns<'a>(&self, cells: impl IntoIterator<Item = &'a [u8]>) -> Vec<usize> {
        cells
            .into_iter()
            .enumerate()
            .filter(|&(column, cell)| self.looks_in(column) && self.raw.passes(cell))
            .map(|(column, _)| column)
            .collect()
    }

    /// The columns, from 0, whose cells in `cells`, already decoded, hold a
    /// match.
    pub fn columns_in<'a>(&self, cells: impl IntoIterator<Item = &'a str>) -> Vec<usize> {
        cells
            .into_iter()
            .enumerate()
            .filter(|&(column, cell)| self.looks_in(column) && self.decoded.passes(cell.as_bytes()))
            .map(|(column, _)| column)
            .collect()
    }
}

/// A cell, by its place in the rows shown (from 0) and its column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// The row's place in the order shown.
    pub position: usize,
    /// The column, from 0.
    pub column: usize,
}

/// A match moved to: where, and which one of all (from 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    /// The cell.
    pub place: Place,
    /// Its number among the matches, from 1.
    pub index: u64,
}

/// Which way to go from a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// To the first match at the cell or after it (a new search).
    Here,
    /// To the first match after the cell (`Enter`).
    Next,
    /// To the last match before the cell (`Shift+Enter`).
    Previous,
}

/// The rows that hold matches, in the order shown, with how many matches
/// come before each.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hits {
    positions: Vec<u32>,
    before: Vec<u64>,
    total: u64,
}

impl Hits {
    /// Adds a row at `position`, after every row added so far, holding
    /// `cells` matches.
    pub fn push(&mut self, position: usize, cells: usize) {
        if cells == 0 {
            return;
        }
        self.positions
            .push(u32::try_from(position).unwrap_or(u32::MAX));
        self.before.push(self.total);
        self.total += cells as u64;
    }

    /// How many cells match.
    #[must_use]
    pub fn total(&self) -> u64 {
        self.total
    }

    /// The positions of the rows that hold matches, in order.
    pub fn positions(&self) -> impl Iterator<Item = usize> + '_ {
        self.positions.iter().map(|&position| position as usize)
    }

    /// How many matches the row at `position` holds.
    #[must_use]
    pub fn cells_at(&self, position: usize) -> u64 {
        let Ok(hit) = self
            .positions
            .binary_search(&u32::try_from(position).unwrap_or(u32::MAX))
        else {
            return 0;
        };
        let next = self.before.get(hit + 1).copied().unwrap_or(self.total);
        next - self.before[hit]
    }

    /// The match that `step` goes to from `from`, going round at either
    /// end; `None` when nothing matches. `columns` gives the matching
    /// columns of the row at a position, in order.
    pub fn step(
        &self,
        from: Place,
        step: Step,
        columns: impl Fn(usize) -> Vec<usize>,
    ) -> Option<Found> {
        let count = self.positions.len();
        if count == 0 {
            return None;
        }
        let position = |hit: usize| self.positions[hit] as usize;
        // The first row that holds matches at `from`'s row or after it.
        let at = self
            .positions
            .partition_point(|&row| (row as usize) < from.position);
        let found = |hit: usize, columns: &[usize], rank: usize| {
            Some(Found {
                place: Place {
                    position: position(hit),
                    column: *columns.get(rank)?,
                },
                index: self.before[hit] + rank as u64 + 1,
            })
        };
        if step == Step::Previous {
            if at < count && position(at) == from.position {
                let own = columns(from.position);
                let rank = own.partition_point(|&column| column < from.column);
                if rank > 0 {
                    return found(at, &own, rank - 1);
                }
            }
            let hit = (at + count - 1) % count;
            let own = columns(position(hit));
            return found(hit, &own, own.len().checked_sub(1)?);
        }
        if at < count && position(at) == from.position {
            let own = columns(from.position);
            let rank = own.partition_point(|&column| {
                column < from.column || (step == Step::Next && column == from.column)
            });
            if rank < own.len() {
                return found(at, &own, rank);
            }
            let hit = (at + 1) % count;
            let own = columns(position(hit));
            return found(hit, &own, 0);
        }
        let hit = at % count;
        let own = columns(position(hit));
        found(hit, &own, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UTF8: Encoding = Encoding::Utf8 { bom: false };

    fn finder(text: &str, regex: bool, sensitive: bool) -> Finder {
        let query = Query {
            text: text.to_owned(),
            regex,
            sensitive,
        };
        Finder::new(query, UTF8).unwrap().unwrap()
    }

    fn row(cells: &[&str]) -> Vec<&'static [u8]> {
        cells
            .iter()
            .map(|cell| &*Box::leak(cell.as_bytes().to_vec().into_boxed_slice()))
            .collect()
    }

    #[test]
    fn finds_text_ignoring_case_and_accents() {
        let cells = row(&["São Paulo", "sao", "Rio", ""]);
        assert_eq!(finder("SAO", false, false).columns(cells.clone()), [0, 1]);
        assert_eq!(finder("São", false, true).columns(cells.clone()), [0]);
        assert_eq!(finder("o$", true, false).columns(cells.clone()), [0, 1, 2]);
        assert_eq!(finder("^S", true, true).columns(cells), [0]);
    }

    #[test]
    fn finds_in_raw_and_decoded_cells() {
        let query = Query {
            text: "ç".to_owned(),
            regex: false,
            sensitive: true,
        };
        let finder = Finder::new(query, Encoding::Windows1252).unwrap().unwrap();
        assert_eq!(finder.columns([b"a".as_slice(), b"\xe7a"]), [1]);
        assert_eq!(finder.columns_in(["ça", "a", "ç"]), [0, 2]);
        let hiding = finder.hiding(Arc::from([0, 3]));
        assert_eq!(
            hiding.columns_in(["ça", "ç", "ç", "ç"]),
            [1, 2],
            "not in the hidden"
        );
        assert_eq!(
            hiding.columns([b"\xe7".as_slice(), b"\xe7", b"a", b"\xe7"]),
            [1]
        );
    }

    #[test]
    fn nothing_to_find() {
        let query = Query {
            text: String::new(),
            regex: true,
            sensitive: false,
        };
        assert!(Finder::new(query, UTF8).unwrap().is_none());
        let query = Query {
            text: "(".to_owned(),
            regex: true,
            sensitive: false,
        };
        assert!(Finder::new(query, UTF8).unwrap_err().contains("unclosed"));
        let query = Query {
            text: "(".to_owned(),
            regex: false,
            sensitive: false,
        };
        assert!(Finder::new(query, UTF8).unwrap().is_some(), "plain text");
    }

    /// Rows 2 (columns 1, 3), 5 (column 0) and 9 (columns 0, 2, 4).
    fn hits() -> (Hits, impl Fn(usize) -> Vec<usize>) {
        let mut hits = Hits::default();
        hits.push(2, 2);
        hits.push(3, 0);
        hits.push(5, 1);
        hits.push(9, 3);
        let columns = |position| match position {
            2 => vec![1, 3],
            5 => vec![0],
            9 => vec![0, 2, 4],
            _ => vec![],
        };
        (hits, columns)
    }

    fn at(position: usize, column: usize) -> Place {
        Place { position, column }
    }

    fn went(
        hits: &Hits,
        columns: &impl Fn(usize) -> Vec<usize>,
        from: Place,
        step: Step,
    ) -> (usize, usize, u64) {
        let found = hits.step(from, step, columns).unwrap();
        (found.place.position, found.place.column, found.index)
    }

    #[test]
    fn counts_the_cells() {
        let (hits, _) = hits();
        assert_eq!(hits.total(), 6);
        assert_eq!(
            hits.positions,
            [2, 5, 9],
            "a row without matches is left out"
        );
        assert_eq!(hits.before, [0, 2, 3]);
    }

    #[test]
    fn the_rows_that_hold_matches() {
        let (hits, _) = hits();
        assert_eq!(hits.positions().collect::<Vec<_>>(), [2, 5, 9]);
        assert_eq!(hits.cells_at(2), 2);
        assert_eq!(hits.cells_at(5), 1);
        assert_eq!(hits.cells_at(9), 3);
        assert_eq!(hits.cells_at(3), 0);
        assert_eq!(hits.cells_at(100), 0);
    }

    #[test]
    fn a_new_search_starts_at_the_cell() {
        let (hits, columns) = hits();
        assert_eq!(went(&hits, &columns, at(0, 0), Step::Here), (2, 1, 1));
        assert_eq!(went(&hits, &columns, at(2, 1), Step::Here), (2, 1, 1));
        assert_eq!(went(&hits, &columns, at(2, 2), Step::Here), (2, 3, 2));
        assert_eq!(went(&hits, &columns, at(2, 4), Step::Here), (5, 0, 3));
        assert_eq!(went(&hits, &columns, at(6, 0), Step::Here), (9, 0, 4));
        assert_eq!(
            went(&hits, &columns, at(9, 5), Step::Here),
            (2, 1, 1),
            "round"
        );
        assert_eq!(
            went(&hits, &columns, at(10, 0), Step::Here),
            (2, 1, 1),
            "round"
        );
    }

    #[test]
    fn next_goes_cell_by_cell() {
        let (hits, columns) = hits();
        let mut place = at(0, 0);
        let mut seen = Vec::new();
        for _ in 0..7 {
            let (position, column, index) = went(&hits, &columns, place, Step::Next);
            seen.push((position, column, index));
            place = at(position, column);
        }
        assert_eq!(
            seen,
            [
                (2, 1, 1),
                (2, 3, 2),
                (5, 0, 3),
                (9, 0, 4),
                (9, 2, 5),
                (9, 4, 6),
                (2, 1, 1)
            ]
        );
        assert_eq!(went(&hits, &columns, at(5, 0), Step::Next), (9, 0, 4));
    }

    #[test]
    fn previous_goes_back_cell_by_cell() {
        let (hits, columns) = hits();
        let mut place = at(9, 4);
        let mut seen = Vec::new();
        for _ in 0..6 {
            let (position, column, index) = went(&hits, &columns, place, Step::Previous);
            seen.push((position, column, index));
            place = at(position, column);
        }
        assert_eq!(
            seen,
            [
                (9, 2, 5),
                (9, 0, 4),
                (5, 0, 3),
                (2, 3, 2),
                (2, 1, 1),
                (9, 4, 6)
            ]
        );
        assert_eq!(went(&hits, &columns, at(9, 1), Step::Previous), (9, 0, 4));
        assert_eq!(went(&hits, &columns, at(7, 0), Step::Previous), (5, 0, 3));
        assert_eq!(
            went(&hits, &columns, at(0, 0), Step::Previous),
            (9, 4, 6),
            "round"
        );
        assert_eq!(went(&hits, &columns, at(20, 0), Step::Previous), (9, 4, 6));
    }

    #[test]
    fn nothing_found() {
        let hits = Hits::default();
        assert_eq!(hits.total(), 0);
        assert_eq!(hits.step(at(0, 0), Step::Next, |_| vec![0]), None);
        // A row whose cells no longer match, as a stale count would say.
        let mut hits = Hits::default();
        hits.push(1, 1);
        assert_eq!(hits.step(at(0, 0), Step::Here, |_| vec![]), None);
        assert_eq!(hits.step(at(1, 0), Step::Next, |_| vec![]), None);
        assert_eq!(hits.step(at(1, 0), Step::Previous, |_| vec![]), None);
    }
}
