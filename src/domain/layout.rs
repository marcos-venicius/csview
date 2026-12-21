//! The rows of a file as the user arranged them (FR-36): which rows of the
//! file are still there, in their order, and where the rows added sit
//! among them. The file is never touched before saving.
//!
//! A row is named by a key that never changes: a row of the file by its
//! number in the file (from 0, the header left out), a row added by a
//! number from [`ADDED`] on. A row's position is where it is now, from 0,
//! and changes as rows are added or deleted before it.
//!
//! The layout keeps only what changed: pieces of rows, then every row of
//! the file from [`Layout::rest`] on, as the file has them. A file not
//! changed has no pieces, and costs nothing however large.

use std::ops::Range;

/// The first key of the rows added: past any row of a file.
pub const ADDED: usize = 1 << 62;

/// Consecutive rows, by key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// Rows of the file.
    File(Range<usize>),
    /// Rows added.
    Added(Range<usize>),
}

impl Piece {
    /// The keys of its rows.
    #[must_use]
    pub fn keys(&self) -> Range<usize> {
        match self {
            Self::File(keys) | Self::Added(keys) => keys.clone(),
        }
    }

    fn len(&self) -> usize {
        self.keys().len()
    }

    /// The piece without its first `from` rows, nor those from `to` on.
    fn part(&self, from: usize, to: usize) -> Self {
        let keys = self.keys();
        let keys = keys.start + from..keys.start + to;
        match self {
            Self::File(_) => Self::File(keys),
            Self::Added(_) => Self::Added(keys),
        }
    }
}

/// The rows, as arranged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    /// The first rows, as arranged.
    pieces: Vec<Piece>,
    /// The position just past each piece.
    ends: Vec<usize>,
    /// The row of the file the rest starts at: every row of the file from
    /// it on follows the pieces, in order.
    rest: usize,
    /// How many rows were ever added: the next one is `ADDED + added`.
    added: usize,
}

impl Layout {
    /// Whether the rows are those of the file, as it has them.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.pieces.is_empty()
    }

    /// The row of the file the rest starts at.
    #[must_use]
    pub const fn rest(&self) -> usize {
        self.rest
    }

    /// The pieces, before the rest.
    #[must_use]
    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// How many rows the pieces hold.
    fn arranged(&self) -> usize {
        self.ends.last().copied().unwrap_or(0)
    }

    /// Whether `key` names a row added after this layout was taken: one it
    /// has never held.
    #[must_use]
    pub const fn is_newer(&self, key: usize) -> bool {
        key >= ADDED + self.added
    }

    /// How many rows there are, when the file has `file_rows`.
    #[must_use]
    pub fn len(&self, file_rows: usize) -> usize {
        self.arranged() + file_rows.saturating_sub(self.rest)
    }

    /// The key of the row at `position`; past the pieces, a row of the file,
    /// which may be past its end.
    #[must_use]
    pub fn key(&self, position: usize) -> usize {
        let index = self.ends.partition_point(|&end| end <= position);
        match self.pieces.get(index) {
            Some(piece) => piece.keys().start + position - self.start_of(index),
            None => self.rest + position - self.arranged(),
        }
    }

    /// The position of the row named `key`, if it is there.
    #[must_use]
    pub fn position(&self, key: usize) -> Option<usize> {
        for (index, piece) in self.pieces.iter().enumerate() {
            let keys = piece.keys();
            if keys.contains(&key) {
                return Some(self.start_of(index) + key - keys.start);
            }
        }
        (self.rest..ADDED)
            .contains(&key)
            .then(|| self.arranged() + key - self.rest)
    }

    /// The position the piece at `index` starts at.
    fn start_of(&self, index: usize) -> usize {
        index.checked_sub(1).map_or(0, |before| self.ends[before])
    }

    /// Adds `count` empty rows at `position`, before the row there, and
    /// gives their keys.
    pub fn insert(&mut self, position: usize, count: usize) -> Range<usize> {
        let keys = ADDED + self.added..ADDED + self.added + count;
        self.added += count;
        let mut pieces = Vec::with_capacity(self.pieces.len() + 2);
        let mut start = 0;
        let mut placed = false;
        for piece in self.pieces.drain(..) {
            let len = piece.len();
            if !placed && position < start + len {
                // `set` leaves out a part with no rows.
                let cut = position - start;
                pieces.push(piece.part(0, cut));
                pieces.push(Piece::Added(keys.clone()));
                pieces.push(piece.part(cut, len));
                placed = true;
            } else {
                pieces.push(piece);
            }
            start += len;
        }
        if !placed {
            // In the rest: the rows of the file before it are arranged too.
            let through = self.rest + position - start;
            pieces.push(Piece::File(self.rest..through));
            pieces.push(Piece::Added(keys.clone()));
            self.rest = through;
        }
        self.set(pieces);
        keys
    }

    /// Deletes the rows at `positions`, runs of positions in order that do
    /// not overlap, each one within the rows there are.
    pub fn delete(&mut self, positions: &[Range<usize>]) {
        let Some(last) = positions.last() else {
            return;
        };
        // The rows of the file up to the last one deleted are arranged: none
        // when it is among those already, and `set` leaves the piece out.
        let through = self.rest + last.end.saturating_sub(self.arranged());
        self.pieces.push(Piece::File(self.rest..through));
        self.rest = through;
        let mut pieces = Vec::with_capacity(self.pieces.len() + positions.len());
        let mut runs = positions.iter().peekable();
        let mut start = 0;
        for piece in self.pieces.drain(..) {
            let len = piece.len();
            let end = start + len;
            // What is left of the piece, from `kept` on.
            let mut kept = 0;
            while let Some(run) = runs.peek() {
                if run.start >= end {
                    break;
                }
                let from = run.start.max(start) - start;
                let to = run.end.min(end) - start;
                // What is kept before the run; none when it starts there.
                pieces.push(piece.part(kept, from.max(kept)));
                kept = kept.max(to);
                if run.end > end {
                    break;
                }
                runs.next();
            }
            pieces.push(piece.part(kept, len));
            start = end;
        }
        self.set(pieces);
    }

    /// Puts `pieces` in place, joining the ones that follow on and leaving
    /// out what the rest already says.
    fn set(&mut self, pieces: Vec<Piece>) {
        let mut joined: Vec<Piece> = Vec::with_capacity(pieces.len());
        for piece in pieces {
            if piece.len() == 0 {
                continue;
            }
            match (joined.last_mut(), &piece) {
                (Some(Piece::File(last)), Piece::File(next))
                | (Some(Piece::Added(last)), Piece::Added(next))
                    if last.end == next.start =>
                {
                    last.end = next.end;
                }
                _ => joined.push(piece),
            }
        }
        while let Some(Piece::File(last)) = joined.last()
            && last.end == self.rest
        {
            self.rest = last.start;
            joined.pop();
        }
        self.ends = joined
            .iter()
            .scan(0, |end, piece| {
                *end += piece.len();
                Some(*end)
            })
            .collect();
        self.pieces = joined;
    }

    /// The keys of the rows at `positions`, in runs of keys that follow on,
    /// in the order of the positions.
    #[must_use]
    pub fn keys(&self, positions: Range<usize>) -> Vec<Range<usize>> {
        let mut keys = Vec::new();
        let mut position = positions.start;
        while position < positions.end {
            let index = self.ends.partition_point(|&end| end <= position);
            let end = self
                .ends
                .get(index)
                .map_or(positions.end, |&end| end.min(positions.end));
            let first = self.key(position);
            if index >= self.pieces.len() {
                // The rest of the file, up to the end asked for at most.
                keys.push(first..first.saturating_add(end - position).min(ADDED));
                break;
            }
            keys.push(first..first + end - position);
            position = end;
        }
        keys
    }
}

/// Rows added or deleted, as they moved the rows shown (FR-36, FR-37):
/// the positions of the rows, in the order they are or were shown, and
/// where among the rows shown they are or were, from the first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    /// Whether the rows were added; deleted otherwise.
    pub added: bool,
    /// Where the first of them is shown, or was.
    pub index: usize,
    /// Their positions, in runs in the order shown: as they are once
    /// added, as they were before being deleted.
    pub runs: Vec<Range<usize>>,
}

impl Moved {
    /// The same rows, moved back: rows added deleted, rows deleted added.
    #[must_use]
    pub fn back(&self) -> Self {
        Self {
            added: !self.added,
            ..self.clone()
        }
    }

    /// The positions, in the order shown.
    pub fn positions(&self) -> impl Iterator<Item = usize> + '_ {
        self.runs.iter().flat_map(Clone::clone)
    }

    /// The first position.
    #[must_use]
    pub fn first(&self) -> Option<usize> {
        self.positions().min()
    }

    /// Where a row at position `position` before the move is after it, if
    /// it is still there. A row added has no position before.
    #[must_use]
    pub fn shift(&self, gone: &Gone, position: usize) -> Option<usize> {
        if self.added {
            Some(gone.before(position))
        } else {
            gone.after(position)
        }
    }

    /// The positions moved, in order.
    #[must_use]
    pub fn gone(&self) -> Gone {
        Gone::new(&self.runs)
    }
}

/// Positions taken out, in order, to tell where the others go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gone {
    runs: Vec<Range<usize>>,
    /// How many positions the runs before each one take out.
    before: Vec<usize>,
}

impl Gone {
    /// The positions of `runs`, in any order.
    #[must_use]
    pub fn new(runs: &[Range<usize>]) -> Self {
        let mut sorted: Vec<Range<usize>> =
            runs.iter().filter(|run| !run.is_empty()).cloned().collect();
        sorted.sort_unstable_by_key(|run| run.start);
        let mut joined: Vec<Range<usize>> = Vec::with_capacity(sorted.len());
        for run in sorted {
            match joined.last_mut() {
                Some(last) if last.end >= run.start => last.end = last.end.max(run.end),
                _ => joined.push(run),
            }
        }
        let before = joined
            .iter()
            .scan(0, |taken, run| {
                let before = *taken;
                *taken += run.len();
                Some(before)
            })
            .collect();
        Self {
            runs: joined,
            before,
        }
    }

    /// The positions, in runs in order that neither overlap nor touch.
    #[must_use]
    pub fn runs(&self) -> &[Range<usize>] {
        &self.runs
    }

    /// Where `position` goes once the positions are taken out; `None` when
    /// it is one of them.
    #[must_use]
    pub fn after(&self, position: usize) -> Option<usize> {
        let index = self.runs.partition_point(|run| run.end <= position);
        match self.runs.get(index) {
            Some(run) if run.contains(&position) => None,
            _ => Some(position - self.taken(index)),
        }
    }

    /// Where `position`, of a row left once the positions were taken out,
    /// was before: the inverse of [`Gone::after`].
    #[must_use]
    pub fn before(&self, position: usize) -> usize {
        let index = self
            .runs
            .iter()
            .zip(&self.before)
            .take_while(|(run, before)| run.start - **before <= position)
            .count();
        position + self.taken(index)
    }

    /// How many positions the runs before the one at `index` take out.
    fn taken(&self, index: usize) -> usize {
        self.before.get(index).copied().unwrap_or_else(|| {
            self.runs
                .last()
                .map_or(0, |last| self.before[self.runs.len() - 1] + last.len())
        })
    }
}

/// `order`, positions in the order shown, as `moved` leaves it: the rows
/// deleted left out, the rows added put in at their place, and the other
/// positions moved as the rows before them came or went.
#[must_use]
pub fn reorder(order: &[u32], moved: &Moved) -> Vec<u32> {
    let gone = moved.gone();
    let mut shifted: Vec<u32> = order
        .iter()
        .filter_map(|&position| {
            let position = moved.shift(&gone, position as usize)?;
            u32::try_from(position).ok()
        })
        .collect();
    if moved.added {
        let index = moved.index.min(shifted.len());
        let added: Vec<u32> = moved
            .positions()
            .filter_map(|position| u32::try_from(position).ok())
            .collect();
        shifted.splice(index..index, added);
    }
    shifted
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys of the first `count` rows, file rows as their numbers and
    /// rows added as "+n".
    fn rows(layout: &Layout, count: usize) -> Vec<String> {
        (0..count)
            .map(|position| {
                let key = layout.key(position);
                if key >= ADDED {
                    format!("+{}", key - ADDED)
                } else {
                    key.to_string()
                }
            })
            .collect()
    }

    fn one(run: Range<usize>) -> Vec<Range<usize>> {
        std::iter::once(run).collect()
    }

    fn positions(layout: &Layout, keys: &[usize]) -> Vec<Option<usize>> {
        keys.iter().map(|&key| layout.position(key)).collect()
    }

    #[test]
    fn a_plain_file_is_its_rows() {
        let layout = Layout::default();
        assert!(layout.is_plain());
        assert_eq!(rows(&layout, 3), ["0", "1", "2"]);
        assert_eq!(layout.len(5), 5);
        assert_eq!(positions(&layout, &[0, 4]), [Some(0), Some(4)]);
        assert_eq!(layout.position(ADDED), None);
        assert_eq!(layout.keys(2..4), one(2..4));
        assert_eq!(layout.keys(2..usize::MAX), one(2..ADDED), "to the end");
    }

    #[test]
    fn rows_added_go_before_the_row_at_their_position() {
        let mut layout = Layout::default();
        assert_eq!(layout.insert(2, 2), ADDED..ADDED + 2);
        assert!(!layout.is_plain());
        assert_eq!(rows(&layout, 6), ["0", "1", "+0", "+1", "2", "3"]);
        assert_eq!(layout.len(5), 7);
        assert_eq!(layout.rest(), 2);
        assert_eq!(
            positions(&layout, &[1, 2, ADDED + 1, ADDED + 2]),
            [Some(1), Some(4), Some(3), None]
        );
        // Within the rows added, and at the very start.
        assert_eq!(layout.insert(3, 1), ADDED + 2..ADDED + 3);
        assert_eq!(layout.insert(0, 1), ADDED + 3..ADDED + 4);
        assert_eq!(rows(&layout, 7), ["+3", "0", "1", "+0", "+2", "+1", "2"]);
        assert_eq!(layout.len(5), 9);
        assert_eq!(
            layout.keys(0..7),
            [
                ADDED + 3..ADDED + 4,
                0..2,
                ADDED..ADDED + 1,
                ADDED + 2..ADDED + 3,
                ADDED + 1..ADDED + 2,
                2..3,
            ]
        );
    }

    #[test]
    fn rows_added_at_the_end_follow_the_last() {
        let mut layout = Layout::default();
        layout.insert(3, 2);
        assert_eq!(rows(&layout, 5), ["0", "1", "2", "+0", "+1"]);
        assert_eq!(layout.len(3), 5);
        layout.insert(5, 1);
        assert_eq!(rows(&layout, 6), ["0", "1", "2", "+0", "+1", "+2"]);
    }

    #[test]
    fn which_rows_are_newer_than_a_layout() {
        let mut layout = Layout::default();
        layout.insert(0, 2);
        let then = layout.clone();
        layout.insert(0, 1);
        assert!(!then.is_newer(ADDED + 1));
        assert!(then.is_newer(ADDED + 2));
        assert!(!then.is_newer(7), "rows of the file never are");
    }

    #[test]
    fn rows_deleted_are_gone() {
        let mut layout = Layout::default();
        layout.delete(&[1..3, 5..6]);
        assert_eq!(rows(&layout, 4), ["0", "3", "4", "6"]);
        assert_eq!(layout.len(8), 5);
        assert_eq!(
            positions(&layout, &[0, 1, 2, 3, 5, 6]),
            [Some(0), None, None, Some(1), None, Some(3)]
        );
        layout.delete(&[]);
        assert_eq!(layout.len(8), 5);
    }

    #[test]
    fn deleting_takes_rows_added_too() {
        let mut layout = Layout::default();
        layout.insert(1, 3);
        // 0, +0, +1, +2, 1, 2, 3
        layout.delete(&[0..2, 3..5]);
        assert_eq!(rows(&layout, 3), ["+1", "2", "3"]);
        assert_eq!(layout.len(4), 3);
        assert_eq!(layout.position(ADDED + 1), Some(0));
        assert_eq!(layout.position(ADDED), None);
        assert_eq!(layout.position(1), None);
    }

    #[test]
    fn a_run_deleted_across_pieces_takes_each_part() {
        let mut layout = Layout::default();
        layout.insert(2, 1);
        layout.insert(4, 1);
        // 0, 1, +0, 2, +1, 3, 4
        layout.delete(&one(1..6));
        assert_eq!(rows(&layout, 2), ["0", "4"]);
        assert_eq!(layout.len(5), 2);
    }

    #[test]
    fn undone_by_hand_it_is_plain_again() {
        let mut layout = Layout::default();
        let keys = layout.insert(2, 1);
        layout.delete(&one(2..3));
        assert_eq!(layout.position(keys.start), None);
        assert!(layout.is_plain(), "the file's rows, as it has them");
        assert_eq!(layout.rest(), 0);
    }

    #[test]
    fn pieces_that_follow_on_are_joined() {
        let mut layout = Layout::default();
        layout.insert(2, 1);
        layout.insert(1, 1);
        layout.delete(&one(1..2));
        assert_eq!(
            layout.pieces(),
            [Piece::File(0..2), Piece::Added(ADDED..ADDED + 1)]
        );
        layout.insert(3, 1);
        assert_eq!(
            layout.pieces(),
            [
                Piece::File(0..2),
                Piece::Added(ADDED..ADDED + 1),
                Piece::Added(ADDED + 2..ADDED + 3)
            ],
            "rows added at another time are another piece"
        );
        layout.delete(&one(3..4));
        layout.insert(3, 1);
        assert_eq!(rows(&layout, 4), ["0", "1", "+0", "+3"]);
    }

    #[test]
    fn the_keys_of_positions_that_end_with_the_pieces() {
        let mut layout = Layout::default();
        layout.insert(1, 1);
        assert_eq!(layout.keys(0..2), [0..1, ADDED..ADDED + 1]);
        assert_eq!(layout.keys(1..3), [ADDED..ADDED + 1, 1..2]);
    }

    #[test]
    fn the_pieces_say_how_the_rows_go() {
        let mut layout = Layout::default();
        layout.insert(2, 1);
        layout.delete(&one(0..1));
        assert_eq!(
            layout.pieces(),
            [Piece::File(1..2), Piece::Added(ADDED..ADDED + 1)]
        );
        assert_eq!(layout.rest(), 2);
    }

    #[test]
    fn where_positions_go_once_some_are_taken_out() {
        let gone = Gone::new(&[5..7, 1..2]);
        let after: Vec<Option<usize>> = (0..9).map(|position| gone.after(position)).collect();
        assert_eq!(
            after,
            [
                Some(0),
                None,
                Some(1),
                Some(2),
                Some(3),
                None,
                None,
                Some(4),
                Some(5)
            ]
        );
        let before: Vec<usize> = (0..6).map(|position| gone.before(position)).collect();
        assert_eq!(before, [0, 2, 3, 4, 7, 8]);
        let none = Gone::new(&[]);
        assert_eq!((none.after(3), none.before(3)), (Some(3), 3));
        // Runs that touch are one.
        let joined = Gone::new(&[2..4, 4..5, 3..4]);
        assert_eq!(joined.after(5), Some(2));
        assert_eq!(joined.before(2), 5);
    }

    fn moved(added: bool, index: usize, runs: &[Range<usize>]) -> Moved {
        Moved {
            added,
            index,
            runs: runs.to_vec(),
        }
    }

    #[test]
    fn an_order_with_rows_added_and_deleted() {
        // Rows shown in the order 4, 0, 2, 1, 3.
        let order = [4, 0, 2, 1, 3];
        // Two rows added at position 2, shown after the second row.
        let added = moved(true, 2, std::slice::from_ref(&(2..4)));
        assert_eq!(reorder(&order, &added), [6, 0, 2, 3, 4, 1, 5]);
        assert_eq!(reorder(&reorder(&order, &added), &added.back()), order);
        // Rows 0 and 2 deleted, which were shown second and third.
        let deleted = moved(false, 1, &[0..1, 2..3]);
        assert_eq!(reorder(&order, &deleted), [2, 0, 1]);
        assert_eq!(reorder(&reorder(&order, &deleted), &deleted.back()), order);
        assert_eq!(deleted.first(), Some(0));
        assert_eq!(added.first(), Some(2));
        // Put past the end, rows go last.
        assert_eq!(
            reorder(&[0], &moved(true, 9, std::slice::from_ref(&(1..2)))),
            [0, 1]
        );
    }

    #[test]
    fn deleting_the_last_rows_of_the_file() {
        let mut layout = Layout::default();
        layout.delete(&one(3..5));
        assert_eq!(rows(&layout, 3), ["0", "1", "2"]);
        assert_eq!(layout.len(5), 3);
        // The file's row 5 would come next, were there one.
        assert_eq!(layout.key(3), 5);
    }
}
