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
use super::ipc::{self, CloseChoice, Message, SaveEncoding, View};
use super::protocol::{self, SCHEME};
use super::selections::RangeRequest;
use super::sheet::{self, Outcome, Sheet, Waiting};
use super::sorts::SortRequest;
use super::view::{self, Lock};
use crate::application::document::{Document, OpenError};
use crate::application::editing::Unheld;
use crate::application::options::FileOptions;
use crate::application::ports::Store;
use crate::application::recent;
use crate::application::saving::SaveError;
use crate::application::settings::{Language, Settings, Theme};
use crate::application::state::{Geometry, State};
use crate::application::tabs::{Closed, Opening, Scope, Tab, Tabs};
use crate::application::zoom::ZoomChange;
use crate::domain::columns::column_titles;
use crate::domain::detect::Overrides;
use crate::domain::dialect::{Dialect, is_delimiter};
use crate::domain::find::{Place, Step};
use crate::infrastructure::atomic_file::{AtomicFile, can_write};
use crate::infrastructure::mapped_file::{self, MappedFile};
use crate::infrastructure::watcher::Watcher;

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
    /// Whether files open read-only (FR-04, `--readonly`).
    pub readonly: bool,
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
    /// Close the window: the user answered about its unsaved changes.
    Quit,
    /// These open files changed on disk (FR-52).
    Disk(Vec<PathBuf>),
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

    let disk = proxy.clone();
    // Without a watcher, changes on disk go untold; Ctrl+R still reloads.
    let watcher = Watcher::new(move |files| {
        disk.send_event(UserEvent::Disk(files)).ok();
    })
    .ok();

    let mut app = App {
        watcher,
        watched: std::collections::BTreeSet::new(),
        window,
        webview: Some(webview),
        proxy: proxy.clone(),
        clipboard: Rc::default(),
        lingering: false,
        strings,
        command_line: FileOptions::from_overrides(launch.overrides),
        readonly: launch.readonly,
        saves: Vec::new(),
        closing: None,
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
                if !app.ask_close(None, true) && app.close() {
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
            Event::UserEvent(UserEvent::Disk(paths)) => app.found_on_disk(&paths),
            // The files the window was closing over are saved or dropped.
            Event::UserEvent(UserEvent::Quit) if app.close() => {
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
        if *control_flow != ControlFlow::Exit {
            // Files open and close with messages, drops and saves alike.
            app.follow_files();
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
    /// Tells when the open files change on disk (FR-52).
    watcher: Option<Watcher>,
    /// The files it was last told to watch.
    watched: std::collections::BTreeSet<PathBuf>,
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
    /// Whether files open read-only (FR-04).
    readonly: bool,
    /// The saves going on: the tab's id, where its file is being written,
    /// and how, to read it again from there once saved.
    saves: Vec<(u64, PathBuf, Dialect)>,
    /// Tabs to close once their changes are saved or dropped (FR-12).
    closing: Option<Closing>,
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
            Message::Reload { tab, discard } => self.reload(tab, discard),
            Message::KeepDisk { tab } => self.keep_disk(tab),
            Message::Pick => self.pick(),
            Message::Rows { tab, first, count } => self.rows(tab, first, count),
            Message::View { tab, view } => self.view(tab, view),
            Message::NewTab => self.new_tab(),
            Message::NewFile { here } => self.new_file(here),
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
            Message::Save { tab } => self.save(tab),
            Message::SaveAs {
                tab,
                delimiter,
                encoding,
            } => self.save_as(tab, delimiter, encoding),
            Message::CloseAnswer { choice } => self.close_answer(choice),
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
            Message::Cut { tab, range } => self.cut(tab, range),
            Message::Paste {
                tab,
                range,
                text,
                unheld,
            } => self.paste(tab, range, text, unheld),
            Message::InsertRows { tab, range, below } => {
                self.change_rows(tab, |sheet| sheet.insert_rows(&range.into(), below));
            }
            Message::DeleteRows { tab, range } => {
                self.change_rows(tab, |sheet| sheet.delete_rows(&range.into()));
            }
            Message::DuplicateRows { tab, range } => {
                self.change_rows(tab, |sheet| sheet.duplicate_rows(&range.into()));
            }
            Message::InsertColumns { .. }
            | Message::DeleteColumns { .. }
            | Message::DuplicateColumns { .. }
            | Message::MoveColumns { .. }
            | Message::HideColumns { .. }
            | Message::ShowColumns { .. }
            | Message::Widths { .. }
            | Message::Freeze { .. } => self.columns(&message),
            Message::Rename {
                tab,
                column,
                text,
                unheld,
            } => self.rename(tab, column, &text, unheld),
            Message::CancelCopy { tab } => self.cancel_copy(tab),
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
                &[("file", &sheet.name(&self.strings))],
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
                let sheet = self.load(path.clone(), chosen)?;
                self.remember_recent(&path);
                self.tabs.active_mut().content = Some(sheet);
                Ok(self.tabs.active_index())
            }
            Opening::NewTab => {
                let chosen = self.chosen_for(&path);
                let sheet = self.load(path.clone(), chosen)?;
                self.remember_recent(&path);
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
        // A new file has nothing on disk to read again (FR-65).
        let Some(path) = sheet.path().map(Path::to_owned) else {
            return;
        };
        if !sheet.may_reread(discard) {
            self.script(&format!("window.csview.reopenAsk({tab})"));
            return;
        }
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

    /// Reads tab `tab`'s file again from disk as it is there now, keeping
    /// what the user set, as after a save (FR-52, FR-53). Unsaved changes
    /// would be lost, so the page asks first, and sends it again with
    /// `discard` once agreed. When the file cannot be read, the tab keeps
    /// it as it was and the status bar says why.
    fn reload(&mut self, tab: u64, discard: bool) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        if sheet.is_saving() {
            return;
        }
        if !sheet.may_reread(discard) {
            self.script(&format!("window.csview.reloadAsk({tab})"));
            return;
        }
        let (Some(path), options) = (sheet.path().map(Path::to_owned), sheet.options()) else {
            return;
        };
        let Some(old) = self.tabs.by_id_mut(tab).and_then(|tab| tab.content.take()) else {
            return;
        };
        let read = self.load(path, options);
        self.put_back(tab, old, read);
        self.waiting.take();
        self.show();
    }

    /// Open files changed on disk: the tabs holding them hear of it, and the
    /// one shown says so (FR-52).
    fn found_on_disk(&mut self, paths: &[PathBuf]) {
        for path in paths {
            sheet::found_on_disk(&mut self.tabs, path, mapped_file::stamp(path));
        }
        self.tick();
    }

    /// Watches the files of the tabs, those and no others, once they change.
    fn follow_files(&mut self) {
        let files = sheet::files(&self.tabs);
        if files != self.watched {
            if let Some(watcher) = &mut self.watcher {
                watcher.watch(files.clone());
            }
            self.watched = files;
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
        let stamp = file.stamp();
        let options = chosen.or(self.command_line).or(self.settings.files);
        let document = Document::open(Arc::new(file), &options.overrides())
            .map_err(|OpenError::Binary| self.strings.fill("status.binary", &[("file", &name)]))?;
        let zoom = recent::zoom(&self.state.load().recent, &path);
        let mut sheet = self.sheet_for(path, document, chosen);
        sheet.read_as(stamp);
        sheet.zoom = zoom;
        Ok(sheet)
    }

    /// Reads the file at `path` again, just saved as `dialect` says.
    fn reread(
        &self,
        path: PathBuf,
        dialect: Dialect,
        options: FileOptions,
    ) -> Result<Sheet, String> {
        let failed = |reason: String| {
            self.strings.fill(
                "status.open_failed",
                &[("file", &file_name(&path)), ("reason", &reason)],
            )
        };
        let file = MappedFile::open(&path).map_err(|error| failed(error.to_string()))?;
        let stamp = file.stamp();
        let overrides = Overrides {
            delimiter: Some(dialect.delimiter),
            encoding: Some(dialect.encoding),
            has_header: Some(dialect.has_header),
        };
        let document = Document::open(Arc::new(file), &overrides)
            .map_err(|OpenError::Binary| failed(String::new()))?;
        let mut sheet = self.sheet_for(path, document, options);
        sheet.read_as(stamp);
        Ok(sheet)
    }

    /// A tab's sheet for `document`, read from `path`: read-only when the
    /// command line says so or the file cannot be written (FR-47).
    fn sheet_for(&self, path: PathBuf, document: Document, options: FileOptions) -> Sheet {
        let readonly = self.readonly || !can_write(&path);
        let mut sheet = Sheet::new(path, document, options);
        sheet.readonly = readonly;
        sheet
    }

    /// Saves tab `tab`'s file over itself (FR-48), when it has changes and
    /// can be written.
    fn save(&mut self, tab: u64) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        if !sheet.is_modified() || sheet.lock() != Lock::Open {
            return;
        }
        // A new file is saved the first time through Save as (FR-65).
        let Some(path) = sheet.path().map(Path::to_owned) else {
            return;
        };
        let dialect = sheet.save_dialect();
        self.start_save(tab, path, dialect);
    }

    /// Asks where to save tab `tab`'s file, then saves it there with
    /// `delimiter` and `encoding`, as the user chose (FR-19).
    fn save_as(&mut self, tab: u64, delimiter: char, encoding: SaveEncoding) {
        let Ok(delimiter) = u8::try_from(delimiter) else {
            return;
        };
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        if sheet.is_saving() || !is_delimiter(delimiter) {
            return;
        }
        let dialect = Dialect {
            delimiter,
            encoding: encoding.encoding(),
            has_header: sheet.document.dialect().has_header,
        };
        if let Some(path) = self.pick_target(tab) {
            self.start_save(tab, path, dialect);
        }
    }

    /// Asks where to save tab `tab`'s file: none when the user cancels, or
    /// picks a file another tab holds, which the status bar says.
    fn pick_target(&mut self, tab: u64) -> Option<PathBuf> {
        // Any tab: closing saves those behind too.
        let sheet = self
            .tabs
            .iter()
            .find(|other| other.id() == tab)?
            .content
            .as_ref()?;
        // A new file is proposed under its name, in the chooser's own
        // folder (FR-65).
        let current = sheet.path().map_or_else(
            || PathBuf::from(format!("{}.csv", sheet.name(&self.strings))),
            Path::to_owned,
        );
        let path = pick_save_file(&self.window, &self.strings, &current)?;
        let path = std::path::absolute(&path).unwrap_or(path);
        let elsewhere = self.tabs.iter().any(|other| {
            other.id() != tab
                && other
                    .content
                    .as_ref()
                    .is_some_and(|sheet| sheet.holds(&path))
        });
        if elsewhere {
            let message = self
                .strings
                .fill("save.open_elsewhere", &[("file", &file_name(&path))]);
            self.call("failed", &message);
            return None;
        }
        Some(path)
    }

    /// Starts writing tab `tab`'s file to `path` as `dialect` says, and says
    /// whether it did.
    fn start_save(&mut self, tab: u64, path: PathBuf, dialect: Dialect) -> bool {
        let sink = match AtomicFile::create(&path) {
            Ok(sink) => sink,
            Err(error) => {
                self.save_failed(&path, &error.to_string());
                return false;
            }
        };
        let Some(sheet) = self
            .tabs
            .by_id_mut(tab)
            .and_then(|tab| tab.content.as_mut())
        else {
            return false;
        };
        if !sheet.save(dialect, Box::new(sink)) {
            return false;
        }
        self.saves.retain(|(id, ..)| *id != tab);
        self.saves.push((tab, path, dialect));
        self.tick();
        true
    }

    /// Deals with the saves that ended since the last look, in any tab.
    fn check_saves(&mut self) {
        let ended: Vec<(u64, Result<(), SaveError>)> = self
            .tabs
            .iter_mut()
            .filter_map(|tab| {
                let id = tab.id();
                let result = tab.content.as_mut()?.take_saved()?;
                Some((id, result))
            })
            .collect();
        for (tab, result) in ended {
            self.saved(tab, result);
        }
    }

    /// Tab `tab`'s save ended with `result`. Saved, the file is read again
    /// from where it went, keeping what the user set; otherwise the status
    /// bar says why, and the changes stay.
    fn saved(&mut self, tab: u64, result: Result<(), SaveError>) {
        let Some(at) = self.saves.iter().position(|(id, ..)| *id == tab) else {
            return;
        };
        let (_, path, dialect) = self.saves.remove(at);
        match result {
            Ok(()) => self.read_saved(tab, &path, dialect),
            Err(SaveError::Cancelled) => {}
            Err(SaveError::Unheld { missing, .. }) => {
                let message = self.strings.fill(
                    "save.unheld",
                    &[
                        ("file", &file_name(&path)),
                        ("encoding", view::encoding_name(dialect.encoding)),
                        ("characters", &missing.iter().collect::<String>()),
                    ],
                );
                self.closing = None;
                self.call("failed", &message);
            }
            Err(SaveError::Io(reason)) => self.save_failed(&path, &reason),
        }
    }

    /// Tab `tab`'s file was just saved to `path` as `dialect` says. Saved
    /// over itself, it is read again from there, keeping what the user set,
    /// and closing goes on if it waited for it. Saved elsewhere ("Save as"),
    /// the new file opens in a new tab, and the tab reads its own file again
    /// from the disk, as it is there, without the changes.
    fn read_saved(&mut self, tab: u64, path: &Path, dialect: Dialect) {
        let Some(old) = self.tabs.by_id_mut(tab).and_then(|tab| tab.content.take()) else {
            return;
        };
        if !old.holds(path) {
            self.opened_saved(tab, old, path, dialect);
            return;
        }
        let read = self.reread(path.to_owned(), dialect, old.options());
        self.put_back(tab, old, read);
        if self.tabs.active().id() == tab {
            self.show();
            self.script(&format!(
                "window.csview.saved({tab}, {})",
                json!(file_name(path))
            ));
        } else {
            self.draw_strip();
        }
        self.go_on_closing(tab);
    }

    /// Tab `tab`, which held `old`, saved its file as another one, at
    /// `path`: that opens in a new tab, shown, and `old` is read again from
    /// its own file.
    fn opened_saved(&mut self, tab: u64, old: Sheet, path: &Path, dialect: Dialect) {
        // It may be another delimiter and encoding: only the choice of
        // header carries.
        let options = FileOptions {
            header: old.options().header,
            ..FileOptions::default()
        };
        let saved = self.reread(path.to_owned(), dialect, options);
        let Some(own) = old.path().map(Path::to_owned) else {
            // A new file becomes the file it was saved as, in its own tab
            // (FR-65).
            let read = self.reread(path.to_owned(), dialect, options);
            self.put_back(tab, old, read);
            self.remember_recent(path);
            self.show();
            self.script(&format!(
                "window.csview.saved({tab}, {})",
                json!(file_name(path))
            ));
            self.go_on_closing(tab);
            return;
        };
        let original = self.reread(own, old.document.dialect(), old.options());
        self.put_back(tab, old, original);
        match saved {
            Ok(sheet) => {
                self.tabs.add(Some(sheet));
                self.remember_recent(path);
                let id = self.tabs.active().id();
                self.show();
                self.script(&format!(
                    "window.csview.saved({id}, {})",
                    json!(file_name(path))
                ));
            }
            Err(message) => {
                self.draw_strip();
                self.call("failed", &message);
            }
        }
    }

    /// Puts in tab `tab` its file as `read` again, keeping what the user set
    /// in `old`; when it could not be read, `old` stays, changes and all,
    /// and the status bar says why.
    fn put_back(&mut self, tab: u64, old: Sheet, read: Result<Sheet, String>) {
        let content = match read {
            Ok(mut sheet) => {
                sheet.carry_over(old);
                sheet
            }
            Err(message) => {
                self.call("failed", &message);
                old
            }
        };
        if let Some(tab) = self.tabs.by_id_mut(tab) {
            tab.content = Some(content);
        }
    }

    /// The status bar says why the file at `path` was not saved; closing
    /// over it stops.
    fn save_failed(&mut self, path: &Path, reason: &str) {
        let message = self.strings.fill(
            "save.failed",
            &[("file", &file_name(path)), ("reason", reason)],
        );
        self.closing = None;
        self.call("failed", &message);
    }

    /// Asks the page what to do with the files that closing would drop
    /// changes of, `tabs` or every tab, and the window with them when
    /// `window`. Says whether it asked: when it did not, nothing is lost.
    fn ask_close(&mut self, tabs: Option<Vec<u64>>, window: bool) -> bool {
        let tabs = tabs.unwrap_or_else(|| self.tabs.iter().map(Tab::id).collect());
        let names: Vec<String> = self
            .tabs
            .iter()
            .filter(|tab| tabs.contains(&tab.id()))
            .filter_map(|tab| tab.content.as_ref())
            .filter(|sheet| sheet.is_modified())
            .map(|sheet| sheet.name(&self.strings))
            .collect();
        if names.is_empty() {
            return false;
        }
        self.closing = Some(Closing {
            tabs,
            window,
            waiting: Vec::new(),
        });
        let asked = json!({ "files": names, "window": window });
        self.script(&format!("window.csview.closeAsk({asked})"));
        true
    }

    /// Does what the user chose for the files with changes being closed.
    fn close_answer(&mut self, choice: CloseChoice) {
        let Some(mut closing) = self.closing.take() else {
            return;
        };
        match choice {
            CloseChoice::Cancel => {}
            CloseChoice::Discard => self.finish_close(closing),
            CloseChoice::Save => {
                let modified: Vec<(u64, Option<PathBuf>, Dialect, bool)> = self
                    .tabs
                    .iter()
                    .filter(|tab| closing.tabs.contains(&tab.id()))
                    .filter_map(|tab| {
                        let sheet = tab.content.as_ref()?;
                        sheet.is_modified().then(|| {
                            (
                                tab.id(),
                                sheet.path().map(Path::to_owned),
                                sheet.save_dialect(),
                                sheet.is_saving(),
                            )
                        })
                    })
                    .collect();
                closing.waiting = modified.iter().map(|(id, ..)| *id).collect();
                self.closing = Some(closing);
                for (tab, path, dialect, saving) in modified {
                    if saving {
                        continue;
                    }
                    // A new file asks only where, and is written in UTF-8
                    // with commas (FR-65); cancelling stops the closing.
                    let Some(path) = path.or_else(|| self.pick_target(tab)) else {
                        self.closing = None;
                        return;
                    };
                    if !self.start_save(tab, path, dialect) {
                        return;
                    }
                }
                self.go_on_closing(u64::MAX);
            }
        }
    }

    /// Tab `tab` was saved: once every file closing waited for is, the
    /// tabs close, and the window if it was closing.
    fn go_on_closing(&mut self, tab: u64) {
        let Some(closing) = &mut self.closing else {
            return;
        };
        closing.waiting.retain(|id| *id != tab);
        if closing.waiting.is_empty()
            && let Some(closing) = self.closing.take()
        {
            self.finish_close(closing);
        }
    }

    /// Closes the tabs `closing` names, or the window.
    fn finish_close(&mut self, closing: Closing) {
        if closing.window {
            self.proxy.send_event(UserEvent::Quit).ok();
            return;
        }
        let (mut shown, mut behind) = (false, false);
        for id in closing.tabs {
            let Some(index) = self.tabs.iter().position(|tab| tab.id() == id) else {
                continue;
            };
            match self.tabs.close(index, Scope::This) {
                Closed::Shown => shown = true,
                Closed::Behind => behind = true,
                Closed::Nothing => {}
            }
        }
        if shown {
            self.show();
        } else if behind {
            self.draw_strip();
        }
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
        // A new file has no place in the recent files to keep it (FR-65).
        if let Some(path) = sheet.path().map(Path::to_owned) {
            let mut state = self.state.load();
            state.recent = recent::zoomed(&state.recent, &path, zoom);
            self.state.save(&state).ok();
        }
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

    /// A new file, not on disk, shown (FR-65): in a new tab, or in the
    /// empty tab shown when `here`.
    fn new_file(&mut self, here: bool) {
        let sheet = Sheet::untitled(sheet::next_untitled(&self.tabs));
        if here && self.tabs.active().content.is_none() {
            self.tabs.active_mut().content = Some(sheet);
        } else {
            self.tabs.add(Some(sheet));
        }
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
        let ids: Vec<u64> = self.tabs.closing(index, scope).map(Tab::id).collect();
        if self.ask_close(Some(ids), false) {
            return;
        }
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
                "id": id, "file": true, "untitled": sheet.path().is_none(),
                "view": sheet.view, "zoom": sheet.zoom.percent(),
            }),
            None => {
                json!({ "id": id, "file": false, "untitled": false, "view": null, "zoom": 100 })
            }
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
        let strip = sheet::strip(&self.tabs, &self.strings);
        let active = self.tabs.active_index();
        self.script(&format!("window.csview.tabs({strip}, {active})"));
    }

    /// Whether something is still to come for the tab on screen: indexing,
    /// the type scan, or rows waiting for indexing.
    fn busy(&self) -> bool {
        !self.waiting.is_empty()
            || self
                .tabs
                .iter()
                .any(|tab| tab.content.as_ref().is_some_and(Sheet::is_saving))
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
        self.check_saves();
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
        let saving = sheet.update_save();
        if let Some(description) = description {
            self.script(&format!("window.csview.document({id}, {description})"));
        }
        if let Some(values) = values {
            self.script(&format!("window.csview.values({id}, {values})"));
        }
        if let Some(selection) = selection {
            self.script(&format!("window.csview.measured({id}, {selection})"));
        }
        if let Some(saving) = saving {
            self.script(&format!("window.csview.saving({id}, {saving})"));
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
                let again = json!({
                    "type": "edit", "tab": tab, "row": row, "column": column, "text": text,
                });
                self.ask_unheld(tab, &missing, &again);
            }
        }
    }

    /// Asks the page what to do with `missing`, characters the encoding of
    /// tab `tab`'s file cannot hold; the answer sends `again` with it.
    fn ask_unheld(&mut self, tab: u64, missing: &[char], again: &serde_json::Value) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        let asked = json!({
            "again": again,
            "missing": missing.iter().collect::<String>(),
            "encoding": view::encoding_name(sheet.document.dialect().encoding),
        });
        self.script(&format!("window.csview.unheld({tab}, {asked})"));
    }

    /// Renames a column's title in tab `tab` (FR-35), or asks the page what
    /// to do with characters the file's encoding cannot hold.
    fn rename(&mut self, tab: u64, column: usize, text: &str, unheld: Option<Unheld>) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        match sheet.rename(column, text, unheld) {
            Ok(_) => self.edited(),
            Err(missing) => {
                let again = json!({ "type": "rename", "tab": tab, "column": column, "text": text });
                self.ask_unheld(tab, &missing, &again);
            }
        }
    }

    /// Changes whole rows of tab `tab` as `change` does (FR-36), and says
    /// why not when it could not.
    fn change_rows(&mut self, tab: u64, change: impl FnOnce(&mut Sheet) -> Outcome) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        let outcome = change(sheet);
        self.outcome(outcome, "rows.not_now", "rows.too_many");
    }

    /// The user keeps the tab's changes over the file changed on disk (FR-52).
    fn keep_disk(&mut self, tab: u64) {
        if let Some(sheet) = self.sheet(tab) {
            sheet.keep_over_disk();
            self.tick();
        }
    }

    /// The user stops the copy going on in the tab.
    fn cancel_copy(&mut self, tab: u64) {
        if let Some(sheet) = self.sheet(tab) {
            sheet.cancel_copy();
        }
    }

    /// Does what a message about whole columns asks (FR-38 to FR-42).
    fn columns(&mut self, message: &Message) {
        match *message {
            Message::InsertColumns {
                tab,
                first,
                count,
                right,
            } => self.change_columns(tab, |sheet| sheet.insert_columns(first, count, right)),
            Message::DeleteColumns { tab, first, count } => {
                self.change_columns(tab, |sheet| sheet.delete_columns(first, count));
            }
            Message::DuplicateColumns { tab, first, count } => {
                self.change_columns(tab, |sheet| sheet.duplicate_columns(first, count));
            }
            Message::MoveColumns {
                tab,
                first,
                count,
                to,
            } => self.change_columns(tab, |sheet| sheet.move_columns(first, count, to)),
            _ => self.look(message),
        }
    }

    /// Does what a message about how columns are seen asks (FR-40 to
    /// FR-42): nothing in the file changes.
    fn look(&mut self, message: &Message) {
        let (Message::HideColumns { tab, .. }
        | Message::ShowColumns { tab, .. }
        | Message::Widths { tab, .. }
        | Message::Freeze { tab, .. }) = *message
        else {
            return;
        };
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        let refused = match message {
            Message::HideColumns { first, count, .. } => !sheet.hide_columns(*first, *count),
            Message::ShowColumns { first, count, .. } => {
                sheet.show_columns(first.map(|first| (first, *count)));
                false
            }
            Message::Widths { widths, .. } => {
                sheet.set_widths(widths);
                false
            }
            Message::Freeze { frozen, .. } => {
                sheet.freeze(*frozen);
                false
            }
            _ => false,
        };
        if refused {
            let message = self.strings.text("columns.last_shown").to_owned();
            self.call("failed", &message);
        }
        self.tick();
    }

    /// Changes whole columns of tab `tab` as `change` does (FR-38, FR-39),
    /// and says why not when it could not: before every row is read.
    fn change_columns(&mut self, tab: u64, change: impl FnOnce(&mut Sheet) -> Outcome) {
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        let outcome = change(sheet);
        self.outcome(outcome, "columns.not_now", "rows.too_many");
    }

    /// Tells the page what came of a change to rows or a paste: the cells
    /// changed, or why not, `not_now` saying so when it could not be done
    /// yet and `too_many` when they were too many.
    fn outcome(&mut self, outcome: Outcome, not_now: &str, too_many: &str) {
        let message = match outcome {
            Outcome::Done => None,
            Outcome::ColumnsLeftOut => Some("paste.columns_left_out"),
            Outcome::NotNow => Some(not_now),
            Outcome::TooMany => Some(too_many),
        };
        self.edited();
        if let Some(key) = message {
            let message = self.strings.text(key).to_owned();
            self.call("failed", &message);
        }
    }

    /// Pastes `text`, or what the clipboard holds without it, into `range`
    /// in tab `tab` (FR-44), or asks the page what to do with characters
    /// the file's encoding cannot hold.
    fn paste(
        &mut self,
        tab: u64,
        range: RangeRequest,
        text: Option<String>,
        unheld: Option<Unheld>,
    ) {
        let Some(text) = text else {
            // The clipboard answers later; its text comes back as a paste.
            use gtk::gdk;
            let proxy = self.proxy.clone();
            gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).request_text(move |_, text| {
                if let Some(text) = text {
                    let message = Message::Paste {
                        tab,
                        range,
                        text: Some(text.to_owned()),
                        unheld: None,
                    };
                    proxy.send_event(UserEvent::Page(message)).ok();
                }
            });
            return;
        };
        let Some(sheet) = self.sheet(tab) else {
            return;
        };
        match sheet.paste(&range.into(), &text, unheld) {
            Ok(outcome) => self.outcome(outcome, "rows.not_now", "paste.too_many"),
            Err(missing) => {
                let again = json!({ "type": "paste", "tab": tab, "range": range, "text": text });
                self.ask_unheld(tab, &missing, &again);
            }
        }
    }

    /// Copies the cells of `range` in tab `tab`, then clears them (FR-44).
    fn cut(&mut self, tab: u64, range: RangeRequest) {
        self.copy(tab, range);
        // The copy reads the cells as they were when it started.
        self.clear(tab, range);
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

/// Tabs being closed once their changes are saved or dropped (FR-12).
#[derive(Debug)]
struct Closing {
    /// The tabs to close, by id.
    tabs: Vec<u64>,
    /// Whether the window closes with them.
    window: bool,
    /// The tabs whose save is still to end before they close.
    waiting: Vec<u64>,
}

/// The name of the file at `path`, as the status bar says it.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Asks the desktop where to save a file, starting at `current`. Blocking,
/// as [`pick_file`] is. `None` when the user cancels.
fn pick_save_file(window: &Window, strings: &Strings, current: &Path) -> Option<PathBuf> {
    use gtk::prelude::{FileChooserExt, FileExt, NativeDialogExt};
    use tao::platform::unix::WindowExtUnix;

    let dialog = gtk::FileChooserNative::builder()
        .title(strings.text("dialog.save_title"))
        .action(gtk::FileChooserAction::Save)
        .accept_label(strings.text("dialog.save"))
        .cancel_label(strings.text("dialog.cancel"))
        .modal(true)
        .build();
    dialog.set_transient_for(Some(window.gtk_window()));
    dialog.set_do_overwrite_confirmation(true);
    if let Some(folder) = current
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
    {
        dialog.set_current_folder(folder);
    }
    dialog.set_current_name(&file_name(current));
    let picked = match dialog.run() {
        gtk::ResponseType::Accept => dialog.file().and_then(|file| file.path()),
        _ => None,
    };
    dialog.destroy();
    picked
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
