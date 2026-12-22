//! The edit overlay (FR-49): what the user changed, on top of the file,
//! which is never touched before saving. A cell is named by its row in the
//! file and its column, both from 0.
//!
//! A cell written is kept on its own. A block cleared (`Delete`, FR-33), or
//! filled with one value pasted over it (FR-44), is kept whole, as the rows
//! and the columns it covers and what its cells hold, so that clearing a
//! column of 20 million rows costs no more than its rows' numbers.
//! Whichever came last wins: a cell written after a block was cleared over
//! it shows what was written, and a block cleared over it empties it again.
//!
//! Rows added, deleted and duplicated (FR-36) change the [`Layout`]: a cell
//! is named by its row's key, which never changes, not by its position. The
//! titles of the header (FR-35) are the cells of the row [`HEADER`].
//!
//! Columns added, deleted, duplicated and moved (FR-38, FR-39) change the
//! [`Order`] in the same way: a cell is named by its column's key, which
//! never changes, and every way of reading a row gives its fields in the
//! order of the columns now. Everything outside takes and gives columns by
//! their position.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use super::layout::{Layout, Moved};
use super::order::{Order, Slot};

/// The key of the header's row, whose cells are the column titles: past
/// every other row.
pub const HEADER: usize = usize::MAX;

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
    /// The rows of runs in order that neither overlap nor follow on, for rows
    /// too far apart for bits.
    Runs(Arc<[Range<usize>]>),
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
        if (last - first) / 64 > count {
            // Bits would mostly be empty words.
            return Self::runs(rows.map(|row| row..row + 1).collect());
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

    /// The rows of `runs`, in any order: a span when they make one.
    #[must_use]
    pub fn runs(mut runs: Vec<Range<usize>>) -> Self {
        runs.retain(|run| !run.is_empty());
        runs.sort_unstable_by_key(|run| run.start);
        let mut joined: Vec<Range<usize>> = Vec::with_capacity(runs.len());
        for run in runs {
            match joined.last_mut() {
                Some(last) if last.end >= run.start => last.end = last.end.max(run.end),
                _ => joined.push(run),
            }
        }
        match joined.as_slice() {
            [] => Self::Span(0..0),
            [one] => Self::Span(one.clone()),
            _ => Self::Runs(joined.into()),
        }
    }

    /// Whether `row` is one of them.
    #[must_use]
    pub fn contains(&self, row: usize) -> bool {
        match self {
            Self::Span(span) => span.contains(&row),
            Self::Runs(runs) => {
                let index = runs.partition_point(|run| run.end <= row);
                runs.get(index).is_some_and(|run| run.contains(&row))
            }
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
            Self::Runs(runs) => runs.first().map(|run| run.start),
            Self::Bits { first, words } => words
                .iter()
                .position(|&word| word != 0)
                .map(|index| first + index * 64 + words[index].trailing_zeros() as usize),
        }
    }
}

/// A block of cells cleared, or filled, at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    seq: u64,
    rows: RowMask,
    /// The keys of its columns.
    columns: Arc<[usize]>,
    /// What each of its cells holds: nothing, for a block cleared.
    holds: Arc<Written>,
}

impl Block {
    /// Whether it covers the cell at `row` in the column with key `key`.
    fn covers(&self, row: usize, key: usize) -> bool {
        self.columns.contains(&key) && self.rows.contains(row)
    }

    /// The rows it covers.
    #[must_use]
    pub fn rows(&self) -> &RowMask {
        &self.rows
    }

    /// The keys of the columns it covers.
    #[must_use]
    pub fn columns(&self) -> &[usize] {
        &self.columns
    }
}

/// A block that came to cover columns added as copies: its place among the
/// blocks, and the keys of its columns before and after.
pub type Widened = (usize, Arc<[usize]>, Arc<[usize]>);

/// One change to the overlay, which can be taken back and made again
/// (FR-45).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A cell written: what it held in the overlay before, and after.
    Cell {
        /// Its row in the file.
        row: usize,
        /// Its column's key.
        column: usize,
        /// What the overlay held for it before, if anything.
        before: Option<Entry>,
        /// What it holds now.
        after: Entry,
    },
    /// A block cleared or filled.
    Fill(Block),
    /// Rows added or deleted: the layout before and after, and the cells of
    /// the rows added, when they were copied from others.
    Rows {
        /// The rows added or deleted, and where they are shown.
        moved: Moved,
        /// The layout before.
        before: Layout,
        /// The layout after.
        after: Layout,
        /// The cells written in the rows added: (key, column's key, cell).
        cells: Vec<(usize, usize, Entry)>,
    },
    /// Columns added, deleted or moved: the order before and after, and
    /// what the columns added copied from others.
    Columns {
        /// The order before.
        before: Option<Order>,
        /// The order after.
        after: Order,
        /// The cells written in the columns added: (row, column's key, cell).
        cells: Vec<(usize, usize, Entry)>,
        /// The blocks that came to cover the columns added: each one's place
        /// among the blocks, and its columns' keys before and after.
        blocks: Vec<Widened>,
    },
    /// Changes made at once, which are taken back at once: the first first.
    Many(Vec<Change>),
}

/// The cells the user changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Edits {
    /// Cells written, by row, then by column.
    cells: BTreeMap<usize, BTreeMap<usize, Entry>>,
    /// Blocks cleared or filled, oldest first.
    blocks: Vec<Block>,
    /// The count of blocks cleared so far: each one is numbered with the
    /// next, and a cell written takes the count as it stands.
    count: u64,
    /// The rows, as arranged.
    layout: Layout,
    /// The columns, as arranged, once they were.
    order: Option<Order>,
}

impl Edits {
    /// Whether nothing was changed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
            && self.blocks.is_empty()
            && self.layout.is_plain()
            && self.order.is_none()
    }

    /// The columns, as arranged, once they were.
    #[must_use]
    pub fn order(&self) -> Option<&Order> {
        self.order.as_ref()
    }

    /// The key of the column at `position`.
    #[must_use]
    pub fn key(&self, position: usize) -> usize {
        self.order
            .as_ref()
            .map_or(position, |order| order.key(position))
    }

    /// Where the column with `key` is, if it is still there.
    #[must_use]
    pub fn position(&self, key: usize) -> Option<usize> {
        match &self.order {
            Some(order) => order.position(key),
            None => Some(key),
        }
    }

    /// The field of the file the column at `position` reads, if any.
    #[must_use]
    pub fn source(&self, position: usize) -> Option<usize> {
        self.order
            .as_ref()
            .map_or(Some(position), |order| order.source(position))
    }

    /// How many columns there are, for a file whose longest row has
    /// `columns` fields.
    #[must_use]
    pub fn columns(&self, columns: usize) -> usize {
        self.order
            .as_ref()
            .map_or(columns, |order| order.len(columns))
    }

    /// Adds `count` empty columns at `position` (FR-38), in a file of
    /// `width` columns whose rows with every column of the header have
    /// `full` fields.
    pub fn insert_columns(
        &mut self,
        position: usize,
        count: usize,
        (width, full): (usize, usize),
    ) -> Change {
        let before = self.order.clone();
        let mut after = before.clone().unwrap_or_else(|| Order::new(width, full));
        after.insert(position, count);
        self.arranged(before, after, Vec::new(), Vec::new())
    }

    /// Deletes the columns at `positions` (FR-38). Their cells are kept,
    /// for undo to bring them back.
    pub fn delete_columns(&mut self, positions: &[usize], (width, full): (usize, usize)) -> Change {
        let before = self.order.clone();
        let mut after = before.clone().unwrap_or_else(|| Order::new(width, full));
        after.delete(positions);
        self.arranged(before, after, Vec::new(), Vec::new())
    }

    /// Moves the columns at `positions`, in their order, before the column
    /// now at `to` (FR-39).
    pub fn move_columns(
        &mut self,
        positions: &[usize],
        to: usize,
        (width, full): (usize, usize),
    ) -> Change {
        let before = self.order.clone();
        let mut after = before.clone().unwrap_or_else(|| Order::new(width, full));
        after.r#move(positions, to);
        self.arranged(before, after, Vec::new(), Vec::new())
    }

    /// Adds, at `at`, a copy of each column at `positions`, with its
    /// changes and its title (FR-38).
    pub fn duplicate_columns(
        &mut self,
        positions: &[usize],
        at: usize,
        (width, full): (usize, usize),
    ) -> Change {
        let before = self.order.clone();
        let mut after = before.clone().unwrap_or_else(|| Order::new(width, full));
        let keys: Vec<usize> = positions
            .iter()
            .map(|&position| after.key(position))
            .collect();
        let copies = after.copy(at, &keys);
        let copy_of = |key: usize| -> Vec<usize> {
            keys.iter()
                .zip(&copies)
                .filter(|(each, _)| **each == key)
                .map(|(_, &copy)| copy)
                .collect()
        };
        let cells = self
            .cells
            .iter()
            .flat_map(|(&row, entries)| {
                entries.iter().flat_map(move |(&key, entry)| {
                    copy_of(key)
                        .into_iter()
                        .map(move |copy| (row, copy, entry.clone()))
                })
            })
            .collect();
        let blocks = self
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(index, block)| {
                let added: Vec<usize> =
                    block.columns.iter().flat_map(|&key| copy_of(key)).collect();
                (!added.is_empty()).then(|| {
                    let after: Arc<[usize]> = block.columns.iter().copied().chain(added).collect();
                    (index, Arc::clone(&block.columns), after)
                })
            })
            .collect();
        self.arranged(before, after, cells, blocks)
    }

    fn arranged(
        &mut self,
        before: Option<Order>,
        after: Order,
        cells: Vec<(usize, usize, Entry)>,
        blocks: Vec<Widened>,
    ) -> Change {
        let change = Change::Columns {
            before,
            after,
            cells,
            blocks,
        };
        self.apply(&change);
        change
    }

    /// The rows, as arranged.
    #[must_use]
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Adds `count` empty rows at `position`, before the row there, shown
    /// at `index` among the rows shown.
    pub fn insert(&mut self, position: usize, count: usize, index: usize) -> Change {
        self.copy_in(position, index, vec![Vec::new(); count])
    }

    /// Adds rows at `position`, before the row there, shown at `index`
    /// among the rows shown, holding `rows`: the cells of each, from the
    /// first column. Empty cells are not kept.
    pub fn insert_rows(
        &mut self,
        position: usize,
        rows: Vec<Vec<Written>>,
        index: usize,
    ) -> Change {
        self.copy_in(position, index, rows)
    }

    fn copy_in(&mut self, position: usize, index: usize, rows: Vec<Vec<Written>>) -> Change {
        let before = self.layout.clone();
        let mut after = before.clone();
        let count = rows.len();
        let keys = after.insert(position, count);
        let seq = self.count;
        let order = self.order.as_ref();
        let key_of = move |column| order.map_or(column, |order| order.key(column));
        let cells = keys
            .zip(rows)
            .flat_map(|(key, row)| {
                row.into_iter()
                    .enumerate()
                    // An empty cell is no change: text in any encoding has bytes.
                    .filter(|(_, written)| !written.text.is_empty())
                    .map(move |(column, written)| {
                        let entry = Entry {
                            seq,
                            written: Arc::new(written),
                        };
                        (key, key_of(column), entry)
                    })
            })
            .collect();
        let change = Change::Rows {
            moved: Moved {
                added: true,
                index,
                runs: std::iter::once(position..position + count).collect(),
            },
            before,
            after,
            cells,
        };
        self.apply(&change);
        change
    }

    /// Deletes the rows at the positions of `runs`, which are shown from
    /// `index` on in the order of the runs.
    pub fn delete(&mut self, runs: Vec<Range<usize>>, index: usize) -> Change {
        let moved = Moved {
            added: false,
            index,
            runs,
        };
        let before = self.layout.clone();
        let mut after = before.clone();
        after.delete(moved.gone().runs());
        let change = Change::Rows {
            moved,
            before,
            after,
            cells: Vec::new(),
        };
        self.apply(&change);
        change
    }

    /// Writes `written` into the cell at `row` and `column`.
    pub fn write(&mut self, row: usize, column: usize, written: Written) -> Change {
        let column = self.key(column);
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

    /// Clears the cells of `rows` in `columns`, by position.
    pub fn clear(&mut self, rows: RowMask, columns: impl IntoIterator<Item = usize>) -> Change {
        self.fill(
            rows,
            columns,
            Written {
                text: String::new(),
                bytes: Vec::new(),
            },
        )
    }

    /// Writes `written` into every cell of `rows` in `columns`, by position.
    pub fn fill(
        &mut self,
        rows: RowMask,
        columns: impl IntoIterator<Item = usize>,
        written: Written,
    ) -> Change {
        self.count += 1;
        let change = Change::Fill(Block {
            seq: self.count,
            rows,
            columns: columns.into_iter().map(|column| self.key(column)).collect(),
            holds: Arc::new(written),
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
            Change::Fill(block) => self.blocks.push(block.clone()),
            Change::Rows { after, cells, .. } => {
                self.layout.clone_from(after);
                for (key, column, entry) in cells {
                    self.cells
                        .entry(*key)
                        .or_default()
                        .insert(*column, entry.clone());
                }
            }
            Change::Columns {
                after,
                cells,
                blocks,
                ..
            } => {
                self.order = Some(after.clone());
                for (row, key, entry) in cells {
                    self.cells
                        .entry(*row)
                        .or_default()
                        .insert(*key, entry.clone());
                }
                for (index, _, after) in blocks {
                    self.blocks[*index].columns = Arc::clone(after);
                }
            }
            Change::Many(changes) => {
                for change in changes {
                    self.apply(change);
                }
            }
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
            Change::Fill(_) => {
                self.blocks.pop();
            }
            Change::Rows { before, cells, .. } => {
                self.layout.clone_from(before);
                for (key, _, _) in cells {
                    self.cells.remove(key);
                }
            }
            Change::Columns {
                before,
                cells,
                blocks,
                ..
            } => {
                self.order.clone_from(before);
                for (row, key, _) in cells {
                    if let Some(entries) = self.cells.get_mut(row) {
                        entries.remove(key);
                        if entries.is_empty() {
                            self.cells.remove(row);
                        }
                    }
                }
                for (index, before, _) in blocks {
                    self.blocks[*index].columns = Arc::clone(before);
                }
            }
            Change::Many(changes) => {
                for change in changes.iter().rev() {
                    self.revert(change);
                }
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
        self.cell_at(row, self.key(column))
    }

    /// What the cell at `row`, in the column with key `key`, holds now, if
    /// it was changed.
    fn cell_at(&self, row: usize, key: usize) -> Option<&Written> {
        let column = key;
        let entry = self.cells.get(&row).and_then(|cells| cells.get(&column));
        // Blocks cleared or filled after the cell was written, newest first.
        let since = entry.map_or(0, |entry| entry.seq);
        self.blocks
            .iter()
            .rev()
            .take_while(|block| block.seq > since)
            .find(|block| block.covers(row, column))
            .map_or_else(
                || entry.map(|entry| &*entry.written),
                |block| Some(&*block.holds),
            )
    }

    /// The fields of `row`, read as `fields` from the file, with its changes:
    /// cells written past its last field add fields, empty ones between. A
    /// row with none comes as it was read, with no copy made.
    #[must_use]
    pub fn fields<'a, I>(&'a self, row: usize, fields: I) -> Fields<'a, I>
    where
        I: Iterator<Item = &'a [u8]>,
    {
        if self.order.is_none() && !self.touches(row) {
            return Fields::Read(fields);
        }
        let read: Vec<&[u8]> = fields.collect();
        if let Some(slots) = self.slots(row, read.len()) {
            let arranged: Vec<&[u8]> = slots
                .into_iter()
                .map(|slot| match self.cell_at(row, slot.key) {
                    Some(cell) => cell.bytes.as_slice(),
                    None => slot
                        .field
                        .and_then(|field| read.get(field))
                        .copied()
                        .unwrap_or_default(),
                })
                .collect();
            return Fields::Changed(arranged.into_iter());
        }
        let mut read = read;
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
        if let Some(slots) = self.slots(row, cells.len()) {
            let read = std::mem::take(cells);
            *cells = slots
                .into_iter()
                .map(|slot| match self.cell_at(row, slot.key) {
                    Some(cell) => cell.text.clone(),
                    None => slot
                        .field
                        .and_then(|field| read.get(field))
                        .cloned()
                        .unwrap_or_default(),
                })
                .collect();
            return;
        }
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

impl Edits {
    /// Where each field of `row`, of `fields` fields in the file, comes
    /// from, once the columns were arranged.
    fn slots(&self, row: usize, fields: usize) -> Option<Vec<Slot>> {
        let order = self.order.as_ref()?;
        let written = self.cells.get(&row);
        // Cells written past the row's last field, in columns of the file
        // past those arranged, add fields as they do in a file as it is.
        let reach = written
            .and_then(|cells| cells.range(..super::order::ADDED).next_back())
            .map_or(fields, |(&last, _)| fields.max(last + 1));
        Some(order.slots(fields, reach, |key| self.cell_at(row, key).is_some()))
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

    /// The fields of `row`, read from `file`, as the overlay gives them.
    fn row(edits: &Edits, row: usize, file: &[&str]) -> Vec<String> {
        let read = edits
            .fields(row, file.iter().map(|field| field.as_bytes()))
            .map(|field| String::from_utf8_lossy(field).into_owned())
            .collect::<Vec<_>>();
        let mut patched: Vec<String> = file.iter().map(|&field| field.to_owned()).collect();
        edits.patch(row, &mut patched);
        assert_eq!(read, patched, "fields and patch agree");
        read
    }

    const FILE: (usize, usize) = (3, 3);

    #[test]
    fn columns_inserted_come_empty_in_every_full_row() {
        let mut edits = Edits::default();
        let change = edits.insert_columns(1, 2, FILE);
        assert!(!edits.is_empty());
        assert_eq!(edits.columns(3), 5);
        assert_eq!(row(&edits, 0, &["a", "b", "c"]), ["a", "", "", "b", "c"]);
        assert_eq!(row(&edits, 1, &["a"]), ["a"], "a short row stays short");
        assert_eq!(edits.source(1), None);
        assert_eq!(edits.source(3), Some(1));
        assert_eq!(edits.position(1), Some(3));
        edits.write(0, 2, text("new"));
        assert_eq!(row(&edits, 0, &["a", "b", "c"]), ["a", "", "new", "b", "c"]);
        assert_eq!(row(&edits, 1, &["a"]), ["a"]);
        edits.write(1, 2, text("x"));
        assert_eq!(
            row(&edits, 1, &["a"]),
            ["a", "", "x"],
            "written, so it is kept"
        );
        let mut back = edits.clone();
        back.revert(&change);
        assert_eq!(back.order(), None);
    }

    #[test]
    fn columns_deleted_come_back_with_their_changes_on_undo() {
        let mut edits = Edits::default();
        edits.write(0, 1, text("B"));
        edits.write(HEADER, 1, text("Second"));
        let change = edits.delete_columns(&[1], FILE);
        assert_eq!(edits.columns(3), 2);
        assert_eq!(row(&edits, 0, &["a", "b", "c"]), ["a", "c"]);
        assert_eq!(row(&edits, HEADER, &["x", "y", "z"]), ["x", "z"]);
        assert_eq!(
            shown(&edits, 0, 1),
            None,
            "the column now there is the third"
        );
        edits.revert(&change);
        assert_eq!(edits.order(), None);
        assert_eq!(row(&edits, 0, &["a", "b", "c"]), ["a", "B", "c"]);
        assert_eq!(row(&edits, HEADER, &["x", "y", "z"]), ["x", "Second", "z"]);
        edits.apply(&change);
        assert_eq!(row(&edits, 0, &["a", "b", "c"]), ["a", "c"]);
    }

    #[test]
    fn columns_moved_carry_their_cells() {
        let mut edits = Edits::default();
        edits.write(0, 0, text("A"));
        edits.clear(RowMask::Span(0..2), 2..3);
        edits.move_columns(&[0], 3, FILE);
        assert_eq!(row(&edits, 0, &["a", "b", "c"]), ["b", "", "A"]);
        assert_eq!(row(&edits, 5, &["a", "b", "c"]), ["b", "c", "a"]);
        assert_eq!(shown(&edits, 0, 2), Some("A"));
        assert_eq!(edits.key(2), 0);
        // Written where the column is now.
        edits.write(5, 2, text("moved"));
        assert_eq!(row(&edits, 5, &["a", "b", "c"]), ["b", "c", "moved"]);
        edits.fill(RowMask::Span(5..6), 0..1, text("filled"));
        assert_eq!(row(&edits, 5, &["a", "b", "c"]), ["filled", "c", "moved"]);
    }

    #[test]
    fn a_column_duplicated_copies_its_cells_blocks_and_title() {
        let mut edits = Edits::default();
        edits.write(0, 0, text("one"));
        edits.write(HEADER, 0, text("Name"));
        edits.clear(RowMask::Span(1..2), 0..1);
        edits.write(1, 0, text("after"));
        edits.clear(RowMask::Span(2..3), 0..2);
        let change = edits.duplicate_columns(&[0], 1, FILE);
        assert_eq!(edits.columns(3), 4);
        assert_eq!(
            row(&edits, HEADER, &["n", "m", "o"]),
            ["Name", "Name", "m", "o"]
        );
        assert_eq!(row(&edits, 0, &["a", "b", "c"]), ["one", "one", "b", "c"]);
        assert_eq!(
            row(&edits, 1, &["a", "b", "c"]),
            ["after", "after", "b", "c"]
        );
        assert_eq!(row(&edits, 2, &["a", "b", "c"]), ["", "", "", "c"]);
        assert_eq!(
            row(&edits, 3, &["a", "b", "c"]),
            ["a", "a", "b", "c"],
            "the file's"
        );
        // The copy and the column copied change apart from then on.
        edits.write(3, 1, text("copy"));
        assert_eq!(row(&edits, 3, &["a", "b", "c"]), ["a", "copy", "b", "c"]);
        let mut back = edits.clone();
        back.revert(&change);
        assert_eq!(back.order(), None);
        assert_eq!(row(&back, 2, &["a", "b", "c"]), ["", "", "c"]);
        assert_eq!(row(&back, 0, &["a", "b", "c"]), ["one", "b", "c"]);
        assert_eq!(
            back.blocks.last().map(|block| block.columns().len()),
            Some(2)
        );
    }

    #[test]
    fn a_row_longer_than_the_rest_keeps_its_fields_at_the_end() {
        let mut edits = Edits::default();
        edits.move_columns(&[2], 0, FILE);
        assert_eq!(edits.columns(4), 4);
        assert_eq!(row(&edits, 0, &["a", "b", "c", "d"]), ["c", "a", "b", "d"]);
        edits.write(1, 4, text("far"));
        assert_eq!(row(&edits, 1, &["a", "b", "c"]), ["c", "a", "b", "", "far"]);
    }

    #[test]
    fn rows_added_once_columns_moved_hold_their_cells_where_put() {
        let mut edits = Edits::default();
        edits.move_columns(&[0], 3, FILE);
        let added = edits.layout().len(10);
        edits.insert_rows(10, vec![vec![text("x"), text(""), text("z")]], 10);
        let key = crate::domain::layout::ADDED;
        assert_eq!(edits.layout().len(10), added + 1);
        assert_eq!(row(&edits, key, &[]), ["x", "", "z"]);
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
    fn a_block_filled_holds_its_value() {
        let mut edits = Edits::default();
        edits.fill(RowMask::Span(0..3), 1..2, text("x"));
        assert_eq!(shown(&edits, 2, 1), Some("x"));
        assert_eq!(shown(&edits, 3, 1), None);
        edits.clear(RowMask::Span(1..2), 0..2);
        assert_eq!(shown(&edits, 1, 1), Some(""), "the newest block wins");
        assert_eq!(shown(&edits, 0, 1), Some("x"));
    }

    #[test]
    fn rows_far_apart_are_runs() {
        let set = RowMask::of([2, 3, 5_000, crate::domain::layout::ADDED].into_iter());
        assert!(matches!(set, RowMask::Runs(_)));
        for row in [2, 3, 5_000, crate::domain::layout::ADDED] {
            assert!(set.contains(row), "{row}");
        }
        for row in [0, 1, 4, 4_999, 5_001, crate::domain::layout::ADDED + 1] {
            assert!(!set.contains(row), "{row}");
        }
        assert_eq!(set.first(), Some(2));
        assert_eq!(
            RowMask::runs(vec![4..6, 0..0, 1..2, 5..9]),
            RowMask::Runs(vec![1..2, 4..9].into())
        );
        assert_eq!(RowMask::runs(vec![3..4, 4..6]), RowMask::Span(3..6));
        assert_eq!(RowMask::runs(Vec::new()), RowMask::Span(0..0));
    }

    #[test]
    fn rows_added_and_deleted_are_taken_back() {
        let mut edits = Edits::default();
        edits.write(1, 0, text("kept"));
        let added = edits.insert_rows(1, vec![vec![text("a"), text("")], vec![]], 1);
        assert_eq!(edits.layout().len(3), 5);
        let key = edits.layout().key(1);
        assert_eq!(shown(&edits, key, 0), Some("a"));
        assert_eq!(shown(&edits, key, 1), None, "empty cells are not kept");
        assert!(!edits.is_empty());
        let deleted = edits.delete(vec![0..1, 3..4], 0);
        assert_eq!(edits.layout().len(3), 3);
        edits.revert(&deleted);
        edits.revert(&added);
        assert!(edits.layout().is_plain());
        assert_eq!(shown(&edits, key, 0), None);
        assert_eq!(shown(&edits, 1, 0), Some("kept"));
        edits.apply(&added);
        assert_eq!(shown(&edits, key, 0), Some("a"));
        let Change::Rows { moved, .. } = edits.insert(0, 2, 7) else {
            panic!("rows");
        };
        assert_eq!(
            moved,
            Moved {
                added: true,
                index: 7,
                runs: std::iter::once(0..2).collect()
            }
        );
    }

    #[test]
    fn many_changes_go_and_come_back_together() {
        let mut edits = Edits::default();
        let first = edits.write(0, 0, text("a"));
        let second = edits.write(0, 0, text("b"));
        let both = Change::Many(vec![first, second]);
        edits.revert(&both);
        assert_eq!(shown(&edits, 0, 0), None);
        edits.apply(&both);
        assert_eq!(shown(&edits, 0, 0), Some("b"));
    }

    #[test]
    fn the_titles_are_the_header_s_cells() {
        let mut edits = Edits::default();
        edits.write(HEADER, 1, text("name"));
        edits.clear(RowMask::Span(0..usize::MAX), 0..3);
        assert_eq!(
            shown(&edits, HEADER, 1),
            Some("name"),
            "no block reaches the header"
        );
    }

    #[test]
    fn rows_that_follow_on_are_a_span() {
        assert_eq!(RowMask::of([4, 2, 3].into_iter()), RowMask::Span(2..5));
        assert_eq!(RowMask::of([7].into_iter()), RowMask::Span(7..8));
        assert_eq!(RowMask::of(std::iter::empty()), RowMask::Span(0..0));
    }

    #[test]
    fn bits_pay_for_rows_close_enough() {
        let bits = |rows: [usize; 2]| matches!(RowMask::of(rows.into_iter()), RowMask::Bits { .. });
        // Two words of bits for two rows still pay; three do not.
        assert!(bits([0, 128]));
        assert!(bits([1_000, 1_128]), "counted from the first row");
        assert!(!bits([1_000, 1_192]));
        let runs = RowMask::of([1_000, 1_192].into_iter());
        assert_eq!(runs, RowMask::runs(vec![1_000..1_001, 1_192..1_193]));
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
        let Change::Fill(block) = edits.clear(RowMask::Span(1..3), 2..4) else {
            panic!("a block");
        };
        assert_eq!(block.rows(), &RowMask::Span(1..3));
        assert_eq!(block.columns(), [2, 3]);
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
