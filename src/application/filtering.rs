//! Column filters run over a whole file in the background (FR-25, NFR-09):
//! the rows found so far can be shown while the scan goes on, and dropping
//! the run cancels it, as a change of filter does.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError, RwLock};
use std::thread::{self, JoinHandle};

use super::ports::ByteSource;
use crate::domain::dialect::Dialect;
use crate::domain::filter::Matcher;
use crate::domain::index::STRIDE;
use crate::domain::records::RecordReader;
use crate::domain::rows::RowSet;

/// How far a filter run has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilterProgress {
    /// Rows that pass, found so far.
    pub found: usize,
    /// Data bytes looked at so far.
    pub scanned: usize,
    /// Whether the whole file has been looked at.
    pub complete: bool,
}

/// A filter running over a file.
#[derive(Debug)]
pub struct Filtering {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

/// What a run shares with its thread.
#[derive(Debug)]
struct Shared {
    rows: RwLock<RowSet>,
    /// Where the data starts: after the byte order mark, if any.
    data_start: usize,
    /// How far the scan has got: an offset in the file.
    scanned: AtomicUsize,
    complete: AtomicBool,
    cancel: AtomicBool,
}

impl Shared {
    fn new(data_start: usize) -> Self {
        Self {
            rows: RwLock::new(RowSet::new()),
            data_start,
            scanned: AtomicUsize::new(data_start),
            complete: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
        }
    }
}

impl Filtering {
    /// Starts looking through the data rows of `source`, read as `dialect`
    /// says, for those that pass `matcher`.
    #[must_use]
    pub fn start(source: Arc<dyn ByteSource>, dialect: Dialect, matcher: Matcher) -> Self {
        let shared = Arc::new(Shared::new(dialect.encoding.preamble_len()));
        let worker = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || scan(source.bytes(), dialect, &matcher, &shared))
        };
        Self {
            shared,
            worker: Some(worker),
        }
    }

    /// How far the run has got.
    #[must_use]
    pub fn progress(&self) -> FilterProgress {
        // Read before the rows, so the rows are never fewer than complete says.
        let complete = self.shared.complete.load(Ordering::Acquire);
        FilterProgress {
            found: self.rows().count(),
            scanned: self.shared.scanned.load(Ordering::Relaxed) - self.shared.data_start,
            complete,
        }
    }

    /// The rows at positions `first` to `first + count` among those that
    /// pass, as runs of consecutive rows (first row, count). Fewer at the
    /// end. `None` while the run has not found that many yet: ask again
    /// later.
    #[must_use]
    pub fn runs(&self, first: usize, count: usize) -> Option<Vec<(usize, usize)>> {
        let complete = self.shared.complete.load(Ordering::Acquire);
        let rows = self.rows();
        (complete || rows.count() >= first + count).then(|| rows.runs(first, count))
    }

    fn rows(&self) -> std::sync::RwLockReadGuard<'_, RowSet> {
        self.shared
            .rows
            .read()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Filtering {
    fn drop(&mut self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            // A panic in the worker has nothing left to report to.
            worker.join().ok();
        }
    }
}

/// Looks through every data record of `bytes`, a [`STRIDE`] at a time, and
/// keeps the rows that pass `matcher`, until the end or until cancelled.
fn scan(bytes: &[u8], dialect: Dialect, matcher: &Matcher, shared: &Shared) {
    let data_start = shared.data_start;
    let mut reader = RecordReader::new(bytes, data_start, dialect.delimiter);
    if dialect.has_header {
        reader.skip();
    }
    let mut row = 0;
    let mut found = Vec::with_capacity(STRIDE);
    loop {
        if shared.cancel.load(Ordering::Relaxed) {
            return;
        }
        found.clear();
        let batch = std::iter::from_fn(|| {
            let span = reader.read()?;
            if matcher.passes(|column| reader.fields().nth(column).unwrap_or_default()) {
                found.push(row);
            }
            row += 1;
            Some(span.end)
        });
        let (read, end) = batch
            .take(STRIDE)
            .fold((0, data_start), |(read, _), end| (read + 1, end));
        let mut rows = shared.rows.write().unwrap_or_else(PoisonError::into_inner);
        for &row in &found {
            rows.push(row);
        }
        drop(rows);
        if read < STRIDE {
            shared.scanned.store(bytes.len(), Ordering::Relaxed);
            shared.complete.store(true, Ordering::Release);
            return;
        }
        shared.scanned.store(end, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::domain::dialect::Encoding;
    use crate::domain::filter::{Filter, Rule, TextTest};

    const fn dialect(has_header: bool) -> Dialect {
        Dialect {
            delimiter: b',',
            encoding: Encoding::Utf8 { bom: false },
            has_header,
        }
    }

    /// Keeps the rows whose column `column` contains `text`.
    fn containing(column: usize, text: &str) -> Matcher {
        let rule = Rule::Text {
            test: TextTest::Contains,
            text: text.to_owned(),
            sensitive: false,
        };
        Matcher::new(vec![Filter { column, rule }], Encoding::Utf8 { bom: false }).unwrap()
    }

    fn scanned(text: &str, has_header: bool, matcher: &Matcher) -> Shared {
        let shared = Shared::new(0);
        scan(text.as_bytes(), dialect(has_header), matcher, &shared);
        shared
    }

    fn found(shared: &Shared) -> Vec<(usize, usize)> {
        let rows = shared.rows.read().unwrap_or_else(PoisonError::into_inner);
        rows.runs(0, usize::MAX / 2)
    }

    /// `count` rows "i,odd|even", after a header.
    fn parity(count: usize) -> String {
        let mut text = String::from("id,parity\n");
        for i in 0..count {
            writeln!(text, "{i},{}", if i % 2 == 0 { "even" } else { "odd" }).ok();
        }
        text
    }

    #[test]
    fn keeps_the_rows_that_pass() {
        let shared = scanned(
            "name\nAna\nBob\nAnabel\n\nana\n",
            true,
            &containing(0, "ana"),
        );
        assert_eq!(found(&shared), [(0, 1), (2, 2)]);
        assert!(shared.complete.load(Ordering::Relaxed));
        assert_eq!(
            shared.scanned.load(Ordering::Relaxed),
            "name\nAna\nBob\nAnabel\n\nana\n".len()
        );
    }

    #[test]
    fn the_header_is_no_row() {
        let shared = scanned("ana\nana\n", false, &containing(0, "ana"));
        assert_eq!(found(&shared), [(0, 2)]);
        let shared = scanned("ana\nana\n", true, &containing(0, "ana"));
        assert_eq!(found(&shared), [(0, 1)]);
    }

    #[test]
    fn reads_the_column_asked_for() {
        let shared = scanned("a,b\nx,ana\nana,x\nana\n", true, &containing(1, "ana"));
        assert_eq!(found(&shared), [(0, 1)]);
    }

    #[test]
    fn looks_past_a_whole_stride() {
        let text = parity(STRIDE * 2 + 3);
        let shared = scanned(&text, true, &containing(1, "odd"));
        let rows = shared.rows.read().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(rows.count(), STRIDE + 1);
        assert_eq!(rows.runs(STRIDE, 1), [(STRIDE * 2 + 1, 1)]);
        drop(rows);
        assert_eq!(shared.scanned.load(Ordering::Relaxed), text.len());
        // A file of a whole number of strides ends too.
        let text = parity(STRIDE);
        let shared = scanned(&text, true, &containing(1, "even"));
        assert!(shared.complete.load(Ordering::Relaxed));
        assert_eq!(found(&shared).len(), STRIDE / 2);
    }

    #[test]
    fn starts_after_the_preamble() {
        let shared = Shared::new(3);
        let dialect = Dialect {
            encoding: Encoding::Utf8 { bom: true },
            ..dialect(false)
        };
        scan(
            b"\xEF\xBB\xBFana\n",
            dialect,
            &containing(0, "ana"),
            &shared,
        );
        assert_eq!(found(&shared), [(0, 1)]);
        assert_eq!(shared.scanned.load(Ordering::Relaxed), 7);
    }

    #[test]
    fn progress_counts_data_bytes() {
        let dialect = Dialect {
            encoding: Encoding::Utf8 { bom: true },
            ..dialect(false)
        };
        let filtering = Filtering::start(
            Arc::new(b"\xEF\xBB\xBFana\nbob\n".to_vec()),
            dialect,
            containing(0, "ana"),
        );
        assert_eq!(
            finished(&filtering),
            FilterProgress {
                found: 1,
                scanned: 8,
                complete: true
            }
        );
    }

    #[test]
    fn dropping_the_run_stops_it() {
        let text = "ana,bob\n".repeat(3_000_000);
        let filtering = Filtering::start(
            Arc::new(text.into_bytes()),
            dialect(false),
            containing(0, "ana"),
        );
        let shared = Arc::clone(&filtering.shared);
        drop(filtering);
        // The worker's own reference is gone only once it has stopped.
        assert_eq!(Arc::strong_count(&shared), 1);
        assert!(!shared.complete.load(Ordering::Relaxed));
        assert!(
            shared
                .rows
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .count()
                < 3_000_000
        );
    }

    #[test]
    fn stops_when_cancelled() {
        let shared = Shared::new(0);
        shared.cancel.store(true, Ordering::Relaxed);
        scan(
            parity(10).as_bytes(),
            dialect(true),
            &containing(1, "odd"),
            &shared,
        );
        assert_eq!(found(&shared), []);
        assert!(!shared.complete.load(Ordering::Relaxed));
        assert_eq!(shared.scanned.load(Ordering::Relaxed), 0);
    }

    fn finished(filtering: &Filtering) -> FilterProgress {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let progress = filtering.progress();
            if progress.complete {
                return progress;
            }
            assert!(Instant::now() < deadline, "the filter never finished");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn runs_in_the_background() {
        let text = parity(10);
        let filtering = Filtering::start(
            Arc::new(text.clone().into_bytes()),
            dialect(true),
            containing(1, "odd"),
        );
        let progress = finished(&filtering);
        assert_eq!(
            progress,
            FilterProgress {
                found: 5,
                scanned: text.len(),
                complete: true
            }
        );
        assert_eq!(filtering.runs(1, 2), Some(vec![(3, 1), (5, 1)]));
        assert_eq!(filtering.runs(4, 10), Some(vec![(9, 1)]));
        assert_eq!(filtering.runs(5, 1), Some(vec![]));
    }

    #[test]
    fn rows_not_found_yet_are_pending() {
        let filtering = Filtering {
            shared: Arc::new(Shared::new(0)),
            worker: None,
        };
        filtering.shared.rows.write().unwrap().push(7);
        assert_eq!(filtering.runs(0, 1), Some(vec![(7, 1)]));
        assert_eq!(filtering.runs(0, 2), None);
        assert_eq!(filtering.runs(1, 1), None);
        filtering.shared.complete.store(true, Ordering::Release);
        assert_eq!(filtering.runs(0, 2), Some(vec![(7, 1)]));
        assert_eq!(filtering.progress().found, 1);
    }
}
