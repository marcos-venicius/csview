//! The loop every whole-file background scan shares (the column profile, a
//! filter, a count of values): every data record in order, a [`STRIDE`]
//! at a time, with the progress readable from other threads and a way to
//! stop it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::domain::dialect::{Dialect, Encoding};
use crate::domain::edits::{Edits, Fields};
use crate::domain::filter::Matcher;
use crate::domain::index::STRIDE;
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

    /// Asks the scan to stop, at the end of the batch it is in.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Reads every data record of `bytes` (the header left out) and tells
    /// `step` of each one, with its row number (from 0) and the reader
    /// holding its fields, and of the end of every batch of [`STRIDE`]
    /// records and of the last one. Stops early when cancelled.
    pub fn run(&self, bytes: &[u8], dialect: Dialect, mut step: impl FnMut(Step<'_, '_>)) {
        let mut reader = RecordReader::new(bytes, self.data_start, dialect.delimiter);
        if dialect.has_header {
            reader.skip();
        }
        let mut row = 0;
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return;
            }
            let records = std::iter::from_fn(|| {
                let span = reader.read()?;
                step(Step::Record(row, &reader));
                row += 1;
                Some(span.end)
            });
            let (read, end) = records
                .take(STRIDE)
                .fold((0, self.data_start), |(read, _), end| (read + 1, end));
            let finished = read < STRIDE;
            step(Step::Batch { finished });
            if finished {
                self.position.store(bytes.len(), Ordering::Relaxed);
                self.complete.store(true, Ordering::Release);
                return;
            }
            self.position.store(end, Ordering::Relaxed);
        }
    }
}

/// What a scan tells of as it goes.
#[derive(Debug)]
pub enum Step<'r, 'a> {
    /// A record: its row number (from 0), and the reader holding its fields.
    Record(usize, &'r RecordReader<'a>),
    /// The end of a batch; `finished` when it is the last one.
    Batch {
        /// Whether every record has been read.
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

    /// Whether row `row`, which `reader` holds, passes `matcher` as the
    /// filter saw it; every row passes without one.
    #[must_use]
    pub fn passes(&self, matcher: Option<&Matcher>, row: usize, reader: &RecordReader<'_>) -> bool {
        matcher.is_none_or(|matcher| matcher.passes(|column| cell(&self.seen, row, reader, column)))
    }

    /// The raw cell at `column` of row `row`, which `reader` holds.
    #[must_use]
    pub fn cell<'a>(&'a self, row: usize, reader: &'a RecordReader<'_>, column: usize) -> &'a [u8] {
        cell(&self.edits, row, reader, column)
    }

    /// The raw fields of row `row`, which `reader` holds.
    #[must_use]
    pub fn fields<'a>(
        &'a self,
        row: usize,
        reader: &'a RecordReader<'_>,
    ) -> Fields<'a, impl Iterator<Item = &'a [u8]>> {
        self.edits.fields(row, reader.fields())
    }

    /// The fields of row `row`, which `reader` holds, decoded from
    /// `encoding`.
    #[must_use]
    pub fn decode(&self, row: usize, reader: &RecordReader<'_>, encoding: Encoding) -> Vec<String> {
        let mut cells = reader.decode(encoding);
        self.edits.patch(row, &mut cells);
        cells
    }
}

/// The raw cell at `column` of row `row`, which `reader` holds, as `edits`
/// changed it; empty where the row is too short to have it.
fn cell<'a>(edits: &'a Edits, row: usize, reader: &'a RecordReader<'_>, column: usize) -> &'a [u8] {
    edits.cell(row, column).map_or_else(
        || reader.fields().nth(column).unwrap_or_default(),
        |written| written.bytes.as_slice(),
    )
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
        let mut records = Vec::new();
        let mut batches = Vec::new();
        scan.run(bytes, dialect, |step| match step {
            Step::Record(row, reader) => {
                let first = reader.fields().next().unwrap_or_default();
                records.push((row, String::from_utf8_lossy(first).into_owned()));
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
