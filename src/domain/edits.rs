//! The edit overlay (FR-49): what the user changed, on top of the file,
//! which is never touched before saving. A cell is named by its row in the
//! file and its column, both from 0.
//!
//! A cell written is kept on its own. A block cleared (`Delete`, FR-33) is
//! kept whole, as the rows and the columns it covers, so that clearing a
//! column of 20 million rows costs no more than its rows' numbers.
//! Whichever came last wins: a cell written after a block was cleared over
//! it shows what was written, and a block cleared over it empties it again.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

/// A cell's content as written: the text shown, and its bytes in the file's
/// encoding, which every scan reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The text, as the grid shows it.
    pub text: String,
    /// The text in the file's encoding.
    pub bytes: Vec<u8>,
}

/// A cell written, with when: the number of the last block cleared before
/// it, so that only the blocks cleared since count against it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    seq: u64,
    written: Arc<Written>,
}

/// Rows of the file, as a block cleared covers them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowMask {
    /// The rows from `start` up to, not including, `end`.
    Span(Range<usize>),
    /// Any rows: bit `row - first` of `words` is set for each.
    Bits {
        /// The first row the bits count from.
        first: usize,
        /// One bit per row.
        words: Arc<[u64]>,
    },
}

impl RowMask {
    /// The rows `rows` gives, in any order: a span when they follow on from
    /// one another, bits otherwise.
    #[must_use]
    pub fn of(rows: impl Iterator<Item = usize> + Clone) -> Self {
        let Some((first, last, count)) = rows.clone().fold(None, |bounds, row| {
            Some(match bounds {
                None => (row, row, 1),
                Some((first, last, count)) => (row.min(first), row.max(last), count + 1),
            })
        }) else {
            return Self::Span(0..0);
        };
        if count == last - first + 1 {
            return Self::Span(first..last + 1);
        }
        let mut words = vec![0_u64; (last - first) / 64 + 1];
        for row in rows {
            let bit = row - first;
            words[bit / 64] |= 1 << (bit % 64);
        }
        Self::Bits {
            first,
            words: words.into(),
        }
    }

    /// Whether `row` is one of them.
    #[must_use]
    pub fn contains(&self, row: usize) -> bool {
        match self {
            Self::Span(span) => span.contains(&row),
            Self::Bits { first, words } => row.checked_sub(*first).is_some_and(|bit| {
                words
                    .get(bit / 64)
                    .is_some_and(|word| word & (1 << (bit % 64)) != 0)
            }),
        }
    }

    /// The first of them, if any.
    #[must_use]
    pub fn first(&self) -> Option<usize> {
        match self {
            Self::Span(span) => (!span.is_empty()).then_some(span.start),
            Self::Bits { first, words } => words
                .iter()
                .position(|&word| word != 0)
                .map(|index| first + index * 64 + words[index].trailing_zeros() as usize),
        }
    }
}

/// A block of cells cleared at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    seq: u64,
    rows: RowMask,
    columns: Range<usize>,
}

impl Block {
    /// Whether it covers the cell at `row` and `column`.
    fn covers(&self, row: usize, column: usize) -> bool {
        self.columns.contains(&column) && self.rows.contains(row)
    }

    /// The rows it covers.
    #[must_use]
    pub fn rows(&self) -> &RowMask {
        &self.rows
    }

    /// The columns it covers.
    #[must_use]
    pub fn columns(&self) -> Range<usize> {
        self.columns.clone()
    }
}

/// One change to the overlay, which can be taken back and made again
/// (FR-45).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A cell written: what it held in the overlay before, and after.
    Cell {
        /// Its row in the file.
        row: usize,
        /// Its column.
        column: usize,
        /// What the overlay held for it before, if anything.
        before: Option<Entry>,
        /// What it holds now.
        after: Entry,
    },
    /// A block cleared.
    Clear(Block),
}

/// The cells the user changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Edits {
    /// Cells written, by row, then by column.
    cells: BTreeMap<usize, BTreeMap<usize, Entry>>,
    /// Blocks cleared, oldest first.
    blocks: Vec<Block>,
    /// The count of blocks cleared so far: each one is numbered with the
    /// next, and a cell written takes the count as it stands.
    count: u64,
}

/// What a cleared cell holds.
const CLEARED: &Written = &Written {
    text: String::new(),
    bytes: Vec::new(),
};

impl Edits {
    /// Whether nothing was changed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.blocks.is_empty()
    }

    /// Writes `written` into the cell at `row` and `column`.
    pub fn write(&mut self, row: usize, column: usize, written: Written) -> Change {
        let change = Change::Cell {
            row,
            column,
            before: self
                .cells
                .get(&row)
                .and_then(|cells| cells.get(&column))
                .cloned(),
            after: Entry {
                seq: self.count,
                written: Arc::new(written),
            },
        };
        self.apply(&change);
        change
    }

    /// Clears the cells of `rows` in `columns`.
    pub fn clear(&mut self, rows: RowMask, columns: Range<usize>) -> Change {
        self.count += 1;
        let change = Change::Clear(Block {
            seq: self.count,
            rows,
            columns,
        });
        self.apply(&change);
        change
    }

    /// Makes `change` again, after [`Edits::revert`] took it back.
    pub fn apply(&mut self, change: &Change) {
        match change {
            Change::Cell {
                row, column, after, ..
            } => {
                self.cells
                    .entry(*row)
                    .or_default()
                    .insert(*column, after.clone());
            }
            Change::Clear(block) => self.blocks.push(block.clone()),
        }
    }

    /// Takes back `change`, the last one made.
    pub fn revert(&mut self, change: &Change) {
        match change {
            Change::Cell {
                row,
                column,
                before,
                ..
            } => {
                let cells = self.cells.entry(*row).or_default();
                if let Some(before) = before {
                    cells.insert(*column, before.clone());
                } else {
                    cells.remove(column);
                    if cells.is_empty() {
                        self.cells.remove(row);
                    }
                }
            }
            Change::Clear(_) => {
                self.blocks.pop();
            }
        }
    }

    /// Whether any cell of `row` was changed.
    #[must_use]
    pub fn touches(&self, row: usize) -> bool {
        self.cells.contains_key(&row) || self.blocks.iter().any(|block| block.rows.contains(row))
    }

    /// What the cell at `row` and `column` holds now, if it was changed.
    #[must_use]
    pub fn cell(&self, row: usize, column: usize) -> Option<&Written> {
        let entry = self.cells.get(&row).and_then(|cells| cells.get(&column));
        // Blocks cleared after the cell was written, newest first.
        let since = entry.map_or(0, |entry| entry.seq);
        let cleared = self
            .blocks
            .iter()
            .rev()
            .take_while(|block| block.seq > since)
            .any(|block| block.covers(row, column));
        if cleared {
            Some(CLEARED)
        } else {
            entry.map(|entry| &*entry.written)
        }
    }

    /// The fields of `row`, read as `fields` from the file, with its changes:
    /// cells written past its last field add fields, empty ones between. A
    /// row with none comes as it was read, with no copy made.
    #[must_use]
    pub fn fields<'a, I>(&'a self, row: usize, fields: I) -> Fields<'a, I>
    where
        I: Iterator<Item = &'a [u8]>,
    {
        if !self.touches(row) {
            return Fields::Read(fields);
        }
        let mut read: Vec<&[u8]> = fields.collect();
        let written = self
            .cells
            .get(&row)
            .and_then(|cells| cells.keys().next_back())
            .map_or(0, |last| last + 1);
        read.resize(read.len().max(written), &[]);
        for (column, field) in read.iter_mut().enumerate() {
            if let Some(cell) = self.cell(row, column) {
                *field = &cell.bytes;
            }
        }
        Fields::Changed(read.into_iter())
    }

    /// `cells`, the decoded fields of `row`, with its changes, as
    /// [`Edits::fields`] makes them.
    pub fn patch(&self, row: usize, cells: &mut Vec<String>) {
        if !self.touches(row) {
            return;
        }
        if let Some(last) = self
            .cells
            .get(&row)
            .and_then(|cells| cells.keys().next_back())
            && cells.len() <= *last
        {
            cells.resize(last + 1, String::new());
        }
        for (column, cell) in cells.iter_mut().enumerate() {
            if let Some(written) = self.cell(row, column) {
                cell.clone_from(&written.text);
            }
        }
    }
}

/// A row's fields, as [`Edits::fields`] gives them.
#[derive(Debug)]
pub enum Fields<'a, I> {
    /// The fields of a row with no changes, as read.
    Read(I),
    /// The fields of a changed row.
    Changed(std::vec::IntoIter<&'a [u8]>),
}

impl<'a, I: Iterator<Item = &'a [u8]>> Iterator for Fields<'a, I> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Read(fields) => fields.next(),
            Self::Changed(fields) => fields.next(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Written {
        Written {
            text: text.to_owned(),
            bytes: text.as_bytes().to_vec(),
        }
    }

    fn shown(edits: &Edits, row: usize, column: usize) -> Option<&str> {
        edits.cell(row, column).map(|written| written.text.as_str())
    }

    #[test]
    fn nothing_changed_at_first() {
        let edits = Edits::default();
        assert!(edits.is_empty());
        assert_eq!(shown(&edits, 0, 0), None);
        assert!(!edits.touches(0));
    }

    #[test]
    fn a_cell_written_holds_the_text() {
        let mut edits = Edits::default();
        edits.write(3, 1, text("new"));
        assert!(!edits.is_empty());
        assert_eq!(shown(&edits, 3, 1), Some("new"));
        assert_eq!(shown(&edits, 3, 0), None);
        assert_eq!(shown(&edits, 2, 1), None);
        assert!(edits.touches(3));
        assert!(!edits.touches(2));
        edits.write(3, 1, text("newer"));
        assert_eq!(shown(&edits, 3, 1), Some("newer"));
    }

    #[test]
    fn a_change_is_taken_back_and_made_again() {
        let mut edits = Edits::default();
        let first = edits.write(3, 1, text("one"));
        let second = edits.write(3, 1, text("two"));
        edits.revert(&second);
        assert_eq!(shown(&edits, 3, 1), Some("one"));
        edits.revert(&first);
        assert_eq!(shown(&edits, 3, 1), None);
        assert!(!edits.touches(3), "the row is no longer changed");
        assert!(edits.is_empty());
        edits.apply(&first);
        edits.apply(&second);
        assert_eq!(shown(&edits, 3, 1), Some("two"));
    }

    #[test]
    fn taking_back_one_cell_leaves_the_row_s_others() {
        let mut edits = Edits::default();
        edits.write(3, 0, text("a"));
        let second = edits.write(3, 1, text("b"));
        edits.revert(&second);
        assert!(edits.touches(3));
        assert_eq!(shown(&edits, 3, 0), Some("a"));
    }

    #[test]
    fn a_block_cleared_empties_its_cells_and_nothing_else() {
        let mut edits = Edits::default();
        edits.write(5, 1, text("kept"));
        edits.write(2, 1, text("gone"));
        let clear = edits.clear(RowMask::Span(1..4), 0..2);
        assert_eq!(shown(&edits, 1, 0), Some(""));
        assert_eq!(shown(&edits, 3, 1), Some(""));
        assert_eq!(shown(&edits, 2, 1), Some(""), "written before: cleared");
        assert_eq!(shown(&edits, 4, 0), None);
        assert_eq!(shown(&edits, 1, 2), None);
        assert_eq!(shown(&edits, 5, 1), Some("kept"));
        assert!(edits.touches(1));
        assert!(!edits.touches(4));
        edits.revert(&clear);
        assert_eq!(shown(&edits, 2, 1), Some("gone"));
        assert_eq!(shown(&edits, 1, 0), None);
        edits.apply(&clear);
        assert_eq!(shown(&edits, 2, 1), Some(""));
    }

    #[test]
    fn the_last_change_wins() {
        let mut edits = Edits::default();
        edits.clear(RowMask::Span(0..10), 0..1);
        edits.write(4, 0, text("after"));
        assert_eq!(shown(&edits, 4, 0), Some("after"));
        edits.clear(RowMask::Span(3..5), 0..1);
        assert_eq!(shown(&edits, 4, 0), Some(""));
        assert_eq!(shown(&edits, 6, 0), Some(""));
    }

    #[test]
    fn taking_back_a_block_leaves_the_ones_before() {
        let mut edits = Edits::default();
        edits.clear(RowMask::Span(0..2), 0..1);
        let second = edits.clear(RowMask::Span(5..6), 0..1);
        edits.revert(&second);
        assert_eq!(shown(&edits, 5, 0), None);
        assert_eq!(shown(&edits, 1, 0), Some(""));
        assert!(!edits.is_empty());
    }

    #[test]
    fn rows_that_follow_on_are_a_span() {
        assert_eq!(RowMask::of([4, 2, 3].into_iter()), RowMask::Span(2..5));
        assert_eq!(RowMask::of([7].into_iter()), RowMask::Span(7..8));
        assert_eq!(RowMask::of(std::iter::empty()), RowMask::Span(0..0));
    }

    #[test]
    fn other_rows_are_bits() {
        let rows = [130, 3, 70, 5];
        let set = RowMask::of(rows.into_iter());
        assert!(matches!(set, RowMask::Bits { first: 3, .. }));
        for row in 0..200 {
            assert_eq!(set.contains(row), rows.contains(&row), "{row}");
        }
        assert_eq!(set.first(), Some(3));
        // A span and bits holding the same rows say the same.
        let span = RowMask::Span(10..12);
        assert!(!span.contains(9) && span.contains(10) && span.contains(11) && !span.contains(12));
        assert_eq!(span.first(), Some(10));
        assert_eq!(RowMask::Span(4..4).first(), None);
    }

    #[test]
    fn the_first_of_bits_may_be_past_the_first_word() {
        let set = RowMask::Bits {
            first: 10,
            words: vec![0, 0b100].into(),
        };
        assert_eq!(set.first(), Some(10 + 64 + 2));
        let none = RowMask::Bits {
            first: 10,
            words: vec![0].into(),
        };
        assert_eq!(none.first(), None);
    }

    #[test]
    fn a_block_tells_what_it_covers() {
        let mut edits = Edits::default();
        let Change::Clear(block) = edits.clear(RowMask::Span(1..3), 2..4) else {
            panic!("a block");
        };
        assert_eq!(block.rows(), &RowMask::Span(1..3));
        assert_eq!(block.columns(), 2..4);
    }

    fn fields(edits: &Edits, row: usize, read: &[&str]) -> Vec<String> {
        edits
            .fields(row, read.iter().map(|field| field.as_bytes()))
            .map(|field| String::from_utf8(field.to_vec()).unwrap())
            .collect()
    }

    #[test]
    fn a_row_s_fields_with_its_changes() {
        let mut edits = Edits::default();
        assert_eq!(fields(&edits, 0, &["a", "b"]), ["a", "b"]);
        edits.write(0, 1, text("B"));
        assert_eq!(fields(&edits, 0, &["a", "b"]), ["a", "B"]);
        assert_eq!(fields(&edits, 1, &["a", "b"]), ["a", "b"]);
        // A cell past the row's last field makes the fields up to it.
        edits.write(0, 3, text("D"));
        assert_eq!(fields(&edits, 0, &["a"]), ["a", "B", "", "D"]);
        // A block cleared adds none.
        edits.clear(RowMask::Span(1..2), 0..5);
        assert_eq!(fields(&edits, 1, &["a", "b"]), ["", ""]);
    }

    #[test]
    fn a_row_s_text_with_its_changes() {
        let mut edits = Edits::default();
        let patched = |edits: &Edits, row, cells: &[&str]| {
            let mut cells: Vec<String> = cells.iter().map(|&cell| cell.to_owned()).collect();
            edits.patch(row, &mut cells);
            cells
        };
        assert_eq!(patched(&edits, 0, &["a", "b"]), ["a", "b"]);
        edits.write(0, 3, text("D"));
        assert_eq!(patched(&edits, 0, &["a"]), ["a", "", "", "D"]);
        assert_eq!(
            patched(&edits, 0, &["a", "b", "c", "d", "e"]),
            ["a", "b", "c", "D", "e"]
        );
        edits.clear(RowMask::Span(0..2), 1..2);
        assert_eq!(patched(&edits, 0, &["a", "b"]), ["a", "", "", "D"]);
        assert_eq!(patched(&edits, 1, &["a", "b"]), ["a", ""]);
        assert_eq!(patched(&edits, 2, &["a", "b"]), ["a", "b"]);
    }

    #[test]
    fn the_bytes_are_what_scans_read() {
        let mut edits = Edits::default();
        edits.write(
            0,
            0,
            Written {
                text: "é".to_owned(),
                bytes: vec![0xE9],
            },
        );
        let read: Vec<&[u8]> = edits.fields(0, std::iter::once(&b"x"[..])).collect();
        assert_eq!(read, [&[0xE9][..]]);
        assert!(matches!(
            edits.fields(1, std::iter::once(&b"x"[..])),
            Fields::Read(_)
        ));
    }
}
