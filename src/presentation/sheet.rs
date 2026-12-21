//! What the window keeps for each tab that holds a file: the document, where
//! the user was in it, and what the page has been told about it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use super::choices::{self, TypeChoice};
use super::filters::{self, FilterRequest, Problem};
use super::finds::FindRequest;
use super::ipc::View;
use super::sorts::{self, SortRequest};
use super::view::{self, Description, Editing, Lock};
use crate::application::counting::{CountProgress, CountRequest, Counting};
use crate::application::document::{ColumnProfile, Document, Progress};
use crate::application::editing::{Editor, Unheld};
use crate::application::filtering::{FilterProgress, Filtering};
use crate::application::finding::{FindProgress, Finding, Shown};
use crate::application::options::FileOptions;
use crate::application::ports::Sink;
use crate::application::saving::{SaveError, Saving};
use crate::application::scan::Overlay;
use crate::application::selecting::{
    Copied, Copying, Measuring, Numbers, Range, SelectionProgress, cells_in, tally_row,
};
use crate::application::settings::Language;
use crate::application::sorting::{SortProgress, Sorting};
use crate::application::tabs::Tabs;
use crate::application::zoom::Zoom;
use crate::domain::collate::Collation;
use crate::domain::dialect::Dialect;
use crate::domain::edits::{Edits, RowMask};
use crate::domain::filter::Matcher;
use crate::domain::find::{Finder, Found, Hits, Place, Step};
use crate::domain::tally::Tally;
use crate::domain::tsv::Tsv;
use crate::domain::types::ColumnType;

/// The most row requests kept waiting for indexing. The grid only asks for
/// what is on screen and just below it, so older ones are no longer wanted.
pub const MAX_WAITING: usize = 16;

/// The most rows of a selection counted or copied at once, from the rows
/// shown; more are read in the background, in the file's order, which is
/// the one fast way through a large file whatever the order shown.
pub const AT_ONCE: usize = 10_000;

/// One open file.
#[derive(Debug)]
pub struct Sheet {
    /// The file, as opened: absolute, with links resolved where they could
    /// be, so that two ways of naming it find the same tab (FR-09).
    path: PathBuf,
    /// The document read from it.
    pub document: Document,
    /// How the user chose to read it.
    options: FileOptions,
    /// Where the user was, as the page last said.
    pub view: Option<View>,
    /// How large its grid is drawn (FR-57).
    pub zoom: Zoom,
    /// What the page was last told, if it is up to date.
    sent: Option<Sent>,
    /// The filter on the rows, while there is one.
    filter: Option<Filtering>,
    /// The filter, made ready to run, which a sort also runs.
    matcher: Option<Matcher>,
    /// The sort, as the page sent it.
    sort: Vec<SortRequest>,
    /// The order shown, once a sort is done.
    sorted: Option<Sorting>,
    /// A sort still going on; its order shows once it is done.
    sorting: Option<Sorting>,
    /// Whether a sort waits for the column scan, which tells how each
    /// column compares.
    sort_waits: bool,
    /// What is looked for, while there is a search.
    finder: Option<Finder>,
    /// The search over the rows shown.
    finding: Option<Finding>,
    /// Which order of the rows the search is over.
    find_generation: u64,
    /// The interface's language when the filter or the sort last changed,
    /// for the ambiguous formats of a sort that starts later.
    language: Language,
    /// The filters, as the page sent them.
    filters: Vec<FilterRequest>,
    /// The types the user chose, by column.
    choices: BTreeMap<usize, TypeChoice>,
    /// Counts the changes of filter, so that the page can tell the rows of
    /// the filter on screen from those of one it no longer shows.
    generation: u64,
    /// Counts the changes of type.
    revision: u64,
    /// The count of a column's values, while the column menu wants it.
    counting: Option<Counting>,
    /// How far the count had got when the page was last told.
    counted: Option<CountProgress>,
    /// The count and the sum of the cells selected, while more than one is.
    measure: Option<Measure>,
    /// What the page was last told of them: the selection's number, how
    /// far the count had got, and the count once done.
    measure_told: Option<(u64, SelectionProgress, Option<Tally>)>,
    /// A copy of the cells selected, while it is being written.
    copying: Option<Copying>,
    /// How far the copy had got when the page was last told.
    copy_told: Option<SelectionProgress>,
    /// The cells the user changed, and their history (FR-33, FR-45).
    editor: Editor,
    /// The changes the filter shown saw when it ran (FR-46).
    seen: Arc<Edits>,
    /// Counts the changes to the cells, so that the page reads its rows
    /// again.
    edited: u64,
    /// The save going on, if any (FR-50).
    saving: Option<Saving>,
    /// How far the save had got when the page was last told.
    save_told: Option<SelectionProgress>,
    /// Whether the file cannot be changed (FR-47): the command line said
    /// so, or it cannot be written.
    pub readonly: bool,
}

/// The count and the sum of a selection.
#[derive(Debug)]
struct Measure {
    /// The page's number for the selection.
    id: u64,
    /// The cells.
    range: Range,
    /// How each column's numbers are written, when it holds numbers.
    numbers: Numbers,
    /// The interface's language, for columns written either way.
    language: Language,
    /// Which change of filter or sort the selection is in.
    generation: u64,
    /// The count, or the work towards it.
    state: Measured,
}

#[derive(Debug)]
enum Measured {
    Done(Tally),
    Running(Measuring),
}

/// What the page was told of the sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sent {
    progress: Progress,
    filter: Option<FilterProgress>,
    sorting: Option<SortProgress>,
    find: Option<FindProgress>,
    generation: u64,
    revision: u64,
    edited: u64,
    lock: Lock,
}

/// Rows for the grid: their cells, and their numbers in the file (from 0)
/// when a filter leaves some out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rows {
    /// The cells of each row.
    pub cells: Vec<Vec<String>>,
    /// Each row's number, when they are not simply the positions asked for.
    pub numbers: Option<Vec<usize>>,
    /// The columns of each row whose cells hold what is looked for, while
    /// there is a search.
    pub found: Option<Vec<Vec<usize>>>,
}

impl Sheet {
    /// A sheet for `document`, read from `path` as the user chose in
    /// `options`.
    #[must_use]
    pub fn new(path: PathBuf, document: Document, options: FileOptions) -> Self {
        let editor = Editor::new(document.dialect().encoding);
        Self {
            path,
            document,
            options,
            view: None,
            zoom: Zoom::default(),
            sent: None,
            filter: None,
            matcher: None,
            sort: Vec::new(),
            sorted: None,
            sorting: None,
            sort_waits: false,
            finder: None,
            finding: None,
            find_generation: 0,
            language: Language::EnUs,
            filters: Vec::new(),
            choices: BTreeMap::new(),
            generation: 0,
            revision: 0,
            counting: None,
            counted: None,
            measure: None,
            measure_told: None,
            copying: None,
            copy_told: None,
            editor,
            seen: Arc::default(),
            edited: 0,
            saving: None,
            save_told: None,
            readonly: false,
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

    /// How the user chose to read it.
    #[must_use]
    pub const fn options(&self) -> FileOptions {
        self.options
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
        if self.sort_waits && self.document.profiles().is_some() {
            self.start_sort();
        }
        if self
            .sorting
            .as_ref()
            .is_some_and(|sorting| sorting.progress().complete)
        {
            self.sorted = self.sorting.take();
            self.generation += 1;
        }
        if self.find_generation != self.generation {
            self.start_find();
        }
        let sent = Sent {
            progress: self.document.progress(),
            filter: self.filter.as_ref().map(Filtering::progress),
            sorting: self.sorting.as_ref().map(Sorting::progress),
            find: self.finding.as_ref().map(Finding::progress),
            generation: self.generation,
            revision: self.revision,
            edited: self.edited,
            lock: self.lock(),
        };
        if self.sent == Some(sent) {
            return None;
        }
        self.sent = Some(sent);
        let profiles = self.profiles();
        Some(view::document(&Description {
            // The encoding it is to be saved in, once a cell needed UTF-8.
            dialect: self.save_dialect(),
            header: self.document.header(),
            progress: &sent.progress,
            found: self.document.profiles(),
            profiles: profiles.as_deref(),
            choices: &self.choices,
            filter: sent.filter.as_ref(),
            filters: &self.filters,
            sort: &self.sort,
            sorting: sent.sorting.as_ref(),
            find: sent.find.as_ref().map(|progress| {
                let total = self
                    .finding
                    .as_ref()
                    .and_then(Finding::hits)
                    .map_or(0, Hits::total);
                (progress, total)
            }),
            options: self.options,
            generation: sent.generation,
            editing: Editing {
                revision: self.edited,
                modified: self.editor.is_modified(),
                undo: self.editor.can_undo(),
                redo: self.editor.can_redo(),
                lock: sent.lock,
            },
        }))
    }

    /// The columns' profiles, with the types the user chose: `None` until
    /// the file has been looked at.
    #[must_use]
    pub fn profiles(&self) -> Option<Vec<ColumnProfile>> {
        choices::effective(self.document.profiles(), &self.choices)
    }

    /// Whether indexing, the column scan, the filter, the search, a count
    /// of values or the count of the selection is still going on, as far as
    /// the page was told, or a sort or a copy is to come.
    #[must_use]
    pub fn working(&self) -> bool {
        self.sent.is_some_and(|sent| {
            !sent.progress.complete
                || !sent.progress.profile_complete
                || sent.filter.is_some_and(|filter| !filter.complete)
                || sent.find.is_some_and(|find| !find.complete)
        }) || self.counted.is_some_and(|counted| !counted.complete)
            || self.sorting.is_some()
            || self.sort_waits
            || self.measure.is_some()
                && !self
                    .measure_told
                    .is_some_and(|(_, progress, _)| progress.complete)
            || self.copying.is_some()
            || self.saving.is_some()
    }

    /// Sorts the rows by `requests`, in priority order, or puts them back in
    /// the file's order with none (FR-27, FR-28). The order shown stays until
    /// the new one is done (FR-30).
    pub fn set_sort(&mut self, requests: Vec<SortRequest>, language: Language) {
        self.sort = requests;
        self.language = language;
        self.revision += 1;
        if self.sort.is_empty() {
            self.sorting = None;
            self.sort_waits = false;
            if self.sorted.take().is_some() {
                self.generation += 1;
            }
            return;
        }
        self.start_sort();
    }

    /// Looks for `request` in the rows shown, or stops looking with `None`.
    /// Nothing changes when it cannot be looked for.
    ///
    /// # Errors
    ///
    /// When the regular expression is not valid: what is wrong with it.
    pub fn find(&mut self, request: Option<FindRequest>) -> Result<(), String> {
        let finder = match request {
            Some(request) => Finder::new(request.into(), self.document.dialect().encoding)
                .map_err(|reason| filters::regex_reason(&reason).to_owned())?,
            None => None,
        };
        self.finder = finder;
        self.start_find();
        self.revision += 1;
        Ok(())
    }

    /// Starts the search over the rows shown now, if there is one.
    fn start_find(&mut self) {
        self.finding = None;
        self.find_generation = self.generation;
        let Some(finder) = &self.finder else {
            return;
        };
        self.finding = Some(self.document.find(self.shown(), finder.clone()));
    }

    /// The match `step` goes to from `from`, once the search is done.
    #[must_use]
    pub fn find_step(&self, from: Place, step: Step) -> Option<Found> {
        let finder = self.finder.as_ref()?;
        let hits = self.finding.as_ref()?.hits()?;
        hits.step(from, step, |position| {
            self.shown_rows(position, 1)
                .and_then(|rows| rows.cells.into_iter().next())
                .map(|cells| finder.columns_in(cells.iter().map(String::as_str)))
                .unwrap_or_default()
        })
    }

    /// Where row `row` of the file (from 0) is among the rows shown, or the
    /// first row shown after it when it is not shown: (position, row).
    /// `None` when no row from it on is shown.
    #[must_use]
    pub fn position_of(&self, row: usize) -> Option<(usize, usize)> {
        if let Some(order) = self.sorted.as_ref().and_then(Sorting::order) {
            // Shown rows are sorted: the nearest row after it may be anywhere.
            return order
                .iter()
                .enumerate()
                .map(|(position, &shown)| (position, shown as usize))
                .filter(|&(_, shown)| shown >= row)
                .min_by_key(|&(_, shown)| shown);
        }
        if let Some(filter) = &self.filter {
            return filter.at_or_after(row);
        }
        (row < self.document.progress().rows).then_some((row, row))
    }

    /// The rows shown, as a background job walks them.
    fn shown(&self) -> Shown {
        Shown {
            matcher: self.matcher.clone(),
            order: self.sorted.as_ref().and_then(Sorting::shared_order),
            overlay: self.overlay(),
        }
    }

    /// The user's changes, as a background job reads the file through them.
    fn overlay(&self) -> Overlay {
        Overlay {
            seen: Arc::clone(&self.seen),
            edits: Arc::clone(self.editor.edits()),
        }
    }

    /// Whether the file has changes not saved (FR-12, FR-51).
    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.editor.is_modified()
    }

    /// How the file is saved over itself (FR-19): as it was read, in UTF-8
    /// once a cell needed it.
    #[must_use]
    pub fn save_dialect(&self) -> Dialect {
        Dialect {
            encoding: self.editor.encoding(),
            ..self.document.dialect()
        }
    }

    /// Whether the cells can change now: not in a read-only file, nor
    /// while the file is being saved (FR-47, FR-50).
    #[must_use]
    pub fn lock(&self) -> Lock {
        if self.readonly {
            Lock::ReadOnly
        } else if self.saving.is_some() {
            Lock::Saving
        } else {
            Lock::Open
        }
    }

    fn locked(&self) -> bool {
        self.lock() != Lock::Open
    }

    /// Starts saving the file with its changes, as `target` says, into
    /// `sink` (FR-48 to FR-50), and says whether it did: not while a save
    /// is going on. The cells cannot change until it ends.
    pub fn save(&mut self, target: Dialect, sink: Box<dyn Sink>) -> bool {
        if self.saving.is_some() {
            return false;
        }
        let edits = Arc::clone(self.editor.edits());
        self.saving = Some(self.document.save(target, edits, sink));
        self.save_told = None;
        true
    }

    /// Whether a save is going on.
    #[must_use]
    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// How far the save has got, when that moved on since the page was
    /// last told, as [`view::job_progress`] makes it.
    pub fn update_save(&mut self) -> Option<Value> {
        let (scanned, complete) = self.saving.as_ref()?.progress();
        let progress = SelectionProgress { scanned, complete };
        if self.save_told == Some(progress) {
            return None;
        }
        self.save_told = Some(progress);
        Some(view::job_progress(
            &progress,
            self.document.progress().bytes_total,
        ))
    }

    /// How the save ended, once it has: only the first call gets it. The
    /// cells can change again.
    pub fn take_saved(&mut self) -> Option<Result<(), SaveError>> {
        let result = self.saving.as_ref()?.take()?;
        self.saving = None;
        self.save_told = None;
        Some(result)
    }

    /// Takes on what the user had set in `from`, the same file before it
    /// was saved and read again: where they were, the zoom, the types
    /// chosen, the filters and the sort. A filter that no longer reads is
    /// dropped.
    pub fn carry_over(&mut self, from: Sheet) {
        let language = from.language;
        self.view = from.view;
        self.zoom = from.zoom;
        self.language = language;
        self.choices = from.choices;
        self.revision += 1;
        if !from.filters.is_empty() {
            self.apply(from.filters, language).ok();
        }
        if !from.sort.is_empty() {
            self.set_sort(from.sort, language);
        }
    }

    /// Whether the file may be read again: that drops the changes, so with
    /// changes only once the user agreed to (`discard`).
    #[must_use]
    pub fn may_reread(&self, discard: bool) -> bool {
        discard || !self.is_modified()
    }

    /// The row of the file at `position` among the rows shown, once known.
    fn file_row(&self, position: usize) -> Option<usize> {
        if let Some(order) = self.sorted.as_ref().and_then(Sorting::order) {
            return order.get(position).map(|&row| row as usize);
        }
        if let Some(filter) = &self.filter {
            return filter.runs(position, 1)?.first().map(|&(row, _)| row);
        }
        (position < self.document.progress().rows).then_some(position)
    }

    /// Writes `text` into the cell at `column` of the row at `position`
    /// among those shown (FR-33), and says whether it could be: a row not
    /// read yet cannot. Characters the file's encoding cannot hold are dealt
    /// with as `unheld` says.
    ///
    /// # Errors
    ///
    /// Without `unheld`, the characters the encoding cannot hold: nothing
    /// is written until the user chooses.
    pub fn write(
        &mut self,
        position: usize,
        column: usize,
        text: &str,
        unheld: Option<Unheld>,
    ) -> Result<bool, Vec<char>> {
        if self.locked() {
            return Ok(false);
        }
        let Some(row) = self.file_row(position) else {
            return Ok(false);
        };
        self.editor.write(row, column, text, unheld)?;
        self.changed();
        Ok(true)
    }

    /// Clears the cells of `range` (FR-33), and says whether it could: not
    /// while the rows it covers are still being found.
    pub fn clear(&mut self, range: &Range) -> bool {
        if self.locked() {
            return true;
        }
        let Some(rows) = self.mask(range) else {
            return false;
        };
        self.editor
            .clear(rows, range.first_column..range.last_column + 1);
        self.changed();
        true
    }

    /// The rows of the file at the places of `range` among those shown, once
    /// known.
    fn mask(&self, range: &Range) -> Option<RowMask> {
        if let Some(order) = self.sorted.as_ref().and_then(Sorting::order) {
            let end = range
                .last_row
                .map_or(order.len(), |last| last.saturating_add(1).min(order.len()));
            let rows = order.get(range.first_row..end)?;
            return Some(RowMask::of(rows.iter().map(|&row| row as usize)));
        }
        if let Some(filter) = &self.filter {
            let end = match range.last_row {
                Some(last) => last.saturating_add(1),
                None => self.shown_count()?,
            };
            let runs = filter.runs(range.first_row, end.saturating_sub(range.first_row))?;
            return Some(RowMask::of(
                runs.iter().flat_map(|&(start, count)| start..start + count),
            ));
        }
        // Every row from the first, read yet or not, when the range goes to
        // the end.
        let end = range
            .last_row
            .map_or(usize::MAX, |last| last.saturating_add(1));
        Some(RowMask::Span(range.first_row..end))
    }

    /// Takes back the last change (FR-45), and says where the cell it was
    /// about is shown now: its place among the rows shown, or the first
    /// shown after it, and its column.
    pub fn undo(&mut self) -> Option<(usize, usize)> {
        if self.locked() {
            return None;
        }
        let spot = self.editor.undo();
        self.changed();
        self.place_of(spot?)
    }

    /// Makes again the last change undone, as [`Sheet::undo`] says.
    pub fn redo(&mut self) -> Option<(usize, usize)> {
        if self.locked() {
            return None;
        }
        let spot = self.editor.redo();
        self.changed();
        self.place_of(spot?)
    }

    /// Where the cell at `row` of the file and `column` is shown.
    fn place_of(&self, (row, column): (usize, usize)) -> Option<(usize, usize)> {
        self.position_of(row)
            .map(|(position, _)| (position, column))
    }

    /// The cells changed: what was worked out from them is worked out again.
    /// The filter and the sort stay as they are until they run again
    /// (FR-46).
    fn changed(&mut self) {
        self.edited += 1;
        if self.finder.is_some() {
            self.start_find();
        }
        if let Some(measure) = &self.measure {
            let (id, range, language) = (measure.id, measure.range, measure.language);
            let numbers = measure.numbers.clone();
            self.measure_told = None;
            self.measure = Some(self.measuring(id, range, numbers, language));
        }
        self.counting = None;
        self.counted = None;
    }

    /// How many rows are shown, once that is known.
    fn shown_count(&self) -> Option<usize> {
        if let Some(order) = self.sorted.as_ref().and_then(Sorting::order) {
            return Some(order.len());
        }
        if let Some(filter) = &self.filter {
            let progress = filter.progress();
            return progress.complete.then_some(progress.found);
        }
        let progress = self.document.progress();
        progress.complete.then_some(progress.rows)
    }

    /// How each column's numbers are written, for the columns that hold
    /// numbers, those written either way as `language` writes them.
    fn numbers(&self, language: Language) -> Numbers {
        self.profiles()
            .unwrap_or_default()
            .iter()
            .map(|profile| match choices::collation(profile.kind, language) {
                Collation::Number(separators) => Some(separators),
                _ => None,
            })
            .collect()
    }

    /// The rows of `range`, when there are few enough to read at once and
    /// they can be read now.
    fn rows_at_once(&self, range: &Range) -> Option<Rows> {
        let end = match range.last_row {
            Some(last) => last.checked_add(1)?,
            None => self.shown_count()?,
        };
        let count = end.saturating_sub(range.first_row);
        if count > AT_ONCE {
            return None;
        }
        self.shown_rows(range.first_row, count)
    }

    /// Counts and sums the cells of `range`, the selection the page numbers
    /// `id` (FR-56), or forgets the selection with `None`.
    pub fn select(&mut self, id: u64, range: Option<Range>, language: Language) {
        self.measure = None;
        self.measure_told = None;
        self.measure =
            range.map(|range| self.measuring(id, range, self.numbers(language), language));
    }

    fn measuring(&self, id: u64, range: Range, numbers: Numbers, language: Language) -> Measure {
        let state = match self.rows_at_once(&range) {
            Some(rows) => {
                let mut tally = Tally::default();
                for row in &rows.cells {
                    tally_row(
                        &mut tally,
                        row.iter().map(String::as_bytes),
                        &range,
                        &numbers,
                    );
                }
                Measured::Done(tally)
            }
            None => Measured::Running(self.document.measure(self.shown(), range, numbers.clone())),
        };
        Measure {
            id,
            range,
            numbers,
            language,
            generation: self.generation,
            state,
        }
    }

    /// The count and the sum of the selection, when they moved on since the
    /// page was last told, as [`view::selection`] makes them. Counted again
    /// when the columns' types change; forgotten when the rows shown do.
    pub fn update_selection(&mut self) -> Option<Value> {
        let measure = self.measure.as_ref()?;
        if measure.generation != self.generation {
            self.measure = None;
            return None;
        }
        let numbers = self.numbers(measure.language);
        if numbers != measure.numbers {
            let (id, range, language) = (measure.id, measure.range, measure.language);
            self.measure = Some(self.measuring(id, range, numbers, language));
        }
        let measure = self.measure.as_ref()?;
        let (progress, tally) = match &measure.state {
            Measured::Done(tally) => (
                SelectionProgress {
                    scanned: 0,
                    complete: true,
                },
                Some(*tally),
            ),
            Measured::Running(measuring) => (measuring.progress(), measuring.tally()),
        };
        let told = (measure.id, progress, tally);
        if self.measure_told == Some(told) {
            return None;
        }
        self.measure_told = Some(told);
        Some(view::selection(
            measure.id,
            &progress,
            self.document.progress().bytes_total,
            tally.as_ref(),
        ))
    }

    /// Copies the cells of `range` as TSV (FR-44): the text and its rows
    /// when there are few enough to copy at once; otherwise the copy goes on
    /// in the background, and [`Sheet::take_copied`] gives it once done. A
    /// copy still going on stops.
    pub fn copy(&mut self, range: Range) -> Option<Copied> {
        self.cancel_copy();
        if let Some(rows) = self.rows_at_once(&range) {
            let mut tsv = Tsv::default();
            for row in &rows.cells {
                tsv.push_row(cells_in(row, &range));
            }
            let rows = tsv.rows();
            return Some((tsv.into_text(), rows));
        }
        self.copying = Some(self.document.copy(self.shown(), range));
        None
    }

    /// How far the copy has got, when that moved on since the page was last
    /// told, as [`view::copying`] makes it.
    pub fn update_copy(&mut self) -> Option<Value> {
        let progress = self.copying.as_ref()?.progress();
        if self.copy_told == Some(progress) {
            return None;
        }
        self.copy_told = Some(progress);
        Some(view::job_progress(
            &progress,
            self.document.progress().bytes_total,
        ))
    }

    /// The copy going on in the background, once written: only the first
    /// call gets it.
    pub fn take_copied(&mut self) -> Option<Copied> {
        let copied = self.copying.as_ref()?.take()?;
        self.cancel_copy();
        Some(copied)
    }

    /// Stops the copy going on, if there is one.
    pub fn cancel_copy(&mut self) {
        self.copying = None;
        self.copy_told = None;
    }

    /// Starts the sort over the rows the filter keeps, or waits for the
    /// column scan to tell how the columns compare.
    fn start_sort(&mut self) {
        self.start_sort_by(self.profiles());
    }

    /// [`Sheet::start_sort`], with the columns' profiles, if known.
    fn start_sort_by(&mut self, profiles: Option<Vec<ColumnProfile>>) {
        self.sorting = None;
        self.sort_waits = false;
        if self.sort.is_empty() {
            return;
        }
        let Some(profiles) = profiles else {
            self.sort_waits = true;
            return;
        };
        let criteria = sorts::criteria(&self.sort, &profiles, self.language);
        self.sorting = Some(
            self.document
                .sort(self.matcher.clone(), criteria, self.overlay()),
        );
    }

    /// Filters the rows as `requests` say, a column's numbers and dates read
    /// in its format, or an ambiguous one as `language` writes. Nothing
    /// changes when they cannot be: the problem says why.
    ///
    /// # Errors
    ///
    /// When a request cannot be read, or a regular expression is not valid.
    pub fn apply(
        &mut self,
        requests: Vec<FilterRequest>,
        language: Language,
    ) -> Result<(), Problem> {
        let matcher = self.matcher(requests.clone(), language)?;
        self.set_filter(matcher.clone());
        self.matcher = matcher;
        self.filters = requests;
        self.language = language;
        // The order shown was of other rows: they show in the file's order
        // until the sort of the new ones is done.
        self.sorted = None;
        self.start_sort();
        Ok(())
    }

    /// Reads the values of `column` as `choice` says, or as found in the
    /// file with `None`. The filters on the column run again, read the new
    /// way; when they cannot be, nothing changes and the problem says why.
    ///
    /// # Errors
    ///
    /// When a filter on the column cannot be read the new way.
    pub fn choose_type(
        &mut self,
        column: usize,
        choice: Option<TypeChoice>,
        language: Language,
    ) -> Result<(), Problem> {
        let previous = match choice {
            Some(choice) => self.choices.insert(column, choice),
            None => self.choices.remove(&column),
        };
        if self.filters.iter().any(|filter| filter.column == column)
            && let Err(problem) = self.apply(self.filters.clone(), language)
        {
            match previous {
                Some(previous) => self.choices.insert(column, previous),
                None => self.choices.remove(&column),
            };
            return Err(problem);
        }
        if self.sort.iter().any(|sort| sort.column == column) {
            self.language = language;
            self.start_sort();
        }
        self.revision += 1;
        Ok(())
    }

    /// Starts counting the values of `column` in the rows that pass the
    /// other columns' filters, listed in the column's order, or stops the
    /// count with `None`.
    pub fn count_values(&mut self, column: Option<usize>, language: Language) {
        self.counting = None;
        self.counted = None;
        let Some(column) = column else {
            return;
        };
        let others = self
            .filters
            .iter()
            .filter(|filter| filter.column != column)
            .cloned()
            .collect();
        // The filters in place could all be read, so the others can be.
        let matcher = self.matcher(others, language).ok().flatten();
        let kind = self
            .profiles()
            .and_then(|profiles| profiles.get(column).map(|profile| profile.kind))
            .unwrap_or(ColumnType::Text);
        self.counting = Some(self.document.count_values(CountRequest {
            column,
            matcher,
            collation: choices::collation(kind, language),
            overlay: Overlay::now(Arc::clone(self.editor.edits())),
        }));
    }

    /// The count of values, when it moved on since the page was last told,
    /// as [`view::values`] makes it.
    pub fn update_values(&mut self) -> Option<Value> {
        let counting = self.counting.as_ref()?;
        let progress = counting.progress();
        if self.counted == Some(progress) {
            return None;
        }
        self.counted = Some(progress);
        Some(view::values(
            counting.column(),
            &progress,
            self.document.progress().bytes_total,
            counting.counts(),
        ))
    }

    fn matcher(
        &self,
        requests: Vec<FilterRequest>,
        language: Language,
    ) -> Result<Option<Matcher>, Problem> {
        let profiles = self.profiles();
        filters::matcher(
            requests,
            profiles.as_deref(),
            language,
            self.document.dialect().encoding,
        )
    }

    /// Filters the rows with `matcher`, or shows them all with `None`. The
    /// filter shown so far stops at once.
    fn set_filter(&mut self, matcher: Option<Matcher>) {
        self.filter = None;
        self.seen = Arc::clone(self.editor.edits());
        let overlay = Overlay::now(Arc::clone(&self.seen));
        self.filter = matcher.map(|matcher| self.document.filter(matcher, overlay));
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
        let mut rows = self.shown_rows(first, count)?;
        rows.found = self.finder.as_ref().map(|finder| {
            rows.cells
                .iter()
                .map(|row| finder.columns_in(row.iter().map(String::as_str)))
                .collect()
        });
        Some(rows)
    }

    /// [`Sheet::rows`], without the matches of a search, with the user's
    /// changes.
    fn shown_rows(&self, first: usize, count: usize) -> Option<Rows> {
        let mut rows = self.read_rows(first, count)?;
        let edits = self.editor.edits();
        for (index, cells) in rows.cells.iter_mut().enumerate() {
            let row = rows
                .numbers
                .as_ref()
                .map_or(first + index, |numbers| numbers[index]);
            edits.patch(row, cells);
        }
        Some(rows)
    }

    /// [`Sheet::shown_rows`] as the file has them.
    fn read_rows(&self, first: usize, count: usize) -> Option<Rows> {
        if let Some(order) = self.sorted.as_ref().and_then(Sorting::order) {
            let shown = order
                .iter()
                .skip(first)
                .take(count)
                .map(|&row| row as usize);
            let runs = runs_of(shown);
            let cells = self.document.rows_in(&runs)?;
            let numbers = runs
                .iter()
                .flat_map(|&(start, len)| start..start + len)
                .collect();
            return Some(Rows {
                cells,
                numbers: Some(numbers),
                found: None,
            });
        }
        let Some(filter) = &self.filter else {
            return self.document.rows(first, count).map(|cells| Rows {
                cells,
                numbers: None,
                found: None,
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
            found: None,
        })
    }
}

/// `rows` as runs of consecutive rows: (first row, count).
fn runs_of(rows: impl IntoIterator<Item = usize>) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for row in rows {
        match runs.last_mut() {
            Some((start, len)) if *start + *len == row => *len += 1,
            _ => runs.push((row, 1)),
        }
    }
    runs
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
                "modified": sheet.is_modified(),
            }),
            None => json!({ "id": tab.id(), "name": null, "path": null, "modified": false }),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::domain::detect::Overrides;
    use crate::domain::dialect::Encoding;
    use crate::domain::index::STRIDE;

    fn sheet(path: &str, bytes: &[u8]) -> Sheet {
        let document = Document::open(Arc::new(bytes.to_vec()), &Overrides::default()).unwrap();
        Sheet::new(PathBuf::from(path), document, FileOptions::default())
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
            sorting: sheet.sorting.as_ref().map(Sorting::progress),
            find: sheet.finding.as_ref().map(Finding::progress),
            generation: sheet.generation,
            revision: sheet.revision,
            edited: sheet.edited,
            lock: sheet.lock(),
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

    fn requests(value: Value) -> Vec<FilterRequest> {
        serde_json::from_value(value).unwrap()
    }

    /// The first field of every row the sheet shows.
    fn shown(sheet: &Sheet) -> Vec<String> {
        filtered_if_any(sheet);
        let rows = sheet.rows(0, 100).expect("the rows");
        rows.cells.into_iter().map(|row| row[0].clone()).collect()
    }

    fn filtered_if_any(sheet: &Sheet) {
        if sheet.filter.is_some() {
            filtered(sheet);
        }
    }

    #[test]
    fn applies_filters_the_page_sends() {
        use crate::application::settings::Language::PtBr;
        let mut sheet = sheet("a.csv", b"id,price\n1,\"1,5\"\n2,10\n3,\"2,5\"\n");
        indexed(&sheet);
        let more =
            json!([{ "column": 1, "rule": { "kind": "number", "order": "gt", "value": "2" } }]);
        assert_eq!(sheet.apply(requests(more.clone()), PtBr), Ok(()));
        assert_eq!(shown(&sheet), ["2", "3"]);
        assert_eq!(sheet.generation(), 1);
        let description = sheet.update().unwrap();
        assert_eq!(description["filters"][0]["rule"]["value"], "2");

        let bad = json!([{ "column": 1, "rule": { "kind": "regex", "pattern": "(", "sensitive": false } }]);
        assert!(sheet.apply(requests(bad), PtBr).is_err());
        assert_eq!(sheet.generation(), 1, "the filter in place stays");
        assert_eq!(sheet.update(), None);

        assert_eq!(sheet.apply(vec![], PtBr), Ok(()));
        assert_eq!(shown(&sheet), ["1", "2", "3"]);
        assert_eq!(sheet.update().unwrap()["filters"], json!([]));
    }

    #[test]
    fn a_chosen_type_reads_the_filters_again() {
        use super::super::choices::KindRequest;
        use super::super::filters::FormatRequest;
        use crate::application::settings::Language::PtBr;
        // Read the Brazilian way, "1.5" is fifteen; the American way, one and a half.
        let mut sheet = sheet("a.csv", b"id,n,m\n1,1.5,x\n2,3,y\n");
        indexed(&sheet);
        let below =
            json!([{ "column": 1, "rule": { "kind": "number", "order": "lt", "value": "2" } }]);
        sheet.apply(requests(below), PtBr).unwrap();
        assert_eq!(shown(&sheet), ["1"], "found American");
        sheet.update();

        let brazilian = TypeChoice {
            kind: KindRequest::Number,
            format: FormatRequest::Brazilian,
        };
        assert_eq!(sheet.choose_type(1, Some(brazilian), PtBr), Ok(()));
        assert_eq!(sheet.generation(), 2, "the filter on the column ran again");
        assert_eq!(shown(&sheet), Vec::<String>::new());
        let description = sheet.update().unwrap();
        assert_eq!(description["columns"][1]["chosen"], true);
        assert_eq!(description["columns"][1]["format"], "brazilian");

        let text = TypeChoice {
            kind: KindRequest::Text,
            format: FormatRequest::Brazilian,
        };
        assert_eq!(sheet.choose_type(2, Some(text), PtBr), Ok(()));
        assert_eq!(sheet.generation(), 2, "no filter on that column");
        assert_eq!(sheet.update().unwrap()["columns"][2]["chosen"], true);

        assert_eq!(sheet.choose_type(1, None, PtBr), Ok(()));
        assert_eq!(shown(&sheet), ["1"]);
        assert_eq!(sheet.update().unwrap()["columns"][1]["chosen"], false);
    }

    #[test]
    fn a_type_the_filters_cannot_be_read_in_is_refused() {
        use super::super::choices::KindRequest;
        use super::super::filters::FormatRequest;
        use crate::application::settings::Language::EnUs;
        let mut sheet = sheet("a.csv", b"id,n\n1,1\n");
        indexed(&sheet);
        let american = TypeChoice {
            kind: KindRequest::Number,
            format: FormatRequest::American,
        };
        sheet.choose_type(1, Some(american), EnUs).unwrap();
        let after = json!([{ "column": 1, "rule": { "kind": "number", "order": "gt", "value": "1,000.5" } }]);
        sheet.apply(requests(after), EnUs).unwrap();
        // The filter done, nothing is left to tell the page after this.
        filtered(&sheet);
        sheet.update();
        let brazilian = TypeChoice {
            format: FormatRequest::Brazilian,
            ..american
        };
        assert!(sheet.choose_type(1, Some(brazilian), EnUs).is_err());
        assert_eq!(
            sheet.choices.get(&1),
            Some(&american),
            "the choice in place stays"
        );
        assert_eq!(sheet.update(), None);
        // With no choice before, none stays.
        sheet.choose_type(1, None, EnUs).unwrap();
        assert!(sheet.choose_type(1, Some(brazilian), EnUs).is_err());
        assert_eq!(sheet.choices.get(&1), None);
    }

    /// Waits for the sheet's count of values to finish, and gives what the
    /// page is then told.
    fn counted(sheet: &mut Sheet) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(values) = sheet.update_values()
                && values["complete"] == true
            {
                return values;
            }
            assert!(Instant::now() < deadline, "the count never finished");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn counts_values_in_the_rows_the_other_filters_leave() {
        use crate::application::settings::Language::PtBr;
        let mut sheet = sheet("a.csv", b"uf,n\nSP,10\nRJ,9\nSP,\nMG,1.000\n");
        indexed(&sheet);
        assert_eq!(sheet.update_values(), None, "nothing counted yet");
        sheet.count_values(Some(1), PtBr);
        let values = counted(&mut sheet);
        assert_eq!(values["column"], 1);
        assert_eq!(values["values"], json!([["9", 1], ["10", 1], ["1.000", 1]]));
        assert_eq!(values["blanks"], 1);
        assert_eq!(sheet.update_values(), None, "told once");
        assert!(!sheet.working());

        let filters = json!([
            { "column": 0, "rule": { "kind": "values", "values": ["SP"], "blanks": false } },
            { "column": 1, "rule": { "kind": "not-empty" } },
        ]);
        sheet.apply(requests(filters), PtBr).unwrap();
        sheet.count_values(Some(0), PtBr);
        let values = counted(&mut sheet);
        assert_eq!(values["values"], json!([["MG", 1], ["RJ", 1], ["SP", 1]]));
        sheet.count_values(Some(1), PtBr);
        let values = counted(&mut sheet);
        assert_eq!(values["values"], json!([["10", 1]]));
        assert_eq!(values["blanks"], 1);

        sheet.count_values(None, PtBr);
        assert_eq!(sheet.update_values(), None);
    }

    #[test]
    fn a_count_going_on_is_work() {
        use crate::application::settings::Language::PtBr;
        let mut sheet = sheet("a.csv", b"id\n1\n");
        indexed(&sheet);
        sheet.update();
        sheet.count_values(Some(0), PtBr);
        sheet.counted = Some(CountProgress {
            scanned: 0,
            complete: false,
        });
        assert!(sheet.working());
        counted(&mut sheet);
        assert!(!sheet.working());
    }

    #[test]
    fn a_column_s_values_in_its_order() {
        use super::super::choices::KindRequest;
        use super::super::filters::FormatRequest;
        use crate::application::settings::Language::EnUs;
        let mut sheet = sheet("a.csv", b"n\nb\n10\n9\n");
        indexed(&sheet);
        sheet.count_values(Some(0), EnUs);
        assert_eq!(
            counted(&mut sheet)["values"],
            json!([["10", 1], ["9", 1], ["b", 1]])
        );
        let number = TypeChoice {
            kind: KindRequest::Number,
            format: FormatRequest::American,
        };
        sheet.choose_type(0, Some(number), EnUs).unwrap();
        sheet.count_values(Some(0), EnUs);
        assert_eq!(
            counted(&mut sheet)["values"],
            json!([["9", 1], ["10", 1], ["b", 1]])
        );
        // A column past those found holds text.
        sheet.count_values(Some(5), EnUs);
        assert_eq!(counted(&mut sheet)["blanks"], 3);
    }

    fn sort_by(column: usize, direction: &str) -> Vec<SortRequest> {
        serde_json::from_value(json!([{ "column": column, "direction": direction }])).unwrap()
    }

    /// Waits for the sort going on to be done, and gives what the page is
    /// then told.
    fn sorted(sheet: &mut Sheet) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let description = sheet.update();
            if sheet.sorting.is_none() && !sheet.sort_waits {
                return description.unwrap_or_else(|| {
                    sheet.forget_sent();
                    sheet.update().unwrap()
                });
            }
            assert!(Instant::now() < deadline, "the sort never finished");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn sorts_the_rows() {
        use crate::application::settings::Language::PtBr;
        let mut sheet = sheet("a.csv", b"id,n\n1,10\n2,9\n3,\n4,100\n");
        indexed(&sheet);
        sheet.update();
        assert_eq!(sheet.generation(), 0);
        sheet.set_sort(sort_by(1, "descending"), PtBr);
        assert!(sheet.working(), "sorting");
        let description = sorted(&mut sheet);
        assert_eq!(
            description["sort"],
            json!([{ "column": 1, "direction": "descending" }])
        );
        assert_eq!(description["sorting"], Value::Null);
        assert_eq!(sheet.generation(), 1, "the order changed");
        assert!(!sheet.working());
        let rows = sheet.rows(0, 10).unwrap();
        assert_eq!(
            rows.numbers,
            Some(vec![3, 0, 1, 2]),
            "numbers, then the blank"
        );
        assert_eq!(rows.cells[0], ["4", "100"]);
        assert_eq!(shown(&sheet), ["4", "1", "2", "3"]);
        assert_eq!(sheet.rows(1, 2).unwrap().numbers, Some(vec![0, 1]));

        // Another sort: the order shown stays until it is done (FR-30).
        sheet.set_sort(sort_by(0, "descending"), PtBr);
        assert_eq!(shown(&sheet), ["4", "1", "2", "3"]);
        assert!(sheet.sorting.is_some() && sheet.sorted.is_some());
        sorted(&mut sheet);
        assert_eq!(shown(&sheet), ["4", "3", "2", "1"]);
        assert_eq!(sheet.generation(), 2);

        // No sort: back to the file's order.
        sheet.set_sort(vec![], PtBr);
        assert_eq!(sheet.generation(), 3);
        assert_eq!(shown(&sheet), ["1", "2", "3", "4"]);
        assert_eq!(sheet.rows(0, 10).unwrap().numbers, None);
        sheet.update();
        sheet.set_sort(vec![], PtBr);
        assert_eq!(sheet.generation(), 3, "nothing was sorted");
        assert_eq!(sheet.update().unwrap()["sort"], json!([]));
    }

    #[test]
    fn a_new_filter_shows_its_rows_in_the_files_order_until_they_are_sorted() {
        use crate::application::settings::Language::PtBr;
        let mut sheet = sheet("a.csv", b"id,n\n1,b\n2,\n3,a\n4,c\n");
        indexed(&sheet);
        sheet.set_sort(sort_by(1, "ascending"), PtBr);
        sorted(&mut sheet);
        assert_eq!(shown(&sheet), ["3", "1", "4", "2"]);
        let not_empty = json!([{ "column": 1, "rule": { "kind": "not-empty" } }]);
        sheet.apply(requests(not_empty), PtBr).unwrap();
        assert_eq!(shown(&sheet), ["1", "3", "4"]);
        sorted(&mut sheet);
        assert_eq!(shown(&sheet), ["3", "1", "4"]);
    }

    #[test]
    fn a_new_type_sorts_again() {
        use super::super::choices::KindRequest;
        use super::super::filters::FormatRequest;
        use crate::application::settings::Language::PtBr;
        let mut sheet = sheet("a.csv", b"n\n10\n9\nb\n");
        indexed(&sheet);
        sheet.set_sort(sort_by(0, "ascending"), PtBr);
        sorted(&mut sheet);
        assert_eq!(shown(&sheet), ["10", "9", "b"], "as text");
        let number = TypeChoice {
            kind: KindRequest::Number,
            format: FormatRequest::Brazilian,
        };
        sheet.choose_type(0, Some(number), PtBr).unwrap();
        sorted(&mut sheet);
        assert_eq!(shown(&sheet), ["9", "10", "b"], "as numbers");
        // A type on another column changes nothing.
        let generation = sheet.generation();
        sheet.choose_type(1, Some(number), PtBr).unwrap();
        assert!(sheet.sorting.is_none());
        assert_eq!(sheet.generation(), generation);
    }

    #[test]
    fn a_sort_waits_for_the_column_scan() {
        use crate::application::settings::Language::PtBr;
        let mut sheet = sheet("a.csv", b"n\nb\na\n");
        indexed(&sheet);
        sheet.sort = sort_by(0, "ascending");
        sheet.start_sort_by(None);
        assert!(sheet.sort_waits);
        assert!(sheet.sorting.is_none());
        assert!(sheet.working());
        sheet.language = PtBr;
        sorted(&mut sheet);
        assert!(!sheet.sort_waits);
        assert_eq!(shown(&sheet), ["a", "b"]);
        // A sort taken away waits no more.
        sheet.start_sort_by(None);
        sheet.set_sort(vec![], PtBr);
        assert!(!sheet.sort_waits);
        assert!(!sheet.working());
    }

    fn looking_for(text: &str, regex: bool) -> FindRequest {
        FindRequest {
            text: text.to_owned(),
            regex,
            sensitive: false,
        }
    }

    /// Waits for the search going on to be done, and gives what the page is
    /// then told.
    fn searched(sheet: &mut Sheet) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            sheet.update();
            if sheet
                .finding
                .as_ref()
                .is_none_or(|finding| finding.progress().complete)
            {
                sheet.forget_sent();
                return sheet.update().unwrap();
            }
            assert!(Instant::now() < deadline, "the search never finished");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_search_done_between_ticks_is_still_told() {
        let mut sheet = sheet("a.csv", b"id\n1\n");
        indexed(&sheet);
        sheet.find(Some(looking_for("1", false))).unwrap();
        // The page heard the search was going on; it ended before the next
        // tick, and the page has still to hear that.
        sheet.sent = Some(sent(&sheet, |sent| {
            sent.find = Some(FindProgress {
                scanned: 0,
                complete: false,
            });
        }));
        let deadline = Instant::now() + Duration::from_secs(5);
        while !sheet
            .finding
            .as_ref()
            .is_some_and(|finding| finding.progress().complete)
        {
            assert!(Instant::now() < deadline, "the search never finished");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(sheet.working(), "the page has not heard the search is done");
        assert!(sheet.update().is_some());
        assert!(!sheet.working());
    }

    fn block(rows: (usize, Option<usize>), columns: (usize, usize)) -> Range {
        Range {
            first_row: rows.0,
            last_row: rows.1,
            first_column: columns.0,
            last_column: columns.1,
        }
    }

    /// Waits for the count of the selection, and gives what the page is
    /// then told.
    fn measured(sheet: &mut Sheet) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(told) = sheet.update_selection()
                && !told["count"].is_null()
            {
                return told;
            }
            assert!(Instant::now() < deadline, "the count never finished");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn at_once(sheet: &Sheet) -> bool {
        matches!(
            sheet.measure.as_ref().map(|measure| &measure.state),
            Some(Measured::Done(_))
        )
    }

    #[test]
    fn counts_and_sums_the_selection() {
        use crate::application::settings::Language::EnUs;
        let mut sheet = sheet("a.csv", b"id,city,v\n1,Rio,2.5\n2,,3\n3,Belem,\n");
        indexed(&sheet);
        assert_eq!(sheet.update_selection(), None, "nothing selected");
        sheet.select(4, Some(block((0, Some(1)), (0, 2))), EnUs);
        assert!(sheet.working(), "the page has not been told");
        assert_eq!(
            sheet.update_selection(),
            Some(json!({ "id": 4, "percent": 100, "count": 5, "sum": "8.5" }))
        );
        assert!(!sheet.working());
        assert_eq!(sheet.update_selection(), None, "nothing new");

        // Text only: a count, and no sum.
        sheet.select(5, Some(block((0, None), (1, 1))), EnUs);
        assert_eq!(
            sheet.update_selection(),
            Some(json!({ "id": 5, "percent": 100, "count": 2, "sum": null }))
        );
        sheet.select(6, None, EnUs);
        assert_eq!(sheet.update_selection(), None);
        assert!(!sheet.working());
    }

    #[test]
    fn counts_a_large_selection_in_the_background() {
        use crate::application::settings::Language::EnUs;
        let text = format!("n\n{}", "1\n".repeat(AT_ONCE + 1));
        let mut sheet = sheet("a.csv", text.as_bytes());
        indexed(&sheet);
        sheet.select(1, Some(block((0, Some(AT_ONCE - 1)), (0, 0))), EnUs);
        assert!(at_once(&sheet));
        sheet.select(2, Some(block((1, None), (0, 0))), EnUs);
        assert!(at_once(&sheet), "to the end, as many rows");
        sheet.select(3, Some(block((0, Some(AT_ONCE)), (0, 0))), EnUs);
        assert!(!at_once(&sheet));
        sheet.select(4, Some(block((0, None), (0, 0))), EnUs);
        assert!(!at_once(&sheet));
        assert!(sheet.working());
        let told = measured(&mut sheet);
        assert_eq!(told["id"], 4);
        assert_eq!(told["percent"], 100);
        assert_eq!(told["count"], AT_ONCE + 1);
        assert_eq!(told["sum"], (AT_ONCE + 1).to_string());
        assert!(!sheet.working());
        // Past the end, nothing.
        sheet.select(5, Some(block((usize::MAX, Some(usize::MAX)), (0, 0))), EnUs);
        assert_eq!(measured(&mut sheet)["count"], 0);
    }

    #[test]
    fn the_selection_follows_the_rows_shown() {
        use crate::application::settings::Language::EnUs;
        let mut sheet = sheet("a.csv", b"id,city\n1,Rio\n2,SP\n3,Rio\n");
        indexed(&sheet);
        sheet.set_sort(sort_by(0, "descending"), EnUs);
        sorted(&mut sheet);
        sheet.select(1, Some(block((0, None), (0, 0))), EnUs);
        assert!(at_once(&sheet), "the order tells how many rows");
        assert_eq!(measured(&mut sheet)["sum"], "6");
        // Another filter: other rows, so the selection is gone.
        let rio = json!([{ "column": 1, "rule": { "kind": "values", "values": ["Rio"], "blanks": false } }]);
        sheet.apply(requests(rio), EnUs).unwrap();
        sheet.update();
        assert_eq!(sheet.update_selection(), None);
        assert!(sheet.measure.is_none());
        filtered_if_any(&sheet);
        sheet.select(2, Some(block((0, None), (0, 0))), EnUs);
        assert!(at_once(&sheet), "the filter tells how many rows");
        assert_eq!(measured(&mut sheet)["sum"], "4");
    }

    #[test]
    fn a_new_type_counts_the_selection_again() {
        use super::super::choices::KindRequest;
        use super::super::filters::FormatRequest;
        use crate::application::settings::Language::EnUs;
        let mut sheet = sheet("a.csv", b"n\n1\n2\n");
        indexed(&sheet);
        sheet.select(1, Some(block((0, None), (0, 0))), EnUs);
        assert_eq!(measured(&mut sheet)["sum"], "3");
        let text = TypeChoice {
            kind: KindRequest::Text,
            format: FormatRequest::Brazilian,
        };
        sheet.choose_type(0, Some(text), EnUs).unwrap();
        let told = measured(&mut sheet);
        assert_eq!(
            (told["count"].clone(), told["sum"].clone()),
            (json!(2), json!(null))
        );
    }

    #[test]
    fn copies_the_selection() {
        let mut sheet = sheet("a.csv", b"id,city\n1,Rio\n2,\"S\xc3\xa3o\nPaulo\"\n");
        indexed(&sheet);
        assert_eq!(
            sheet.copy(block((0, None), (0, 1))),
            Some(("1\tRio\n2\t\"São\nPaulo\"".to_owned(), 2))
        );
        assert_eq!(
            sheet.copy(block((1, Some(1)), (1, 2))),
            Some(("\"São\nPaulo\"\t".to_owned(), 1))
        );
        assert!(!sheet.working());
        assert_eq!(sheet.take_copied(), None);
        assert_eq!(sheet.update_copy(), None);
    }

    #[test]
    fn copies_a_large_selection_in_the_background() {
        let text = format!("n\n{}", "7\n".repeat(AT_ONCE + 1));
        let mut sheet = sheet("a.csv", text.as_bytes());
        indexed(&sheet);
        assert_eq!(sheet.copy(block((0, None), (0, 0))), None);
        assert!(sheet.working());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !sheet.copying.as_ref().unwrap().progress().complete {
            assert!(Instant::now() < deadline, "the copy never finished");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(sheet.update_copy(), Some(json!({ "percent": 100 })));
        assert_eq!(sheet.update_copy(), None, "nothing new");
        let (copied, rows) = sheet.take_copied().unwrap();
        assert_eq!(rows, AT_ONCE + 1);
        assert_eq!(copied, vec!["7"; AT_ONCE + 1].join("\n"));
        assert!(!sheet.working());
        assert_eq!(sheet.take_copied(), None);

        // Stopped: nothing comes of it.
        assert_eq!(sheet.copy(block((0, None), (0, 0))), None);
        assert!(sheet.update_copy().is_some());
        sheet.cancel_copy();
        assert!(!sheet.working());
        assert_eq!(sheet.update_copy(), None);
        assert_eq!(sheet.take_copied(), None);
        // A copy at once stops the one going on.
        assert_eq!(sheet.copy(block((0, None), (0, 0))), None);
        assert!(sheet.copy(block((0, Some(0)), (0, 0))).is_some());
        assert!(sheet.copying.is_none());
    }

    fn place(position: usize, column: usize) -> Place {
        Place { position, column }
    }

    #[test]
    fn finds_cells() {
        let mut sheet = sheet(
            "a.csv",
            b"id,city\n1,Sao Paulo\n2,Rio\n3,S\xc3\xa3o Carlos\n",
        );
        indexed(&sheet);
        assert_eq!(sheet.rows(0, 1).unwrap().found, None, "no search");
        assert_eq!(sheet.find_step(place(0, 0), Step::Here), None);
        sheet.find(Some(looking_for("são", false))).unwrap();
        let description = searched(&mut sheet);
        assert_eq!(description["find"]["total"], 2);
        assert_eq!(description["find"]["complete"], true);
        assert!(!sheet.working());
        assert_eq!(
            sheet.rows(0, 3).unwrap().found,
            Some(vec![vec![1], vec![], vec![1]])
        );
        let found = sheet.find_step(place(1, 0), Step::Here).unwrap();
        assert_eq!((found.place, found.index), (place(2, 1), 2));
        let found = sheet.find_step(place(2, 1), Step::Next).unwrap();
        assert_eq!((found.place, found.index), (place(0, 1), 1));

        // A filter: the search runs again over the rows it keeps.
        let not_rio = json!([{ "column": 1, "rule": { "kind": "text", "test": "not-contains", "text": "carlos", "sensitive": false } }]);
        sheet.apply(requests(not_rio), Language::PtBr).unwrap();
        assert_eq!(searched(&mut sheet)["find"]["total"], 1);

        // No search: nothing found, nothing highlighted.
        sheet.find(None).unwrap();
        assert!(sheet.finding.is_none());
        assert_eq!(sheet.rows(0, 1).unwrap().found, None);
        assert_eq!(sheet.update().unwrap()["find"], Value::Null);
    }

    #[test]
    fn finds_in_quoted_cells() {
        let mut sheet = sheet(
            "a.csv",
            "id,name,city\n0,Márcia,\"Rio de Janeiro, RJ\"\n1,Íris,\"Belém, PA\"\n".as_bytes(),
        );
        indexed(&sheet);
        sheet.find(Some(looking_for("Belém, PA", false))).unwrap();
        assert_eq!(searched(&mut sheet)["find"]["total"], 1);
    }

    #[test]
    fn finds_in_the_order_shown() {
        let mut sheet = sheet("a.csv", b"n\nxb\na\nxa\n");
        indexed(&sheet);
        sheet.set_sort(sort_by(0, "ascending"), Language::PtBr);
        sorted(&mut sheet);
        sheet.find(Some(looking_for("^x", true))).unwrap();
        searched(&mut sheet);
        // Shown: a, xa, xb.
        let found = sheet.find_step(place(0, 0), Step::Here).unwrap();
        assert_eq!((found.place, found.index), (place(1, 0), 1));
        let found = sheet.find_step(found.place, Step::Next).unwrap();
        assert_eq!((found.place, found.index), (place(2, 0), 2));
    }

    #[test]
    fn the_page_is_told_of_a_new_search() {
        let mut sheet = sheet("a.csv", b"n\nxb\n");
        indexed(&sheet);
        sheet.update();
        assert_eq!(sheet.update(), None, "nothing new");
        sheet.find(None).unwrap();
        assert_eq!(sheet.update().unwrap()["find"], Value::Null);
    }

    #[test]
    fn a_bad_expression_changes_nothing() {
        let mut sheet = sheet("a.csv", b"n\nxb\n");
        indexed(&sheet);
        sheet.find(Some(looking_for("b", false))).unwrap();
        let reason = sheet.find(Some(looking_for("(", true))).unwrap_err();
        assert!(reason.starts_with("unclosed"), "one line: {reason}");
        assert_eq!(
            searched(&mut sheet)["find"]["total"],
            1,
            "the search in place stays"
        );
    }

    #[test]
    fn where_a_row_is_shown() {
        let mut sheet = sheet("a.csv", b"n,m\nc,1\nb,2\n,3\na,4\n");
        indexed(&sheet);
        assert_eq!(sheet.position_of(2), Some((2, 2)));
        assert_eq!(sheet.position_of(4), None, "the file has four rows");
        let not_empty = json!([{ "column": 0, "rule": { "kind": "not-empty" } }]);
        sheet.apply(requests(not_empty), Language::PtBr).unwrap();
        filtered(&sheet);
        assert_eq!(sheet.position_of(1), Some((1, 1)));
        assert_eq!(
            sheet.position_of(2),
            Some((2, 3)),
            "row 2 is hidden: the next one"
        );
        assert_eq!(sheet.position_of(4), None);
        sheet.set_sort(sort_by(0, "ascending"), Language::PtBr);
        sorted(&mut sheet);
        // Shown: a (3), b (1), c (0).
        assert_eq!(sheet.position_of(0), Some((2, 0)));
        assert_eq!(sheet.position_of(1), Some((1, 1)));
        assert_eq!(
            sheet.position_of(2),
            Some((0, 3)),
            "row 2 is hidden: the next one"
        );
        assert_eq!(sheet.position_of(4), None);
    }

    #[test]
    fn consecutive_rows_make_runs() {
        assert_eq!(
            runs_of([4, 5, 6, 1, 2, 9, 8]),
            [(4, 3), (1, 2), (9, 1), (8, 1)]
        );
        assert_eq!(runs_of([]), []);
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
        tabs.active_mut().content = Some(sheet("/data/a.csv", b"id\n1\n"));
        tabs.add(None);
        assert_eq!(
            strip(&tabs),
            json!([
                { "id": 1, "name": "a.csv", "path": "/data/a.csv", "modified": false },
                { "id": 2, "name": null, "path": null, "modified": false },
            ])
        );
        tabs.select(0);
        let first = tabs.active_mut().content.as_mut().unwrap();
        indexed(first);
        first.write(0, 0, "2", None).unwrap();
        assert_eq!(strip(&tabs)[0]["modified"], true);
    }

    /// Every cell of every row the sheet shows.
    fn cells(sheet: &Sheet) -> Vec<Vec<String>> {
        filtered_if_any(sheet);
        sheet.rows(0, 100).expect("the rows").cells
    }

    /// A sink that puts what was written in `kept` once committed.
    struct Kept(Vec<u8>, Arc<std::sync::Mutex<Option<Vec<u8>>>>);

    impl std::io::Write for Kept {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Sink for Kept {
        fn commit(self: Box<Self>) -> std::io::Result<()> {
            *self.1.lock().expect("lock") = Some(self.0);
            Ok(())
        }
    }

    /// Starts saving `sheet` over itself, and gives where what is saved
    /// lands.
    fn start_save(sheet: &mut Sheet) -> Arc<std::sync::Mutex<Option<Vec<u8>>>> {
        let kept = Arc::default();
        let sink = Kept(Vec::new(), Arc::clone(&kept));
        assert!(sheet.save(sheet.save_dialect(), Box::new(sink)));
        kept
    }

    /// Waits for the save going on to end, and says how.
    fn saved(sheet: &mut Sheet) -> Result<(), SaveError> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(result) = sheet.take_saved() {
                return result;
            }
            assert!(Instant::now() < deadline, "the save never ended");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn saves_the_changes_and_keeps_the_cells_as_they_are_meanwhile() {
        let mut sheet = sheet("a.csv", b"id,city\n1,Rio\n2,Belem\n");
        indexed(&sheet);
        assert_eq!(sheet.lock(), Lock::Open);
        assert_eq!(sheet.write(1, 1, "Natal", None), Ok(true));
        let kept = start_save(&mut sheet);
        assert!(sheet.is_saving());
        assert!(sheet.working());
        assert_eq!(sheet.lock(), Lock::Saving);
        assert_eq!(sheet.update().expect("told")["edits"]["lock"], "saving");
        // Nothing changes while the file is being saved.
        assert_eq!(sheet.write(0, 1, "x", None), Ok(false));
        assert!(
            sheet.clear(&block((0, Some(1)), (0, 1))),
            "nothing to wait for"
        );
        assert_eq!(sheet.undo(), None);
        assert_eq!(sheet.redo(), None);
        assert_eq!(cells(&sheet), [["1", "Rio"], ["2", "Natal"]]);
        let sink = Kept(Vec::new(), Arc::default());
        assert!(
            !sheet.save(sheet.save_dialect(), Box::new(sink)),
            "one save at a time"
        );
        assert_eq!(saved(&mut sheet), Ok(()));
        assert_eq!(
            kept.lock().expect("lock").as_deref(),
            Some(&b"id,city\n1,Rio\n2,Natal\n"[..])
        );
        assert!(!sheet.is_saving());
        assert_eq!(sheet.take_saved(), None, "told once");
        assert_eq!(sheet.lock(), Lock::Open);
        assert_eq!(sheet.update().expect("told")["edits"]["lock"], "open");
        assert_eq!(sheet.write(0, 1, "x", None), Ok(true));
    }

    #[test]
    fn the_page_hears_how_far_the_save_got() {
        let mut sheet = sheet("a.csv", b"id\n1\n");
        indexed(&sheet);
        assert_eq!(sheet.update_save(), None, "no save");
        start_save(&mut sheet);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !sheet
            .saving
            .as_ref()
            .is_some_and(|saving| saving.progress().1)
        {
            assert!(Instant::now() < deadline, "the save never ended");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(sheet.update_save(), Some(json!({ "percent": 100 })));
        assert_eq!(sheet.update_save(), None, "told once");
        assert_eq!(saved(&mut sheet), Ok(()));
    }

    #[test]
    fn a_file_saved_in_utf8_after_an_edit_is_saved_so() {
        let mut sheet = sheet("a.csv", b"a\nS\xE3o\n");
        indexed(&sheet);
        assert_eq!(sheet.save_dialect().encoding, Encoding::Windows1252);
        sheet
            .write(0, 0, "\u{3b1}", Some(Unheld::Switch))
            .expect("written");
        assert_eq!(sheet.save_dialect().encoding, Encoding::Utf8 { bom: false });
        let kept = start_save(&mut sheet);
        assert_eq!(saved(&mut sheet), Ok(()));
        assert_eq!(
            kept.lock().expect("lock").as_deref(),
            Some("a\n\u{3b1}\n".as_bytes())
        );
    }

    #[test]
    fn a_read_only_file_cannot_change() {
        let mut sheet = sheet("a.csv", b"id,city\n1,Rio\n");
        indexed(&sheet);
        sheet.readonly = true;
        assert_eq!(sheet.lock(), Lock::ReadOnly);
        assert_eq!(sheet.update().expect("told")["edits"]["lock"], "readonly");
        assert_eq!(sheet.write(0, 1, "x", None), Ok(false));
        assert!(sheet.clear(&block((0, Some(0)), (0, 1))));
        assert_eq!(cells(&sheet), [["1", "Rio"]]);
        assert!(!sheet.is_modified());
    }

    #[test]
    fn a_type_carried_over_is_told_to_the_page() {
        use super::super::choices::KindRequest;
        use super::super::filters::FormatRequest;
        use crate::application::settings::Language::PtBr;
        let bytes = b"id,n\n1,10\n";
        let mut before = sheet("a.csv", bytes);
        indexed(&before);
        let text = TypeChoice {
            kind: KindRequest::Text,
            format: FormatRequest::Brazilian,
        };
        before.choose_type(1, Some(text), PtBr).expect("chosen");
        let mut after = sheet("a.csv", bytes);
        indexed(&after);
        assert!(after.update().is_some());
        after.carry_over(before);
        let description = after.update().expect("told again");
        assert_eq!(description["columns"][1]["chosen"], true);
    }

    #[test]
    fn a_file_read_again_keeps_what_the_user_set() {
        use super::super::choices::KindRequest;
        use super::super::filters::FormatRequest;
        use crate::application::settings::Language::PtBr;
        use crate::application::zoom::ZoomChange;
        let bytes = b"id,n\n1,10\n2,30\n3,20\n";
        let mut before = sheet("a.csv", bytes);
        indexed(&before);
        let over =
            json!([{ "column": 1, "rule": { "kind": "number", "order": "gt", "value": "15" } }]);
        before.apply(requests(over), PtBr).expect("filtered");
        before.set_sort(sort_by(1, "descending"), PtBr);
        let brazilian = TypeChoice {
            kind: KindRequest::Number,
            format: FormatRequest::Brazilian,
        };
        before
            .choose_type(1, Some(brazilian), PtBr)
            .expect("chosen");
        before.zoom = before.zoom.changed(ZoomChange::In);
        let zoom = before.zoom;
        let mut after = sheet("a.csv", bytes);
        indexed(&after);
        after.carry_over(before);
        assert_eq!(after.zoom, zoom);
        assert_eq!(after.choices.len(), 1);
        let description = sorted(&mut after);
        assert_eq!(description["filters"][0]["rule"]["value"], "15");
        assert_eq!(description["sort"][0]["column"], 1);
        assert_eq!(shown(&after), ["2", "3"]);
        // With nothing set, nothing is run.
        let mut plain = sheet("a.csv", bytes);
        indexed(&plain);
        plain.carry_over(sheet("a.csv", bytes));
        assert!(plain.filter.is_none());
        assert!(plain.sorting.is_none() && plain.sorted.is_none());
    }

    #[test]
    fn the_file_is_read_again_over_changes_only_when_they_may_go() {
        let mut sheet = sheet("a.csv", b"id,city\n1,Rio\n");
        indexed(&sheet);
        assert!(sheet.may_reread(false));
        assert!(sheet.may_reread(true));
        assert_eq!(sheet.write(0, 1, "Natal", None), Ok(true));
        assert!(!sheet.may_reread(false));
        assert!(sheet.may_reread(true));
    }

    #[test]
    fn an_edit_shows_in_the_rows_and_is_undone() {
        let mut sheet = sheet("a.csv", b"id,city\n1,Rio\n2,Belem\n");
        indexed(&sheet);
        assert!(!sheet.is_modified());
        assert_eq!(sheet.write(1, 1, "Natal", None), Ok(true));
        assert_eq!(cells(&sheet), [["1", "Rio"], ["2", "Natal"]]);
        assert!(sheet.is_modified());
        // A cell past the row's end makes the row longer.
        assert_eq!(sheet.write(0, 3, "x", None), Ok(true));
        assert_eq!(cells(&sheet)[0], ["1", "Rio", "", "x"]);
        // A row not read yet cannot be written.
        assert_eq!(sheet.write(2, 0, "3", None), Ok(false));
        assert_eq!(sheet.undo(), Some((0, 3)));
        assert_eq!(sheet.undo(), Some((1, 1)));
        assert_eq!(cells(&sheet), [["1", "Rio"], ["2", "Belem"]]);
        assert!(!sheet.is_modified());
        assert_eq!(sheet.undo(), None);
        assert_eq!(sheet.redo(), Some((1, 1)));
        assert_eq!(cells(&sheet)[1], ["2", "Natal"]);
    }

    #[test]
    fn the_page_hears_of_each_change() {
        let mut sheet = sheet("a.csv", b"id\n1\n");
        indexed(&sheet);
        let before = sheet.update().unwrap();
        assert_eq!(
            before["edits"],
            json!({ "revision": 0, "modified": false, "undo": false, "redo": false, "lock": "open" })
        );
        sheet.write(0, 0, "2", None).unwrap();
        assert_eq!(
            sheet.update().unwrap()["edits"],
            json!({ "revision": 1, "modified": true, "undo": true, "redo": false, "lock": "open" })
        );
        sheet.undo();
        assert_eq!(
            sheet.update().unwrap()["edits"],
            json!({ "revision": 2, "modified": false, "undo": false, "redo": true, "lock": "open" })
        );
        assert_eq!(sheet.update(), None);
    }

    #[test]
    fn an_edit_lands_on_the_row_shown_there() {
        use crate::application::settings::Language::EnUs;
        let mut sheet = sheet("a.csv", b"id,city\n1,Rio\n2,\n3,Belem\n4,Natal\n");
        indexed(&sheet);
        // Filtered: the second row shown is the file's third.
        let some = json!([{ "column": 1, "rule": { "kind": "not-empty" } }]);
        sheet.apply(requests(some), EnUs).unwrap();
        filtered(&sheet);
        sheet.write(1, 1, "Recife", None).unwrap();
        assert_eq!(cells(&sheet)[1], ["3", "Recife"]);
        // Sorted, from the last: the first row shown is the file's fourth.
        sheet.set_sort(sort_by(0, "descending"), EnUs);
        sorted(&mut sheet);
        sheet.write(0, 1, "Manaus", None).unwrap();
        assert_eq!(
            cells(&sheet),
            [["4", "Manaus"], ["3", "Recife"], ["1", "Rio"]]
        );
        // Undone, the cursor goes where the cell is shown.
        assert_eq!(sheet.undo(), Some((0, 1)));
        assert_eq!(sheet.undo(), Some((1, 1)));
    }

    #[test]
    fn an_edited_row_stays_shown_until_the_filter_runs_again() {
        use crate::application::settings::Language::EnUs;
        let mut sheet = sheet("a.csv", b"id,city\n1,Rio\n2,\n3,Belem\n");
        indexed(&sheet);
        let some = json!([{ "column": 1, "rule": { "kind": "not-empty" } }]);
        sheet.apply(requests(some.clone()), EnUs).unwrap();
        assert_eq!(shown(&sheet), ["1", "3"]);
        sheet.write(0, 1, "", None).unwrap();
        assert_eq!(cells(&sheet), [["1", ""], ["3", "Belem"]], "still shown");
        // Work over the rows shown still finds it, in its place.
        sheet.find(Some(looking_for("3", false))).unwrap();
        searched(&mut sheet);
        let hit = sheet.find_step(
            Place {
                position: 0,
                column: 0,
            },
            Step::Next,
        );
        assert_eq!(hit.map(|found| found.place.position), Some(1));
        // So does a sort, until the filter runs again.
        sheet.set_sort(sort_by(0, "descending"), EnUs);
        sorted(&mut sheet);
        assert_eq!(shown(&sheet), ["3", "1"]);
        sheet.apply(requests(some), EnUs).unwrap();
        sorted(&mut sheet);
        assert_eq!(shown(&sheet), ["3"]);
        // A filter that runs now reads the cells as they are.
        sheet.write(0, 1, "Natal", None).unwrap();
        sheet.apply(requests(json!([{ "column": 1, "rule": { "kind": "text", "test": "contains", "text": "nat", "sensitive": false } }])), EnUs).unwrap();
        sorted(&mut sheet);
        assert_eq!(shown(&sheet), ["3"]);
    }

    #[test]
    fn a_sort_that_runs_again_reads_the_cells_as_they_are() {
        use crate::application::settings::Language::EnUs;
        let mut sheet = sheet("a.csv", b"id,city\n1,Belem\n2,Rio\n");
        indexed(&sheet);
        sheet.set_sort(sort_by(1, "ascending"), EnUs);
        sorted(&mut sheet);
        assert_eq!(shown(&sheet), ["1", "2"]);
        sheet.write(0, 1, "Sao Paulo", None).unwrap();
        assert_eq!(shown(&sheet), ["1", "2"], "in place until sorted again");
        sheet.set_sort(sort_by(1, "ascending"), EnUs);
        sorted(&mut sheet);
        assert_eq!(shown(&sheet), ["2", "1"]);
    }

    #[test]
    fn a_search_finds_what_was_written() {
        let mut sheet = sheet("a.csv", b"id,city\n1,Rio\n2,Belem\n");
        indexed(&sheet);
        sheet.find(Some(looking_for("natal", false))).unwrap();
        assert_eq!(searched(&mut sheet)["find"]["total"], 0);
        sheet.write(1, 1, "Natal", None).unwrap();
        assert_eq!(searched(&mut sheet)["find"]["total"], 1);
        assert_eq!(sheet.rows(0, 2).unwrap().found, Some(vec![vec![], vec![1]]));
    }

    #[test]
    fn the_selection_is_counted_again_after_an_edit() {
        use crate::application::settings::Language::EnUs;
        let mut small = sheet("a.csv", b"v\n1\n2\n");
        indexed(&small);
        small.select(1, Some(block((0, None), (0, 0))), EnUs);
        assert_eq!(measured(&mut small)["sum"], "3");
        small.write(0, 0, "10", None).unwrap();
        assert_eq!(measured(&mut small)["sum"], "12");
        // In the background too.
        let text = format!("v\n{}", "1\n".repeat(AT_ONCE + 1));
        let mut large = sheet("b.csv", text.as_bytes());
        indexed(&large);
        large.select(1, Some(block((0, None), (0, 0))), EnUs);
        large.write(0, 0, "", None).unwrap();
        assert!(!at_once(&large));
        assert_eq!(measured(&mut large)["sum"], AT_ONCE.to_string());
    }

    #[test]
    fn a_copy_holds_what_was_written() {
        let mut small = sheet("a.csv", b"id,city\n1,Rio\n");
        indexed(&small);
        small.write(0, 1, "Natal", None).unwrap();
        assert_eq!(
            small.copy(block((0, None), (0, 1))),
            Some(("1\tNatal".to_owned(), 1))
        );
        let text = format!("n\n{}", "7\n".repeat(AT_ONCE + 1));
        let mut large = sheet("b.csv", text.as_bytes());
        indexed(&large);
        large.write(AT_ONCE, 0, "8", None).unwrap();
        assert_eq!(large.copy(block((0, None), (0, 0))), None);
        let deadline = Instant::now() + Duration::from_secs(5);
        let copied = loop {
            if let Some(copied) = large.take_copied() {
                break copied;
            }
            assert!(Instant::now() < deadline, "the copy never finished");
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(copied.0.ends_with("7\n8"));
    }

    #[test]
    fn the_values_counted_are_those_written() {
        use crate::application::settings::Language::EnUs;
        let mut sheet = sheet("a.csv", b"city\nRio\nRio\n");
        indexed(&sheet);
        sheet.write(0, 0, "Natal", None).unwrap();
        sheet.count_values(Some(0), EnUs);
        let values = counted(&mut sheet);
        assert_eq!(values["values"], json!([["Natal", 1], ["Rio", 1]]));
        // An edit drops a count made before it.
        sheet.write(1, 0, "Natal", None).unwrap();
        assert_eq!(sheet.update_values(), None);
    }

    #[test]
    fn clears_a_block_of_the_rows_shown() {
        use crate::application::settings::Language::EnUs;
        let mut sheet = sheet(
            "a.csv",
            b"id,city,uf\n1,Rio,RJ\n2,,SP\n3,Belem,PA\n4,Natal,RN\n",
        );
        indexed(&sheet);
        assert!(sheet.clear(&block((1, Some(2)), (1, 2))));
        assert_eq!(
            cells(&sheet),
            [
                ["1", "Rio", "RJ"],
                ["2", "", ""],
                ["3", "", ""],
                ["4", "Natal", "RN"]
            ]
        );
        assert_eq!(sheet.undo(), Some((1, 1)));
        // Filtered: the rows shown, not those between them.
        sheet.set_filter(Some(not_empty(&sheet, 1)));
        filtered(&sheet);
        assert!(sheet.clear(&block((1, None), (2, 2))));
        sheet.set_filter(None);
        assert_eq!(
            cells(&sheet),
            [
                ["1", "Rio", "RJ"],
                ["2", "", "SP"],
                ["3", "Belem", ""],
                ["4", "Natal", ""]
            ]
        );
        // Sorted: the rows shown there, wherever they are in the file.
        sheet.set_sort(sort_by(0, "descending"), EnUs);
        sorted(&mut sheet);
        assert!(sheet.clear(&block((0, Some(0)), (0, 0))));
        assert!(sheet.clear(&block((2, None), (1, 1))));
        sheet.set_sort(Vec::new(), EnUs);
        assert_eq!(
            cells(&sheet),
            [
                ["1", "", "RJ"],
                ["2", "", "SP"],
                ["3", "Belem", ""],
                ["", "Natal", ""]
            ]
        );
        // Down to the end, rows read later included.
        assert!(sheet.clear(&block((0, None), (2, 2))));
        assert_eq!(cells(&sheet)[0], ["1", "", ""]);
    }

    #[test]
    fn a_block_waits_for_the_filter_to_find_its_rows() {
        let text = format!("n\n{}", "7\n".repeat(STRIDE * 40));
        let mut sheet = sheet("a.csv", text.as_bytes());
        indexed(&sheet);
        sheet.set_filter(Some(not_empty(&sheet, 0)));
        // Down to the end of a filter still running: not yet.
        let running = sheet
            .filter
            .as_ref()
            .is_some_and(|filter| !filter.progress().complete);
        if running {
            assert!(!sheet.clear(&block((0, None), (0, 0))));
        }
        filtered(&sheet);
        assert!(sheet.clear(&block((0, None), (0, 0))));
        assert_eq!(sheet.rows(STRIDE * 40 - 1, 1).unwrap().cells, [[""]]);
    }

    #[test]
    fn a_character_the_file_cannot_hold_waits_for_a_choice() {
        let mut sheet = sheet("a.csv", b"id,nome\n1,Jos\xe9\n");
        indexed(&sheet);
        assert_eq!(sheet.document.dialect().encoding, Encoding::Windows1252);
        assert_eq!(sheet.write(0, 1, "José →", None), Err(vec!['→']));
        assert!(!sheet.is_modified());
        assert_eq!(sheet.write(0, 1, "José →", Some(Unheld::Keep)), Ok(true));
        assert_eq!(cells(&sheet)[0], ["1", "José ?"]);
        assert_eq!(sheet.update().unwrap()["encoding"], "windows-1252");
        assert_eq!(sheet.write(0, 1, "José →", Some(Unheld::Switch)), Ok(true));
        assert_eq!(cells(&sheet)[0], ["1", "José →"]);
        assert_eq!(
            sheet.update().unwrap()["encoding"],
            "utf-8",
            "saved as UTF-8"
        );
        sheet.undo();
        assert_eq!(sheet.update().unwrap()["encoding"], "windows-1252");
        sheet.redo();
        assert_eq!(sheet.write(0, 1, "✓", None), Ok(true), "UTF-8 from then on");
    }
}
