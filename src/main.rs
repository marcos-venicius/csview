// A window, not a console program, on Windows: started from Explorer it
// shows no console, and started from a terminal it does not hold it
// (NFR-12). desktop::attach_console borrows the terminal to print.
#![windows_subsystem = "windows"]
//! The `csview` binary. It only reads the command line and the settings and
//! wires the layers together; see the library crate for everything else.
//!
//! Like `presentation::window`, it is left out of mutation testing and
//! checked by running it.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use csview::application::ports::Store;
use csview::application::settings::{Language, Settings};
use csview::application::state::State;
use csview::domain::detect::SAMPLE_LEN;
use csview::infrastructure::sample::read_start;
use csview::infrastructure::toml_store::TomlStore;
// Where the settings and the state go: the XDG folders on Linux, the
// application data folders on Windows.
#[cfg(windows)]
use csview::infrastructure::appdata as folders;
#[cfg(not(windows))]
use csview::infrastructure::xdg as folders;
use csview::presentation::cli::{self, Command};
use csview::presentation::desktop;
use csview::presentation::i18n::Strings;
use csview::presentation::window::{self, Launch};

fn main() -> ExitCode {
    let environment = |name: &str| std::env::var(name).ok();
    // Without a home folder there is nowhere to keep anything: settings and
    // the window's size then live only as long as the run.
    let nowhere = || PathBuf::from(if cfg!(windows) { "NUL" } else { "/dev/null" });
    let settings_store = TomlStore::<Settings>::new(
        folders::config_dir(environment).map_or_else(nowhere, |dir| dir.join("config.toml")),
    );
    let settings = settings_store.load();
    let system_language = Language::from_environment(environment);
    let language = settings.language_or(system_language);
    let strings = Strings::new(language);

    let invocation = match cli::parse(std::env::args_os().skip(1), Path::is_file) {
        Ok(Command::Help) => {
            desktop::attach_console();
            print!("{}", cli::usage(&strings));
            return ExitCode::SUCCESS;
        }
        Ok(Command::Version) => {
            desktop::attach_console();
            println!("csview {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(Command::Open(invocation)) => invocation,
        Err(error) => {
            desktop::attach_console();
            eprintln!("csview: {}", error.message(&strings));
            return ExitCode::FAILURE;
        }
    };

    if let Err(error) = cli::check_files(&invocation.files, |path| read_start(path, SAMPLE_LEN)) {
        desktop::attach_console();
        eprintln!("csview: {}", error.message(&strings));
        return ExitCode::FAILURE;
    }

    if !invocation.foreground {
        desktop::detach();
    }

    let state_path =
        folders::state_dir(environment).map_or_else(nowhere, |dir| dir.join("state.toml"));
    let launch = Launch {
        files: invocation
            .files
            .iter()
            .map(|file| std::path::absolute(file).unwrap_or_else(|_| file.clone()))
            .collect(),
        overrides: invocation.overrides,
        readonly: invocation.readonly,
        settings,
        system_language,
        settings_store: Box::new(settings_store),
        state: Box::new(TomlStore::<State>::new(state_path)),
    };
    match window::run(launch) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            desktop::attach_console();
            eprintln!(
                "csview: {}",
                strings.fill("cli.error.window", &[("reason", &reason)])
            );
            ExitCode::FAILURE
        }
    }
}
