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
use crate::domain::edits::Edits;
use crate::domain::index::STRIDE;
use crate::domain::records::RecordReader;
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
    /// once all is written.
    #[must_use]
    pub fn start(
        source: Arc<dyn ByteSource>,
        read: Dialect,
        target: Dialect,
        edits: Arc<Edits>,
        sink: Box<dyn Sink>,
    ) -> Self {
        Self(Job::start(read, move |scan| {
            let mut sink = sink;
            write_file(source.bytes(), read, target, &edits, scan, &mut sink)?;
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
/// `target` says, to `out`, telling `progress` how far it got.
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
    progress: &Scan,
    out: &mut dyn Write,
) -> Result<(), SaveError> {
    let start = read.encoding.preamble_len();
    let same = target.delimiter == read.delimiter && target.encoding == read.encoding;
    out.write_all(&preamble(target.encoding))?;
    let mut reader = RecordReader::new(bytes, start, read.delimiter);
    // Bytes up to here are written; those after wait, to be copied in runs.
    let mut copied = start;
    let mut row = if read.has_header { None } else { Some(0) };
    let mut record = Vec::new();
    for count in 1.. {
        let rewrite = !same || row.is_some_and(|row| edits.touches(row));
        let span = if rewrite {
            reader.read()
        } else {
            reader.skip()
        };
        let Some(span) = span else {
            break;
        };
        if rewrite {
            out.write_all(&bytes[copied..span.start])?;
            let raw = &bytes[span.start..span.end];
            record.clear();
            record.extend_from_slice(blank_lines(raw));
            if same {
                let row = row.unwrap_or_default();
                push_record(
                    &mut record,
                    edits.fields(row, reader.fields()),
                    target.delimiter,
                );
            } else {
                let mut cells = reader.decode(read.encoding);
                if let Some(row) = row {
                    edits.patch(row, &mut cells);
                }
                let encoded = cells
                    .iter()
                    .map(|cell| target.encoding.encode(cell))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|missing| SaveError::Unheld { row, missing })?;
                push_record(
                    &mut record,
                    encoded.iter().map(Vec::as_slice),
                    target.delimiter,
                );
            }
            record.extend_from_slice(terminator(raw));
            out.write_all(&record)?;
            copied = span.end;
        }
        row = Some(row.map_or(0, |row| row + 1));
        if count % STRIDE == 0 {
            progress.reached(span.end);
            if progress.is_cancelled() {
                return Err(SaveError::Cancelled);
            }
        }
    }
    out.write_all(&bytes[copied..])?;
    progress.reached(bytes.len());
    Ok(())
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
        write_file(bytes, read, target, editor.edits(), &scan, &mut out)?;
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
        let result = write_file(file.as_bytes(), COMMAS, COMMAS, &edits, &scan, &mut out);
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
