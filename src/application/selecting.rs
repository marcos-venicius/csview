//! The selected cells (FR-43): counted and summed for the status bar
//! (FR-56), or copied as TSV (FR-44), in the background when there are too
//! many of them to read at once. Dropping either one cancels it.
//!
//! The rows are read in the file's order, whatever the order shown, which
//! is the one way through a large file that is fast: each row is placed by
//! its position among the rows shown.

use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use super::finding::Shown;
use super::ports::ByteSource;
use super::scan::{Scan, Step};
use crate::domain::dialect::Dialect;
use crate::domain::records::RecordReader;
use crate::domain::tally::Tally;
use crate::domain::tsv::{self, Tsv};
use crate::domain::types::Separators;

/// The cells selected: a block of the rows shown and of the columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    /// The first row's place among the rows shown (from 0).
    pub first_row: usize,
    /// The last row's place, or `None` for the last row shown, which may
    /// not be known yet.
    pub last_row: Option<usize>,
    /// The first column (from 0).
    pub first_column: usize,
    /// The last column.
    pub last_column: usize,
}

impl Range {
    fn columns(&self) -> RangeInclusive<usize> {
        self.first_column..=self.last_column
    }

    fn holds(&self, position: usize) -> bool {
        position >= self.first_row && self.last_row.is_none_or(|last| position <= last)
    }
}

/// How the cells of each column add up: `numbers[column]` holds the
/// separators of a column of numbers, and `None` for any other.
pub type Numbers = Vec<Option<Separators>>;

/// Adds the cells of one row in `range`'s columns to `tally`.
pub fn tally_row<'a>(
    tally: &mut Tally,
    cells: impl IntoIterator<Item = &'a [u8]>,
    range: &Range,
    numbers: &Numbers,
) {
    for (column, cell) in cells.into_iter().enumerate().skip(range.first_column) {
        if column > range.last_column {
            break;
        }
        tally.observe(cell, numbers.get(column).copied().flatten());
    }
}

/// The cells of one row in `range`'s columns, a blank one for each the row
/// lacks.
pub fn cells_in<'a>(cells: &'a [String], range: &Range) -> impl Iterator<Item = &'a str> {
    range
        .columns()
        .map(|column| cells.get(column).map_or("", String::as_str))
}

/// How far a count or a copy has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionProgress {
    /// Data bytes looked at so far.
    pub scanned: usize,
    /// Whether every row selected has been read.
    pub complete: bool,
}

/// A background job over the rows selected, with its result once done.
#[derive(Debug)]
struct Job<T> {
    shared: Arc<Shared<T>>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Debug)]
struct Shared<T> {
    scan: Scan,
    result: Mutex<Option<T>>,
    /// Whether `result` was put in place, even if taken since.
    done: AtomicBool,
}

impl<T: Send + 'static> Job<T> {
    fn start(dialect: Dialect, run: impl FnOnce(&Scan) -> T + Send + 'static) -> Self {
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

    fn progress(&self) -> SelectionProgress {
        SelectionProgress {
            scanned: self.shared.scan.scanned(),
            complete: self.shared.done.load(Ordering::Acquire),
        }
    }

    fn with_result<R>(&self, read: impl FnOnce(&mut Option<T>) -> R) -> R {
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

/// The count and the sum of the cells selected, worked out in the
/// background.
#[derive(Debug)]
pub struct Measuring(Job<Tally>);

impl Measuring {
    /// Starts counting the cells of `range` in the rows of `source` that
    /// are `shown`, read as `dialect` says, their numbers as `numbers` says.
    #[must_use]
    pub fn start(
        source: Arc<dyn ByteSource>,
        dialect: Dialect,
        shown: Shown,
        range: Range,
        numbers: Numbers,
    ) -> Self {
        Self(Job::start(dialect, move |scan| {
            let mut tally = Tally::default();
            walk(
                source.bytes(),
                dialect,
                &shown,
                &range,
                scan,
                |_, row, reader| {
                    tally_row(
                        &mut tally,
                        shown.overlay.fields(row, reader),
                        &range,
                        &numbers,
                    );
                },
            );
            tally
        }))
    }

    /// How far it has got.
    #[must_use]
    pub fn progress(&self) -> SelectionProgress {
        self.0.progress()
    }

    /// The count and the sum, once every row has been read.
    #[must_use]
    pub fn tally(&self) -> Option<Tally> {
        self.0.with_result(|result| *result)
    }
}

/// Cells copied as TSV: the text, and how many rows it holds.
pub type Copied = (String, usize);

/// The cells selected as TSV, written in the background.
#[derive(Debug)]
pub struct Copying(Job<Copied>);

impl Copying {
    /// Starts writing the cells of `range` in the rows of `source` that are
    /// `shown`, read as `dialect` says, in the order shown.
    #[must_use]
    pub fn start(
        source: Arc<dyn ByteSource>,
        dialect: Dialect,
        shown: Shown,
        range: Range,
    ) -> Self {
        Self(Job::start(dialect, move |scan| {
            copy(source.bytes(), dialect, &shown, &range, scan)
        }))
    }

    /// How far it has got.
    #[must_use]
    pub fn progress(&self) -> SelectionProgress {
        self.0.progress()
    }

    /// The text and its rows, once written, which only the first call
    /// gets.
    #[must_use]
    pub fn take(&self) -> Option<Copied> {
        self.0.with_result(Option::take)
    }
}

/// Writes the cells of `range` in the rows of `bytes` that are `shown` as
/// TSV, in the order shown.
fn copy(bytes: &[u8], dialect: Dialect, shown: &Shown, range: &Range, scan: &Scan) -> Copied {
    let encoding = dialect.encoding;
    let line = |row: usize, reader: &RecordReader<'_>, text: &mut String| {
        let cells = shown.overlay.decode(row, reader, encoding);
        tsv::push_row(text, cells_in(&cells, range));
    };
    if shown.order.is_none() {
        // The rows come in the order shown.
        let mut tsv = Tsv::default();
        walk(bytes, dialect, shown, range, scan, |_, row, reader| {
            tsv.push_row_with(|text| line(row, reader, text));
        });
        let rows = tsv.rows();
        return (tsv.into_text(), rows);
    }
    // Each row's text is kept where it lands, and put in order at the end.
    let mut text = String::new();
    let mut spans: Vec<Option<(usize, usize)>> = Vec::new();
    walk(bytes, dialect, shown, range, scan, |slot, row, reader| {
        let start = text.len();
        line(row, reader, &mut text);
        if spans.len() <= slot {
            spans.resize(slot + 1, None);
        }
        spans[slot] = Some((start, text.len()));
    });
    let mut tsv = Tsv::default();
    for &(start, end) in spans.iter().flatten() {
        tsv.push_row_with(|row| row.push_str(&text[start..end]));
    }
    let rows = tsv.rows();
    (tsv.into_text(), rows)
}

/// Tells `visit` of each row of `bytes` that `range` selects among those
/// `shown`, in the file's order, with its place in the range (from 0) and
/// its row in the file.
/// Stops once no row after it can be selected.
fn walk(
    bytes: &[u8],
    dialect: Dialect,
    shown: &Shown,
    range: &Range,
    scan: &Scan,
    mut visit: impl FnMut(usize, usize, &RecordReader<'_>),
) {
    let Some(order) = &shown.order else {
        // The rows come in the order shown, which is the file's.
        let mut position = 0;
        scan.run(bytes, dialect, |step| {
            let Step::Record(row, reader) = step else {
                return;
            };
            if !shown.overlay.passes(shown.matcher.as_ref(), row, reader) {
                return;
            }
            if range.holds(position) {
                visit(position - range.first_row, row, reader);
            }
            position += 1;
            if range.last_row.is_some_and(|last| position > last) {
                scan.cancel();
            }
        });
        return;
    };
    // The rows of the range, by number in the file: their places.
    let last = range
        .last_row
        .map_or(order.len(), |last| last.saturating_add(1).min(order.len()));
    let rows = order.get(range.first_row..last).unwrap_or_default();
    let size = rows.iter().max().map_or(0, |&row| row as usize + 1);
    let mut slots = vec![u32::MAX; size];
    for (slot, &row) in (0u32..).zip(rows) {
        slots[row as usize] = slot;
    }
    let mut left = rows.len();
    scan.run(bytes, dialect, |step| {
        if let Step::Record(row, reader) = step
            && let Some(&slot) = slots.get(row).filter(|&&slot| slot != u32::MAX)
        {
            visit(slot as usize, row, reader);
            left -= 1;
            if left == 0 {
                scan.cancel();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::domain::dialect::Encoding;
    use crate::domain::filter::{Filter, Matcher, Rule};
    use crate::domain::types::BRAZILIAN;

    const DIALECT: Dialect = Dialect {
        delimiter: b',',
        encoding: Encoding::Utf8 { bom: false },
        has_header: true,
    };

    const TEXT: &str = "n,city,v\n1,Rio,\"1,5\"\n2,\"São\nPaulo\",2\n3,Belém,x\n4,Rio,\n";

    fn range(rows: (usize, Option<usize>), columns: (usize, usize)) -> Range {
        Range {
            first_row: rows.0,
            last_row: rows.1,
            first_column: columns.0,
            last_column: columns.1,
        }
    }

    fn source(text: &str) -> Arc<dyn ByteSource> {
        Arc::new(text.as_bytes().to_vec())
    }

    fn wait(progress: impl Fn() -> SelectionProgress) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !progress().complete {
            assert!(Instant::now() < deadline, "the job never finished");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn copied(text: &str, shown: Shown, range: Range) -> String {
        let copying = Copying::start(source(text), DIALECT, shown, range);
        wait(|| copying.progress());
        let (copied, rows) = copying.take().unwrap();
        let lines = if copied.is_empty() {
            0
        } else {
            copied.matches('\n').count() + 1
        };
        // A line break in a cell is quoted, never a row of its own.
        assert_eq!(
            rows,
            lines - copied.matches("\"São\nPaulo\"").count(),
            "rows of {copied:?}"
        );
        assert_eq!(copying.take(), None, "only taken once");
        assert!(copying.progress().complete);
        copied
    }

    fn measured(text: &str, shown: Shown, range: Range) -> Tally {
        let numbers = vec![Some(BRAZILIAN), None, Some(BRAZILIAN)];
        let measuring = Measuring::start(source(text), DIALECT, shown, range, numbers);
        wait(|| measuring.progress());
        measuring.tally().unwrap()
    }

    fn rio() -> Matcher {
        let filter = Filter {
            column: 1,
            rule: Rule::Values {
                values: ["Rio".to_owned()].into(),
                blanks: false,
            },
        };
        Matcher::new(vec![filter], DIALECT.encoding).unwrap()
    }

    fn sorted(order: &[u32]) -> Shown {
        Shown {
            matcher: None,
            order: Some(order.into()),
            ..Shown::default()
        }
    }

    #[test]
    fn copies_a_block_in_the_order_shown() {
        let all = Shown::default();
        assert_eq!(
            copied(TEXT, all.clone(), range((0, None), (0, 2))),
            "1\tRio\t1,5\n2\t\"São\nPaulo\"\t2\n3\tBelém\tx\n4\tRio\t"
        );
        assert_eq!(
            copied(TEXT, all.clone(), range((1, Some(2)), (1, 1))),
            "\"São\nPaulo\"\nBelém"
        );
        assert_eq!(
            copied(TEXT, all.clone(), range((3, Some(9)), (2, 4))),
            "\t\t"
        );
        assert_eq!(copied(TEXT, all, range((7, None), (0, 0))), "");
        let filtered = Shown {
            matcher: Some(rio()),
            order: None,
            ..Shown::default()
        };
        assert_eq!(
            copied(TEXT, filtered, range((1, Some(1)), (0, 1))),
            "4\tRio"
        );
        assert_eq!(
            copied(TEXT, sorted(&[3, 0, 2, 1]), range((1, Some(2)), (0, 0))),
            "1\n3"
        );
        assert_eq!(
            copied(TEXT, sorted(&[3, 0, 2, 1]), range((0, None), (0, 0))),
            "4\n1\n3\n2"
        );
        assert_eq!(copied(TEXT, sorted(&[3, 0]), range((2, None), (0, 0))), "");
    }

    #[test]
    fn counts_and_sums_a_block() {
        let all = Shown::default();
        let tally = measured(TEXT, all.clone(), range((0, None), (0, 2)));
        assert_eq!(tally.count, 11);
        assert_eq!(tally.sum.text().as_deref(), Some("13.5"));
        let tally = measured(TEXT, all, range((1, Some(2)), (1, 2)));
        assert_eq!((tally.count, tally.sum.text().as_deref()), (4, Some("2")));
        let tally = measured(TEXT, sorted(&[3, 1]), range((0, Some(0)), (0, 2)));
        assert_eq!((tally.count, tally.sum.text().as_deref()), (2, Some("4")));
        let filtered = Shown {
            matcher: Some(rio()),
            order: None,
            ..Shown::default()
        };
        let tally = measured(TEXT, filtered, range((0, None), (0, 0)));
        assert_eq!((tally.count, tally.sum.text().as_deref()), (2, Some("5")));
    }

    #[test]
    fn stops_after_the_last_row_selected() {
        let text = format!("n\n{}", "1\n".repeat(crate::domain::index::STRIDE * 4));
        let copying = Copying::start(
            source(&text),
            DIALECT,
            Shown::default(),
            range((0, Some(0)), (0, 0)),
        );
        wait(|| copying.progress());
        assert!(
            copying.progress().scanned < text.len() / 2,
            "read on past the range"
        );
        let shown = sorted(&[0]);
        let copying = Copying::start(source(&text), DIALECT, shown, range((0, None), (0, 0)));
        wait(|| copying.progress());
        assert!(
            copying.progress().scanned < text.len() / 2,
            "read on past the range"
        );
        assert_eq!(copying.take(), Some(("1".to_owned(), 1)));
    }

    #[test]
    fn a_row_with_fewer_cells_counts_none_for_them() {
        let range = range((0, None), (1, 3));
        let mut tally = Tally::default();
        tally_row(
            &mut tally,
            [b"9".as_slice(), b"8"],
            &range,
            &vec![None, Some(BRAZILIAN)],
        );
        assert_eq!((tally.count, tally.sum.text().as_deref()), (1, Some("8")));
        let cells = ["a".to_owned(), "b".to_owned()];
        assert_eq!(cells_in(&cells, &range).collect::<Vec<_>>(), ["b", "", ""]);
    }

    #[test]
    fn dropping_a_job_stops_it() {
        let text = format!("n\n{}", "1\n".repeat(4_000_000));
        let all = range((0, None), (0, 0));
        let measuring = Measuring::start(source(&text), DIALECT, Shown::default(), all, Vec::new());
        let shared = Arc::clone(&measuring.0.shared);
        drop(measuring);
        assert_eq!(Arc::strong_count(&shared), 1, "the worker still runs");
        assert!(
            shared.scan.scanned() < text.len() / 2,
            "read on after the drop"
        );
        let copying = Copying::start(source(&text), DIALECT, Shown::default(), all);
        let shared = Arc::clone(&copying.0.shared);
        drop(copying);
        assert_eq!(Arc::strong_count(&shared), 1, "the worker still runs");
        assert!(
            shared.scan.scanned() < text.len() / 2,
            "read on after the drop"
        );
    }

    /// The rows `walk` visits, with their places in the range.
    fn walked(text: &str, shown: &Shown, range: &Range) -> Vec<(usize, String)> {
        let mut visited = Vec::new();
        let scan = Scan::new(0);
        walk(
            text.as_bytes(),
            DIALECT,
            shown,
            range,
            &scan,
            |slot, _, reader| {
                let first = reader.fields().next().unwrap_or_default();
                visited.push((slot, String::from_utf8_lossy(first).into_owned()));
            },
        );
        visited
    }

    #[test]
    fn each_row_comes_with_its_place_in_the_range() {
        let range = range((1, Some(2)), (0, 0));
        let visits = |rows: &[(usize, &str)]| -> Vec<(usize, String)> {
            rows.iter()
                .map(|&(slot, row)| (slot, row.to_owned()))
                .collect()
        };
        assert_eq!(
            walked(TEXT, &Shown::default(), &range),
            visits(&[(0, "2"), (1, "3")])
        );
        assert_eq!(
            walked(TEXT, &sorted(&[3, 2, 0, 1]), &range),
            visits(&[(1, "1"), (0, "3")])
        );
    }

    #[test]
    fn a_range_that_ends_on_a_new_batch_reads_it() {
        use crate::domain::index::STRIDE;
        let rows: Vec<String> = (0..STRIDE + 2).map(|row| row.to_string()).collect();
        let text = format!("n\n{}\n", rows.join("\n"));
        let range = range((STRIDE - 1, Some(STRIDE)), (0, 0));
        let expected = format!("{}\n{}", STRIDE - 1, STRIDE);
        assert_eq!(copied(&text, Shown::default(), range), expected);
    }
}
