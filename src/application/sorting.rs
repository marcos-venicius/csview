//! A sort run over a whole file in the background (FR-27, FR-30, NFR-09):
//! the rows that pass the filter, if any, in the order of the criteria.
//! Dropping the run cancels it.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};

use super::ports::ByteSource;
use super::scan::{Overlay, Scan, Step};
use crate::domain::dialect::Dialect;
use crate::domain::filter::Matcher;
use crate::domain::layout::{Moved, reorder};
use crate::domain::sort::{Criterion, Sorter};

/// How far a sort has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortProgress {
    /// Data bytes looked at so far.
    pub scanned: usize,
    /// Whether the rows are in order.
    pub complete: bool,
}

/// A sort running over a file.
#[derive(Debug)]
pub struct Sorting {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Debug)]
struct Shared {
    scan: Scan,
    /// Set as the scan is, for the sort that comes after it.
    cancel: AtomicBool,
    order: OnceLock<Arc<[u32]>>,
}

impl Sorting {
    /// Starts putting the data rows of `source`, read as `dialect` says,
    /// that pass `matcher` (every row, without one) in the order of
    /// `criteria`.
    #[must_use]
    pub fn start(
        source: Arc<dyn ByteSource>,
        dialect: Dialect,
        matcher: Option<Matcher>,
        criteria: Vec<Criterion>,
        overlay: Overlay,
    ) -> Self {
        let shared = Arc::new(Shared {
            scan: Scan::new(dialect.encoding.preamble_len()),
            cancel: AtomicBool::new(false),
            order: OnceLock::new(),
        });
        let worker = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || {
                sort(
                    source.bytes(),
                    dialect,
                    matcher.as_ref(),
                    &criteria,
                    &overlay,
                    &shared,
                );
            })
        };
        Self {
            shared,
            worker: Some(worker),
        }
    }

    /// How far the sort has got.
    #[must_use]
    pub fn progress(&self) -> SortProgress {
        SortProgress {
            scanned: self.shared.scan.scanned(),
            complete: self.shared.order.get().is_some(),
        }
    }

    /// The order of this sort, once done, as `moved` leaves it (FR-37): a
    /// sort that needs no scan. `None` while it goes on.
    #[must_use]
    pub fn moved(&self, moved: &Moved) -> Option<Self> {
        let order: Arc<[u32]> = reorder(self.order()?, moved).into();
        Some(Self {
            shared: Arc::new(Shared {
                scan: Scan::done(),
                cancel: AtomicBool::new(false),
                order: OnceLock::from(order),
            }),
            worker: None,
        })
    }

    /// The rows in order, by position (from 0), once sorted.
    #[must_use]
    pub fn order(&self) -> Option<&[u32]> {
        self.shared.order.get().map(|order| &**order)
    }

    /// [`Sorting::order`], to keep beyond the sort, such as for a search.
    #[must_use]
    pub fn shared_order(&self) -> Option<Arc<[u32]>> {
        self.shared.order.get().cloned()
    }
}

impl Drop for Sorting {
    fn drop(&mut self) {
        self.shared.scan.cancel();
        self.shared
            .cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            // A panic in the worker has nothing left to report to.
            worker.join().ok();
        }
    }
}

/// Puts the rows of `bytes` that pass `matcher` in the order of `criteria`.
fn sort(
    bytes: &[u8],
    dialect: Dialect,
    matcher: Option<&Matcher>,
    criteria: &[Criterion],
    overlay: &Overlay,
    shared: &Shared,
) {
    let mut sorter = Some(Sorter::new(criteria));
    shared.scan.run(bytes, dialect, overlay.layout(), |step| {
        let Some(keys) = &mut sorter else {
            return;
        };
        match step {
            Step::Record(row, reader) => {
                if overlay.passes(matcher, row, reader) {
                    keys.observe(row.position, |column| overlay.cell(row, reader, column));
                }
            }
            Step::Batch { finished: true } => {
                if let Some(keys) = sorter.take() {
                    let order = keys.finish(dialect.encoding, &shared.cancel);
                    shared.order.set(order.into()).ok();
                }
            }
            Step::Batch { finished: false } => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::domain::collate::Collation;
    use crate::domain::dialect::Encoding;
    use crate::domain::filter::{Filter, Rule};
    use crate::domain::index::STRIDE;
    use crate::domain::sort::Direction;

    const DIALECT: Dialect = Dialect {
        delimiter: b',',
        encoding: Encoding::Utf8 { bom: false },
        has_header: true,
    };

    const BY_NAME: Criterion = Criterion {
        column: 1,
        direction: Direction::Ascending,
        collation: Collation::Text,
    };

    fn sorted(text: &str, matcher: Option<Matcher>) -> (Sorting, SortProgress) {
        let sorting = Sorting::start(
            Arc::new(text.as_bytes().to_vec()),
            DIALECT,
            matcher,
            vec![BY_NAME],
            Overlay::default(),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let progress = sorting.progress();
            if progress.complete {
                return (sorting, progress);
            }
            assert!(Instant::now() < deadline, "the sort never finished");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn sorts_the_rows() {
        let text = "id,name\n0,c\n1,a\n2,b\n";
        let (sorting, progress) = sorted(text, None);
        assert_eq!(sorting.order(), Some([1, 2, 0].as_slice()));
        assert_eq!(
            sorting.shared_order().as_deref(),
            Some([1, 2, 0].as_slice())
        );
        assert_eq!(progress.scanned, text.len());
    }

    #[test]
    fn sorts_only_the_rows_that_pass() {
        let matcher = Matcher::new(
            vec![Filter {
                column: 0,
                rule: Rule::NotEmpty,
            }],
            DIALECT.encoding,
        )
        .unwrap();
        let (sorting, _) = sorted("id,name\n0,c\n,a\n2,b\n", Some(matcher));
        assert_eq!(sorting.order(), Some([2, 0].as_slice()));
    }

    #[test]
    fn sorts_past_a_whole_stride() {
        let mut text = String::from("id,name\n");
        for row in 0..STRIDE * 2 {
            writeln!(text, "{row},b").ok();
        }
        text.push_str("last,a\n");
        let (sorting, _) = sorted(&text, None);
        let order = sorting.order().unwrap();
        assert_eq!(order.len(), STRIDE * 2 + 1);
        assert_eq!(order[0] as usize, STRIDE * 2);
        assert_eq!(order[1], 0, "ties keep the file's order");
    }

    #[test]
    fn dropping_the_sort_stops_it() {
        let text = "id,name\n".to_owned() + &"1,a\n".repeat(5_000_000);
        let sorting = Sorting::start(
            Arc::new(text.into_bytes()),
            DIALECT,
            None,
            vec![BY_NAME],
            Overlay::default(),
        );
        let shared = Arc::clone(&sorting.shared);
        drop(sorting);
        // The worker's own reference is gone only once it has stopped.
        assert_eq!(Arc::strong_count(&shared), 1);
        assert_eq!(shared.order.get(), None);
        assert!(shared.cancel.load(std::sync::atomic::Ordering::Relaxed));
    }
}
