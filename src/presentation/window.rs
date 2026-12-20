//! The window: tao's event loop and wry's webview, wired to the page and to
//! the application. Adapted from mark, which solves the same problems on the
//! same stack.
//!
//! This is GUI glue only. Everything here needs a display, so it is checked by
//! running csview in the real session (CLAUDE.md, "Definition of done") and is
//! left out of mutation testing (`.cargo/mutants.toml`). Anything that can be
//! decided without a window belongs in a tested module instead.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder};
use wry::http::Response as HttpResponse;
use wry::{DragDropEvent, WebView, WebViewBuilder};

use super::drop::{self, Dropped};
use super::i18n::Strings;
use super::ipc::{self, Message};
use super::protocol::{self, SCHEME};
use super::view;
use crate::application::document::{Document, OpenError, Progress};
use crate::application::ports::Store;
use crate::application::settings::{Language, Theme};
use crate::application::state::{Geometry, State};
use crate::domain::detect::Overrides;
use crate::infrastructure::mapped_file::MappedFile;

/// What a window opens at when nothing is remembered, in logical pixels.
const DEFAULT_SIZE: (f64, f64) = (1200.0, 800.0);

/// How long the window waits hidden for the page before it is shown anyway,
/// so that a page that never answers still leaves a window to close.
const REVEAL_ANYWAY: Duration = Duration::from_secs(5);

/// How often the page hears how indexing is going, and rows it asked for
/// before indexing reached them are tried again.
const TICK: Duration = Duration::from_millis(100);

/// The most row requests kept waiting for indexing. The grid only asks for
/// what is on screen and just below it, so older ones are no longer wanted.
const MAX_WAITING: usize = 16;

/// File name extensions the file chooser offers first, in both cases since
/// GTK's patterns are case-sensitive.
const CSV_PATTERNS: &[&str] = &["*.csv", "*.CSV", "*.tsv", "*.TSV"];

/// Everything the window needs to start.
pub struct Launch {
    /// The files given on the command line; the first is opened.
    pub files: Vec<PathBuf>,
    /// The parts of the dialect given on the command line.
    pub overrides: Overrides,
    /// The interface language.
    pub language: Language,
    /// The theme.
    pub theme: Theme,
    /// Where the window's size is kept between runs.
    pub state: Box<dyn Store<State>>,
}

impl std::fmt::Debug for Launch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Launch")
            .field("files", &self.files)
            .field("overrides", &self.overrides)
            .field("language", &self.language)
            .field("theme", &self.theme)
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
}

/// Opens the window and runs until it is closed.
///
/// # Errors
///
/// When the window or the webview cannot be created.
pub fn run(launch: Launch) -> Result<(), String> {
    let strings = Strings::new(launch.language);
    let shell = protocol::shell(launch.language, launch.theme);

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
        webview,
        strings,
        overrides: launch.overrides,
        pending: launch.files.into_iter().next(),
        document: None,
        sent: None,
        waiting: Vec::new(),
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
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::Page(Message::Ready)) => app.ready(),
            Event::UserEvent(UserEvent::Page(Message::Pick)) => app.pick(),
            Event::UserEvent(UserEvent::Page(Message::Rows { first, count })) => {
                app.rows(first, count);
            }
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
    webview: WebView,
    strings: Strings,
    overrides: Overrides,
    /// The file to open once the page is ready.
    pending: Option<PathBuf>,
    /// The open file. Tabs come later; for now there is one.
    document: Option<Document>,
    /// The progress the page was last told of.
    sent: Option<Progress>,
    /// Row requests indexing has not reached yet, oldest first.
    waiting: Vec<(usize, usize)>,
    state: Box<dyn Store<State>>,
    /// Whether the page has said it is ready.
    answered: bool,
}

impl App {
    /// The page has loaded: show the window and open the file it was given.
    fn ready(&mut self) {
        self.answered = true;
        self.reveal();
        if let Some(path) = self.pending.take() {
            self.open(&path);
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
        self.webview.focus().ok();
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
            self.open(&path);
        }
    }

    /// Opens `path`, replacing the open file.
    fn open(&mut self, path: &Path) {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let opened = MappedFile::open(path)
            .map_err(|error| {
                self.strings.fill(
                    "status.open_failed",
                    &[("file", &name), ("reason", &error.to_string())],
                )
            })
            .and_then(|file| {
                Document::open(Arc::new(file), &self.overrides).map_err(|OpenError::Binary| {
                    self.strings.fill("status.binary", &[("file", &name)])
                })
            });
        match opened {
            Ok(document) => {
                self.document = Some(document);
                self.sent = None;
                self.waiting.clear();
                self.window
                    .set_title(&self.strings.fill("app.title_with_file", &[("file", &name)]));
                self.call("opened", &name);
                self.tick();
            }
            // The file already open, if any, stays open.
            Err(message) => self.call("failed", &message),
        }
    }

    /// Files were dropped on the window.
    fn dropped(&mut self, paths: &[PathBuf]) {
        match drop::choose(paths, Path::is_file) {
            Some(Dropped::Open(path)) => self.open(&path),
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

    /// Whether something is still to come: indexing, or rows waiting for it.
    fn busy(&self) -> bool {
        !self.waiting.is_empty() || self.sent.is_some_and(|progress| !progress.complete)
    }

    /// Tells the page how indexing is going, when that changed, and serves
    /// the rows indexing has now reached.
    fn tick(&mut self) {
        let Some(document) = &self.document else {
            return;
        };
        let progress = document.progress();
        if self.sent != Some(progress) {
            self.sent = Some(progress);
            let message = view::document(document.dialect(), document.header(), &progress);
            self.script(&format!("window.csview.document({message})"));
        }
        for (first, count) in std::mem::take(&mut self.waiting) {
            self.rows(first, count);
        }
    }

    /// Sends the page `count` rows from `first`, or keeps the request for
    /// when indexing reaches them.
    fn rows(&mut self, first: usize, count: usize) {
        let Some(document) = &self.document else {
            return;
        };
        if let Some(rows) = document.rows(first, count) {
            let rows = serde_json::to_string(&rows).unwrap_or_default();
            self.script(&format!("window.csview.rows({first}, {rows})"));
        } else {
            self.waiting.retain(|&waiting| waiting != (first, count));
            self.waiting.push((first, count));
            if self.waiting.len() > MAX_WAITING {
                self.waiting.remove(0);
            }
        }
    }

    /// Calls `window.csview.<function>(argument)` in the page.
    fn call(&self, function: &str, argument: &str) {
        let argument = serde_json::to_string(argument).unwrap_or_default();
        self.script(&format!("window.csview.{function}({argument})"));
    }

    /// Runs `script` in the page.
    fn script(&self, script: &str) {
        self.webview.evaluate_script(script).ok();
    }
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
