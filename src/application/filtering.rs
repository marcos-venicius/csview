//! Column filters run over a whole file in the background (FR-25, NFR-09):
//! the rows found so far can be shown while the scan goes on, and dropping
//! the run cancels it, as a change of filter does.

use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};
use std::thread::{self, JoinHandle};

use super::ports::ByteSource;
use super::scan::{Overlay, Scan, Step};
use crate::domain::dialect::Dialect;
use crate::domain::filter::Matcher;
use crate::domain::layout::Moved;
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
    scan: Scan,
}

impl Shared {
    fn new(data_start: usize) -> Self {
        Self {
            rows: RwLock::new(RowSet::new()),
            scan: Scan::new(data_start),
        }
    }
}

impl Filtering {
    /// Starts looking through the data rows of `source`, read as `dialect`
    /// says, for those that pass `matcher`.
    #[must_use]
    pub fn start(
        source: Arc<dyn ByteSource>,
        dialect: Dialect,
        matcher: Matcher,
        overlay: Overlay,
    ) -> Self {
        let shared = Arc::new(Shared::new(dialect.encoding.preamble_len()));
        let worker = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || scan(source.bytes(), dialect, &matcher, &overlay, &shared))
        };
        Self {
            shared,
            worker: Some(worker),
        }
    }

    /// The rows this run found, once complete, as `moved` leaves them (FR-37):
    /// a run that needs no scan. `None` while the run goes on.
    #[must_use]
    pub fn moved(&self, moved: &Moved) -> Option<Self> {
        if !self.shared.scan.is_complete() {
            return None;
        }
        let rows = self.rows().moved(moved);
        Some(Self {
            shared: Arc::new(Shared {
                rows: RwLock::new(rows),
                scan: Scan::done(),
            }),
            worker: None,
        })
    }

    /// How far the run has got.
    #[must_use]
    pub fn progress(&self) -> FilterProgress {
        // Read before the rows, so the rows are never fewer than complete says.
        let complete = self.shared.scan.is_complete();
        FilterProgress {
            found: self.rows().count(),
            scanned: self.shared.scan.scanned(),
            complete,
        }
    }

    /// The rows at positions `first` to `first + count` among those that
    /// pass, as runs of consecutive rows (first row, count). Fewer at the
    /// end. `None` while the run has not found that many yet: ask again
    /// later.
    #[must_use]
    pub fn runs(&self, first: usize, count: usize) -> Option<Vec<(usize, usize)>> {
        let complete = self.shared.scan.is_complete();
        let rows = self.rows();
        (complete || rows.count() >= first + count).then(|| rows.runs(first, count))
    }

    /// The first row that passes and is `row` or comes after it, among
    /// those found so far: (position among those that pass, row).
    #[must_use]
    pub fn at_or_after(&self, row: usize) -> Option<(usize, usize)> {
        self.rows().at_or_after(row)
    }

    fn rows(&self) -> RwLockReadGuard<'_, RowSet> {
        self.shared
            .rows
            .read()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Filtering {
    fn drop(&mut self) {
        self.shared.scan.cancel();
        if let Some(worker) = self.worker.take() {
            // A panic in the worker has nothing left to report to.
            worker.join().ok();
        }
    }
}

/// Keeps the rows of `bytes` that pass `matcher`, a batch at a time.
fn scan(bytes: &[u8], dialect: Dialect, matcher: &Matcher, overlay: &Overlay, shared: &Shared) {
    let mut found = Vec::new();
    shared
        .scan
        .run(bytes, dialect, overlay.layout(), |step| match step {
            Step::Record(row, reader) => {
                if overlay.passes(Some(matcher), row, reader) {
                    found.push(row.position);
                }
            }
            Step::Batch { .. } => {
                let mut rows = shared.rows.write().unwrap_or_else(PoisonError::into_inner);
                for row in found.drain(..) {
                    rows.push(row);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use crate::domain::layout::Layout;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::domain::dialect::Encoding;
    use crate::domain::filter::{Filter, Rule, TextTest};
    use crate::domain::index::STRIDE;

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
        scan(
            text.as_bytes(),
            dialect(has_header),
            matcher,
            &Overlay::default(),
            &shared,
        );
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
        assert!(shared.scan.is_complete());
    }

    #[test]
    fn the_first_row_kept_at_or_after_one() {
        let text = "name\nAna\nBob\nAnabel\n";
        let filtering = Filtering::start(
            Arc::new(text.as_bytes().to_vec()),
            dialect(true),
            containing(0, "ana"),
            Overlay::default(),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !filtering.progress().complete {
            assert!(Instant::now() < deadline, "the filter never finished");
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(filtering.at_or_after(1), Some((1, 2)));
        assert_eq!(filtering.at_or_after(3), None);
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
        assert_eq!(shared.scan.scanned(), text.len());
        // A file of a whole number of strides ends too.
        let text = parity(STRIDE);
        let shared = scanned(&text, true, &containing(1, "even"));
        assert!(shared.scan.is_complete());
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
            &Overlay::default(),
            &shared,
        );
        assert_eq!(found(&shared), [(0, 1)]);
        assert_eq!(shared.scan.scanned(), 4);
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
            Overlay::default(),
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
            Overlay::default(),
        );
        let shared = Arc::clone(&filtering.shared);
        drop(filtering);
        // The worker's own reference is gone only once it has stopped.
        assert_eq!(Arc::strong_count(&shared), 1);
        assert!(!shared.scan.is_complete());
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
        shared.scan.cancel();
        scan(
            parity(10).as_bytes(),
            dialect(true),
            &containing(1, "odd"),
            &Overlay::default(),
            &shared,
        );
        assert_eq!(found(&shared), []);
        assert!(!shared.scan.is_complete());
        assert_eq!(shared.scan.scanned(), 0);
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
            Overlay::default(),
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
        filtering
            .shared
            .scan
            .run(b"", dialect(false), &Layout::default(), |_| {});
        assert_eq!(filtering.runs(0, 2), Some(vec![(7, 1)]));
        assert_eq!(filtering.progress().found, 1);
    }
}
