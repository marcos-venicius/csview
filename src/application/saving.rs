//! Saving a file (FR-19, FR-48 to FR-50): its records written again, with
//! the user's changes, into a sink that takes the file's place only once
//! all is written. In the background, as a large file takes a while.
//!
//! A record no change touches is copied byte for byte, quotes, blank lines
//! and line breaks as they were, unless the file is saved with another
//! delimiter or encoding: then every record is written again, its fields
//! quoted only where they need to be and its line break kept.

use std::io::{self, Write};
use std::sync::Arc;

use super::ports::{ByteSource, Sink};
use super::scan::{Job, Scan};
use crate::domain::dialect::{Dialect, Encoding, UTF8_BOM};
use crate::domain::edits::{Edits, HEADER};
use crate::domain::index::STRIDE;
use crate::domain::layout::{ADDED, Piece};
use crate::domain::records::{RecordReader, RecordSpan};
use crate::domain::write::{blank_lines, push_record, terminator};

/// Why a file was not saved. The file is left as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// The encoding saved in has no bytes for `missing`, found in the data
    /// row `row` (from 0), or in the header when `None`.
    Unheld {
        /// The row, from 0, or `None` for the header.
        row: Option<usize>,
        /// The characters, each once.
        missing: Vec<char>,
    },
    /// The file could not be written: what the system said.
    Io(String),
    /// The save was called off.
    Cancelled,
}

impl From<io::Error> for SaveError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

/// A file being saved in the background. Dropping it calls the save off and
/// leaves the file as it was.
#[derive(Debug)]
pub struct Saving(Job<Result<(), SaveError>>);

impl Saving {
    /// Starts writing the file in `source`, read as `read` says, with
    /// `edits`, as `target` says, into `sink`, which takes the file's place
    /// once all is written. Rows added hold at least `columns` fields.
    #[must_use]
    pub fn start(
        source: Arc<dyn ByteSource>,
        read: Dialect,
        target: Dialect,
        edits: Arc<Edits>,
        columns: usize,
        sink: Box<dyn Sink>,
    ) -> Self {
        Self(Job::start(read, move |scan| {
            let mut sink = sink;
            write_file(
                source.bytes(),
                read,
                target,
                &edits,
                columns,
                scan,
                &mut sink,
            )?;
            sink.commit()?;
            Ok(())
        }))
    }

    /// The data bytes written so far, and whether the save is over.
    #[must_use]
    pub fn progress(&self) -> (usize, bool) {
        self.0.progress()
    }

    /// How the save ended, once it has, which only the first call gets.
    #[must_use]
    pub fn take(&self) -> Option<Result<(), SaveError>> {
        self.0.with_result(Option::take)
    }
}

/// Writes the file in `bytes`, read as `read` says, with `edits`, as
/// `target` says, to `out`, telling `progress` how far it got. Rows added
/// hold at least `columns` fields, so that they read back as rows.
///
/// # Errors
///
/// When a character cannot be written in `target`'s encoding, `out` fails,
/// or `progress` is cancelled.
pub fn write_file(
    bytes: &[u8],
    read: Dialect,
    target: Dialect,
    edits: &Edits,
    columns: usize,
    progress: &Scan,
    out: &mut dyn Write,
) -> Result<(), SaveError> {
    let start = read.encoding.preamble_len();
    out.write_all(&preamble(target.encoding))?;
    let mut writer = Writer {
        bytes,
        read,
        target,
        same: target.delimiter == read.delimiter && target.encoding == read.encoding,
        edits,
        columns: columns.max(1),
        reader: RecordReader::new(bytes, start, read.delimiter),
        copied: start,
        done_to: start,
        open: false,
        line_end: line_end(bytes),
        record: Vec::new(),
        record_number: 0,
        position: 0,
        count: 0,
        progress,
        out,
    };
    if read.has_header {
        writer.keep(HEADER, None)?;
    }
    for piece in edits.layout().pieces() {
        match piece {
            Piece::File(keys) => writer.file(keys.clone())?,
            Piece::Added(keys) => {
                for key in keys.clone() {
                    writer.add(key)?;
                }
            }
        }
    }
    writer.file(edits.layout().rest()..ADDED)?;
    writer.out.write_all(&bytes[writer.copied..])?;
    progress.reached(bytes.len());
    Ok(())
}

/// A file being written.
struct Writer<'a, 'o> {
    bytes: &'a [u8],
    read: Dialect,
    target: Dialect,
    /// Whether the file is saved with the delimiter and encoding it was
    /// read with.
    same: bool,
    edits: &'a Edits,
    /// The fewest fields a row added has.
    columns: usize,
    reader: RecordReader<'a>,
    /// Bytes up to here are written; those after wait, to be copied in
    /// runs.
    copied: usize,
    /// The end of the line of the last record gone through.
    done_to: usize,
    /// Whether the last record kept has no line break after it.
    open: bool,
    /// The line break the file's records end with.
    line_end: &'static [u8],
    /// The record being written.
    record: Vec<u8>,
    /// The record of the file the reader reads next, the header left out.
    record_number: usize,
    /// The position of the next data row.
    position: usize,
    /// Rows gone through.
    count: usize,
    progress: &'a Scan,
    out: &'o mut dyn Write,
}

impl Writer<'_, '_> {
    /// Goes through the records of the file up to the end of `keys`,
    /// leaving out those before its start, which were deleted.
    fn file(&mut self, keys: std::ops::Range<usize>) -> Result<(), SaveError> {
        while self.record_number < keys.start {
            let Some(span) = self.reader.skip() else {
                return Ok(());
            };
            let (start, end) = self.line(span);
            self.out.write_all(&self.bytes[self.copied..start])?;
            self.copied = end;
            self.record_number += 1;
            self.went_on()?;
        }
        for key in keys {
            if !self.keep(key, Some(self.position))? {
                return Ok(());
            }
            self.position += 1;
        }
        Ok(())
    }

    /// Writes the next record of the file, the row `key`, at `position`
    /// among the data rows (none for the header): copied as it is when
    /// nothing changed it. Says whether there was one.
    fn keep(&mut self, key: usize, position: Option<usize>) -> Result<bool, SaveError> {
        let rewrite = !self.same || self.edits.order().is_some() || self.edits.touches(key);
        let span = if rewrite {
            self.reader.read()
        } else {
            self.reader.skip()
        };
        let Some(span) = span else {
            return Ok(false);
        };
        if position.is_some() {
            self.record_number += 1;
        }
        let (start, end) = self.line(span);
        let raw = &self.bytes[start..end];
        self.open = terminator(raw).is_empty();
        if rewrite {
            self.out.write_all(&self.bytes[self.copied..start])?;
            self.record.clear();
            self.record.extend_from_slice(blank_lines(raw));
            if self.same {
                push_record(
                    &mut self.record,
                    self.edits.fields(key, self.reader.fields()),
                    self.target.delimiter,
                );
            } else {
                let mut cells = self.reader.decode(self.read.encoding);
                self.edits.patch(key, &mut cells);
                self.push_cells(&cells, position)?;
            }
            self.record.extend_from_slice(terminator(raw));
            self.out.write_all(&self.record)?;
            self.copied = end;
        }
        self.went_on()?;
        Ok(true)
    }

    /// Where the line of the record read at `span` starts and ends: after
    /// the line before it, and through its own line break, of which the
    /// reader leaves a `\n` after a `\r` to the record that follows.
    fn line(&mut self, span: RecordSpan) -> (usize, usize) {
        let start = span.start.max(self.done_to);
        let mut end = span.end;
        if self.bytes[..end].ends_with(b"\r") && self.bytes.get(end) == Some(&b'\n') {
            end += 1;
        }
        self.done_to = end;
        (start, end)
    }

    /// Writes the row added `key`, after the records gone through.
    fn add(&mut self, key: usize) -> Result<(), SaveError> {
        self.out.write_all(&self.bytes[self.copied..self.done_to])?;
        self.copied = self.done_to;
        if self.open {
            self.out.write_all(self.line_end)?;
            self.open = false;
        }
        self.record.clear();
        let mut cells = Vec::new();
        self.edits.patch(key, &mut cells);
        cells.resize(cells.len().max(self.columns), String::new());
        if self.same {
            // The cells hold their bytes in the file's encoding.
            let fields: Vec<&[u8]> = self.edits.fields(key, std::iter::empty()).collect();
            push_record(
                &mut self.record,
                (0..cells.len()).map(|column| fields.get(column).copied().unwrap_or_default()),
                self.target.delimiter,
            );
        } else {
            self.push_cells(&cells, Some(self.position))?;
        }
        self.record.extend_from_slice(self.line_end);
        self.out.write_all(&self.record)?;
        self.position += 1;
        self.went_on()
    }

    /// Writes `cells`, the row at `position`, in the target's encoding.
    fn push_cells(&mut self, cells: &[String], position: Option<usize>) -> Result<(), SaveError> {
        let encoded = cells
            .iter()
            .map(|cell| self.target.encoding.encode(cell))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|missing| SaveError::Unheld {
                row: position,
                missing,
            })?;
        push_record(
            &mut self.record,
            encoded.iter().map(Vec::as_slice),
            self.target.delimiter,
        );
        Ok(())
    }

    /// Counts a row gone through, and says how far the save got every
    /// [`STRIDE`] rows.
    fn went_on(&mut self) -> Result<(), SaveError> {
        self.count += 1;
        if self.count.is_multiple_of(STRIDE) {
            self.progress.reached(self.done_to);
            if self.progress.is_cancelled() {
                return Err(SaveError::Cancelled);
            }
        }
        Ok(())
    }
}

/// The line break of the file's first line: `\r\n` or `\n`.
fn line_end(bytes: &[u8]) -> &'static [u8] {
    match bytes.iter().position(|&byte| byte == b'\n') {
        Some(at) if at > 0 && bytes[at - 1] == b'\r' => b"\r\n",
        _ => b"\n",
    }
}

/// The bytes a file in `encoding` starts with.
fn preamble(encoding: Encoding) -> Vec<u8> {
    match encoding {
        Encoding::Utf8 { bom: true } => UTF8_BOM.to_vec(),
        Encoding::Utf8 { bom: false } | Encoding::Windows1252 => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::application::editing::{Editor, Unheld};
    use crate::domain::edits::RowMask;

    const UTF8: Encoding = Encoding::Utf8 { bom: false };

    const fn dialect(delimiter: u8, encoding: Encoding, has_header: bool) -> Dialect {
        Dialect {
            delimiter,
            encoding,
            has_header,
        }
    }

    const COMMAS: Dialect = dialect(b',', UTF8, true);

    /// `bytes`, read as `read` says, saved with what `change` does to it.
    fn saved(
        bytes: &[u8],
        read: Dialect,
        target: Dialect,
        change: impl FnOnce(&mut Editor),
    ) -> Result<Vec<u8>, SaveError> {
        let mut editor = Editor::new(read.encoding);
        change(&mut editor);
        let mut out = Vec::new();
        let scan = Scan::new(read.encoding.preamble_len());
        write_file(bytes, read, target, editor.edits(), 2, &scan, &mut out)?;
        assert_eq!(scan.scanned(), bytes.len() - read.encoding.preamble_len());
        Ok(out)
    }

    fn text(bytes: Result<Vec<u8>, SaveError>) -> String {
        String::from_utf8(bytes.expect("saved")).expect("UTF-8")
    }

    fn write(editor: &mut Editor, row: usize, column: usize, text: &str) {
        editor.write(row, column, text, None).expect("written");
    }

    #[test]
    fn rows_come_and_go_in_a_file_of_crlf_lines() {
        let file = "h\r\na\r\nb\r\nc\r\n";
        let out = saved(file.as_bytes(), COMMAS, COMMAS, |editor| {
            editor.delete(std::iter::once(1..2).collect(), 0);
            editor.insert(1, 1, 0);
        });
        assert_eq!(text(out), "h\r\na\r\n,\r\nc\r\n");
        let rewritten = saved(file.as_bytes(), COMMAS, COMMAS, |editor| {
            editor.insert(1, 1, 0);
            // Row b of the file: cells are named by key, not position.
            write(editor, 1, 0, "B");
        });
        assert_eq!(text(rewritten), "h\r\na\r\n,\r\nB\r\nc\r\n");
    }

    #[test]
    fn rows_deleted_are_left_out() {
        let file = "h\n\na\nb\n\nc\nd";
        let out = saved(file.as_bytes(), COMMAS, COMMAS, |editor| {
            editor.delete(std::iter::once(1..3).collect(), 0);
        });
        assert_eq!(
            text(out),
            "h\n\na\nd",
            "the blank line before c goes with it"
        );
        let last = saved(file.as_bytes(), COMMAS, COMMAS, |editor| {
            editor.delete(std::iter::once(3..4).collect(), 0);
        });
        assert_eq!(text(last), "h\n\na\nb\n\nc\n");
    }

    #[test]
    fn a_blank_line_goes_with_the_row_after_it() {
        let file = "h\na\n\nb\nc\n";
        let out = saved(file.as_bytes(), COMMAS, COMMAS, |editor| {
            editor.delete(std::iter::once(1..2).collect(), 0);
        });
        assert_eq!(text(out), "h\na\nc\n");
        let crlf = saved(b"h\r\na\r\n\r\nb\r\nc\r\n", COMMAS, COMMAS, |editor| {
            editor.delete(std::iter::once(1..2).collect(), 0);
        });
        assert_eq!(text(crlf), "h\r\na\r\nc\r\n");
    }

    #[test]
    fn columns_are_written_as_arranged() {
        let file = b"a,b,c\r\n1,2,3\r\n4,5\r\n6,7,8,9\r\n";
        let base = (4, 3);
        let mut editor = Editor::new(UTF8);
        editor.move_columns(&[2], 0, base);
        editor.insert_columns(2, 1, base);
        write(&mut editor, HEADER, 2, "new");
        editor.duplicate_columns(&[1], 5, base);
        editor.delete_columns(&[3], base);
        editor.insert(3, 1, 3);
        write(&mut editor, ADDED, 0, "x");
        let columns = editor.edits().columns(4);
        assert_eq!(columns, 5);
        let mut out = Vec::new();
        let scan = Scan::new(0);
        write_file(
            file,
            COMMAS,
            COMMAS,
            editor.edits(),
            columns,
            &scan,
            &mut out,
        )
        .unwrap();
        // c, a, the column added, the longer row's fourth field, a copy of a;
        // b was deleted. The short row has its fields, and empty ones only
        // where a later one needs them.
        assert_eq!(
            text(Ok(out)),
            "c,a,new,,a\r\n3,1,,,1\r\n,4,,,4\r\n8,6,,9,6\r\nx,,,,\r\n"
        );
    }

    #[test]
    fn columns_arranged_are_written_in_the_target_s_encoding() {
        let read = dialect(b';', Encoding::Windows1252, true);
        let out = saved(b"h;i\nJos\xe9;1\n", read, COMMAS, |editor| {
            editor.move_columns(&[1], 0, (2, 2));
        });
        assert_eq!(text(out), "i,h\n1,José\n");
    }

    #[test]
    fn rows_added_are_written_where_they_are() {
        let file = "h1,h2\r\na,1\r\nb,2\r\n";
        let out = saved(file.as_bytes(), COMMAS, COMMAS, |editor| {
            editor.insert(1, 1, 0);
            editor.insert_rows(3, &[vec!["x,y".to_owned(), "z".to_owned()]], 0);
        });
        assert_eq!(
            text(out),
            "h1,h2\r\na,1\r\n,\r\nb,2\r\n\"x,y\",z\r\n",
            "with the file's line break, and as many fields as the others"
        );
    }

    #[test]
    fn a_row_added_after_a_last_line_with_no_break_starts_a_line() {
        let out = saved(b"h\na", COMMAS, COMMAS, |editor| {
            editor.insert(1, 1, 0);
        });
        assert_eq!(text(out), "h\na\n,\n", "two fields, as the helper says");
        let mut editor = Editor::new(UTF8);
        editor.insert(0, 1, 0);
        let mut one = Vec::new();
        let scan = Scan::new(0);
        write_file(b"h\n", COMMAS, COMMAS, editor.edits(), 0, &scan, &mut one).unwrap();
        assert_eq!(one, b"h\n\"\"\n", "one empty field, quoted");
    }

    #[test]
    fn rows_added_are_written_in_the_target_s_encoding() {
        let read = dialect(b';', Encoding::Windows1252, true);
        let out = saved(b"h;i\nJos\xe9;1\n", read, COMMAS, |editor| {
            editor.insert_rows(0, &[vec!["é".to_owned()]], 0);
        });
        assert_eq!(text(out), "h,i\né,\nJosé,1\n");
        let unheld = saved(
            b"h\na\n",
            COMMAS,
            dialect(b',', Encoding::Windows1252, true),
            |editor| {
                editor.insert_rows(1, &[vec!["→".to_owned()]], 0);
            },
        );
        assert_eq!(
            unheld,
            Err(SaveError::Unheld {
                row: Some(1),
                missing: vec!['→']
            })
        );
    }

    #[test]
    fn a_character_lacking_in_a_later_row_added_names_that_row() {
        let unheld = saved(
            b"h\na\n",
            COMMAS,
            dialect(b',', Encoding::Windows1252, true),
            |editor| {
                let rows = [
                    vec!["x".to_owned()],
                    vec!["y".to_owned()],
                    vec!["→".to_owned()],
                ];
                editor.insert_rows(1, &rows, 0);
            },
        );
        assert_eq!(
            unheld,
            Err(SaveError::Unheld {
                row: Some(3),
                missing: vec!['→']
            })
        );
    }

    #[test]
    fn blank_crlf_lines_keep_their_breaks_around_rows_changed() {
        let file = "h\r\n\r\na\r\n\r\nb\r\n";
        let out = saved(file.as_bytes(), COMMAS, COMMAS, |editor| {
            editor.insert(1, 1, 0);
            write(editor, 1, 0, "B");
        });
        assert_eq!(text(out), "h\r\n\r\na\r\n,\r\n\r\nB\r\n");
        let first = saved(file.as_bytes(), COMMAS, COMMAS, |editor| {
            editor.delete(std::iter::once(0..1).collect(), 0);
        });
        assert_eq!(text(first), "h\r\n\r\nb\r\n");
    }

    #[test]
    fn a_title_renamed_rewrites_the_header() {
        let out = saved(b"id,name\n1,x\n", COMMAS, COMMAS, |editor| {
            write(editor, HEADER, 1, "full name");
        });
        assert_eq!(text(out), "id,full name\n1,x\n");
    }

    #[test]
    fn a_whole_stride_of_rows_added_tells_how_far_it_got() {
        let mut editor = Editor::new(UTF8);
        editor.insert(0, STRIDE, 0);
        let scan = Scan::new(0);
        scan.cancel();
        let mut out = Vec::new();
        let result = write_file(b"h\n", COMMAS, COMMAS, editor.edits(), 1, &scan, &mut out);
        assert_eq!(result, Err(SaveError::Cancelled));
    }

    #[test]
    fn the_line_break_of_the_first_line() {
        assert_eq!(line_end(b"a\r\nb\n"), b"\r\n");
        assert_eq!(line_end(b"a\nb\r\n"), b"\n");
        assert_eq!(line_end(b"\nb"), b"\n");
        assert_eq!(line_end(b"a"), b"\n");
    }

    #[test]
    fn a_file_with_no_changes_comes_back_as_it_was() {
        let file = b"id;name\r\n\r\n1;\"Rio\"\r\n\"2\";x\r\n\n";
        let read = dialect(b';', UTF8, true);
        assert_eq!(saved(file, read, read, |_| {}), Ok(file.to_vec()));
        let bom = dialect(b',', Encoding::Utf8 { bom: true }, false);
        let file = b"\xEF\xBB\xBFa,b\n1,2";
        assert_eq!(saved(file, bom, bom, |_| {}), Ok(file.to_vec()));
        assert_eq!(saved(b"", COMMAS, COMMAS, |_| {}), Ok(Vec::new()));
    }

    #[test]
    fn only_the_rows_changed_are_written_again() {
        let file = b"id,city\r\n\"1\",Rio\r\n\n2,\"Belem\"\r\n3,Natal";
        let out = saved(file, COMMAS, COMMAS, |editor| {
            write(editor, 1, 1, "S\u{e3}o Paulo, SP");
            write(editor, 2, 2, "new");
        });
        assert_eq!(
            text(out),
            "id,city\r\n\"1\",Rio\r\n\n2,\"S\u{e3}o Paulo, SP\"\r\n3,Natal,new"
        );
    }

    #[test]
    fn a_row_changed_keeps_its_untouched_bytes() {
        // A field that is not valid UTF-8 stays as it was beside an edit.
        let file = b"a,b\n\xFF,x\n";
        let out = saved(file, COMMAS, COMMAS, |editor| write(editor, 0, 1, "y"));
        assert_eq!(out, Ok(b"a,b\n\xFF,y\n".to_vec()));
    }

    #[test]
    fn a_file_with_no_header_counts_rows_from_the_first_record() {
        let read = dialect(b',', UTF8, false);
        let out = saved(b"a\nb\n", read, read, |editor| write(editor, 0, 0, "z"));
        assert_eq!(text(out), "z\nb\n");
    }

    #[test]
    fn cleared_cells_are_written_empty() {
        let out = saved(b"h,i\n1,2\n3,4\n5,6\n", COMMAS, COMMAS, |editor| {
            editor.clear(RowMask::Span(1..3), 0..1);
        });
        assert_eq!(text(out), "h,i\n1,2\n,4\n,6\n");
        // A row of one field cleared stays a row.
        let out = saved(b"h\n1\n2\n", COMMAS, COMMAS, |editor| {
            editor.clear(RowMask::Span(0..1), 0..1);
        });
        assert_eq!(text(out), "h\n\"\"\n2\n");
    }

    #[test]
    fn another_delimiter_writes_every_record_again() {
        let file = b"id,note\r\n1,\"a;b\"\r\n\r\n\"2\",\"say \"\"hi\"\"\"\r\n";
        let target = dialect(b';', UTF8, true);
        let out = saved(file, COMMAS, target, |editor| write(editor, 0, 0, "one"));
        assert_eq!(
            text(out),
            "id;note\r\none;\"a;b\"\r\n\r\n2;\"say \"\"hi\"\"\"\r\n"
        );
    }

    #[test]
    fn another_encoding_writes_the_text_in_it() {
        let latin = dialect(b',', Encoding::Windows1252, true);
        let file = b"nome\nS\xE3o\n";
        assert_eq!(text(saved(file, latin, COMMAS, |_| {})), "nome\nS\u{e3}o\n");
        let bom = dialect(b',', Encoding::Utf8 { bom: true }, true);
        let out = saved("nome\nSão\n".as_bytes(), COMMAS, bom, |_| {}).expect("saved");
        assert_eq!(out, "\u{feff}nome\nSão\n".as_bytes());
        let out = saved(&out, bom, latin, |_| {});
        assert_eq!(out, Ok(b"nome\nS\xE3o\n".to_vec()));
    }

    #[test]
    fn a_cell_switched_to_utf8_is_saved_as_written() {
        let latin = dialect(b',', Encoding::Windows1252, true);
        let out = saved(b"a\nS\xE3o\n", latin, COMMAS, |editor| {
            editor
                .write(0, 0, "\u{3b1}\u{3b2}", Some(Unheld::Switch))
                .expect("written");
        });
        assert_eq!(text(out), "a\n\u{3b1}\u{3b2}\n");
    }

    #[test]
    fn a_character_the_new_encoding_lacks_stops_the_save() {
        let latin = dialect(b',', Encoding::Windows1252, true);
        assert_eq!(
            saved(
                "a\nok\n\u{3b1}x\u{3b1}\u{3b2}\n".as_bytes(),
                COMMAS,
                latin,
                |_| {}
            ),
            Err(SaveError::Unheld {
                row: Some(1),
                missing: vec!['\u{3b1}', '\u{3b2}']
            })
        );
        assert_eq!(
            saved("\u{3b1}\nok\n".as_bytes(), COMMAS, latin, |_| {}),
            Err(SaveError::Unheld {
                row: None,
                missing: vec!['\u{3b1}']
            })
        );
    }

    #[test]
    fn a_file_of_many_strides_is_saved_whole() {
        let file = "x\n".repeat(STRIDE * 2 + 5);
        assert_eq!(text(saved(file.as_bytes(), COMMAS, COMMAS, |_| {})), file);
        let out = saved(file.as_bytes(), COMMAS, COMMAS, |editor| {
            write(editor, STRIDE * 2, 0, "y");
        });
        assert_eq!(text(out).matches('y').count(), 1);
    }

    #[test]
    fn progress_is_told_a_stride_at_a_time_and_cancel_stops_it() {
        let file = "x\n".repeat(STRIDE * 2 + 5);
        let scan = Scan::new(0);
        scan.cancel();
        let mut out = Vec::new();
        let edits = Edits::default();
        let result = write_file(file.as_bytes(), COMMAS, COMMAS, &edits, 1, &scan, &mut out);
        assert_eq!(result, Err(SaveError::Cancelled));
        assert_eq!(scan.scanned(), STRIDE * 2, "stopped after the first stride");
    }

    /// A sink that keeps what was written, and whether it was committed.
    struct Memory {
        written: Vec<u8>,
        kept: Arc<Mutex<Option<Vec<u8>>>>,
        fail: bool,
    }

    impl Write for Memory {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.fail {
                return Err(io::Error::other("disk full"));
            }
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Sink for Memory {
        fn commit(self: Box<Self>) -> io::Result<()> {
            *self.kept.lock().expect("lock") = Some(self.written);
            Ok(())
        }
    }

    fn finished(saving: &Saving) -> Result<(), SaveError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(result) = saving.take() {
                assert!(saving.progress().1);
                return result;
            }
            assert!(Instant::now() < deadline, "the save never ended");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn start(file: &str, fail: bool) -> (Saving, Arc<Mutex<Option<Vec<u8>>>>) {
        let kept = Arc::new(Mutex::new(None));
        let sink = Memory {
            written: Vec::new(),
            kept: Arc::clone(&kept),
            fail,
        };
        let mut editor = Editor::new(UTF8);
        write(&mut editor, 0, 0, "z");
        let saving = Saving::start(
            Arc::new(file.as_bytes().to_vec()),
            COMMAS,
            COMMAS,
            Arc::clone(editor.edits()),
            1,
            Box::new(sink),
        );
        (saving, kept)
    }

    #[test]
    fn a_save_commits_what_it_wrote() {
        let (saving, kept) = start("h\na\nb\n", false);
        assert_eq!(finished(&saving), Ok(()));
        assert_eq!(saving.progress(), (6, true), "every byte written");
        assert_eq!(saving.take(), None, "told once");
        assert_eq!(
            kept.lock().expect("lock").as_deref(),
            Some(&b"h\nz\nb\n"[..])
        );
    }

    #[test]
    fn a_failed_save_commits_nothing() {
        let (saving, kept) = start("h\na\nb\n", true);
        assert_eq!(
            finished(&saving),
            Err(SaveError::Io("disk full".to_owned()))
        );
        assert_eq!(*kept.lock().expect("lock"), None);
    }
}
