//! Editing a file's cells (FR-33): the changes on top of the file, their
//! history to undo and redo (FR-45), and the encoding the file will be
//! saved in, which an edit may change when the file's own cannot hold it.

use std::sync::Arc;

use serde::Deserialize;

use crate::domain::dialect::Encoding;
use crate::domain::edits::{Change, Edits, RowMask, Written};
use crate::domain::layout::Moved;
use crate::domain::order::Order;

/// What to do with an edit holding characters the file's encoding cannot
/// hold, as the user chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Unheld {
    /// Keep the encoding: each such character is written as "?".
    Keep,
    /// Save the file in UTF-8 from now on.
    Switch,
}

/// Where a change is: the cell or the first cell it is about, by its row's
/// key and its column, or the position of the first row it added or
/// deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// A cell: its row's key, and its column.
    Cell(usize, usize),
    /// The position of a row.
    Row(usize),
}

/// One step of the history: a change, and whether it moved the file to
/// UTF-8.
#[derive(Debug, Clone)]
struct Done {
    change: Change,
    switched: bool,
}

/// How a change of columns arranged them: the order before and after,
/// none for the file's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arranged {
    /// The order before.
    pub before: Option<Order>,
    /// The order after.
    pub after: Option<Order>,
}

/// What undoing or redoing a change did: where the change is, and how the
/// rows it added or deleted moved those shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undone {
    /// Where the change is.
    pub spot: Option<Spot>,
    /// How rows added or deleted moved those shown, as undone or redone.
    pub moved: Option<Moved>,
    /// How the columns were arranged, as undone or redone.
    pub arranged: Option<Arranged>,
}

/// The changes made to one file, and their history.
#[derive(Debug)]
pub struct Editor {
    /// The encoding the file was read in.
    read: Encoding,
    /// The changes made, as scans read them.
    edits: Arc<Edits>,
    /// Changes made, oldest first: the last one is undone first.
    done: Vec<Done>,
    /// Changes undone, the last one undone last: it is redone first.
    undone: Vec<Done>,
    /// Whether the file will be saved in UTF-8 rather than as it was read.
    utf8: bool,
}

impl Editor {
    /// No changes yet to a file read in `read`.
    #[must_use]
    pub fn new(read: Encoding) -> Self {
        Self {
            read,
            edits: Arc::default(),
            done: Vec::new(),
            undone: Vec::new(),
            utf8: false,
        }
    }

    /// The changes, as scans read them.
    #[must_use]
    pub fn edits(&self) -> &Arc<Edits> {
        &self.edits
    }

    /// The encoding the file is to be saved in.
    #[must_use]
    pub fn encoding(&self) -> Encoding {
        if self.utf8 {
            Encoding::Utf8 { bom: false }
        } else {
            self.read
        }
    }

    /// Whether there are changes not undone (FR-12, FR-51).
    #[must_use]
    pub fn is_modified(&self) -> bool {
        !self.done.is_empty()
    }

    /// Whether there is a change to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    /// Whether there is a change to redo.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Writes `text` into the cell at `row` and `column`. Characters the
    /// file's encoding cannot hold are dealt with as `unheld` says.
    ///
    /// # Errors
    ///
    /// Without `unheld`, the characters the encoding cannot hold, each once:
    /// nothing is written until the user chooses.
    pub fn write(
        &mut self,
        row: usize,
        column: usize,
        text: &str,
        unheld: Option<Unheld>,
    ) -> Result<(), Vec<char>> {
        let switched = self.check([text].into_iter(), unheld)?;
        let written = self.written(text, unheld);
        let change = Arc::make_mut(&mut self.edits).write(row, column, written);
        self.record(change, switched);
        Ok(())
    }

    /// Writes `cells` at once, each (row, column, text), and adds `rows` at
    /// the end, at position `end`, shown at `index`, with the texts of
    /// their cells: one change, as a paste makes (FR-44). Characters the file's encoding cannot hold are
    /// dealt with as `unheld` says.
    ///
    /// # Errors
    ///
    /// As [`Editor::write`]. Says how the rows added moved those shown.
    pub fn write_all(
        &mut self,
        cells: &[(usize, usize, String)],
        rows: Option<(usize, usize, Vec<Vec<String>>)>,
        unheld: Option<Unheld>,
    ) -> Result<Option<Moved>, Vec<char>> {
        let texts = cells.iter().map(|(_, _, text)| text.as_str()).chain(
            rows.iter()
                .flat_map(|(_, _, rows)| rows.iter().flatten().map(String::as_str)),
        );
        let switched = self.check(texts, unheld)?;
        let mut changes = Vec::with_capacity(cells.len() + 1);
        for (row, column, text) in cells {
            let written = self.written(text, unheld);
            changes.push(Arc::make_mut(&mut self.edits).write(*row, *column, written));
        }
        if let Some((end, index, rows)) = rows {
            let rows = rows
                .iter()
                .map(|row| row.iter().map(|text| self.written(text, unheld)).collect())
                .collect();
            changes.push(Arc::make_mut(&mut self.edits).insert_rows(end, rows, index));
        }
        if changes.is_empty() {
            return Ok(None);
        }
        let change = Change::Many(changes);
        let moved = moved(&change);
        self.record(change, switched);
        Ok(moved)
    }

    /// Adds `count` empty rows at `position`, before the row there, shown
    /// at `index` among the rows shown (FR-36).
    pub fn insert(&mut self, position: usize, count: usize, index: usize) -> Option<Moved> {
        if count == 0 {
            return None;
        }
        let change = Arc::make_mut(&mut self.edits).insert(position, count, index);
        let moved = moved(&change);
        self.record(change, false);
        moved
    }

    /// Adds rows at `position`, before the row there, shown at `index`,
    /// holding the texts of `rows` (FR-36: duplicates). The texts are those
    /// of rows already in the file, which its encoding holds as they come.
    pub fn insert_rows(
        &mut self,
        position: usize,
        rows: &[Vec<String>],
        index: usize,
    ) -> Option<Moved> {
        if rows.is_empty() {
            return None;
        }
        let rows = rows
            .iter()
            .map(|row| row.iter().map(|text| self.written(text, None)).collect())
            .collect();
        let change = Arc::make_mut(&mut self.edits).insert_rows(position, rows, index);
        let moved = moved(&change);
        self.record(change, false);
        moved
    }

    /// Deletes the rows at the positions of `runs`, shown from `index` on
    /// in the order of the runs (FR-36).
    pub fn delete(&mut self, runs: Vec<std::ops::Range<usize>>, index: usize) -> Option<Moved> {
        if runs.iter().all(std::ops::Range::is_empty) {
            return None;
        }
        let change = Arc::make_mut(&mut self.edits).delete(runs, index);
        let moved = moved(&change);
        self.record(change, false);
        moved
    }

    /// Adds `count` empty columns at `position` (FR-38), in a file of
    /// `base`: its columns and the fields of a row with every column of the
    /// header.
    pub fn insert_columns(
        &mut self,
        position: usize,
        count: usize,
        base: (usize, usize),
    ) -> Option<Arranged> {
        (count > 0).then(|| {
            let change = Arc::make_mut(&mut self.edits).insert_columns(position, count, base);
            self.arranged(change)
        })
    }

    /// Deletes the columns at `positions` (FR-38).
    pub fn delete_columns(
        &mut self,
        positions: &[usize],
        base: (usize, usize),
    ) -> Option<Arranged> {
        (!positions.is_empty()).then(|| {
            let change = Arc::make_mut(&mut self.edits).delete_columns(positions, base);
            self.arranged(change)
        })
    }

    /// Adds, at `at`, a copy of each column at `positions` (FR-38).
    pub fn duplicate_columns(
        &mut self,
        positions: &[usize],
        at: usize,
        base: (usize, usize),
    ) -> Option<Arranged> {
        (!positions.is_empty()).then(|| {
            let change = Arc::make_mut(&mut self.edits).duplicate_columns(positions, at, base);
            self.arranged(change)
        })
    }

    /// Moves the columns at `positions` before the column now at `to`
    /// (FR-39), unless that leaves them where they are.
    pub fn move_columns(
        &mut self,
        positions: &[usize],
        to: usize,
        base: (usize, usize),
    ) -> Option<Arranged> {
        if positions.is_empty() {
            return None;
        }
        let mut edits = (*self.edits).clone();
        let change = edits.move_columns(positions, to, base);
        let Change::Columns { before, after, .. } = &change else {
            return None;
        };
        let same = before.as_ref().map_or_else(
            || (0..base.0).all(|position| after.key(position) == position),
            |before| before == after,
        );
        if same {
            return None;
        }
        self.edits = Arc::new(edits);
        Some(self.arranged(change))
    }

    fn arranged(&mut self, change: Change) -> Arranged {
        let arranged = arranged(&change).unwrap_or(Arranged {
            before: None,
            after: None,
        });
        self.record(change, false);
        arranged
    }

    /// Whether `texts` can be written as `unheld` says: with it, whether
    /// they move the file to UTF-8.
    ///
    /// # Errors
    ///
    /// Without `unheld`, the characters the encoding cannot hold, each once.
    fn check<'t>(
        &self,
        texts: impl Iterator<Item = &'t str>,
        unheld: Option<Unheld>,
    ) -> Result<bool, Vec<char>> {
        let target = self.encoding();
        let mut missing: Vec<char> = Vec::new();
        for text in texts {
            if let Err(lacking) = target.encode(text) {
                for character in lacking {
                    if !missing.contains(&character) {
                        missing.push(character);
                    }
                }
            }
        }
        match unheld {
            _ if missing.is_empty() => Ok(false),
            None => Err(missing),
            Some(Unheld::Keep) => Ok(false),
            Some(Unheld::Switch) => Ok(true),
        }
    }

    /// `text` as a cell holds it, its characters the encoding cannot hold
    /// dealt with as `unheld` says.
    fn written(&self, text: &str, unheld: Option<Unheld>) -> Written {
        let text = match unheld {
            Some(Unheld::Keep) => self.encoding().replace_missing(text),
            _ => text.to_owned(),
        };
        // Scans read the file's bytes, in the encoding it was read in.
        let bytes = self.read.encode_lossy(&text);
        Written { text, bytes }
    }

    /// Clears the cells of `rows` in `columns`, at once whatever their
    /// number (FR-33).
    pub fn clear(&mut self, rows: RowMask, columns: impl IntoIterator<Item = usize>) {
        let change = Arc::make_mut(&mut self.edits).clear(rows, columns);
        self.record(change, false);
    }

    /// Writes `text` into every cell of `rows` in `columns`, at once
    /// whatever their number: one value pasted over a selection (FR-44).
    /// Characters the file's encoding cannot hold are dealt with as
    /// `unheld` says.
    ///
    /// # Errors
    ///
    /// As [`Editor::write`].
    pub fn fill(
        &mut self,
        rows: RowMask,
        columns: impl IntoIterator<Item = usize>,
        text: &str,
        unheld: Option<Unheld>,
    ) -> Result<(), Vec<char>> {
        let switched = self.check([text].into_iter(), unheld)?;
        let written = self.written(text, unheld);
        let change = Arc::make_mut(&mut self.edits).fill(rows, columns, written);
        self.record(change, switched);
        Ok(())
    }

    /// Takes back the last change, and says which cell it was about.
    pub fn undo(&mut self) -> Option<Undone> {
        let done = self.done.pop()?;
        Arc::make_mut(&mut self.edits).revert(&done.change);
        if done.switched {
            self.utf8 = false;
        }
        let undone = Undone {
            spot: spot(&done.change),
            moved: moved(&done.change).map(|moved| moved.back()),
            arranged: arranged(&done.change).map(|arranged| Arranged {
                before: arranged.after,
                after: arranged.before,
            }),
        };
        self.undone.push(done);
        Some(undone)
    }

    /// Makes again the last change undone, and says which cell it was
    /// about.
    pub fn redo(&mut self) -> Option<Undone> {
        let done = self.undone.pop()?;
        Arc::make_mut(&mut self.edits).apply(&done.change);
        if done.switched {
            self.utf8 = true;
        }
        let redone = Undone {
            spot: spot(&done.change),
            moved: moved(&done.change),
            arranged: arranged(&done.change),
        };
        self.done.push(done);
        Some(redone)
    }

    /// Adds a change made to the history. Changes undone can no longer be
    /// redone.
    fn record(&mut self, change: Change, switched: bool) {
        if switched {
            self.utf8 = true;
        }
        self.undone.clear();
        self.done.push(Done { change, switched });
    }
}

/// How the rows `change` added or deleted moved those shown, if it did.
fn moved(change: &Change) -> Option<Moved> {
    match change {
        Change::Rows { moved, .. } => Some(moved.clone()),
        Change::Many(changes) => changes.iter().find_map(moved),
        Change::Cell { .. } | Change::Fill(_) | Change::Columns { .. } => None,
    }
}

/// How `change` arranged the columns, if it did.
fn arranged(change: &Change) -> Option<Arranged> {
    match change {
        Change::Columns { before, after, .. } => Some(Arranged {
            before: before.clone(),
            after: Some(after.clone()),
        }),
        Change::Many(changes) => changes.iter().find_map(arranged),
        Change::Cell { .. } | Change::Fill(_) | Change::Rows { .. } => None,
    }
}

/// The cell `change` is about, or the first one of its block.
fn spot(change: &Change) -> Option<Spot> {
    match change {
        Change::Cell { row, column, .. } => Some(Spot::Cell(*row, *column)),
        Change::Fill(block) => block
            .rows()
            .first()
            .zip(block.columns().first())
            .map(|(row, &key)| Spot::Cell(row, key)),
        Change::Rows { moved, .. } => moved.first().map(Spot::Row),
        Change::Columns { .. } => None,
        Change::Many(changes) => changes.first().and_then(spot),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATIN: Encoding = Encoding::Windows1252;

    fn shown(editor: &Editor, row: usize, column: usize) -> Option<String> {
        editor
            .edits()
            .cell(row, column)
            .map(|written| written.text.clone())
    }

    #[test]
    fn columns_changed_are_undone_and_redone_with_how_they_moved() {
        let mut editor = Editor::new(LATIN);
        let base = (3, 3);
        assert_eq!(
            editor.insert_columns(1, 0, base),
            None,
            "no column, no change"
        );
        assert_eq!(editor.delete_columns(&[], base), None);
        assert_eq!(editor.duplicate_columns(&[], 0, base), None);
        assert_eq!(editor.move_columns(&[], 0, base), None);
        assert_eq!(
            editor.move_columns(&[1], 1, base),
            None,
            "left where it was"
        );
        assert_eq!(
            editor.move_columns(&[1], 2, base),
            None,
            "before the next one"
        );
        assert!(!editor.can_undo());
        let inserted = editor.insert_columns(1, 1, base).expect("inserted");
        assert_eq!(inserted.before, None);
        assert_eq!(inserted.after.as_ref().map(|order| order.len(3)), Some(4));
        let moved = editor.move_columns(&[0], 4, base).expect("moved");
        assert_eq!(moved.before, inserted.after);
        assert_eq!(
            editor.move_columns(&[3], 3, base),
            None,
            "the last stays last"
        );
        editor.delete_columns(&[0], base).expect("deleted");
        editor.duplicate_columns(&[0], 1, base).expect("duplicated");
        assert_eq!(editor.edits().columns(3), 4);
        let undone = editor.undo().expect("undone");
        assert_eq!(undone.spot, None);
        assert_eq!(undone.moved, None);
        let arranged = undone.arranged.expect("arranged");
        assert_eq!(arranged.after.as_ref().map(|order| order.len(3)), Some(3));
        assert_eq!(arranged.before.as_ref().map(|order| order.len(3)), Some(4));
        let redone = editor.redo().expect("redone").arranged.expect("arranged");
        assert_eq!(redone.after.as_ref().map(|order| order.len(3)), Some(4));
        while editor.undo().is_some() {}
        assert_eq!(editor.edits().order(), None);
        assert!(!editor.is_modified());
        editor.write(0, 0, "a", None).expect("written");
        assert_eq!(
            editor.undo().expect("undone").arranged,
            None,
            "no column moved"
        );
    }

    #[test]
    fn nothing_to_undo_at_first() {
        let mut editor = Editor::new(LATIN);
        assert!(!editor.is_modified());
        assert!(!editor.can_undo());
        assert!(!editor.can_redo());
        assert_eq!(editor.undo(), None);
        assert_eq!(editor.redo(), None);
        assert_eq!(editor.encoding(), LATIN);
    }

    #[test]
    fn writes_undoes_and_redoes() {
        let mut editor = Editor::new(LATIN);
        editor.write(2, 1, "um", None).unwrap();
        editor.write(5, 0, "dois", None).unwrap();
        assert!(editor.is_modified());
        assert!(editor.can_undo());
        assert!(!editor.can_redo());
        assert_eq!(
            editor.undo().and_then(|undone| undone.spot),
            Some(Spot::Cell(5, 0))
        );
        assert_eq!(shown(&editor, 5, 0), None);
        assert_eq!(shown(&editor, 2, 1).as_deref(), Some("um"));
        assert!(editor.can_redo());
        assert_eq!(
            editor.undo().and_then(|undone| undone.spot),
            Some(Spot::Cell(2, 1))
        );
        assert!(!editor.is_modified(), "everything undone");
        assert_eq!(
            editor.redo().and_then(|undone| undone.spot),
            Some(Spot::Cell(2, 1))
        );
        assert_eq!(shown(&editor, 2, 1).as_deref(), Some("um"));
        assert!(editor.is_modified());
    }

    #[test]
    fn a_new_change_drops_the_ones_undone() {
        let mut editor = Editor::new(LATIN);
        editor.write(0, 0, "a", None).unwrap();
        editor.undo();
        editor.write(1, 0, "b", None).unwrap();
        assert!(!editor.can_redo());
        assert_eq!(editor.redo(), None);
        assert_eq!(shown(&editor, 0, 0), None);
    }

    #[test]
    fn scans_read_the_text_in_the_file_s_encoding() {
        let mut editor = Editor::new(LATIN);
        editor.write(0, 0, "é", None).unwrap();
        assert_eq!(editor.edits().cell(0, 0).unwrap().bytes, [0xE9]);
        let mut utf8 = Editor::new(Encoding::Utf8 { bom: true });
        utf8.write(0, 0, "é", None).unwrap();
        assert_eq!(utf8.edits().cell(0, 0).unwrap().bytes, "é".as_bytes());
    }

    #[test]
    fn a_character_the_encoding_cannot_hold_waits_for_a_choice() {
        let mut editor = Editor::new(LATIN);
        assert_eq!(editor.write(0, 0, "a → b ✓ →", None), Err(vec!['→', '✓']));
        assert!(!editor.is_modified(), "nothing written");
        assert_eq!(shown(&editor, 0, 0), None);
    }

    #[test]
    fn keeping_the_encoding_writes_a_question_mark() {
        let mut editor = Editor::new(LATIN);
        editor.write(0, 0, "a → b", Some(Unheld::Keep)).unwrap();
        assert_eq!(shown(&editor, 0, 0).as_deref(), Some("a ? b"));
        assert_eq!(editor.encoding(), LATIN);
    }

    #[test]
    fn switching_saves_in_utf8_until_undone() {
        let mut editor = Editor::new(LATIN);
        editor.write(0, 0, "a → b", Some(Unheld::Switch)).unwrap();
        assert_eq!(shown(&editor, 0, 0).as_deref(), Some("a → b"));
        assert_eq!(editor.encoding(), Encoding::Utf8 { bom: false });
        // Scans still read the file's own encoding: "?" for the arrow.
        assert_eq!(editor.edits().cell(0, 0).unwrap().bytes, b"a ? b");
        // UTF-8 holds anything from then on: no more asking.
        assert_eq!(editor.write(1, 0, "✓", None), Ok(()));
        editor.undo();
        assert_eq!(editor.encoding(), Encoding::Utf8 { bom: false });
        editor.undo();
        assert_eq!(editor.encoding(), LATIN);
        editor.redo();
        assert_eq!(editor.encoding(), Encoding::Utf8 { bom: false });
    }

    #[test]
    fn a_choice_is_not_needed_when_nothing_is_missing() {
        let mut editor = Editor::new(LATIN);
        editor.write(0, 0, "plain", Some(Unheld::Switch)).unwrap();
        assert_eq!(editor.encoding(), LATIN, "no reason to switch");
    }

    #[test]
    fn clears_a_block_in_one_step() {
        let mut editor = Editor::new(LATIN);
        editor.write(3, 1, "x", None).unwrap();
        editor.clear(RowMask::Span(2..1_000_000), 0..3);
        assert_eq!(shown(&editor, 3, 1).as_deref(), Some(""));
        assert_eq!(shown(&editor, 999_999, 2).as_deref(), Some(""));
        assert_eq!(
            editor.undo().and_then(|undone| undone.spot),
            Some(Spot::Cell(2, 0))
        );
        assert_eq!(shown(&editor, 3, 1).as_deref(), Some("x"));
        assert_eq!(
            editor.redo().and_then(|undone| undone.spot),
            Some(Spot::Cell(2, 0))
        );
        // A block of no rows is about no cell.
        editor.clear(RowMask::Span(0..0), 0..1);
        assert_eq!(editor.undo().and_then(|undone| undone.spot), None);
    }

    #[test]
    fn jobs_keep_the_changes_they_started_with() {
        let mut editor = Editor::new(LATIN);
        editor.write(0, 0, "a", None).unwrap();
        let job = Arc::clone(editor.edits());
        editor.write(0, 0, "b", None).unwrap();
        assert_eq!(job.cell(0, 0).unwrap().text, "a");
        assert_eq!(shown(&editor, 0, 0).as_deref(), Some("b"));
    }

    #[test]
    fn rows_added_and_deleted_say_how_they_moved() {
        let mut editor = Editor::new(LATIN);
        assert_eq!(editor.insert(2, 0, 0), None, "no rows, no change");
        assert_eq!(
            editor.delete(std::iter::once(3..3).collect::<Vec<_>>(), 0),
            None
        );
        assert_eq!(editor.insert_rows(0, &[], 0), None);
        assert!(!editor.is_modified());
        let added = editor.insert(2, 2, 5).expect("added");
        assert_eq!(added.runs, std::slice::from_ref(&(2..4)));
        assert_eq!((added.added, added.index), (true, 5));
        let deleted = editor.delete(vec![0..1, 3..4], 1).expect("deleted");
        assert!(!deleted.added);
        let undone = editor.undo().expect("undone");
        assert_eq!(undone.moved, Some(deleted.back()));
        assert_eq!(undone.spot, Some(Spot::Row(0)));
        let redone = editor.redo().expect("redone");
        assert_eq!(redone.moved, Some(deleted));
        editor.undo();
        assert_eq!(
            editor.undo().and_then(|undone| undone.spot),
            Some(Spot::Row(2))
        );
        assert!(!editor.is_modified());
    }

    #[test]
    fn duplicates_hold_the_texts_of_the_rows() {
        let mut editor = Editor::new(LATIN);
        let moved = editor
            .insert_rows(1, &[vec!["José".to_owned(), String::new()]], 1)
            .expect("added");
        let key = editor.edits().layout().key(1);
        assert_eq!(moved.runs, std::slice::from_ref(&(1..2)));
        assert_eq!(shown(&editor, key, 0).as_deref(), Some("José"));
        assert_eq!(
            editor.edits().cell(key, 0).map(|cell| cell.bytes.clone()),
            Some(b"Jos\xe9".to_vec())
        );
    }

    #[test]
    fn a_paste_is_one_step() {
        let mut editor = Editor::new(LATIN);
        let cells = [(0, 0, "a".to_owned()), (1, 0, "b".to_owned())];
        assert_eq!(editor.write_all(&cells, None, None), Ok(None));
        assert_eq!(shown(&editor, 1, 0).as_deref(), Some("b"));
        editor.undo();
        assert_eq!(shown(&editor, 0, 0), None);
        assert!(!editor.is_modified());
        assert_eq!(
            editor.write_all(&[], None, None),
            Ok(None),
            "nothing, no change"
        );
        assert!(!editor.can_undo());
        // Rows added at the end, in the same step.
        let moved = editor
            .write_all(&cells, Some((4, 2, vec![vec!["c".to_owned()]])), None)
            .expect("pasted")
            .expect("moved");
        assert_eq!(
            (moved.runs.clone(), moved.index),
            (std::iter::once(4..5).collect::<Vec<_>>(), 2)
        );
        assert_eq!(
            shown(&editor, editor.edits().layout().key(4), 0).as_deref(),
            Some("c")
        );
        let undone = editor.undo().expect("undone");
        assert_eq!(undone.moved, Some(moved.back()));
        assert_eq!(undone.spot, Some(Spot::Cell(0, 0)));
        assert!(editor.edits().layout().is_plain());
    }

    #[test]
    fn a_paste_the_file_cannot_hold_waits_for_a_choice() {
        let mut editor = Editor::new(LATIN);
        let cells = [(0, 0, "→ ✓".to_owned()), (1, 0, "→".to_owned())];
        let rows = Some((2, 2, vec![vec!["€ ✗".to_owned()]]));
        assert_eq!(
            editor.write_all(&cells, rows.clone(), None),
            Err(vec!['→', '✓', '✗'])
        );
        assert!(!editor.is_modified());
        editor.write_all(&cells, rows, Some(Unheld::Keep)).unwrap();
        assert_eq!(shown(&editor, 0, 0).as_deref(), Some("? ?"));
        assert_eq!(editor.encoding(), LATIN);
        editor
            .write_all(&cells, None, Some(Unheld::Switch))
            .unwrap();
        assert_eq!(editor.encoding(), Encoding::Utf8 { bom: false });
        assert_eq!(shown(&editor, 0, 0).as_deref(), Some("→ ✓"));
    }

    #[test]
    fn one_value_fills_a_block() {
        let mut editor = Editor::new(LATIN);
        assert_eq!(
            editor.fill(RowMask::Span(0..3), 1..2, "→", None),
            Err(vec!['→'])
        );
        editor.fill(RowMask::Span(0..3), 1..2, "x", None).unwrap();
        assert_eq!(shown(&editor, 2, 1).as_deref(), Some("x"));
        assert_eq!(
            editor.undo().and_then(|undone| undone.spot),
            Some(Spot::Cell(0, 1))
        );
        editor
            .fill(RowMask::Span(0..1), 0..1, "→", Some(Unheld::Switch))
            .unwrap();
        assert_eq!(editor.encoding(), Encoding::Utf8 { bom: false });
    }
}
