//! The window: tao's event loop and wry's webview, wired to the page and to
//! the application. Adapted from mark, which solves the same problems on the
//! same stack.
//!
//! This is GUI glue only. Everything here needs a display, so it is checked by
//! running csview in the real session (CLAUDE.md, "Definition of done") and is
//! left out of mutation testing (`.cargo/mutants.toml`). Anything that can be
//! decided without a window belongs in a tested module instead.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::json;

use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder};
use wry::http::Response as HttpResponse;
use wry::{DragDropEvent, WebView, WebViewBuilder};

use super::choices::TypeChoice;
use super::clipboard::Ownership;
use super::drop::{self, Dropped};
use super::filters::{self, FilterRequest, Problem};
use super::finds::FindRequest;
use super::i18n::{self, Strings};
use super::ipc::{self, Message, View};
use super::protocol::{self, SCHEME};
use super::selections::RangeRequest;
use super::sheet::{self, Sheet, Waiting};
use super::sorts::SortRequest;
use super::view;
use crate::application::document::{Document, OpenError};
use crate::application::editing::Unheld;
use crate::application::options::FileOptions;
use crate::application::ports::Store;
use crate::application::recent;
use crate::application::settings::{Language, Settings, Theme};
use crate::application::state::{Geometry, State};
use crate::application::tabs::{Closed, Opening, Scope, Tabs};
use crate::application::zoom::ZoomChange;
use crate::domain::columns::column_titles;
use crate::domain::detect::Overrides;
use crate::domain::find::{Place, Step};
use crate::infrastructure::mapped_file::MappedFile;

/// What a window opens at when nothing is remembered, in logical pixels.
const DEFAULT_SIZE: (f64, f64) = (1200.0, 800.0);

/// How long the window waits hidden for the page before it is shown anyway,
/// so that a page that never answers still leaves a window to close.
const REVEAL_ANYWAY: Duration = Duration::from_secs(5);

/// How often the page hears how indexing is going, and rows it asked for
/// before indexing reached them are tried again.
const TICK: Duration = Duration::from_millis(100);

/// File name extensions the file chooser offers first, in both cases since
/// GTK's patterns are case-sensitive.
const CSV_PATTERNS: &[&str] = &["*.csv", "*.CSV", "*.tsv", "*.TSV"];

/// Everything the window needs to start.
pub struct Launch {
    /// The files given on the command line, each opened in a tab.
    pub files: Vec<PathBuf>,
    /// The parts of the dialect given on the command line.
    pub overrides: Overrides,
    /// The settings, as read at start.
    pub settings: Settings,
    /// The system's language, which the interface follows until the user
    /// chooses one.
    pub system_language: Language,
    /// Where the settings are kept.
    pub settings_store: Box<dyn Store<Settings>>,
    /// Where the window's size is kept between runs.
    pub state: Box<dyn Store<State>>,
}

impl std::fmt::Debug for Launch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Launch")
            .field("files", &self.files)
            .field("overrides", &self.overrides)
            .field("settings", &self.settings)
            .field("system_language", &self.system_language)
            .finish_non_exhaustive()
    }
}

/// What reaches the event loop from elsewhere.
#[derive(Debug)]
enum UserEvent {
    /// A message from the page.
    Page(Message),
    /// Show the window whether the page has answered or not.
    Reveal,
    /// Files are over the window, or have stopped being.
    Dragging(bool),
    /// Files were dropped on the window.
    Dropped(Vec<PathBuf>),
    /// Another program took the clipboard over from cells copied here.
    ClipboardReleased,
}

/// Opens the window and runs until it is closed.
///
/// # Errors
///
/// When the window or the webview cannot be created.
pub fn run(launch: Launch) -> Result<(), String> {
    let language = launch.settings.language_or(launch.system_language);
    let strings = Strings::new(language);
    let shell = protocol::shell(language, launch.settings.theme);

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title(strings.text("app.name"))
        .with_inner_size(LogicalSize::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1))
        // Hidden until the page is ready, so that it is sized before the
        // compositor places it, and never shows an empty white webview.
        .with_visible(false)
        .build(&event_loop)
        .map_err(|error| error.to_string())?;
    let webview =
        build_webview(&window, shell, proxy.clone()).map_err(|error| error.to_string())?;

    let mut app = App {
        window,
        webview: Some(webview),
        proxy: proxy.clone(),
        clipboard: Rc::default(),
        lingering: false,
        strings,
        command_line: FileOptions::from_overrides(launch.overrides),
        pending: launch.files,
        tabs: Tabs::new(),
        waiting: Waiting::default(),
        settings: launch.settings,
        system_language: launch.system_language,
        settings_store: launch.settings_store,
        state: launch.state,
        answered: false,
    };

    let late = proxy;
    std::thread::spawn(move || {
        std::thread::sleep(REVEAL_ANYWAY);
        late.send_event(UserEvent::Reveal).ok();
    });

    event_loop.run(move |event, _, control_flow| {
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => app.tick(),
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                app.remember_window();
                if app.close() {
                    *control_flow = ControlFlow::Exit;
                }
            }
            // The last thing a window closed with cells on the clipboard was
            // waiting for. See `App::close`.
            Event::UserEvent(UserEvent::ClipboardReleased) => {
                if app.lingering {
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(UserEvent::Page(message)) => app.message(message),
            Event::UserEvent(UserEvent::Reveal) => app.reveal(),
            Event::UserEvent(UserEvent::Dragging(over)) => {
                app.script(&format!("window.csview.dragging({over})"));
            }
            Event::UserEvent(UserEvent::Dropped(paths)) => app.dropped(&paths),
            _ => {}
        }
        if *control_flow != ControlFlow::Exit {
            *control_flow = if app.busy() {
                ControlFlow::WaitUntil(Instant::now() + TICK)
            } else {
                ControlFlow::Wait
            };
        }
    })
}

/// The window and what it shows.
struct App {
    window: Window,
    /// The page, until the window closes with cells on the clipboard.
    webview: Option<WebView>,
    /// For what happens outside the event loop, such as the clipboard.
    proxy: EventLoopProxy<UserEvent>,
    /// Which copy from here is on the clipboard (see clipboard.rs).
    clipboard: Rc<Ownership>,
    /// Whether the window has closed, and only the clipboard is left.
    lingering: bool,
    strings: Strings,
    /// How the command line said to read files.
    command_line: FileOptions,
    /// The files to open once the page is ready.
    pending: Vec<PathBuf>,
    /// The open files, a tab each.
    tabs: Tabs<Sheet>,
    /// Rows the tab on screen asked for before indexing reached them.
    waiting: Waiting,
    settings: Settings,
    system_language: Language,
    settings_store: Box<dyn Store<Settings>>,
    state: Box<dyn Store<State>>,
    /// Whether the page has said it is ready.
    answered: bool,
}

impl App {
    /// Does what a message from the page asks.
    fn message(&mut self, message: Message) {
        match message {
            Message::Ready => self.ready(),
            Message::Pick => self.pick(),
            Message::Rows { tab, first, count } => self.rows(tab, first, count),
            Message::View { tab, view } => self.view(tab, view),
            Message::NewTab => self.new_tab(),
            Message::SelectTab { index } => self.select_tab(index),
            Message::CloseTabs { index, scope } => self.close_tabs(index, scope),
            Message::MoveTab { from, to } => self.move_tab(from, to),
            Message::Settings {
                language,
                theme,
                files,
            } => self.change_settings(language, theme, files),
            Message::Reopen {
                tab,
                options,
                discard,
            } => self.reopen(tab, options, discard),
            Message::Zoom { tab, change } => self.zoom(tab, change),
            Message::Edit {
                tab,
                row,
                column,
                text,
                unheld,
            } => self.edit(tab, row, column, &text, unheld),
            Message::Clear { tab, range } => self.clear(tab, range),
            Message::Undo { tab } => self.undo(tab, false),
            Message::Redo { tab } => self.undo(tab, true),
            Message::Filter { tab, filters } => self.filter(tab, filters),
            Message::SetType {
                tab,
                column,
                choice,
            } => self.set_type(tab, column, choice),
            Message::CountValues { tab, column } => self.count_values(tab, column),
            Message::Sort { tab, sort } => self.sort(tab, sort),
            Message::Find { tab, query } => self.find(tab, query),
            Message::FindStep {
                tab,
                position,
                column,
                step,
            } => self.find_step(tab, Place { position, column }, step.into()),
            Message::GoToRow { tab, row } => self.go_to_row(tab, row),
            Message::Select { tab, id, range } => self.select(tab, id, range),
            Message::Copy { tab, range } => self.copy(tab, range),
            Message::CancelCopy { tab } => {
                if let Some(sheet) = self.sheet(tab) {
                    sheet.cancel_copy();
                }
            }
            Message::Open { path } => {
                self.open_all(&[path]);
            }
            Message::ForgetRecent { path } => self.forget_recent(&path),
            Message::ClearRecent => self.clear_recent(),
        }
    }

    /// The user chose a language or a theme: keep it, and apply it at once,
    /// in every tab (FR-61).
    fn change_settings(
        &mut self,
        language: Option<Language>,
        theme: Option<Theme>,
        files: Option<FileOptions>,
    ) {
        let before = self.settings;
        let after = before.with(language, theme, files);
        if after == before {
            return;
        }
        self.settings = after;
        // A failure to write it only costs the choice at the next start.
        self.settings_store.save(&after).ok();
        if after.theme != before.theme {
            let attribute = serde_json::to_string(&after.theme.attribute()).unwrap_or_default();
            self.script(&format!("window.csview.theme({attribute})"));
        }
        let language = after.language_or(self.system_language);
        if language != before.language_or(self.system_language) {
            self.strings = Strings::new(language);
            self.script(&format!(
                "window.csview.language({}, {})",
                serde_json::to_string(language.tag()).unwrap_or_default(),
                i18n::source(language)
            ));
            self.set_title();
        }
        self.send_settings();
    }

    /// Tells the settings screen what the settings are.
    fn send_settings(&self) {
        let settings = view::settings(self.settings, self.system_language);
        self.script(&format!("window.csview.settings({settings})"));
    }

    /// Names the window after the file on screen.
    fn set_title(&self) {
        let title = match &self.tabs.active().content {
            Some(sheet) => self.strings.fill(
                if sheet.is_modified() {
                    "app.title_modified"
                } else {
                    "app.title_with_file"
                },
                &[("file", &sheet.name())],
            ),
            None => self.strings.text("app.name").to_owned(),
        };
        self.window.set_title(&title);
    }

    /// The page has loaded: show the window and open the files it was given.
    fn ready(&mut self) {
        self.answered = true;
        self.reveal();
        self.send_settings();
        let files = std::mem::take(&mut self.pending);
        // With no file to open, or none that opened, the empty tab the
        // window starts with is what shows.
        if !self.open_all(&files) {
            self.show();
        }
    }

    /// Shows the window at the size it was closed at. Only the first call
    /// does anything: resizing a window already on screen is a visible jump.
    fn reveal(&self) {
        if self.window.is_visible() {
            return;
        }
        if let Some(geometry) = self.state.load().window {
            let screen = self.window.current_monitor().map(|monitor| {
                let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
                (size.width, size.height)
            });
            let geometry = geometry.clamped(screen);
            self.window
                .set_inner_size(LogicalSize::new(geometry.width, geometry.height));
            self.window.set_maximized(geometry.maximized);
        }
        self.window.set_visible(true);
        // The keyboard goes to the page from the start, not after a click.
        if let Some(webview) = &self.webview {
            webview.focus().ok();
        }
    }

    /// Keeps the window's size for next time. Called as the window closes;
    /// a failure to write it only costs the size.
    fn remember_window(&self) {
        if !self.answered || !self.window.is_visible() || self.window.is_minimized() {
            return;
        }
        let (width, height) = restorable_size(&self.window);
        if width < 1.0 || height < 1.0 {
            return;
        }
        let mut state = self.state.load();
        state.window = Some(Geometry {
            width: width.round(),
            height: height.round(),
            maximized: self.window.is_maximized(),
        });
        self.state.save(&state).ok();
    }

    /// Asks the desktop for a file and opens it.
    fn pick(&mut self) {
        if let Some(path) = pick_file(&self.window, &self.strings) {
            self.open_all(&[path]);
        }
    }

    /// Files were dropped on the window.
    fn dropped(&mut self, paths: &[PathBuf]) {
        match drop::choose(paths, Path::is_file) {
            Some(Dropped::Open(files)) => {
                self.open_all(&files);
            }
            Some(Dropped::NotAFile(path)) => {
                let message = self.strings.fill(
                    "status.not_a_file",
                    &[("file", &path.display().to_string())],
                );
                self.call("failed", &message);
            }
            None => {}
        }
    }

    /// Opens `paths`, each in a tab, and shows the first that opened. One
    /// that cannot be opened is reported, and the others still open. Says
    /// whether any opened.
    fn open_all(&mut self, paths: &[PathBuf]) -> bool {
        let mut first = None;
        let mut failures = Vec::new();
        for path in paths {
            match self.place(path) {
                Ok(index) => {
                    first.get_or_insert(index);
                }
                Err(message) => failures.push(message),
            }
        }
        if let Some(index) = first {
            self.tabs.select(index);
            self.show();
        }
        // After the tab is shown, which clears the status bar's notice.
        if let Some(message) = failures.last() {
            self.call("failed", message);
        }
        first.is_some()
    }

    /// Finds or makes the tab for `path` (FR-09) and says where it is in the
    /// strip, or why the file cannot be opened.
    fn place(&mut self, path: &Path) -> Result<usize, String> {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        match self.tabs.opening(|sheet| sheet.holds(&path)) {
            Opening::Forward(index) => Ok(index),
            Opening::Here => {
                let chosen = self.chosen_for(&path);
                let sheet = self.load(path, chosen)?;
                self.remember_recent(sheet.path());
                self.tabs.active_mut().content = Some(sheet);
                Ok(self.tabs.active_index())
            }
            Opening::NewTab => {
                let chosen = self.chosen_for(&path);
                let sheet = self.load(path, chosen)?;
                self.remember_recent(sheet.path());
                self.tabs.add(Some(sheet));
                Ok(self.tabs.active_index())
            }
        }
    }

    /// How the user chose to read the file at `path`, kept in the recent files.
    fn chosen_for(&self, path: &Path) -> FileOptions {
        recent::options(&self.state.load().recent, path)
    }

    /// Reads tab `tab`'s file again, as `options` says from now on (FR-13 to
    /// FR-15). Its filters, chosen types and place go: the columns may be
    /// others. When the file can no longer be read, the tab keeps it as it
    /// was and the status bar says why. Unsaved changes would be lost, so
    /// the page asks first, and sends it again with `discard` once agreed.
    fn reopen(&mut self, tab: u64, options: FileOptions, discard: bool) {
        let active = self.tabs.active();
        if active.id() != tab {
            return;
        }
        let Some(sheet) = &active.content else {
            return;
        };
        if !sheet.may_reread(discard) {
            self.script(&format!("window.csview.reopenAsk({tab})"));
            return;
        }
        let path = sheet.path().to_owned();
        match self.load(path.clone(), options) {
            Ok(sheet) => {
                self.tabs.active_mut().content = Some(sheet);
                let now = now();
                let mut state = self.state.load();
                state.recent = recent::reopened(&state.recent, &path, options, now);
                self.state.save(&state).ok();
                self.waiting.take();
                self.show();
            }
            Err(message) => self.call("failed", &message),
        }
    }

    /// Reads the file at `path`, as `chosen` says, then the command line,
    /// then the settings, or says why it cannot be.
    fn load(&self, path: PathBuf, chosen: FileOptions) -> Result<Sheet, String> {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let file = MappedFile::open(&path).map_err(|error| {
            self.strings.fill(
                "status.open_failed",
                &[("file", &name), ("reason", &error.to_string())],
            )
        })?;
        let options = chosen.or(self.command_line).or(self.settings.files);
        let document = Document::open(Arc::new(file), &options.overrides())
            .map_err(|OpenError::Binary| self.strings.fill("status.binary", &[("file", &name)]))?;
        let mut sheet = Sheet::new(path, document, chosen);
        sheet.zoom = recent::zoom(&self.state.load().recent, sheet.path());
        Ok(sheet)
    }

    /// Draws tab `tab`'s grid larger, smaller or at 100%, and remembers that
    /// with its file (FR-57).
    fn zoom(&mut self, tab: u64, change: ZoomChange) {
        let active = self.tabs.active_mut();
        if active.id() != tab {
            return;
        }
        let Some(sheet) = &mut active.content else {
            return;
        };
        sheet.zoom = sheet.zoom.changed(change);
        let zoom = sheet.zoom;
        let path = sheet.path().to_owned();
        let mut state = self.state.load();
        state.recent = recent::zoomed(&state.recent, &path, zoom);
        self.state.save(&state).ok();
        self.script(&format!("window.csview.zoom({tab}, {})", zoom.percent()));
    }

    /// Puts `path` first in the recent files. A failure to write it only
    /// costs the list.
    fn remember_recent(&self, path: &Path) {
        let mut state = self.state.load();
        state.recent = recent::remember(&state.recent, path, now());
        self.state.save(&state).ok();
    }

    /// Sends the start screen the recent files, leaving out, for good, those
    /// no longer there.
    fn send_recent(&self) {
        let mut state = self.state.load();
        let kept = recent::existing(&state.recent, Path::is_file);
        if kept != state.recent {
            state.recent.clone_from(&kept);
            self.state.save(&state).ok();
        }
        let list = view::recent(&kept, |path| {
            std::fs::metadata(path).ok().map(|metadata| metadata.len())
        });
        self.script(&format!("window.csview.recent({list})"));
    }

    /// Takes one file off the recent files.
    fn forget_recent(&self, path: &Path) {
        let mut state = self.state.load();
        state.recent = recent::forget(&state.recent, path);
        self.state.save(&state).ok();
        self.send_recent();
    }

    /// Forgets the recent files.
    fn clear_recent(&self) {
        let mut state = self.state.load();
        state.recent.clear();
        self.state.save(&state).ok();
        self.send_recent();
    }

    /// A new, empty tab, shown.
    fn new_tab(&mut self) {
        self.tabs.add(None);
        self.show();
    }

    /// Shows the tab at `index` in the strip.
    fn select_tab(&mut self, index: usize) {
        if self.tabs.select(index) {
            self.show();
        }
    }

    /// Closes the tabs `scope` names, counted from the one at `index`.
    fn close_tabs(&mut self, index: usize, scope: Scope) {
        match self.tabs.close(index, scope) {
            Closed::Nothing => {}
            Closed::Behind => self.draw_strip(),
            Closed::Shown => self.show(),
        }
    }

    /// Moves a tab in the strip.
    fn move_tab(&mut self, from: usize, to: usize) {
        if self.tabs.reorder(from, to) {
            self.draw_strip();
        }
    }

    /// Remembers where the user is in tab `tab`.
    fn view(&mut self, tab: u64, view: View) {
        let active = self.tabs.active_mut();
        if active.id() == tab
            && let Some(sheet) = &mut active.content
        {
            sheet.view = Some(view);
        }
    }

    /// Draws the strip and the tab on screen, as they are now.
    fn show(&mut self) {
        self.waiting.take();
        self.draw_strip();
        self.set_title();
        let tab = self.tabs.active();
        let id = tab.id();
        let shown = match &tab.content {
            Some(sheet) => json!({
                "id": id, "file": true, "view": sheet.view, "zoom": sheet.zoom.percent(),
            }),
            None => json!({ "id": id, "file": false, "view": null, "zoom": 100 }),
        };
        self.script(&format!("window.csview.show({shown})"));
        if let Some(sheet) = &mut self.tabs.active_mut().content {
            sheet.forget_sent();
        } else {
            self.send_recent();
        }
        self.tick();
    }

    /// Draws the tab strip.
    fn draw_strip(&self) {
        let strip = sheet::strip(&self.tabs);
        let active = self.tabs.active_index();
        self.script(&format!("window.csview.tabs({strip}, {active})"));
    }

    /// Whether something is still to come for the tab on screen: indexing,
    /// the type scan, or rows waiting for indexing.
    fn busy(&self) -> bool {
        !self.waiting.is_empty()
            || self
                .tabs
                .active()
                .content
                .as_ref()
                .is_some_and(Sheet::working)
    }

    /// Tells the page how indexing is going, when that changed, and serves
    /// the rows indexing has now reached.
    fn tick(&mut self) {
        let tab = self.tabs.active_mut();
        let id = tab.id();
        let Some(sheet) = &mut tab.content else {
            return;
        };
        let description = sheet.update();
        let values = sheet.update_values();
        let selection = sheet.update_selection();
        let copied = sheet.take_copied();
        let copying = sheet.update_copy();
        if let Some(description) = description {
            self.script(&format!("window.csview.document({id}, {description})"));
        }
        if let Some(values) = values {
            self.script(&format!("window.csview.values({id}, {values})"));
        }
        if let Some(selection) = selection {
            self.script(&format!("window.csview.measured({id}, {selection})"));
        }
        if let Some(copying) = copying {
            self.script(&format!("window.csview.copying({id}, {copying})"));
        }
        if let Some((text, rows)) = copied {
            self.copied(id, text, rows);
        }
        for (first, count) in self.waiting.take() {
            self.rows(id, first, count);
        }
    }

    /// Filters the rows of tab `tab` as the page asks, or says in the status
    /// bar why it cannot. Rows asked for under the previous filter are no
    /// longer wanted.
    fn filter(&mut self, tab: u64, requests: Vec<FilterRequest>) {
        let language = self.settings.language_or(self.system_language);
        let result = self.sheet(tab).map(|sheet| sheet.apply(requests, language));
        self.changed(tab, result);
    }

    /// Reads a column of tab `tab` as the page asks, or says in the status
    /// bar why it cannot.
    fn set_type(&mut self, tab: u64, column: usize, choice: Option<TypeChoice>) {
        let language = self.settings.language_or(self.system_language);
        let result = self
            .sheet(tab)
            .map(|sheet| sheet.choose_type(column, choice, language));
        self.changed(tab, result);
    }

    /// Sorts the rows of tab `tab` as the page asks.
    fn sort(&mut self, tab: u64, requests: Vec<SortRequest>) {
        let language = self.settings.language_or(self.system_language);
        let result = self.sheet(tab).map(|sheet| {
            sheet.set_sort(requests, language);
            Ok(())
        });
        self.changed(tab, result);
    }

    /// Looks for `query` in tab `tab`, or tells the page why it cannot.
    fn find(&mut self, tab: u64, query: Option<FindRequest>) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        match sheet.find(query) {
            Ok(()) => self.tick(),
            Err(reason) => self.call("findFailed", &reason),
        }
    }

    /// Tells the page which match `step` goes to from `from` in tab `tab`.
    fn find_step(&mut self, tab: u64, from: Place, step: Step) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        let found = sheet.find_step(from, step).map(|found| {
            json!({
                "position": found.place.position,
                "column": found.place.column,
                "index": found.index,
            })
        });
        self.script(&format!("window.csview.found({tab}, {})", json!(found)));
    }

    /// Tells the page where row `row` of tab `tab` is shown, or the row shown
    /// after it.
    fn go_to_row(&mut self, tab: u64, row: usize) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        let shown = sheet
            .position_of(row)
            .map(|(position, shown)| json!({ "position": position, "row": shown }));
        self.script(&format!(
            "window.csview.wentTo({tab}, {row}, {})",
            json!(shown)
        ));
    }

    /// Writes `text` into a cell of tab `tab` (FR-33), or asks the page what
    /// to do with characters the file's encoding cannot hold.
    fn edit(&mut self, tab: u64, row: usize, column: usize, text: &str, unheld: Option<Unheld>) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        match sheet.write(row, column, text, unheld) {
            Ok(_) => self.edited(),
            Err(missing) => {
                let encoding = view::encoding_name(sheet.document.dialect().encoding);
                let asked = json!({
                    "row": row,
                    "column": column,
                    "text": text,
                    "missing": missing.iter().collect::<String>(),
                    "encoding": encoding,
                });
                self.script(&format!("window.csview.unheld({tab}, {asked})"));
            }
        }
    }

    /// Clears the cells of `range` in tab `tab` (FR-33), or says why not yet.
    fn clear(&mut self, tab: u64, range: RangeRequest) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        if sheet.clear(&range.into()) {
            self.edited();
        } else {
            let message = self.strings.text("edit.wait_filter").to_owned();
            self.call("failed", &message);
        }
    }

    /// Takes back tab `tab`'s last change, or makes the last one undone
    /// again with `redo`, and moves the active cell to it (FR-45).
    fn undo(&mut self, tab: u64, redo: bool) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        let place = if redo { sheet.redo() } else { sheet.undo() };
        self.edited();
        if let Some((position, column)) = place {
            let cell = json!({ "row": position, "column": column });
            self.script(&format!("window.csview.changedAt({tab}, {cell})"));
        }
    }

    /// The cells of the tab shown changed: the strip and the title show
    /// whether there are changes not saved, and the page reads them.
    fn edited(&mut self) {
        self.draw_strip();
        self.set_title();
        self.tick();
    }

    /// Counts and sums the cells selected in tab `tab`, or forgets them.
    fn select(&mut self, tab: u64, id: u64, range: Option<RangeRequest>) {
        let language = self.settings.language_or(self.system_language);
        if let Some(sheet) = self.sheet(tab) {
            sheet.select(id, range.map(Into::into), language);
            self.tick();
        }
    }

    /// Copies the cells selected in tab `tab`: at once when they are few,
    /// otherwise once the copy in the background is done (see `tick`).
    fn copy(&mut self, tab: u64, range: RangeRequest) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        match sheet.copy(range.into()) {
            Some((text, rows)) => self.copied(tab, text, rows),
            None => self.tick(),
        }
    }

    /// Puts `text`, `rows` rows copied in tab `tab`, on the clipboard, and
    /// tells the page.
    fn copied(&self, tab: u64, text: String, rows: usize) {
        self.put_on_clipboard(text);
        self.script(&format!("window.csview.copied({tab}, {rows})"));
    }

    /// Puts `text` on the clipboard from here, so that the window can tell
    /// when another program takes it over (see clipboard.rs).
    fn put_on_clipboard(&self, text: String) {
        use gtk::gdk;

        let copy = self.clipboard.claim();
        let guard = Released {
            ownership: Rc::clone(&self.clipboard),
            copy,
            proxy: self.proxy.clone(),
        };
        let targets: Vec<_> = ["UTF8_STRING", "text/plain;charset=utf-8", "STRING", "TEXT"]
            .into_iter()
            .map(|target| gtk::TargetEntry::new(target, gtk::TargetFlags::empty(), 0))
            .collect();
        let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        clipboard.set_with_data(&targets, move |_, selection, _| {
            // Held here only to be dropped along with the closure, which GTK
            // does when the clipboard stops being csview's.
            let _ = &guard;
            selection.set_text(&text);
        });
    }

    /// Whether the process ends as the window closes. Not while cells
    /// copied from here are still on the clipboard: on Wayland they would
    /// go with the process (see clipboard.rs). Then the window hides and
    /// the page goes, and what is left serves the cells until another
    /// program takes the clipboard over.
    fn close(&mut self) -> bool {
        if !self.clipboard.holding() {
            return true;
        }
        self.lingering = true;
        self.window.set_visible(false);
        self.webview = None;
        self.tabs = Tabs::new();
        false
    }

    /// Counts the values of a column of tab `tab` for its menu, or stops.
    fn count_values(&mut self, tab: u64, column: Option<usize>) {
        let language = self.settings.language_or(self.system_language);
        if let Some(sheet) = self.sheet(tab) {
            sheet.count_values(column, language);
            self.tick();
        }
    }

    /// The sheet of tab `tab`, when it is the one on screen.
    fn sheet(&mut self, tab: u64) -> Option<&mut Sheet> {
        let active = self.tabs.active_mut();
        if active.id() != tab {
            return None;
        }
        active.content.as_mut()
    }

    /// Tells the page what a change to tab `tab` made of it, or why it
    /// could not be made. Rows asked for before it are no longer wanted.
    fn changed(&mut self, tab: u64, result: Option<Result<(), Problem>>) {
        match result {
            Some(Ok(())) => {
                self.waiting.take();
                self.tick();
            }
            Some(Err(problem)) => {
                let Some(sheet) = self.sheet(tab) else {
                    return;
                };
                let document = &sheet.document;
                let titles = column_titles(document.header(), document.progress().columns);
                let message = filters::problem_text(&self.strings, &problem, &titles);
                self.call("failed", &message);
            }
            None => {}
        }
    }

    /// Sends the page `count` rows from position `first` among those tab
    /// `tab` shows, with their numbers in the file when a filter leaves rows
    /// out, or keeps the request for when indexing or the filter reaches
    /// them. A request from a tab that is no longer on screen is no longer
    /// wanted.
    fn rows(&mut self, tab: u64, first: usize, count: usize) {
        let active = self.tabs.active();
        if active.id() != tab {
            return;
        }
        let Some(sheet) = &active.content else {
            return;
        };
        if let Some(rows) = sheet.rows(first, count) {
            let cells = serde_json::to_string(&rows.cells).unwrap_or_default();
            let numbers = serde_json::to_string(&rows.numbers).unwrap_or_default();
            let found = serde_json::to_string(&rows.found).unwrap_or_default();
            let generation = sheet.generation();
            self.script(&format!(
                "window.csview.rows({tab}, {first}, {cells}, {numbers}, {generation}, {found})"
            ));
        } else {
            self.waiting.push(first, count);
        }
    }

    /// Calls `window.csview.<function>(argument)` in the page.
    fn call(&self, function: &str, argument: &str) {
        let argument = serde_json::to_string(argument).unwrap_or_default();
        self.script(&format!("window.csview.{function}({argument})"));
    }

    /// Runs `script` in the page.
    fn script(&self, script: &str) {
        if let Some(webview) = &self.webview {
            webview.evaluate_script(script).ok();
        }
    }
}

/// Dropped by GTK, along with the closure that holds it, when a copy leaves
/// the clipboard: tells the event loop when that was the newest one.
struct Released {
    ownership: Rc<Ownership>,
    copy: u64,
    proxy: EventLoopProxy<UserEvent>,
}

impl Drop for Released {
    fn drop(&mut self) {
        if self.ownership.release(self.copy) {
            self.proxy.send_event(UserEvent::ClipboardReleased).ok();
        }
    }
}

/// Now, in seconds since the Unix epoch.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn build_webview(
    window: &Window,
    shell: String,
    proxy: EventLoopProxy<UserEvent>,
) -> wry::Result<WebView> {
    let origin = protocol::url("/");
    let dragged = proxy.clone();
    let builder = WebViewBuilder::new()
        .with_custom_protocol(SCHEME.to_owned(), move |_id, request| {
            let response = protocol::serve(request.uri().path(), &shell);
            HttpResponse::builder()
                .status(response.status)
                .header("Content-Type", response.mime)
                .header("Cache-Control", "no-store")
                .body(response.body)
                .unwrap_or_default()
        })
        .with_ipc_handler(move |request| {
            if let Some(message) = ipc::decode(request.body()) {
                proxy.send_event(UserEvent::Page(message)).ok();
            }
        })
        // Only Rust learns where a dropped file is: the page would get a File
        // with no path. Installing this handler turns the page's own drag
        // events off, so the highlight is driven from here too.
        .with_drag_drop_handler(move |event| {
            let event = match event {
                DragDropEvent::Enter { .. } => Some(UserEvent::Dragging(true)),
                DragDropEvent::Leave => Some(UserEvent::Dragging(false)),
                DragDropEvent::Drop { paths, .. } => Some(UserEvent::Dropped(paths)),
                _ => None,
            };
            if let Some(event) = event {
                if matches!(event, UserEvent::Dropped(_)) {
                    dragged.send_event(UserEvent::Dragging(false)).ok();
                }
                dragged.send_event(event).ok();
            }
            // Claim the drop, or the webview would navigate to the file.
            true
        })
        // The page never leaves itself.
        .with_navigation_handler(move |url| url.starts_with(&origin))
        .with_url(protocol::url("/"));
    attach(builder, window)
}

/// Puts the webview into the window through GTK's own container: wry's
/// generic builder only accepts an X11 handle, so it fails on a native
/// Wayland session (which `GDK_BACKEND=x11` would hide).
fn attach(builder: WebViewBuilder<'_>, window: &Window) -> wry::Result<WebView> {
    use tao::platform::unix::WindowExtUnix;
    use wry::WebViewBuilderExtUnix;

    match window.default_vbox() {
        Some(vbox) => builder.build_gtk(vbox),
        None => builder.build_gtk(window.gtk_window()),
    }
}

/// The window's size as `set_inner_size` takes it back. Not tao's
/// `inner_size`, which on GTK includes the shadows of client-side
/// decorations and would grow the window on every run.
fn restorable_size(window: &Window) -> (f64, f64) {
    use gtk::prelude::GtkWindowExt;
    use tao::platform::unix::WindowExtUnix;

    let (width, height) = window.gtk_window().size();
    (f64::from(width), f64::from(height))
}

/// Asks the desktop for a file: the portal's chooser where there is one.
/// Blocking, in a nested GTK loop, which is tao's own loop on Linux. `None`
/// when the user cancels.
fn pick_file(window: &Window, strings: &Strings) -> Option<PathBuf> {
    use gtk::prelude::{FileChooserExt, FileExt, NativeDialogExt};
    use tao::platform::unix::WindowExtUnix;

    let dialog = gtk::FileChooserNative::builder()
        .title(strings.text("dialog.open_title"))
        .action(gtk::FileChooserAction::Open)
        .accept_label(strings.text("dialog.open"))
        .cancel_label(strings.text("dialog.cancel"))
        .modal(true)
        .build();
    dialog.set_transient_for(Some(window.gtk_window()));

    let csv = gtk::FileFilter::new();
    csv.set_name(Some(strings.text("dialog.filter_csv")));
    for pattern in CSV_PATTERNS {
        csv.add_pattern(pattern);
    }
    dialog.add_filter(csv);
    let everything = gtk::FileFilter::new();
    everything.set_name(Some(strings.text("dialog.filter_all")));
    everything.add_pattern("*");
    dialog.add_filter(everything);

    let picked = match dialog.run() {
        gtk::ResponseType::Accept => dialog.file().and_then(|file| file.path()),
        _ => None,
    };
    dialog.destroy();
    picked
}

/// Hands the terminal back to the shell and keeps running (FR-01).
///
/// Called after the arguments are checked, so mistakes still reach the
/// terminal, and before any thread starts or GTK is touched: forking past
/// either leaves the child holding locks nobody will release. stderr stays
/// attached when it is a terminal, so a window that fails to open still says
/// why; otherwise it is closed too, so that `csview a.csv | cat` does not hang.
#[allow(unsafe_code)]
pub fn detach() {
    // SAFETY: the process is single-threaded here, and the child only calls
    // async-signal-safe functions before carrying on.
    unsafe {
        match libc::fork() {
            // Could not fork: staying in the foreground beats not opening.
            -1 => return,
            0 => {}
            _ => libc::_exit(0),
        }
        libc::setsid();
        let devnull = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
        if devnull >= 0 {
            libc::dup2(devnull, libc::STDIN_FILENO);
            libc::dup2(devnull, libc::STDOUT_FILENO);
            if libc::isatty(libc::STDERR_FILENO) != 1 {
                libc::dup2(devnull, libc::STDERR_FILENO);
            }
            if devnull > libc::STDERR_FILENO {
                libc::close(devnull);
            }
        }
    }
}
