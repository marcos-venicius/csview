//! What csview asks of the desktop it runs on, one way on Linux and another
//! on Windows (NFR-12): the file choosers, the clipboard, putting the
//! webview in the window, the window's size, and letting go of the
//! terminal. Everything else in the window is the same on both.
//!
//! Like `window.rs`, this is GUI glue: it needs a display, so it is checked
//! by running csview on each system, and left out of mutation testing.

use std::path::Path;

use super::i18n::Strings;

/// File name extensions the file chooser offers first, in both cases since
/// GTK's patterns are case-sensitive.
const CSV_PATTERNS: &[&str] = &["*.csv", "*.CSV", "*.tsv", "*.TSV"];

/// The name of the file at `path`, as a chooser proposes it.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The folder of `path`, when it names one.
fn folder_of(path: &Path) -> Option<&Path> {
    path.parent()
        .filter(|folder| !folder.as_os_str().is_empty())
}

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux {
    use std::path::{Path, PathBuf};

    use tao::platform::unix::WindowExtUnix;
    use tao::window::Window;
    use wry::{WebView, WebViewBuilder, WebViewBuilderExtUnix};

    use super::{CSV_PATTERNS, Strings, file_name, folder_of};

    /// Whether what is put on the clipboard stays there once csview has
    /// ended. Not on Wayland: the clipboard holds a promise from the
    /// program that copied, which is gone with it (see clipboard.rs).
    pub const CLIPBOARD_OUTLIVES: bool = false;

    /// Puts the webview into the window through GTK's own container: wry's
    /// generic builder only accepts an X11 handle, so it fails on a native
    /// Wayland session (which `GDK_BACKEND=x11` would hide).
    ///
    /// # Errors
    ///
    /// When the webview cannot be made.
    pub fn attach(builder: WebViewBuilder<'_>, window: &Window) -> wry::Result<WebView> {
        match window.default_vbox() {
            Some(vbox) => builder.build_gtk(vbox),
            None => builder.build_gtk(window.gtk_window()),
        }
    }

    /// None: the desktop finds the window's icon through the `.desktop`
    /// entry that install.sh puts in place (NFR-04).
    #[must_use]
    pub const fn window_icon() -> Option<tao::window::Icon> {
        None
    }

    /// The window's size as `set_inner_size` takes it back. Not tao's
    /// `inner_size`, which on GTK includes the shadows of client-side
    /// decorations and would grow the window on every run.
    #[must_use]
    pub fn restorable_size(window: &Window) -> (f64, f64) {
        use gtk::prelude::GtkWindowExt;

        let (width, height) = window.gtk_window().size();
        (f64::from(width), f64::from(height))
    }

    /// Asks the desktop for a file: the portal's chooser where there is
    /// one. Blocking, in a nested GTK loop, which is tao's own loop on
    /// Linux. `None` when the user cancels.
    #[must_use]
    pub fn pick_file(window: &Window, strings: &Strings) -> Option<PathBuf> {
        use gtk::prelude::{FileChooserExt, FileExt, NativeDialogExt};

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

    /// Asks the desktop where to save a file, starting at `current`.
    /// Blocking, as [`pick_file`] is. `None` when the user cancels.
    #[must_use]
    pub fn pick_save_file(window: &Window, strings: &Strings, current: &Path) -> Option<PathBuf> {
        use gtk::prelude::{FileChooserExt, FileExt, NativeDialogExt};

        let dialog = gtk::FileChooserNative::builder()
            .title(strings.text("dialog.save_title"))
            .action(gtk::FileChooserAction::Save)
            .accept_label(strings.text("dialog.save"))
            .cancel_label(strings.text("dialog.cancel"))
            .modal(true)
            .build();
        dialog.set_transient_for(Some(window.gtk_window()));
        dialog.set_do_overwrite_confirmation(true);
        if let Some(folder) = folder_of(current) {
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

    /// Puts `text` on the clipboard. `keep` is dropped when the copy
    /// leaves it, which is when GTK drops the closure that serves it.
    pub fn put_text<K: 'static>(_window: &Window, text: String, keep: K) {
        use gtk::gdk;

        let targets: Vec<_> = ["UTF8_STRING", "text/plain;charset=utf-8", "STRING", "TEXT"]
            .into_iter()
            .map(|target| gtk::TargetEntry::new(target, gtk::TargetFlags::empty(), 0))
            .collect();
        let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        clipboard.set_with_data(&targets, move |_, selection, _| {
            // Held here only to be dropped along with the closure.
            let _ = &keep;
            selection.set_text(&text);
        });
    }

    /// Asks the clipboard for its text, which `done` gets later, if it
    /// holds any.
    pub fn request_text(_window: &Window, done: impl FnOnce(String) + 'static) {
        use gtk::gdk;

        gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).request_text(move |_, text| {
            if let Some(text) = text {
                done(text.to_owned());
            }
        });
    }

    /// Nothing to do: on Linux csview prints to the terminal it was started
    /// from as any program does.
    pub const fn attach_console() {}

    /// Hands the terminal back to the shell and keeps running (FR-01).
    ///
    /// Called after the arguments are checked, so mistakes still reach the
    /// terminal, and before any thread starts or GTK is touched: forking
    /// past either leaves the child holding locks nobody will release.
    /// stderr stays attached when it is a terminal, so a window that fails
    /// to open still says why; otherwise it is closed too, so that
    /// `csview a.csv | cat` does not hang.
    #[allow(unsafe_code)]
    pub fn detach() {
        // SAFETY: the process is single-threaded here, and the child only
        // calls async-signal-safe functions before carrying on.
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
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use std::ptr;

    use tao::platform::windows::WindowExtWindows;
    use tao::window::Window;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY,
        OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use wry::{WebView, WebViewBuilder};

    use super::{CSV_PATTERNS, Strings, file_name, folder_of};

    /// Whether what is put on the clipboard stays there once csview has
    /// ended. On Windows it does: the clipboard keeps its own copy.
    pub const CLIPBOARD_OUTLIVES: bool = true;

    /// The longest path the choosers take back, in UTF-16 units: not
    /// `MAX_PATH`, which a file a few folders deep under a long user name
    /// passes more often than it sounds.
    const PATH_UNITS: usize = 32768;

    /// Puts the webview in the window, `WebView2` being a child of it.
    ///
    /// # Errors
    ///
    /// When the webview cannot be made.
    pub fn attach(builder: WebViewBuilder<'_>, window: &Window) -> wry::Result<WebView> {
        builder.build(window)
    }

    /// The icon build.rs compiled into the .exe, which the window does not
    /// take by itself: without it, the title bar and the taskbar show none.
    #[must_use]
    pub fn window_icon() -> Option<tao::window::Icon> {
        use tao::platform::windows::IconExtWindows;
        // winresource gives the application's icon the resource id 1.
        tao::window::Icon::from_resource(1, None).ok()
    }

    /// The window's size as `set_inner_size` takes it back, in logical
    /// pixels.
    #[must_use]
    pub fn restorable_size(window: &Window) -> (f64, f64) {
        let size = window.inner_size().to_logical::<f64>(window.scale_factor());
        (size.width, size.height)
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    /// The choosers' list of filters: pairs of a name and its patterns,
    /// each ended by a NUL, and the list by one more.
    fn filters(strings: &Strings) -> Vec<u16> {
        let csv = CSV_PATTERNS
            .iter()
            .filter(|pattern| pattern.ends_with(|c: char| c.is_ascii_lowercase()))
            .copied()
            .collect::<Vec<_>>()
            .join(";");
        let mut list = Vec::new();
        for part in [
            strings.text("dialog.filter_csv"),
            &csv,
            strings.text("dialog.filter_all"),
            "*.*",
        ] {
            list.extend(wide(part));
        }
        list.push(0);
        list
    }

    /// The path the chooser wrote into `buffer`, up to its NUL.
    fn path_in(buffer: &[u16]) -> PathBuf {
        let end = buffer
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(buffer.len());
        PathBuf::from(OsString::from_wide(&buffer[..end]))
    }

    /// The common dialog's question, set up for `window`.
    fn question(
        window: &Window,
        title: &[u16],
        filter: &[u16],
        buffer: &mut [u16],
    ) -> OPENFILENAMEW {
        // SAFETY: OPENFILENAMEW is plain data, for which all zeros is the
        // documented "not set" of every field.
        let mut options: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        options.lStructSize = u32::try_from(size_of::<OPENFILENAMEW>()).unwrap_or(0);
        options.hwndOwner = window.hwnd() as HWND;
        options.lpstrTitle = title.as_ptr();
        options.lpstrFilter = filter.as_ptr();
        options.nFilterIndex = 1;
        options.lpstrFile = buffer.as_mut_ptr();
        options.nMaxFile = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        options
    }

    /// Asks Windows for a file to open. Blocking: the dialog pumps the
    /// window's messages, and tao holds what arrives meanwhile for after.
    /// `None` when the user cancels.
    #[must_use]
    pub fn pick_file(window: &Window, strings: &Strings) -> Option<PathBuf> {
        let title = wide(strings.text("dialog.open_title"));
        let filter = filters(strings);
        let mut buffer = vec![0u16; PATH_UNITS];
        let mut options = question(window, &title, &filter, &mut buffer);
        // NOCHANGEDIR: otherwise the dialog moves the process's working
        // folder to wherever the user browsed.
        options.Flags = OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_HIDEREADONLY
            | OFN_NOCHANGEDIR;
        // SAFETY: every pointer in `options` points into buffers that live
        // until the call returns.
        if unsafe { GetOpenFileNameW(&raw mut options) } == 0 {
            return None;
        }
        Some(path_in(&buffer))
    }

    /// Asks Windows where to save a file, proposing `current`. Blocking,
    /// as [`pick_file`] is. `None` when the user cancels.
    #[must_use]
    pub fn pick_save_file(window: &Window, strings: &Strings, current: &Path) -> Option<PathBuf> {
        let title = wide(strings.text("dialog.save_title"));
        let filter = filters(strings);
        let folder: Option<Vec<u16>> = folder_of(current)
            .map(|folder| folder.as_os_str().encode_wide().chain(Some(0)).collect());
        let extension = wide("csv");
        let mut buffer = vec![0u16; PATH_UNITS];
        for (slot, unit) in buffer.iter_mut().zip(file_name(current).encode_utf16()) {
            *slot = unit;
        }
        let mut options = question(window, &title, &filter, &mut buffer);
        if let Some(folder) = &folder {
            options.lpstrInitialDir = folder.as_ptr();
        }
        options.lpstrDefExt = extension.as_ptr();
        options.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
        // SAFETY: as in pick_file.
        if unsafe { GetSaveFileNameW(&raw mut options) } == 0 {
            return None;
        }
        Some(path_in(&buffer))
    }

    /// Opens the clipboard for `window`, trying a few times: another
    /// program may hold it for a moment.
    fn open_clipboard(window: &Window) -> bool {
        use windows_sys::Win32::System::DataExchange::OpenClipboard;

        for _ in 0..10 {
            // SAFETY: a plain call with the window's own handle.
            if unsafe { OpenClipboard(window.hwnd() as HWND) } != 0 {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        false
    }

    /// Puts `text` on the clipboard, which keeps its own copy: `keep` has
    /// nothing to wait for, and goes at once.
    pub fn put_text<K: 'static>(window: &Window, text: String, keep: K) {
        use windows_sys::Win32::Foundation::GlobalFree;
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, SetClipboardData,
        };
        use windows_sys::Win32::System::Memory::{
            GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
        };
        use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

        drop(keep);
        let units = wide(&text);
        drop(text);
        if !open_clipboard(window) {
            return;
        }
        // SAFETY: the memory is allocated, filled and handed over while the
        // clipboard is open; once SetClipboardData takes it, it is the
        // clipboard's, and only freed here when it did not.
        unsafe {
            EmptyClipboard();
            let bytes = units.len() * size_of::<u16>();
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if !memory.is_null() {
                let target = GlobalLock(memory).cast::<u16>();
                if target.is_null() {
                    GlobalFree(memory);
                } else {
                    ptr::copy_nonoverlapping(units.as_ptr(), target, units.len());
                    GlobalUnlock(memory);
                    if SetClipboardData(u32::from(CF_UNICODETEXT), memory).is_null() {
                        GlobalFree(memory);
                    }
                }
            }
            CloseClipboard();
        }
    }

    /// Reads the clipboard's text, which `done` gets, if it holds any.
    pub fn request_text(window: &Window, done: impl FnOnce(String) + 'static) {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, IsClipboardFormatAvailable,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
        use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

        if !open_clipboard(window) {
            return;
        }
        // SAFETY: the clipboard's memory is only read while it is open and
        // locked, and no further than its size.
        let text = unsafe {
            let mut text = None;
            if IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT)) != 0 {
                let memory = GetClipboardData(u32::from(CF_UNICODETEXT));
                if !memory.is_null() {
                    let source = GlobalLock(memory).cast::<u16>();
                    if !source.is_null() {
                        let units = GlobalSize(memory) / size_of::<u16>();
                        let all = std::slice::from_raw_parts(source, units);
                        let end = all.iter().position(|&unit| unit == 0).unwrap_or(units);
                        text = Some(String::from_utf16_lossy(&all[..end]));
                        GlobalUnlock(memory);
                    }
                }
            }
            CloseClipboard();
            text
        };
        if let Some(text) = text {
            done(text);
        }
    }

    /// Borrows the console of whoever started csview, for as long as it
    /// takes to print: a GUI-subsystem program starts with none, so
    /// `--help`, `--version` and a mistake in the arguments would go
    /// nowhere. Only the slots left empty are filled: `csview --version >
    /// out.txt` already has a handle for stdout, from the shell.
    pub fn attach_console() {
        use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        };
        use windows_sys::Win32::System::Console::{
            ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
            STD_OUTPUT_HANDLE, SetStdHandle,
        };
        use windows_sys::core::w;

        // SAFETY: plain calls; the only pointers are static wide strings
        // and nulls where the calls take them.
        unsafe {
            // Fails when there is no console to attach to (started from
            // Explorer): then there is nobody to print to.
            AttachConsole(ATTACH_PARENT_PROCESS);
            for (slot, device) in [
                (STD_INPUT_HANDLE, w!("CONIN$")),
                (STD_OUTPUT_HANDLE, w!("CONOUT$")),
                (STD_ERROR_HANDLE, w!("CONOUT$")),
            ] {
                let inherited = GetStdHandle(slot);
                if !inherited.is_null() && inherited != INVALID_HANDLE_VALUE {
                    continue;
                }
                let opened = CreateFileW(
                    device,
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    ptr::null(),
                    OPEN_EXISTING,
                    0,
                    ptr::null_mut(),
                );
                if opened != INVALID_HANDLE_VALUE {
                    SetStdHandle(slot, opened);
                }
            }
        }
    }

    /// Nothing to do: a GUI-subsystem program never holds the terminal it
    /// was started from (FR-01).
    pub const fn detach() {}
}

/// Neither Linux nor Windows: the window cannot be made yet (NFR-03).
#[cfg(not(any(target_os = "linux", windows)))]
compile_error!("csview's window runs on Linux and Windows only (NFR-03)");
