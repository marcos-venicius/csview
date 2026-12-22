//! An open CSV file: its dialect, its header and its rows, readable while the
//! row index is still being built in the background, and what its columns
//! hold (their types and fixed options), worked out from the whole file by a
//! second background scan.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};
use std::thread::{self, JoinHandle};

use super::counting::{CountRequest, Counting};
use super::filtering::Filtering;
use super::finding::{Finding, Shown};
use super::ports::{ByteSource, Sink};
use super::saving::Saving;
use super::scan::Overlay;
use super::scan::{Scan, Step};
use super::selecting::{Copying, Measuring, Numbers, Range};
use super::sorting::Sorting;
use crate::domain::detect::{Overrides, SAMPLE_LEN, detect, looks_binary};
use crate::domain::dialect::Dialect;
use crate::domain::edits::Edits;
use crate::domain::filter::Matcher;
use crate::domain::find::Finder;
use crate::domain::index::{RowIndex, STRIDE};
use crate::domain::layout::Layout;
use crate::domain::options::OptionGuess;
use crate::domain::records::{RecordReader, RecordSpan};
use crate::domain::sort::Criterion;
use crate::domain::types::{ColumnType, TypeGuess};

/// How far the background scan has got, in terms of data rows (the header
/// is not a row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// Data bytes scanned so far (the byte order mark is not data).
    pub bytes_scanned: usize,
    /// Data bytes in the file.
    pub bytes_total: usize,
    /// Rows indexed so far.
    pub rows: usize,
    /// Whether the whole file has been scanned.
    pub complete: bool,
    /// The largest number of fields in any record so far.
    pub columns: usize,
    /// Rows with a different number of fields than the first record.
    pub ragged_rows: usize,
    /// Data bytes looked at so far to work out what the columns hold.
    pub profile_scanned: usize,
    /// Whether what the columns hold is known.
    pub profile_complete: bool,
}

/// What a column holds, as the whole file shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnProfile {
    /// Its type (FR-18).
    pub kind: ColumnType,
    /// Its fixed options, in byte order, when it has them.
    pub options: Option<Vec<String>>,
}

impl Progress {
    /// The number of rows the file is expected to have: exact once the scan
    /// is complete, extrapolated from the bytes scanned until then.
    #[must_use]
    pub fn estimated_rows(&self) -> usize {
        if self.complete || self.bytes_scanned == 0 {
            return self.rows;
        }
        self.rows.saturating_mul(self.bytes_total) / self.bytes_scanned
    }
}

/// An open CSV file.
pub struct Document {
    source: Arc<dyn ByteSource>,
    dialect: Dialect,
    header: Option<Vec<String>>,
    shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
}

/// What the document shares with its background threads.
#[derive(Debug)]
struct Shared {
    index: RwLock<RowIndex>,
    /// The column scan.
    profile: Scan,
    /// What the columns hold, once the whole file has been looked at.
    profiles: OnceLock<Vec<ColumnProfile>>,
    cancel: AtomicBool,
}

impl Shared {
    fn new(data_start: usize) -> Self {
        Self {
            index: RwLock::new(RowIndex::new(data_start)),
            profile: Scan::new(data_start),
            profiles: OnceLock::new(),
            cancel: AtomicBool::new(false),
        }
    }
}

/// Why a file cannot be opened as a CSV.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    /// The file holds binary data (FR-20).
    Binary,
}

impl Document {
    /// Opens the CSV in `source`: detects its dialect (keeping what
    /// `overrides` sets), reads its header, and starts indexing its rows in
    /// the background, while a second scan works out what the columns hold. Rows
    /// near the start can be read at once.
    ///
    /// # Errors
    ///
    /// When the start of the file holds binary data.
    pub fn open(source: Arc<dyn ByteSource>, overrides: &Overrides) -> Result<Self, OpenError> {
        let bytes = source.bytes();
        if looks_binary(&bytes[..bytes.len().min(SAMPLE_LEN)]) {
            return Err(OpenError::Binary);
        }
        let dialect = detect(bytes, overrides);
        let data_start = dialect.encoding.preamble_len();
        let header = dialect.has_header.then(|| {
            let mut reader = RecordReader::new(bytes, data_start, dialect.delimiter);
            reader.read();
            reader.decode(dialect.encoding)
        });
        let shared = Arc::new(Shared::new(data_start));
        let indexer = {
            let source = Arc::clone(&source);
            let shared = Arc::clone(&shared);
            thread::spawn(move || {
                build_index(source.bytes(), data_start, dialect.delimiter, &shared);
            })
        };
        let profiler = {
            let source = Arc::clone(&source);
            let shared = Arc::clone(&shared);
            thread::spawn(move || profile_columns(source.bytes(), dialect, &shared))
        };
        Ok(Self {
            source,
            dialect,
            header,
            shared,
            workers: vec![indexer, profiler],
        })
    }

    /// A new file, not on disk (FR-65): a header of one column with an
    /// empty title and no rows, in UTF-8 with commas.
    #[must_use]
    pub fn blank() -> Self {
        let overrides = Overrides {
            delimiter: Some(b','),
            encoding: Some(crate::domain::dialect::Encoding::Utf8 { bom: false }),
            has_header: Some(true),
        };
        Self::open(Arc::new(b"\"\"\n".to_vec()), &overrides)
            .unwrap_or_else(|OpenError::Binary| unreachable!("an empty title is text"))
    }

    /// The dialect the file is read with.
    #[must_use]
    pub fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// The column names from the header, when the file has one.
    #[must_use]
    pub fn header(&self) -> Option<&[String]> {
        self.header.as_deref()
    }

    /// How far indexing has got.
    #[must_use]
    pub fn progress(&self) -> Progress {
        let index = self
            .shared
            .index
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let data_start = self.dialect.encoding.preamble_len();
        let header_rows = usize::from(self.dialect.has_header);
        Progress {
            bytes_scanned: index.scanned_to() - data_start,
            bytes_total: self.source.bytes().len() - data_start,
            rows: index.records().saturating_sub(header_rows),
            complete: index.is_complete(),
            columns: index.max_fields(),
            ragged_rows: index.ragged_records(),
            profile_scanned: self.shared.profile.scanned(),
            profile_complete: self.shared.profiles.get().is_some(),
        }
    }

    /// What each column holds, once the whole file has been looked at.
    #[must_use]
    pub fn profiles(&self) -> Option<&[ColumnProfile]> {
        self.shared.profiles.get().map(Vec::as_slice)
    }

    /// Up to `count` data rows from row `first` (0 is the first row after the
    /// header), decoded. Fewer when the file ends sooner. `None` while
    /// indexing has not got near `first` yet: ask again later.
    #[must_use]
    pub fn rows(&self, first: usize, count: usize) -> Option<Vec<Vec<String>>> {
        let index = self
            .shared
            .index
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        read_rows(self.source.bytes(), self.dialect, &index, first, count)
    }

    /// The data rows in `runs` of consecutive rows (first row, count), in
    /// order. `None` while indexing has not got near one of them yet.
    #[must_use]
    pub fn rows_in(&self, runs: &[(usize, usize)]) -> Option<Vec<Vec<String>>> {
        let index = self
            .shared
            .index
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let mut rows = Vec::new();
        for &(first, count) in runs {
            rows.extend(read_rows(
                self.source.bytes(),
                self.dialect,
                &index,
                first,
                count,
            )?);
        }
        Some(rows)
    }

    /// Starts counting a column's values, as `request` asks.
    #[must_use]
    pub fn count_values(&self, request: CountRequest) -> Counting {
        Counting::start(Arc::clone(&self.source), self.dialect, request)
    }

    /// Starts looking for `finder`'s matches in the rows `shown`.
    #[must_use]
    pub fn find(&self, shown: Shown, finder: Finder) -> Finding {
        Finding::start(Arc::clone(&self.source), self.dialect, shown, finder)
    }

    /// Starts counting and summing the cells of `range` in the rows `shown`,
    /// their numbers as `numbers` says.
    #[must_use]
    pub fn measure(&self, shown: Shown, range: Range, numbers: Numbers) -> Measuring {
        Measuring::start(
            Arc::clone(&self.source),
            self.dialect,
            shown,
            range,
            numbers,
        )
    }

    /// Starts saving the file with `edits`, as `target` says, into `sink`
    /// (FR-48 to FR-50).
    #[must_use]
    pub fn save(&self, target: Dialect, edits: Arc<Edits>, sink: Box<dyn Sink>) -> Saving {
        let columns = edits.columns(self.progress().columns);
        Saving::start(
            Arc::clone(&self.source),
            self.dialect,
            target,
            edits,
            columns,
            sink,
        )
    }

    /// Starts writing the cells of `range` in the rows `shown` as TSV.
    #[must_use]
    pub fn copy(&self, shown: Shown, range: Range) -> Copying {
        Copying::start(Arc::clone(&self.source), self.dialect, shown, range)
    }

    /// Starts putting the rows that pass `matcher` (every row, without
    /// one) in the order of `criteria`.
    #[must_use]
    pub fn sort(
        &self,
        matcher: Option<Matcher>,
        criteria: Vec<Criterion>,
        overlay: Overlay,
    ) -> Sorting {
        Sorting::start(
            Arc::clone(&self.source),
            self.dialect,
            matcher,
            criteria,
            overlay,
        )
    }

    /// Starts looking through the file for the rows that pass `matcher`.
    #[must_use]
    pub fn filter(&self, matcher: Matcher, overlay: Overlay) -> Filtering {
        Filtering::start(Arc::clone(&self.source), self.dialect, matcher, overlay)
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
        self.shared.profile.cancel();
        for worker in self.workers.drain(..) {
            // A panic in a worker has nothing left to report to.
            worker.join().ok();
        }
    }
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Document")
            .field("dialect", &self.dialect)
            .field("header", &self.header)
            .field("progress", &self.progress())
            .finish_non_exhaustive()
    }
}

/// Reads up to `count` data rows from row `first`, through `index`.
fn read_rows(
    bytes: &[u8],
    dialect: Dialect,
    index: &RowIndex,
    first: usize,
    count: usize,
) -> Option<Vec<Vec<String>>> {
    let record = first + usize::from(dialect.has_header);
    let location = index.locate(record)?;
    let mut reader = RecordReader::new(bytes, location.offset, dialect.delimiter);
    for _ in 0..location.skip {
        if reader.skip().is_none() {
            // The bytes are all there: running out of records is the end of
            // the file, not a pending scan.
            return Some(Vec::new());
        }
    }
    let mut rows = Vec::with_capacity(count.min(STRIDE));
    while rows.len() < count && reader.read().is_some() {
        rows.push(reader.decode(dialect.encoding));
    }
    Some(rows)
}

/// Scans `bytes` from `data_start` and adds every record to the shared
/// index, a [`STRIDE`] at a time, until the end or until cancelled.
fn build_index(bytes: &[u8], data_start: usize, delimiter: u8, shared: &Shared) {
    let mut reader = RecordReader::new(bytes, data_start, delimiter);
    let mut batch: Vec<RecordSpan> = Vec::with_capacity(STRIDE);
    loop {
        if shared.cancel.load(Ordering::Relaxed) {
            return;
        }
        batch.clear();
        batch.extend(std::iter::from_fn(|| reader.skip()).take(STRIDE));
        let finished = batch.len() < STRIDE;
        let mut index = shared.index.write().unwrap_or_else(PoisonError::into_inner);
        index.extend(&batch);
        if finished {
            index.finish(bytes.len());
            return;
        }
    }
}

/// Reads every data record of `bytes` and works out what each column holds,
/// a [`STRIDE`] of records at a time, until the end or until cancelled.
fn profile_columns(bytes: &[u8], dialect: Dialect, shared: &Shared) {
    let mut types = TypeGuess::new();
    let mut options = OptionGuess::new();
    shared
        .profile
        .run(bytes, dialect, &Layout::default(), |step| match step {
            Step::Record(_, reader) => {
                types.observe(reader.fields());
                options.observe(reader.fields());
            }
            Step::Batch { finished: true } => {
                let profiles = types
                    .types()
                    .into_iter()
                    .zip(options.options(dialect.encoding))
                    .map(|(kind, options)| ColumnProfile { kind, options })
                    .collect();
                shared.profiles.set(profiles).ok();
            }
            Step::Batch { finished: false } => {}
        });
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::domain::dialect::Encoding;

    fn open(bytes: &[u8]) -> Document {
        Document::open(Arc::new(bytes.to_vec()), &Overrides::default()).unwrap()
    }

    fn wait(document: &Document) -> Progress {
        // Well under cargo-mutants' test timeout, so a mutant that stops the
        // index from completing fails instead of timing out.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let progress = document.progress();
            if progress.complete && progress.profile_complete {
                return progress;
            }
            assert!(Instant::now() < deadline, "indexing did not finish");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_blank_file_has_one_untitled_column_and_no_rows() {
        let document = Document::blank();
        let progress = wait(&document);
        assert_eq!(document.header(), Some(&[String::new()][..]));
        assert_eq!(progress.rows, 0);
        assert_eq!(progress.columns, 1);
        assert_eq!(
            document.dialect(),
            Dialect {
                delimiter: b',',
                encoding: Encoding::Utf8 { bom: false },
                has_header: true,
            }
        );
        assert_eq!(document.rows(0, 10), Some(Vec::new()));
    }

    fn row(cells: &[&str]) -> Vec<String> {
        cells.iter().map(|&cell| cell.to_owned()).collect()
    }

    /// `count` rows "i,name i", after a header.
    fn numbered(count: usize) -> String {
        let mut text = String::from("id,name\n");
        for i in 0..count {
            writeln!(text, "{i},name {i}").ok();
        }
        text
    }

    #[test]
    fn reads_the_header_and_rows() {
        let document = open(b"id,name\n1,Ana\n2,Bia\n");
        assert_eq!(document.header(), Some(&row(&["id", "name"])[..]));
        assert_eq!(
            document.rows(0, 10),
            Some(vec![row(&["1", "Ana"]), row(&["2", "Bia"])])
        );
        assert_eq!(document.rows(1, 1), Some(vec![row(&["2", "Bia"])]));
    }

    #[test]
    fn without_a_header_rows_start_at_the_first_record() {
        let document = open(b"1,2\n3,4\n");
        assert_eq!(document.header(), None);
        assert_eq!(document.rows(0, 1), Some(vec![row(&["1", "2"])]));
        assert_eq!(wait(&document).rows, 2);
    }

    #[test]
    fn reads_past_the_end_as_fewer_rows() {
        let document = open(b"id\n1\n2\n");
        wait(&document);
        assert_eq!(document.rows(1, 5), Some(vec![row(&["2"])]));
        assert_eq!(document.rows(2, 5), Some(vec![]));
        assert_eq!(document.rows(0, 0), Some(vec![]));
    }

    #[test]
    fn reads_rows_far_into_the_file() {
        let document = open(numbered(STRIDE * 3 + 10).as_bytes());
        let progress = wait(&document);
        assert_eq!(progress.rows, STRIDE * 3 + 10);
        let first = STRIDE * 2 + 5;
        let rows = document.rows(first, 3).unwrap_or_default();
        let expected: Vec<Vec<String>> = (first..first + 3)
            .map(|i| vec![i.to_string(), format!("name {i}")])
            .collect();
        assert_eq!(rows, expected);
        let last = document.rows(STRIDE * 3 + 9, 5).unwrap_or_default();
        assert_eq!(
            last,
            vec![row(&[
                &(STRIDE * 3 + 9).to_string(),
                &format!("name {}", STRIDE * 3 + 9)
            ])]
        );
    }

    #[test]
    fn reads_rows_that_cross_a_checkpoint() {
        let document = open(numbered(STRIDE * 2).as_bytes());
        wait(&document);
        let rows = document.rows(STRIDE - 2, 4).unwrap_or_default();
        let ids: Vec<&str> = rows.iter().map(|row| row[0].as_str()).collect();
        let expected: Vec<String> = (STRIDE - 2..STRIDE + 2).map(|i| i.to_string()).collect();
        assert_eq!(ids, expected);
    }

    #[test]
    fn keeps_the_detected_dialect() {
        let document = open(b"\xEF\xBB\xBFnome;cidade\nJo\xC3\xA3o;Bel\xC3\xA9m\n");
        assert_eq!(
            document.dialect(),
            Dialect {
                delimiter: b';',
                encoding: Encoding::Utf8 { bom: true },
                has_header: true
            }
        );
        assert_eq!(document.header(), Some(&row(&["nome", "cidade"])[..]));
        assert_eq!(document.rows(0, 1), Some(vec![row(&["João", "Belém"])]));
    }

    #[test]
    fn decodes_windows_1252() {
        let document = open(b"nome;valor\nS\xE3o Paulo;\x80 5\n");
        assert_eq!(document.rows(0, 1), Some(vec![row(&["São Paulo", "€ 5"])]));
    }

    #[test]
    fn refuses_binary_data() {
        let opened = Document::open(Arc::new(b"\x89PNG\r\n\0\0".to_vec()), &Overrides::default());
        assert_eq!(opened.err(), Some(OpenError::Binary));
    }

    #[test]
    fn binary_data_past_the_sample_is_not_looked_for() {
        let mut bytes = b"id\n".repeat(SAMPLE_LEN);
        bytes.push(0);
        assert!(Document::open(Arc::new(bytes), &Overrides::default()).is_ok());
    }

    #[test]
    fn keeps_the_overrides() {
        let overrides = Overrides {
            has_header: Some(false),
            ..Overrides::default()
        };
        let document = Document::open(Arc::new(b"id\n1\n".to_vec()), &overrides).unwrap();
        assert_eq!(document.header(), None);
        assert_eq!(document.rows(0, 1), Some(vec![row(&["id"])]));
    }

    #[test]
    fn reports_progress_once_complete() {
        let document = open(b"\xEF\xBB\xBFa,b\n1,2\n3\n4,5,6\n");
        assert_eq!(
            wait(&document),
            Progress {
                bytes_scanned: 16,
                bytes_total: 16,
                rows: 3,
                complete: true,
                columns: 3,
                ragged_rows: 2,
                profile_scanned: 16,
                profile_complete: true,
            }
        );
    }

    #[test]
    fn an_empty_file_has_nothing() {
        let document = open(b"");
        let progress = wait(&document);
        assert_eq!(progress.rows, 0);
        assert_eq!(progress.bytes_total, 0);
        assert_eq!(document.header(), None);
        assert_eq!(document.rows(0, 10), Some(vec![]));
    }

    #[test]
    fn a_file_with_only_a_header_has_no_rows() {
        let document = open(b"id,name\n");
        assert_eq!(wait(&document).rows, 0);
        assert_eq!(document.rows(0, 10), Some(vec![]));
    }

    #[test]
    fn debug_shows_the_dialect_and_progress() {
        let document = open(b"a\n");
        wait(&document);
        let text = format!("{document:?}");
        assert!(text.starts_with("Document { dialect: Dialect {"), "{text}");
        assert!(text.contains("complete: true"), "{text}");
    }

    #[test]
    fn dropping_the_document_stops_indexing() {
        let bytes = "0123456789,abcdefghij\n".repeat(3_000_000);
        let document = open(bytes.as_bytes());
        let shared = Arc::clone(&document.shared);
        drop(document);
        // The worker's own reference is gone only once it has stopped.
        assert_eq!(Arc::strong_count(&shared), 1);
        let index = shared.index.read().unwrap_or_else(PoisonError::into_inner);
        assert!(!index.is_complete());
        assert!(index.records() < 3_000_000);
    }

    // --- read_rows, against an index built by hand ---

    fn dialect(has_header: bool) -> Dialect {
        Dialect {
            delimiter: b',',
            encoding: Encoding::Utf8 { bom: false },
            has_header,
        }
    }

    fn index_of(bytes: &[u8], records: usize) -> RowIndex {
        let mut reader = RecordReader::new(bytes, 0, b',');
        let spans: Vec<RecordSpan> = std::iter::from_fn(|| reader.skip()).take(records).collect();
        let mut index = RowIndex::new(0);
        index.extend(&spans);
        index
    }

    #[test]
    fn rows_beyond_the_index_are_pending() {
        let text = numbered(STRIDE * 2);
        let index = index_of(text.as_bytes(), STRIDE - 1);
        assert!(read_rows(text.as_bytes(), dialect(true), &index, STRIDE - 2, 1).is_some());
        assert_eq!(
            read_rows(text.as_bytes(), dialect(true), &index, STRIDE, 1),
            None
        );
        let index = index_of(text.as_bytes(), STRIDE);
        let rows = read_rows(text.as_bytes(), dialect(true), &index, STRIDE, 1);
        assert_eq!(
            rows,
            Some(vec![vec![STRIDE.to_string(), format!("name {STRIDE}")]])
        );
    }

    #[test]
    fn the_header_shifts_rows_by_one() {
        let bytes = b"a\nb\n";
        let index = index_of(bytes, 2);
        assert_eq!(
            read_rows(bytes, dialect(true), &index, 0, 1),
            Some(vec![row(&["b"])])
        );
        assert_eq!(
            read_rows(bytes, dialect(false), &index, 0, 1),
            Some(vec![row(&["a"])])
        );
    }

    #[test]
    fn skipping_past_the_end_reads_nothing() {
        let bytes = b"a\nb\n";
        let index = index_of(bytes, 2);
        assert_eq!(read_rows(bytes, dialect(false), &index, 5, 1), Some(vec![]));
    }

    // --- build_index ---

    fn shared() -> Shared {
        Shared::new(0)
    }

    #[test]
    fn build_index_indexes_every_record() {
        let text = numbered(STRIDE * 2 + 3);
        let shared = shared();
        build_index(text.as_bytes(), 0, b',', &shared);
        let index = shared.index.read().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(*index, {
            let mut expected = index_of(text.as_bytes(), usize::MAX);
            expected.finish(text.len());
            expected
        });
    }

    #[test]
    fn build_index_finishes_an_exact_number_of_strides() {
        let text = numbered(STRIDE - 1);
        let shared = shared();
        build_index(text.as_bytes(), 0, b',', &shared);
        let index = shared.index.read().unwrap_or_else(PoisonError::into_inner);
        assert!(index.is_complete());
        assert_eq!(index.records(), STRIDE);
    }

    #[test]
    fn build_index_starts_after_the_preamble() {
        let shared = Shared::new(3);
        build_index(b"\xEF\xBB\xBF1,2\n", 3, b',', &shared);
        let index = shared.index.read().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(index.records(), 1);
        assert_eq!(index.max_fields(), 2);
    }

    #[test]
    fn build_index_stops_when_cancelled() {
        let shared = shared();
        shared.cancel.store(true, Ordering::Relaxed);
        build_index(numbered(10).as_bytes(), 0, b',', &shared);
        let index = shared.index.read().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(index.records(), 0);
        assert!(!index.is_complete());
    }

    #[test]
    fn reads_rows_in_runs() {
        let document = open(numbered(STRIDE * 2).as_bytes());
        wait(&document);
        let rows = document
            .rows_in(&[(1, 2), (STRIDE + 5, 1), (0, 1)])
            .unwrap_or_default();
        let ids: Vec<&str> = rows.iter().map(|row| row[0].as_str()).collect();
        let far = (STRIDE + 5).to_string();
        assert_eq!(ids, ["1", "2", far.as_str(), "0"]);
        assert_eq!(document.rows_in(&[]), Some(vec![]));
    }

    #[test]
    fn filters_the_file() {
        use crate::domain::filter::{Filter, Rule};
        let document = open(b"n\n1\n\n \n2\n");
        let matcher = Matcher::new(
            vec![Filter {
                column: 0,
                rule: Rule::NotEmpty,
            }],
            document.dialect().encoding,
        )
        .unwrap();
        let filtering = document.filter(matcher, Overlay::default());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !filtering.progress().complete {
            assert!(Instant::now() < deadline, "the filter never finished");
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(filtering.runs(0, 10), Some(vec![(0, 1), (2, 1)]));
    }

    #[test]
    fn sorts_the_file() {
        use crate::domain::collate::Collation;
        use crate::domain::sort::Direction;
        let document = open(b"uf\nSP\nRJ\nMG\n");
        let sorting = document.sort(
            None,
            vec![Criterion {
                column: 0,
                direction: Direction::Descending,
                collation: Collation::Text,
            }],
            Overlay::default(),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !sorting.progress().complete {
            assert!(Instant::now() < deadline, "the sort never finished");
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(sorting.order(), Some([0, 1, 2].as_slice()));
    }

    #[test]
    fn counts_values() {
        use crate::domain::collate::Collation;
        let document = open(b"uf\nSP\nRJ\nSP\n");
        let counting = document.count_values(CountRequest {
            column: 0,
            matcher: None,
            collation: Collation::Text,
            overlay: Overlay::default(),
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while !counting.progress().complete {
            assert!(Instant::now() < deadline, "the count never finished");
            thread::sleep(Duration::from_millis(1));
        }
        let counts = counting.counts().unwrap();
        assert_eq!(counts.values, [("RJ".to_owned(), 1), ("SP".to_owned(), 2)]);
    }

    // --- profile_columns ---

    fn profiled(text: &str, has_header: bool) -> Shared {
        let shared = shared();
        profile_columns(text.as_bytes(), dialect(has_header), &shared);
        shared
    }

    /// The type of each column `shared` found, or `None`.
    fn kinds(shared: &Shared) -> Option<Vec<ColumnType>> {
        let profiles = shared.profiles.get()?;
        Some(profiles.iter().map(|profile| profile.kind).collect())
    }

    #[test]
    fn profile_columns_reads_every_record() {
        use crate::domain::types::Convention::Either;
        // The record that makes the first column text comes after a whole
        // stride of numbers.
        let mut text = numbered(STRIDE);
        text.push_str("x,name\n");
        let shared = profiled(&text, true);
        assert_eq!(
            kinds(&shared),
            Some(vec![ColumnType::Text, ColumnType::Text])
        );
        assert_eq!(shared.profile.scanned(), text.len());
        let shared = profiled(&numbered(STRIDE * 2), true);
        assert_eq!(
            kinds(&shared),
            Some(vec![ColumnType::Number(Either), ColumnType::Text])
        );
    }

    #[test]
    fn profile_columns_leaves_the_header_out() {
        use crate::domain::types::Convention::Either;
        let shared = profiled("id\n1\n", true);
        assert_eq!(kinds(&shared), Some(vec![ColumnType::Number(Either)]));
        let shared = profiled("id\n1\n", false);
        assert_eq!(kinds(&shared), Some(vec![ColumnType::Text]));
    }

    #[test]
    fn profile_columns_starts_after_the_preamble() {
        use crate::domain::types::Convention::Either;
        let shared = shared();
        let dialect = Dialect {
            encoding: Encoding::Utf8 { bom: true },
            ..dialect(false)
        };
        profile_columns(b"\xEF\xBB\xBF1\n", dialect, &shared);
        assert_eq!(kinds(&shared), Some(vec![ColumnType::Number(Either)]));
    }

    #[test]
    fn profile_columns_stops_when_cancelled() {
        let shared = shared();
        shared.profile.cancel();
        profile_columns(numbered(10).as_bytes(), dialect(true), &shared);
        assert_eq!(shared.profiles.get(), None);
        assert_eq!(shared.profile.scanned(), 0);
    }

    #[test]
    fn the_document_knows_what_its_columns_hold() {
        use crate::domain::types::Convention::{American, Either};
        let mut text = String::from("\u{feff}id,price,when,state\n");
        for i in 0..20 {
            let state = ["SP", "RJ"][i % 2];
            writeln!(text, "{i},2.5,2024-12-20,{state}").ok();
        }
        let document = open(text.as_bytes());
        let progress = wait(&document);
        assert_eq!(progress.profile_scanned, progress.bytes_total);
        let profile = |kind, options: Option<&[&str]>| ColumnProfile {
            kind,
            options: options.map(|options| options.iter().map(|&o| o.to_owned()).collect()),
        };
        assert_eq!(
            document.profiles(),
            Some(
                [
                    profile(ColumnType::Number(Either), None),
                    profile(ColumnType::Number(American), Some(&["2.5"])),
                    profile(ColumnType::Date(Either), Some(&["2024-12-20"])),
                    profile(ColumnType::Text, Some(&["RJ", "SP"])),
                ]
                .as_slice()
            )
        );
    }

    // --- Progress ---

    fn progress(rows: usize, scanned: usize, total: usize, complete: bool) -> Progress {
        Progress {
            bytes_scanned: scanned,
            bytes_total: total,
            rows,
            complete,
            columns: 1,
            ragged_rows: 0,
            profile_scanned: 0,
            profile_complete: false,
        }
    }

    #[test]
    fn estimates_rows_from_the_bytes_scanned() {
        assert_eq!(progress(100, 250, 1000, false).estimated_rows(), 400);
        assert_eq!(progress(0, 0, 1000, false).estimated_rows(), 0);
        assert_eq!(progress(7, 10, 1000, true).estimated_rows(), 7);
    }
}
