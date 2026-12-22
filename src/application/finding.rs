//! A search over a whole file in the background (FR-31, NFR-09): the cells
//! that hold what is looked for, in the rows shown and in their order.
//! Dropping the search cancels it.

use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};

use super::ports::ByteSource;
use super::scan::{Overlay, Scan, Step};
use crate::domain::dialect::Dialect;
use crate::domain::filter::Matcher;
use crate::domain::find::{Finder, Hits};

/// How far a search has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FindProgress {
    /// Data bytes looked at so far.
    pub scanned: usize,
    /// Whether every row has been looked at.
    pub complete: bool,
}

/// A search running over a file.
#[derive(Debug)]
pub struct Finding {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Debug)]
struct Shared {
    scan: Scan,
    hits: OnceLock<Hits>,
}

/// The rows shown, as a search walks them.
#[derive(Debug, Clone, Default)]
pub struct Shown {
    /// The filter: rows that do not pass it are not shown.
    pub matcher: Option<Matcher>,
    /// The order of the rows shown, by number in the file, when sorted;
    /// the file's order without it.
    pub order: Option<Arc<[u32]>>,
    /// The user's changes.
    pub overlay: Overlay,
    /// The columns hidden (FR-42), in order: a copy, a count or a sum
    /// leaves them out.
    pub hidden: Arc<[usize]>,
}

impl Finding {
    /// Starts looking for `finder`'s matches in the data rows of `source`,
    /// read as `dialect` says, that are `shown`.
    #[must_use]
    pub fn start(
        source: Arc<dyn ByteSource>,
        dialect: Dialect,
        shown: Shown,
        finder: Finder,
    ) -> Self {
        let shared = Arc::new(Shared {
            scan: Scan::new(dialect.encoding.preamble_len()),
            hits: OnceLock::new(),
        });
        let worker = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || find(source.bytes(), dialect, &shown, &finder, &shared))
        };
        Self {
            shared,
            worker: Some(worker),
        }
    }

    /// How far the search has got.
    #[must_use]
    pub fn progress(&self) -> FindProgress {
        FindProgress {
            scanned: self.shared.scan.scanned(),
            complete: self.shared.hits.get().is_some(),
        }
    }

    /// The rows that hold matches, once every row has been looked at.
    #[must_use]
    pub fn hits(&self) -> Option<&Hits> {
        self.shared.hits.get()
    }
}

impl Drop for Finding {
    fn drop(&mut self) {
        self.shared.scan.cancel();
        if let Some(worker) = self.worker.take() {
            // A panic in the worker has nothing left to report to.
            worker.join().ok();
        }
    }
}

/// Finds `finder`'s matches in the rows of `bytes` that are `shown`.
fn find(bytes: &[u8], dialect: Dialect, shown: &Shown, finder: &Finder, shared: &Shared) {
    // Without an order, the rows come in the order shown; with one, the
    // matches are put in it at the end.
    let mut hits = Hits::default();
    let mut found = Hits::default();
    let mut position = 0;
    shared
        .scan
        .run(bytes, dialect, shown.overlay.layout(), |step| match step {
            Step::Record(row, reader) => {
                let overlay = &shown.overlay;
                if overlay.passes(shown.matcher.as_ref(), row, reader) {
                    let cells = finder.columns(overlay.fields(row, reader)).len();
                    if shown.order.is_some() {
                        found.push(row.position, cells);
                    } else {
                        hits.push(position, cells);
                    }
                    position += 1;
                }
            }
            Step::Batch { finished: true } => {
                if let Some(order) = &shown.order {
                    hits = in_order(order, &found);
                }
                shared.hits.set(std::mem::take(&mut hits)).ok();
            }
            Step::Batch { finished: false } => {}
        });
}

/// The rows of `found`, by number in the file, put in `order`.
fn in_order(order: &[u32], found: &Hits) -> Hits {
    // A bit per row tells, without a search, which rows hold matches.
    let last = found.positions().last().unwrap_or(0);
    let mut holds = vec![0u64; last / 64 + 1];
    for row in found.positions() {
        holds[row / 64] |= 1 << (row % 64);
    }
    let mut hits = Hits::default();
    for (position, &row) in order.iter().enumerate() {
        let row = row as usize;
        if holds
            .get(row / 64)
            .is_some_and(|bits| bits >> (row % 64) & 1 == 1)
        {
            let cells = usize::try_from(found.cells_at(row)).unwrap_or(usize::MAX);
            hits.push(position, cells);
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::domain::dialect::Encoding;
    use crate::domain::filter::{Filter, Rule};
    use crate::domain::find::{Place, Query, Step as Go};

    const DIALECT: Dialect = Dialect {
        delimiter: b',',
        encoding: Encoding::Utf8 { bom: false },
        has_header: true,
    };

    fn finder(text: &str) -> Finder {
        let query = Query {
            text: text.to_owned(),
            regex: false,
            sensitive: false,
        };
        Finder::new(query, DIALECT.encoding).unwrap().unwrap()
    }

    fn found(text: &str, shown: Shown, what: &str) -> (Finding, FindProgress) {
        let finding = Finding::start(
            Arc::new(text.as_bytes().to_vec()),
            DIALECT,
            shown,
            finder(what),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let progress = finding.progress();
            if progress.complete {
                return (finding, progress);
            }
            assert!(Instant::now() < deadline, "the search never finished");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// Every match, in order, as (position, column).
    fn walk(hits: &Hits, columns: impl Fn(usize) -> Vec<usize>) -> Vec<(usize, usize)> {
        let mut place = Place {
            position: 0,
            column: 0,
        };
        let mut seen: Vec<(usize, usize)> = Vec::new();
        for _ in 0..hits.total() {
            let next = hits.step(
                place,
                if seen.is_empty() { Go::Here } else { Go::Next },
                &columns,
            );
            place = next.unwrap().place;
            seen.push((place.position, place.column));
        }
        seen
    }

    const TEXT: &str = "a,b\nxa,1\nb,2\nax,xa\nc,3\n";

    #[test]
    fn finds_in_the_files_order() {
        let (finding, progress) = found(TEXT, Shown::default(), "A");
        let hits = finding.hits().unwrap();
        assert_eq!(hits.total(), 3);
        assert_eq!(progress.scanned, TEXT.len());
        assert_eq!(
            walk(hits, |position| if position == 0 {
                vec![0]
            } else {
                vec![0, 1]
            }),
            [(0, 0), (2, 0), (2, 1)]
        );
    }

    #[test]
    fn finds_in_quoted_cells() {
        let text = "id,city\n0,\"Belém, PA\"\n1,\"São Paulo, SP\"\n";
        let (finding, _) = found(text, Shown::default(), "Belém, PA");
        assert_eq!(finding.hits().unwrap().total(), 1);
        let (finding, _) = found(text, Shown::default(), "são paulo");
        assert_eq!(finding.hits().unwrap().total(), 1);
    }

    #[test]
    fn finds_in_the_rows_the_filter_keeps() {
        let matcher = Matcher::new(
            vec![Filter {
                column: 0,
                rule: Rule::Values {
                    values: ["ax".to_owned(), "b".to_owned(), "c".to_owned()].into(),
                    blanks: false,
                },
            }],
            DIALECT.encoding,
        )
        .unwrap();
        let shown = Shown {
            matcher: Some(matcher),
            order: None,
            ..Shown::default()
        };
        let (finding, _) = found(TEXT, shown, "a");
        let hits = finding.hits().unwrap();
        assert_eq!(hits.total(), 2, "xa,1 is filtered out");
        assert_eq!(
            walk(hits, |_| vec![0, 1]),
            [(1, 0), (1, 1)],
            "ax,xa is shown second"
        );
    }

    #[test]
    fn finds_in_the_order_shown() {
        // Rows shown: 3 (c,3), 2 (ax,xa), 0 (xa,1).
        let shown = Shown {
            matcher: None,
            order: Some(Arc::from([3, 2, 0].as_slice())),
            ..Shown::default()
        };
        let (finding, _) = found(TEXT, shown, "a");
        let hits = finding.hits().unwrap();
        assert_eq!(hits.total(), 3);
        let columns = |position| if position == 1 { vec![0, 1] } else { vec![0] };
        assert_eq!(walk(hits, columns), [(1, 0), (1, 1), (2, 0)]);
    }

    fn file_hits(rows: &[(usize, usize)]) -> Hits {
        let mut hits = Hits::default();
        for &(row, cells) in rows {
            hits.push(row, cells);
        }
        hits
    }

    #[test]
    fn puts_far_rows_in_order() {
        let found = file_hits(&[(3, 1), (64, 2), (130, 1)]);
        let mut expected = Hits::default();
        expected.push(0, 1);
        expected.push(1, 1);
        expected.push(3, 2);
        assert_eq!(in_order(&[130, 3, 5, 64, 200], &found), expected);
        assert_eq!(in_order(&[1, 2], &Hits::default()), Hits::default());
        assert_eq!(
            in_order(&[65], &file_hits(&[(1, 1)])),
            Hits::default(),
            "the same bit of another word"
        );
    }

    #[test]
    fn dropping_the_search_stops_it() {
        let text = "a\n".to_owned() + &"xa\n".repeat(5_000_000);
        let finding = Finding::start(
            Arc::new(text.into_bytes()),
            DIALECT,
            Shown::default(),
            finder("a"),
        );
        let shared = Arc::clone(&finding.shared);
        drop(finding);
        // The worker's own reference is gone only once it has stopped.
        assert_eq!(Arc::strong_count(&shared), 1);
        assert_eq!(shared.hits.get(), None);
    }
}
