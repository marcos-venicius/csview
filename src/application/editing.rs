//! Editing a file's cells (FR-33): the changes on top of the file, their
//! history to undo and redo (FR-45), and the encoding the file will be
//! saved in, which an edit may change when the file's own cannot hold it.

use std::sync::Arc;

use serde::Deserialize;

use crate::domain::dialect::Encoding;
use crate::domain::edits::{Change, Edits, RowMask, Written};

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

/// The cell or the first cell a change is about: its row in the file and
/// its column.
pub type Spot = (usize, usize);

/// One step of the history: a change, and whether it moved the file to
/// UTF-8.
#[derive(Debug, Clone)]
struct Done {
    change: Change,
    switched: bool,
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
        let target = self.encoding();
        let (text, switched) = match (target.encode(text), unheld) {
            (Ok(_), _) => (text.to_owned(), false),
            (Err(missing), None) => return Err(missing),
            (Err(_), Some(Unheld::Keep)) => (target.replace_missing(text), false),
            (Err(_), Some(Unheld::Switch)) => (text.to_owned(), true),
        };
        // Scans read the file's bytes, in the encoding it was read in.
        let bytes = self.read.encode_lossy(&text);
        let change = Arc::make_mut(&mut self.edits).write(row, column, Written { text, bytes });
        self.record(change, switched);
        Ok(())
    }

    /// Clears the cells of `rows` in `columns`, at once whatever their
    /// number (FR-33).
    pub fn clear(&mut self, rows: RowMask, columns: std::ops::Range<usize>) {
        let change = Arc::make_mut(&mut self.edits).clear(rows, columns);
        self.record(change, false);
    }

    /// Takes back the last change, and says which cell it was about.
    pub fn undo(&mut self) -> Option<Spot> {
        let done = self.done.pop()?;
        Arc::make_mut(&mut self.edits).revert(&done.change);
        if done.switched {
            self.utf8 = false;
        }
        let spot = spot(&done.change);
        self.undone.push(done);
        spot
    }

    /// Makes again the last change undone, and says which cell it was
    /// about.
    pub fn redo(&mut self) -> Option<Spot> {
        let done = self.undone.pop()?;
        Arc::make_mut(&mut self.edits).apply(&done.change);
        if done.switched {
            self.utf8 = true;
        }
        let spot = spot(&done.change);
        self.done.push(done);
        spot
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

/// The cell `change` is about, or the first one of its block.
fn spot(change: &Change) -> Option<Spot> {
    match change {
        Change::Cell { row, column, .. } => Some((*row, *column)),
        Change::Clear(block) => block.rows().first().map(|row| (row, block.columns().start)),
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
        assert_eq!(editor.undo(), Some((5, 0)));
        assert_eq!(shown(&editor, 5, 0), None);
        assert_eq!(shown(&editor, 2, 1).as_deref(), Some("um"));
        assert!(editor.can_redo());
        assert_eq!(editor.undo(), Some((2, 1)));
        assert!(!editor.is_modified(), "everything undone");
        assert_eq!(editor.redo(), Some((2, 1)));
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
        assert_eq!(editor.undo(), Some((2, 0)));
        assert_eq!(shown(&editor, 3, 1).as_deref(), Some("x"));
        assert_eq!(editor.redo(), Some((2, 0)));
        // A block of no rows is about no cell.
        editor.clear(RowMask::Span(0..0), 0..1);
        assert_eq!(editor.undo(), None);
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
}
