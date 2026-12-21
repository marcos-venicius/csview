//! A column's values counted over a whole file in the background, for the
//! filter by values (FR-22). Only the rows that pass the other columns'
//! filters count, as in a spreadsheet. Dropping the count stops it.

use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};

use super::ports::ByteSource;
use super::scan::{Overlay, Scan, Step};
use crate::domain::collate::Collation;
use crate::domain::dialect::Dialect;
use crate::domain::filter::Matcher;
use crate::domain::values::{ValueCounter, ValueCounts};

/// How far a count has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountProgress {
    /// Data bytes looked at so far.
    pub scanned: usize,
    /// Whether the counts are ready.
    pub complete: bool,
}

/// A column's values being counted.
#[derive(Debug)]
pub struct Counting {
    column: usize,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Debug)]
struct Shared {
    scan: Scan,
    counts: OnceLock<ValueCounts>,
}

/// What a count looks at.
#[derive(Debug)]
pub struct CountRequest {
    /// The column whose values are counted.
    pub column: usize,
    /// The rows that count: those that pass, or every row.
    pub matcher: Option<Matcher>,
    /// The order the values are listed in.
    pub collation: Collation,
    /// The user's changes. The rows that count pass the other filters as
    /// they would run now.
    pub overlay: Overlay,
}

impl Counting {
    /// Starts counting, in the data rows of `source` read as `dialect`
    /// says, what `request` asks for.
    #[must_use]
    pub fn start(source: Arc<dyn ByteSource>, dialect: Dialect, request: CountRequest) -> Self {
        let shared = Arc::new(Shared {
            scan: Scan::new(dialect.encoding.preamble_len()),
            counts: OnceLock::new(),
        });
        let column = request.column;
        let worker = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || count(source.bytes(), dialect, &request, &shared))
        };
        Self {
            column,
            shared,
            worker: Some(worker),
        }
    }

    /// The column counted.
    #[must_use]
    pub const fn column(&self) -> usize {
        self.column
    }

    /// How far the count has got.
    #[must_use]
    pub fn progress(&self) -> CountProgress {
        CountProgress {
            scanned: self.shared.scan.scanned(),
            complete: self.shared.counts.get().is_some(),
        }
    }

    /// The counts, once ready.
    #[must_use]
    pub fn counts(&self) -> Option<&ValueCounts> {
        self.shared.counts.get()
    }
}

impl Drop for Counting {
    fn drop(&mut self) {
        self.shared.scan.cancel();
        if let Some(worker) = self.worker.take() {
            // A panic in the worker has nothing left to report to.
            worker.join().ok();
        }
    }
}

/// Counts the values `request` asks for in `bytes`. Stops as soon as there
/// are too many to list.
fn count(bytes: &[u8], dialect: Dialect, request: &CountRequest, shared: &Shared) {
    let mut counter = Some(ValueCounter::new());
    shared
        .scan
        .run(bytes, dialect, request.overlay.layout(), |step| {
            let Some(counting) = &mut counter else {
                return;
            };
            match step {
                Step::Record(row, reader) => {
                    let overlay = &request.overlay;
                    if overlay.passes(request.matcher.as_ref(), row, reader) {
                        counting
                            .observe(overlay.cell(row, reader, request.column), dialect.encoding);
                    }
                }
                Step::Batch { finished } => {
                    if finished || counting.is_too_many() {
                        if let Some(done) = counter.take() {
                            shared.counts.set(done.finish(request.collation)).ok();
                        }
                        shared.scan.cancel();
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::domain::dialect::Encoding;
    use crate::domain::filter::{Filter, Rule};
    use crate::domain::index::STRIDE;
    use crate::domain::values::MAX_VALUES;

    const DIALECT: Dialect = Dialect {
        delimiter: b',',
        encoding: Encoding::Utf8 { bom: false },
        has_header: true,
    };

    fn counted(text: String, request: CountRequest) -> (Counting, CountProgress) {
        let counting = Counting::start(Arc::new(text.into_bytes()), DIALECT, request);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let progress = counting.progress();
            if progress.complete {
                return (counting, progress);
            }
            assert!(Instant::now() < deadline, "the count never finished");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn every_row(column: usize) -> CountRequest {
        CountRequest {
            column,
            matcher: None,
            collation: Collation::Text,
            overlay: Overlay::default(),
        }
    }

    #[test]
    fn counts_a_column() {
        let text = "uf,city\nSP,a\nRJ,b\nSP,\nSP\n,c\n".to_owned();
        let length = text.len();
        let (counting, progress) = counted(text, every_row(0));
        assert_eq!(counting.column(), 0);
        assert_eq!(progress.scanned, length);
        let counts = counting.counts().unwrap();
        assert_eq!(counts.values, [("RJ".to_owned(), 1), ("SP".to_owned(), 3)]);
        assert_eq!(counts.blanks, 1);
        let (counting, _) = counted("uf,city\nSP,a\nSP\n".to_owned(), every_row(1));
        assert_eq!(
            counting.counts().unwrap().blanks,
            1,
            "a short row is blank there"
        );
    }

    #[test]
    fn only_rows_that_pass_count() {
        let matcher = Matcher::new(
            vec![Filter {
                column: 1,
                rule: Rule::NotEmpty,
            }],
            DIALECT.encoding,
        )
        .unwrap();
        let request = CountRequest {
            matcher: Some(matcher),
            ..every_row(0)
        };
        let (counting, _) = counted("uf,city\nSP,a\nRJ,\nSP,\nMG,b\n".to_owned(), request);
        let counts = counting.counts().unwrap();
        assert_eq!(counts.values, [("MG".to_owned(), 1), ("SP".to_owned(), 1)]);
    }

    #[test]
    fn stops_once_there_are_too_many() {
        let mut text = String::from("id\n");
        for i in 0..=MAX_VALUES + STRIDE * 3 {
            writeln!(text, "{i}").ok();
        }
        let length = text.len();
        let (counting, progress) = counted(text, every_row(0));
        let counts = counting.counts().unwrap();
        assert!(counts.too_many);
        assert_eq!(counts.values, []);
        assert!(
            progress.scanned < length,
            "the rest of the file was not read"
        );
    }

    #[test]
    fn reads_past_a_whole_stride() {
        let mut text = String::from("id\n");
        for i in 0..STRIDE * 2 {
            writeln!(text, "{}", i % 3).ok();
        }
        text.push_str("last\n");
        let (counting, _) = counted(text, every_row(0));
        let values: Vec<&str> = counting
            .counts()
            .unwrap()
            .values
            .iter()
            .map(|(value, _)| value.as_str())
            .collect();
        assert_eq!(values, ["0", "1", "2", "last"]);
    }

    #[test]
    fn dropping_the_count_stops_it() {
        let text = "id\n".to_owned() + &"1\n".repeat(5_000_000);
        let counting = Counting::start(Arc::new(text.into_bytes()), DIALECT, every_row(0));
        let shared = Arc::clone(&counting.shared);
        drop(counting);
        // The worker's own reference is gone only once it has stopped.
        assert_eq!(Arc::strong_count(&shared), 1);
        assert_eq!(shared.counts.get(), None);
    }
}
