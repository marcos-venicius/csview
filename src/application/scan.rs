//! The loop every whole-file background scan shares (the column profile, a
//! filter, a count of values): every data record in order, a [`STRIDE`]
//! at a time, with the progress readable from other threads and a way to
//! stop it.

use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use crate::domain::dialect::{Dialect, Encoding};
use crate::domain::edits::{Edits, Fields};
use crate::domain::filter::Matcher;
use crate::domain::index::STRIDE;
use crate::domain::layout::{ADDED, Layout, Piece};
use crate::domain::records::RecordReader;

/// How far a scan has got, and whether it is to stop.
#[derive(Debug)]
pub struct Scan {
    /// Where the data starts: after the byte order mark, if any.
    data_start: usize,
    /// How far the scan has got: an offset in the file.
    position: AtomicUsize,
    complete: AtomicBool,
    cancel: AtomicBool,
}

impl Scan {
    /// A scan of data that starts at `data_start`, not started yet.
    #[must_use]
    pub fn new(data_start: usize) -> Self {
        Self {
            data_start,
            position: AtomicUsize::new(data_start),
            complete: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
        }
    }

    /// Data bytes looked at so far.
    #[must_use]
    pub fn scanned(&self) -> usize {
        self.position.load(Ordering::Relaxed) - self.data_start
    }

    /// Whether every record has been looked at. What the last batch made is
    /// in place once this says so.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.complete.load(Ordering::Acquire)
    }

    /// A scan with nothing to do: complete from the start.
    #[must_use]
    pub fn done() -> Self {
        let scan = Self::new(0);
        scan.complete.store(true, Ordering::Release);
        scan
    }

    /// Says the scan got to `position`, an offset in the file.
    pub fn reached(&self, position: usize) {
        self.position.store(position, Ordering::Relaxed);
    }

    /// Whether the scan was asked to stop.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Asks the scan to stop, at the end of the batch it is in.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Reads every data row of `bytes` (the header left out), as `layout`
    /// arranges them, and tells `step` of each one, with where it is and
    /// its key, and the reader holding its fields (none for a row added),
    /// and of the end of every batch of [`STRIDE`] rows and of the last
    /// one. Stops early when cancelled.
    pub fn run(
        &self,
        bytes: &[u8],
        dialect: Dialect,
        layout: &Layout,
        step: impl FnMut(Step<'_, '_>),
    ) {
        if self.is_cancelled() {
            return;
        }
        let mut reader = RecordReader::new(bytes, self.data_start, dialect.delimiter);
        if dialect.has_header {
            reader.skip();
        }
        let empty = RecordReader::new(&[], 0, dialect.delimiter);
        let mut walk = Walk {
            scan: self,
            step,
            position: 0,
            record: 0,
            in_batch: 0,
            offset: self.data_start,
        };
        for piece in layout.pieces() {
            let going = match piece {
                Piece::File(keys) => walk.file(&mut reader, keys.clone()),
                Piece::Added(keys) => keys.clone().all(|key| walk.row(key, &empty, None)),
            };
            if !going {
                return;
            }
        }
        if walk.file(&mut reader, layout.rest()..ADDED) {
            (walk.step)(Step::Batch { finished: true });
            self.position.store(bytes.len(), Ordering::Relaxed);
            self.complete.store(true, Ordering::Release);
        }
    }
}

/// A scan going through the rows.
struct Walk<'s, F> {
    scan: &'s Scan,
    step: F,
    /// The position of the next row.
    position: usize,
    /// The record of the file the reader reads next.
    record: usize,
    /// Rows told of since the last batch.
    in_batch: usize,
    /// How far in the file the rows told of go, told to the scan once a
    /// batch: a store each row would cost the scan of every row.
    offset: usize,
}

impl<F: FnMut(Step<'_, '_>)> Walk<'_, F> {
    /// Tells of the rows of the file `keys` names, read by `reader`, up to
    /// the end of the file. Says whether to go on.
    fn file(&mut self, reader: &mut RecordReader<'_>, keys: Range<usize>) -> bool {
        while self.record < keys.start {
            if reader.skip().is_none() {
                return true;
            }
            self.record += 1;
        }
        for key in keys {
            let Some(span) = reader.read() else {
                return true;
            };
            self.record += 1;
            if !self.row(key, reader, Some(span.end)) {
                return false;
            }
        }
        true
    }

    /// Tells of the row `key`, held by `reader`, which read up to `offset`
    /// in the file. Says whether to go on.
    fn row(&mut self, key: usize, reader: &RecordReader<'_>, offset: Option<usize>) -> bool {
        let row = Row {
            position: self.position,
            key,
        };
        (self.step)(Step::Record(row, reader));
        self.position += 1;
        self.in_batch += 1;
        if let Some(offset) = offset {
            self.offset = offset;
        }
        if self.in_batch < STRIDE {
            return true;
        }
        self.in_batch = 0;
        self.scan.reached(self.offset);
        (self.step)(Step::Batch { finished: false });
        !self.scan.is_cancelled()
    }
}

/// A row as a scan meets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// Where it is among the rows, as arranged (from 0).
    pub position: usize,
    /// Its key, which names its cells (see [`crate::domain::layout`]).
    pub key: usize,
}

/// What a scan tells of as it goes.
#[derive(Debug)]
pub enum Step<'r, 'a> {
    /// A row, and the reader holding its fields: none for a row added.
    Record(Row, &'r RecordReader<'a>),
    /// The end of a batch; `finished` when it is the last one.
    Batch {
        /// Whether every row has been read.
        finished: bool,
    },
}

/// The user's changes, as a scan reads the file through them (FR-46,
/// FR-49): `edits` tell what the cells hold now, and `seen` what they held
/// when the filter shown ran, which tells the rows it lets through. An
/// edited row that no longer passes the filter stays shown until the
/// filter runs again.
#[derive(Debug, Clone, Default)]
pub struct Overlay {
    /// The changes the filter shown saw.
    pub seen: Arc<Edits>,
    /// The changes made so far.
    pub edits: Arc<Edits>,
}

impl Overlay {
    /// Changes the filter saw all of: those of a filter that runs now.
    #[must_use]
    pub fn now(edits: Arc<Edits>) -> Self {
        Self {
            seen: Arc::clone(&edits),
            edits,
        }
    }

    /// Whether `row`, which `reader` holds, passes `matcher` as the filter
    /// saw it; every row passes without one, and so does a row added since
    /// the filter ran, which stays shown until it runs again (FR-37).
    #[must_use]
    pub fn passes(&self, matcher: Option<&Matcher>, row: Row, reader: &RecordReader<'_>) -> bool {
        matcher.is_none_or(|matcher| {
            self.seen.layout().is_newer(row.key)
                || matcher.passes(|column| cell(&self.seen, row.key, reader, column))
        })
    }

    /// The raw cell at `column` of `row`, which `reader` holds.
    #[must_use]
    pub fn cell<'a>(&'a self, row: Row, reader: &'a RecordReader<'_>, column: usize) -> &'a [u8] {
        cell(&self.edits, row.key, reader, column)
    }

    /// The raw fields of `row`, which `reader` holds.
    #[must_use]
    pub fn fields<'a>(
        &'a self,
        row: Row,
        reader: &'a RecordReader<'_>,
    ) -> Fields<'a, impl Iterator<Item = &'a [u8]>> {
        self.edits.fields(row.key, reader.fields())
    }

    /// The fields of `row`, which `reader` holds, decoded from `encoding`.
    #[must_use]
    pub fn decode(&self, row: Row, reader: &RecordReader<'_>, encoding: Encoding) -> Vec<String> {
        let mut cells = reader.decode(encoding);
        self.edits.patch(row.key, &mut cells);
        cells
    }

    /// The rows, as arranged now.
    #[must_use]
    pub fn layout(&self) -> &Layout {
        self.edits.layout()
    }
}

/// The raw cell at `column` of row `row`, which `reader` holds, as `edits`
/// changed it; empty where the row is too short to have it.
fn cell<'a>(edits: &'a Edits, row: usize, reader: &'a RecordReader<'_>, column: usize) -> &'a [u8] {
    edits.cell(row, column).map_or_else(
        || {
            edits
                .source(column)
                .and_then(|field| reader.fields().nth(field))
                .unwrap_or_default()
        },
        |written| written.bytes.as_slice(),
    )
}

/// A background job over a file's records, with its result once done.
/// Dropping it cancels it, and waits for it to stop.
#[derive(Debug)]
pub struct Job<T> {
    pub(super) shared: Arc<Shared<T>>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Debug)]
pub(super) struct Shared<T> {
    pub(super) scan: Scan,
    result: Mutex<Option<T>>,
    /// Whether `result` was put in place, even if taken since.
    done: AtomicBool,
}

impl<T: Send + 'static> Job<T> {
    pub fn start(dialect: Dialect, run: impl FnOnce(&Scan) -> T + Send + 'static) -> Self {
        let shared = Arc::new(Shared {
            scan: Scan::new(dialect.encoding.preamble_len()),
            result: Mutex::new(None),
            done: AtomicBool::new(false),
        });
        let worker = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || {
                let result = run(&shared.scan);
                *shared.result.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
                shared.done.store(true, Ordering::Release);
            })
        };
        Self {
            shared,
            worker: Some(worker),
        }
    }

    /// The data bytes looked at so far, and whether the result is in
    /// place.
    #[must_use]
    pub fn progress(&self) -> (usize, bool) {
        (
            self.shared.scan.scanned(),
            self.shared.done.load(Ordering::Acquire),
        )
    }

    pub fn with_result<R>(&self, read: impl FnOnce(&mut Option<T>) -> R) -> R {
        read(
            &mut self
                .shared
                .result
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.shared.scan.cancel();
        if let Some(worker) = self.worker.take() {
            // A panic in the worker has nothing left to report to.
            worker.join().ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn dialect(has_header: bool) -> Dialect {
        Dialect {
            delimiter: b',',
            encoding: Encoding::Utf8 { bom: false },
            has_header,
        }
    }

    /// The first field of each record `scan` sees, with its row, and the
    /// batches it reports.
    fn run(scan: &Scan, bytes: &[u8], dialect: Dialect) -> (Vec<(usize, String)>, Vec<bool>) {
        arranged(scan, bytes, dialect, &Layout::default())
    }

    /// [`run`], with the rows as `layout` arranges them.
    fn arranged(
        scan: &Scan,
        bytes: &[u8],
        dialect: Dialect,
        layout: &Layout,
    ) -> (Vec<(usize, String)>, Vec<bool>) {
        let mut records = Vec::new();
        let mut batches = Vec::new();
        scan.run(bytes, dialect, layout, |step| match step {
            Step::Record(row, reader) => {
                let first = reader.fields().next().unwrap_or_default();
                assert_eq!(row.position, records.len());
                records.push((row.key, String::from_utf8_lossy(first).into_owned()));
            }
            Step::Batch { finished } => batches.push(finished),
        });
        (records, batches)
    }

    #[test]
    fn every_data_record_in_order() {
        let scan = Scan::new(0);
        let (records, batches) = run(&scan, b"h\na\nb,x\n\"c\nc\"\n", dialect(true));
        assert_eq!(
            records,
            [
                (0, "a".to_owned()),
                (1, "b".to_owned()),
                (2, "c\nc".to_owned())
            ]
        );
        assert_eq!(batches, [true]);
        assert!(scan.is_complete());
        assert_eq!(scan.scanned(), 14);
        let (records, _) = run(&Scan::new(0), b"h\na\n", dialect(false));
        assert_eq!(records, [(0, "h".to_owned()), (1, "a".to_owned())]);
    }

    #[test]
    fn a_batch_per_stride() {
        let text = "x\n".repeat(STRIDE * 2 + 1);
        let scan = Scan::new(0);
        let (records, batches) = run(&scan, text.as_bytes(), dialect(false));
        assert_eq!(records.len(), STRIDE * 2 + 1);
        assert_eq!(records[STRIDE * 2].0, STRIDE * 2);
        assert_eq!(batches, [false, false, true]);
        assert_eq!(scan.scanned(), text.len());
        // A whole number of strides ends with an empty batch.
        let text = "x\n".repeat(STRIDE);
        let (_, batches) = run(&Scan::new(0), text.as_bytes(), dialect(false));
        assert_eq!(batches, [false, true]);
    }

    #[test]
    fn starts_after_the_preamble() {
        let scan = Scan::new(3);
        assert_eq!(scan.scanned(), 0);
        let dialect = Dialect {
            encoding: Encoding::Utf8 { bom: true },
            ..dialect(false)
        };
        let (records, _) = run(&scan, b"\xEF\xBB\xBFa\n", dialect);
        assert_eq!(records, [(0, "a".to_owned())]);
        assert_eq!(scan.scanned(), 2);
    }

    #[test]
    fn rows_as_arranged() {
        let mut layout = Layout::default();
        layout.insert(1, 1);
        layout.delete(std::slice::from_ref(&(2..3)));
        // a, +0, c, d
        let scan = Scan::new(0);
        let (records, batches) = arranged(&scan, b"h\na\nb\nc\nd\n", dialect(true), &layout);
        assert_eq!(
            records,
            [
                (0, "a".to_owned()),
                (ADDED, String::new()),
                (2, "c".to_owned()),
                (3, "d".to_owned())
            ]
        );
        assert_eq!(batches, [true]);
        assert!(scan.is_complete());
        assert_eq!(scan.scanned(), 10);
    }

    #[test]
    fn rows_added_past_the_end_come_last() {
        let mut layout = Layout::default();
        layout.insert(2, 2);
        let (records, _) = arranged(&Scan::new(0), b"a\nb\n", dialect(false), &layout);
        assert_eq!(
            records,
            [
                (0, "a".to_owned()),
                (1, "b".to_owned()),
                (ADDED, String::new()),
                (ADDED + 1, String::new())
            ]
        );
    }

    #[test]
    fn a_batch_per_stride_of_rows_added_too() {
        let mut layout = Layout::default();
        layout.insert(0, STRIDE + 1);
        let scan = Scan::new(0);
        let (records, batches) = arranged(&scan, b"a\n", dialect(false), &layout);
        assert_eq!(records.len(), STRIDE + 2);
        assert_eq!(batches, [false, true]);
        let stopped = Scan::new(0);
        let mut seen = 0;
        stopped.run(b"a\n", dialect(false), &layout, |step| {
            if let Step::Record(..) = step {
                seen += 1;
                stopped.cancel();
            }
        });
        assert_eq!(seen, STRIDE, "stopped at the end of the batch");
        assert!(!stopped.is_complete());
    }

    #[test]
    fn stops_when_cancelled() {
        let scan = Scan::new(0);
        scan.cancel();
        let (records, batches) = run(&scan, b"a\nb\n", dialect(false));
        assert_eq!(records, []);
        assert_eq!(batches, [false; 0]);
        assert!(!scan.is_complete());
        assert_eq!(scan.scanned(), 0);
    }
}
