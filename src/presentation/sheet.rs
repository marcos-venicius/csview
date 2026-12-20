//! What the window keeps for each tab that holds a file: the document, where
//! the user was in it, and what the page has been told about it.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::ipc::View;
use super::view;
use crate::application::document::{Document, Progress};
use crate::application::filtering::{FilterProgress, Filtering};
use crate::application::tabs::Tabs;
use crate::domain::filter::Matcher;

/// The most row requests kept waiting for indexing. The grid only asks for
/// what is on screen and just below it, so older ones are no longer wanted.
pub const MAX_WAITING: usize = 16;

/// One open file.
#[derive(Debug)]
pub struct Sheet {
    /// The file, as opened: absolute, with links resolved where they could
    /// be, so that two ways of naming it find the same tab (FR-09).
    path: PathBuf,
    /// The document read from it.
    pub document: Document,
    /// Where the user was, as the page last said.
    pub view: Option<View>,
    /// What the page was last told, if it is up to date.
    sent: Option<Sent>,
    /// The filter on the rows, while there is one.
    filter: Option<Filtering>,
    /// Counts the changes of filter, so that the page can tell the rows of
    /// the filter on screen from those of one it no longer shows.
    generation: u64,
}

/// What the page was told of the sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sent {
    progress: Progress,
    filter: Option<FilterProgress>,
    generation: u64,
}

/// Rows for the grid: their cells, and their numbers in the file (from 0)
/// when a filter leaves some out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rows {
    /// The cells of each row.
    pub cells: Vec<Vec<String>>,
    /// Each row's number, when they are not simply the positions asked for.
    pub numbers: Option<Vec<usize>>,
}

impl Sheet {
    /// A sheet for `document`, read from `path`.
    #[must_use]
    pub fn new(path: PathBuf, document: Document) -> Self {
        Self {
            path,
            document,
            view: None,
            sent: None,
            filter: None,
            generation: 0,
        }
    }

    /// The file it was read from.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What the tab and the window title call it: the file's name.
    #[must_use]
    pub fn name(&self) -> String {
        self.path.file_name().map_or_else(
            || self.path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    /// Whether this is the file at `path`, named as [`Sheet::path`] is.
    #[must_use]
    pub fn holds(&self, path: &Path) -> bool {
        self.path == path
    }

    /// The page no longer shows what it was told: it is to be told again.
    pub fn forget_sent(&mut self) {
        self.sent = None;
    }

    /// The document's description, when it changed since the page was last
    /// told, as [`view::document`] makes it.
    pub fn update(&mut self) -> Option<Value> {
        let sent = Sent {
            progress: self.document.progress(),
            filter: self.filter.as_ref().map(Filtering::progress),
            generation: self.generation,
        };
        if self.sent == Some(sent) {
            return None;
        }
        self.sent = Some(sent);
        Some(view::document(
            self.document.dialect(),
            self.document.header(),
            &sent.progress,
            self.document.profiles(),
            sent.filter.as_ref(),
            sent.generation,
        ))
    }

    /// Whether indexing, the column scan or the filter is still going on,
    /// as far as the page was told.
    #[must_use]
    pub fn working(&self) -> bool {
        self.sent.is_some_and(|sent| {
            !sent.progress.complete
                || !sent.progress.profile_complete
                || sent.filter.is_some_and(|filter| !filter.complete)
        })
    }

    /// Filters the rows with `matcher`, or shows them all with `None`. The
    /// filter shown so far stops at once.
    pub fn set_filter(&mut self, matcher: Option<Matcher>) {
        self.filter = None;
        self.filter = matcher.map(|matcher| self.document.filter(matcher));
        self.generation += 1;
    }

    /// Which change of filter the rows are for.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Up to `count` rows from position `first` among those shown. `None`
    /// while indexing or the filter has not got that far: ask again later.
    #[must_use]
    pub fn rows(&self, first: usize, count: usize) -> Option<Rows> {
        let Some(filter) = &self.filter else {
            return self.document.rows(first, count).map(|cells| Rows {
                cells,
                numbers: None,
            });
        };
        let runs = filter.runs(first, count)?;
        let cells = self.document.rows_in(&runs)?;
        let numbers = runs
            .iter()
            .flat_map(|&(start, len)| start..start + len)
            .collect();
        Some(Rows {
            cells,
            numbers: Some(numbers),
        })
    }
}

/// Row requests that indexing has not reached yet, oldest first.
#[derive(Debug, Default)]
pub struct Waiting(Vec<(usize, usize)>);

impl Waiting {
    /// Keeps a request, once, dropping the oldest past [`MAX_WAITING`].
    pub fn push(&mut self, first: usize, count: usize) {
        self.0.retain(|&waiting| waiting != (first, count));
        self.0.push((first, count));
        if self.0.len() > MAX_WAITING {
            self.0.remove(0);
        }
    }

    /// Every request kept, oldest first, leaving none.
    pub fn take(&mut self) -> Vec<(usize, usize)> {
        std::mem::take(&mut self.0)
    }

    /// Whether no request is kept.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The tab strip as the page draws it: each tab's id, and the name and path
/// of its file, which an empty tab has none of.
#[must_use]
pub fn strip(tabs: &Tabs<Sheet>) -> Value {
    tabs.iter()
        .map(|tab| match &tab.content {
            Some(sheet) => json!({
                "id": tab.id(),
                "name": sheet.name(),
                "path": sheet.path().display().to_string(),
            }),
            None => json!({ "id": tab.id(), "name": null, "path": null }),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::domain::detect::Overrides;

    fn sheet(path: &str, bytes: &[u8]) -> Sheet {
        let document = Document::open(Arc::new(bytes.to_vec()), &Overrides::default()).unwrap();
        Sheet::new(PathBuf::from(path), document)
    }

    /// Waits for indexing and the type scan to finish, well under
    /// cargo-mutants' timeout.
    fn indexed(sheet: &Sheet) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !sheet.document.progress().profile_complete || !sheet.document.progress().complete {
            assert!(Instant::now() < deadline, "indexing never finished");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn names_and_paths() {
        let sheet = sheet("/data/sales.csv", b"id\n1\n");
        assert_eq!(sheet.name(), "sales.csv");
        assert_eq!(sheet.path(), Path::new("/data/sales.csv"));
        assert!(sheet.holds(Path::new("/data/sales.csv")));
        assert!(!sheet.holds(Path::new("/data/other.csv")));
        assert_eq!(self::sheet("/", b"id\n").name(), "/");
    }

    #[test]
    fn the_description_is_sent_once_until_forgotten() {
        let mut sheet = sheet("a.csv", b"id,name\n1,Ana\n");
        indexed(&sheet);
        assert!(!sheet.working(), "nothing sent yet");
        let first = sheet.update().expect("first description");
        assert_eq!(first["rows"], 1);
        assert_eq!(first["columns"][1]["title"], "name");
        assert_eq!(first["columns"][0]["type"], "number");
        assert!(!sheet.working());
        assert_eq!(sheet.update(), None);
        sheet.forget_sent();
        assert_eq!(sheet.update(), Some(first));
    }

    /// What the page would be told of `sheet` now, with `change` made.
    fn sent(sheet: &Sheet, change: impl FnOnce(&mut Sent)) -> Sent {
        let mut sent = Sent {
            progress: sheet.document.progress(),
            filter: sheet.filter.as_ref().map(Filtering::progress),
            generation: sheet.generation,
        };
        change(&mut sent);
        sent
    }

    #[test]
    fn working_is_as_last_sent() {
        let mut sheet = sheet("a.csv", b"id\n1\n");
        indexed(&sheet);
        sheet.sent = Some(sent(&sheet, |sent| sent.progress.complete = false));
        assert!(sheet.working());
        assert!(sheet.update().is_some(), "progress moved on");
        assert!(!sheet.working());
        sheet.sent = Some(sent(&sheet, |sent| sent.progress.profile_complete = false));
        assert!(sheet.working(), "the column scan is still going on");
        assert!(sheet.update().is_some());
        assert!(!sheet.working());
        sheet.sent = Some(sent(&sheet, |sent| {
            sent.filter = Some(FilterProgress {
                found: 0,
                scanned: 0,
                complete: false,
            });
        }));
        assert!(sheet.working(), "the filter is still going on");
        sheet.sent = Some(sent(&sheet, |sent| {
            sent.filter = Some(FilterProgress {
                found: 0,
                scanned: 0,
                complete: true,
            });
        }));
        assert!(!sheet.working());
    }

    /// Waits for the sheet's filter to finish.
    fn filtered(sheet: &Sheet) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !sheet
            .filter
            .as_ref()
            .is_some_and(|filter| filter.progress().complete)
        {
            assert!(Instant::now() < deadline, "the filter never finished");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn not_empty(sheet: &Sheet, column: usize) -> Matcher {
        use crate::domain::filter::{Filter, Rule};
        let filter = Filter {
            column,
            rule: Rule::NotEmpty,
        };
        Matcher::new(vec![filter], sheet.document.dialect().encoding).unwrap()
    }

    #[test]
    fn filtered_rows_carry_their_numbers() {
        let mut sheet = sheet("a.csv", b"id,note\n1,x\n2,\n3,y\n4,z\n5,\n");
        indexed(&sheet);
        let all = sheet.rows(0, 10).expect("every row");
        assert_eq!(all.cells.len(), 5);
        assert_eq!(all.numbers, None);
        assert_eq!(sheet.generation(), 0);

        let matcher = not_empty(&sheet, 1);
        sheet.set_filter(Some(matcher));
        assert_eq!(sheet.generation(), 1);
        filtered(&sheet);
        let rows = sheet.rows(1, 10).expect("the rows found");
        let ids: Vec<&str> = rows.cells.iter().map(|row| row[0].as_str()).collect();
        assert_eq!(ids, ["3", "4"]);
        assert_eq!(rows.numbers, Some(vec![2, 3]));

        let description = sheet.update().expect("a description");
        assert_eq!(description["filter"]["rows"], 3);
        assert_eq!(description["filter"]["complete"], true);
        assert_eq!(description["generation"], 1);
        assert_eq!(sheet.update(), None);

        sheet.set_filter(None);
        assert_eq!(sheet.generation(), 2);
        assert_eq!(sheet.rows(0, 10).map(|rows| rows.numbers), Some(None));
        let description = sheet.update().expect("the filter is gone");
        assert_eq!(description["filter"], Value::Null);
        assert_eq!(description["generation"], 2);
    }

    #[test]
    fn rows_the_filter_has_not_found_are_pending() {
        let mut sheet = sheet("a.csv", b"id\n1\n2\n");
        indexed(&sheet);
        let matcher = not_empty(&sheet, 0);
        sheet.set_filter(Some(matcher));
        filtered(&sheet);
        assert_eq!(
            sheet.rows(0, 2).map(|rows| rows.numbers),
            Some(Some(vec![0, 1]))
        );
        assert_eq!(sheet.rows(5, 2).map(|rows| rows.cells), Some(vec![]));
    }

    #[test]
    fn waiting_requests() {
        let mut waiting = Waiting::default();
        assert!(waiting.is_empty());
        waiting.push(0, 128);
        waiting.push(128, 128);
        waiting.push(0, 128);
        assert!(!waiting.is_empty());
        assert_eq!(waiting.take(), [(128, 128), (0, 128)]);
        assert!(waiting.is_empty());
        for first in 0..=MAX_WAITING {
            waiting.push(first, 1);
        }
        let kept = waiting.take();
        assert_eq!(kept.len(), MAX_WAITING);
        assert_eq!(kept[0], (1, 1), "the oldest went");
        assert_eq!(kept[MAX_WAITING - 1], (MAX_WAITING, 1));
    }

    #[test]
    fn the_strip() {
        let mut tabs = Tabs::new();
        tabs.active_mut().content = Some(sheet("/data/a.csv", b"id\n"));
        tabs.add(None);
        assert_eq!(
            strip(&tabs),
            json!([
                { "id": 1, "name": "a.csv", "path": "/data/a.csv" },
                { "id": 2, "name": null, "path": null },
            ])
        );
    }
}
