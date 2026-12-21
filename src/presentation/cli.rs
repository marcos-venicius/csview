//! The command line (FR-01 to FR-05): what it asks for, and the help text.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use super::i18n::Strings;
use super::shortcuts::SHORTCUTS;
use crate::domain::detect::{Overrides, looks_binary};
use crate::domain::dialect::{Encoding, is_delimiter};

/// What a run of `csview` was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Print the help and stop.
    Help,
    /// Print the version and stop.
    Version,
    /// Open the window.
    Open(Invocation),
}

/// What the window opens with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Invocation {
    /// The files to open, one tab each; none for the start screen.
    pub files: Vec<PathBuf>,
    /// The parts of the dialect the user gave.
    pub overrides: Overrides,
    /// Open without allowing edits.
    pub readonly: bool,
    /// Stay attached to the terminal.
    pub foreground: bool,
}

/// A command line that cannot be run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    /// An option csview does not know.
    UnknownOption(String),
    /// An option that needs a value was the last argument.
    MissingValue(&'static str),
    /// `--delimiter` with something that is not one character.
    BadDelimiter(String),
    /// `--encoding` with an encoding csview does not know.
    BadEncoding(String),
    /// A file argument that is not a regular file.
    NotAFile(PathBuf),
    /// A file that cannot be read, and why.
    Unreadable(PathBuf, String),
    /// A file that holds binary data, not CSV (FR-20).
    Binary(PathBuf),
}

impl CliError {
    /// The message for the user, in their language.
    #[must_use]
    pub fn message(&self, strings: &Strings) -> String {
        match self {
            Self::UnknownOption(option) => {
                strings.fill("cli.error.unknown_option", &[("option", option)])
            }
            Self::MissingValue(option) => {
                strings.fill("cli.error.missing_value", &[("option", option)])
            }
            Self::BadDelimiter(value) => {
                strings.fill("cli.error.bad_delimiter", &[("value", value)])
            }
            Self::BadEncoding(value) => strings.fill("cli.error.bad_encoding", &[("value", value)]),
            Self::NotAFile(path) => strings.fill(
                "cli.error.not_a_file",
                &[("path", &path.display().to_string())],
            ),
            Self::Unreadable(path, reason) => strings.fill(
                "cli.error.unreadable",
                &[("path", &path.display().to_string()), ("reason", reason)],
            ),
            Self::Binary(path) => {
                strings.fill("cli.error.binary", &[("path", &path.display().to_string())])
            }
        }
    }
}

/// The options, as `--help` lists them: the spelling and the text's key.
const OPTIONS: &[(&str, &str)] = &[
    ("--delimiter <c>", "cli.option.delimiter"),
    ("--encoding <name>", "cli.option.encoding"),
    ("--no-header", "cli.option.no_header"),
    ("--readonly", "cli.option.readonly"),
    ("-f, --foreground", "cli.option.foreground"),
    ("-h, --help", "cli.option.help"),
    ("-V, --version", "cli.option.version"),
];

/// Reads the arguments (without the program's name). `is_file` says whether
/// a path is a regular file.
///
/// # Errors
///
/// When an option is unknown, lacks its value or has a bad one, or a file
/// argument is not a file.
pub fn parse(
    args: impl IntoIterator<Item = OsString>,
    is_file: impl Fn(&Path) -> bool,
) -> Result<Command, CliError> {
    let mut invocation = Invocation::default();
    let mut args = args.into_iter();
    while let Some(argument) = args.next() {
        let text = argument.to_string_lossy();
        let (option, inline) = match text.split_once('=') {
            Some((option, value)) if matches!(option, "--delimiter" | "--encoding") => {
                (option, Some(value.to_owned()))
            }
            _ => (text.as_ref(), None),
        };
        let mut value = |name: &'static str| {
            inline
                .clone()
                .or_else(|| {
                    args.next()
                        .map(|value| value.to_string_lossy().into_owned())
                })
                .ok_or(CliError::MissingValue(name))
        };
        match option {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "-f" | "--foreground" => invocation.foreground = true,
            "--readonly" => invocation.readonly = true,
            "--no-header" => invocation.overrides.has_header = Some(false),
            "--delimiter" => {
                let value = value("--delimiter")?;
                let delimiter = parse_delimiter(&value).ok_or(CliError::BadDelimiter(value))?;
                invocation.overrides.delimiter = Some(delimiter);
            }
            "--encoding" => {
                let value = value("--encoding")?;
                let encoding = parse_encoding(&value).ok_or(CliError::BadEncoding(value))?;
                invocation.overrides.encoding = Some(encoding);
            }
            _ if option.starts_with('-') && option != "-" => {
                return Err(CliError::UnknownOption(text.into_owned()));
            }
            _ => {
                let path = PathBuf::from(argument);
                if !is_file(&path) {
                    return Err(CliError::NotAFile(path));
                }
                invocation.files.push(path);
            }
        }
    }
    Ok(Command::Open(invocation))
}

/// Looks at the start of each file, as `read_start` gives it, so that one
/// that cannot be opened is reported before the terminal is let go.
///
/// # Errors
///
/// For the first file that cannot be read or holds binary data.
pub fn check_files(
    files: &[PathBuf],
    read_start: impl Fn(&Path) -> io::Result<Vec<u8>>,
) -> Result<(), CliError> {
    for file in files {
        let start = read_start(file)
            .map_err(|error| CliError::Unreadable(file.clone(), error.to_string()))?;
        if looks_binary(&start) {
            return Err(CliError::Binary(file.clone()));
        }
    }
    Ok(())
}

/// One ASCII character other than a quote or a line break, or `\t` for a
/// tab.
fn parse_delimiter(value: &str) -> Option<u8> {
    if value == "\\t" {
        return Some(b'\t');
    }
    match value.as_bytes() {
        &[byte] if is_delimiter(byte) => Some(byte),
        _ => None,
    }
}

/// The names FR-04 lists, in any case. Latin-1 is read as Windows-1252,
/// which agrees with it on every printable character.
fn parse_encoding(value: &str) -> Option<Encoding> {
    match value.to_ascii_lowercase().as_str() {
        "utf-8" => Some(Encoding::Utf8 { bom: false }),
        "windows-1252" | "latin-1" => Some(Encoding::Windows1252),
        _ => None,
    }
}

/// The `--help` text.
#[must_use]
pub fn usage(strings: &Strings) -> String {
    let shortcut_keys: Vec<String> = SHORTCUTS
        .iter()
        .map(|shortcut| shortcut.keys.join(" / "))
        .collect();
    let width = OPTIONS
        .iter()
        .map(|(spelling, _)| spelling.chars().count())
        .chain(shortcut_keys.iter().map(|keys| keys.chars().count()))
        .max()
        .unwrap_or_default()
        + 2;
    let mut text = format!(
        "csview {}\n{}\n\n{}:\n  {}\n\n{}:\n",
        env!("CARGO_PKG_VERSION"),
        strings.text("cli.description"),
        strings.text("cli.usage"),
        strings.text("cli.usage_line"),
        strings.text("cli.options"),
    );
    for (spelling, key) in OPTIONS {
        writeln!(text, "  {spelling:width$}{}", strings.text(key)).ok();
    }
    writeln!(text, "\n{}:", strings.text("cli.shortcuts")).ok();
    for (shortcut, keys) in SHORTCUTS.iter().zip(&shortcut_keys) {
        let action = strings.text(&format!("action.{}", shortcut.id)).to_owned();
        writeln!(text, "  {keys:width$}{action}").ok();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::settings::Language;

    fn run(args: &[&str]) -> Result<Command, CliError> {
        parse(args.iter().map(OsString::from), |path| {
            path.extension().is_some_and(|extension| extension == "csv")
        })
    }

    fn open(args: &[&str]) -> Invocation {
        match run(args) {
            Ok(Command::Open(invocation)) => invocation,
            other => panic!("expected an invocation, got {other:?}"),
        }
    }

    #[test]
    fn no_arguments_open_the_start_screen() {
        assert_eq!(open(&[]), Invocation::default());
    }

    #[test]
    fn files_are_kept_in_order() {
        let invocation = open(&["b.csv", "a.csv"]);
        assert_eq!(
            invocation.files,
            [PathBuf::from("b.csv"), PathBuf::from("a.csv")]
        );
    }

    #[test]
    fn help_and_version_win() {
        assert_eq!(run(&["a.csv", "--help"]), Ok(Command::Help));
        assert_eq!(run(&["-h", "--bogus"]), Ok(Command::Help));
        assert_eq!(run(&["--version"]), Ok(Command::Version));
        assert_eq!(run(&["-V"]), Ok(Command::Version));
    }

    #[test]
    fn flags() {
        let invocation = open(&["--readonly", "--no-header", "-f"]);
        assert!(invocation.readonly);
        assert!(invocation.foreground);
        assert_eq!(invocation.overrides.has_header, Some(false));
        assert!(open(&["--foreground"]).foreground);
        let plain = open(&["a.csv"]);
        assert!(!plain.readonly && !plain.foreground);
        assert_eq!(plain.overrides, Overrides::default());
    }

    #[test]
    fn delimiters() {
        let delimiter = |args: &[&str]| open(args).overrides.delimiter;
        assert_eq!(delimiter(&["--delimiter", ";"]), Some(b';'));
        assert_eq!(delimiter(&["--delimiter=|"]), Some(b'|'));
        assert_eq!(delimiter(&["--delimiter", "\\t"]), Some(b'\t'));
        assert_eq!(delimiter(&["--delimiter", "\t"]), Some(b'\t'));
        assert_eq!(delimiter(&["--delimiter=="]), Some(b'='));
    }

    #[test]
    fn bad_delimiters() {
        for value in [";;", "", "\"", "\n", "\r", "é"] {
            assert_eq!(
                run(&["--delimiter", value]),
                Err(CliError::BadDelimiter(value.to_owned())),
                "{value:?}"
            );
        }
    }

    #[test]
    fn encodings() {
        let encoding = |value: &str| open(&["--encoding", value]).overrides.encoding;
        assert_eq!(encoding("utf-8"), Some(Encoding::Utf8 { bom: false }));
        assert_eq!(encoding("UTF-8"), Some(Encoding::Utf8 { bom: false }));
        assert_eq!(encoding("windows-1252"), Some(Encoding::Windows1252));
        assert_eq!(encoding("Latin-1"), Some(Encoding::Windows1252));
        assert_eq!(
            run(&["--encoding=ascii"]),
            Err(CliError::BadEncoding("ascii".to_owned()))
        );
    }

    #[test]
    fn missing_values() {
        assert_eq!(
            run(&["--delimiter"]),
            Err(CliError::MissingValue("--delimiter"))
        );
        assert_eq!(
            run(&["a.csv", "--encoding"]),
            Err(CliError::MissingValue("--encoding"))
        );
    }

    #[test]
    fn a_value_is_taken_even_when_it_looks_like_an_option() {
        assert_eq!(open(&["--delimiter", "-"]).overrides.delimiter, Some(b'-'));
    }

    #[test]
    fn unknown_options() {
        assert_eq!(
            run(&["--bogus"]),
            Err(CliError::UnknownOption("--bogus".to_owned()))
        );
        assert_eq!(run(&["-x"]), Err(CliError::UnknownOption("-x".to_owned())));
        assert_eq!(
            run(&["--readonly=yes"]),
            Err(CliError::UnknownOption("--readonly=yes".to_owned()))
        );
    }

    #[test]
    fn files_must_be_files() {
        assert_eq!(
            run(&["notes.txt"]),
            Err(CliError::NotAFile(PathBuf::from("notes.txt")))
        );
        // Reading from standard input is out of scope (FR-05).
        assert_eq!(run(&["-"]), Err(CliError::NotAFile(PathBuf::from("-"))));
        // An equals sign in a file name is not an option's value.
        assert_eq!(open(&["a=b.csv"]).files, [PathBuf::from("a=b.csv")]);
    }

    #[test]
    fn messages_are_translated() {
        let english = Strings::new(Language::EnUs);
        let portuguese = Strings::new(Language::PtBr);
        let cases = [
            (
                CliError::UnknownOption("--x".to_owned()),
                "unknown option '--x' (try --help)",
            ),
            (
                CliError::MissingValue("--encoding"),
                "--encoding needs a value (try --help)",
            ),
            (
                CliError::BadDelimiter(";;".to_owned()),
                "';;' is not a delimiter: give one character, or \\t for a tab",
            ),
            (
                CliError::BadEncoding("ascii".to_owned()),
                "'ascii' is not a known encoding: use utf-8, windows-1252 or latin-1",
            ),
            (
                CliError::NotAFile(PathBuf::from("/tmp/x")),
                "'/tmp/x' is not a file",
            ),
            (
                CliError::Unreadable(PathBuf::from("/tmp/x"), "denied".to_owned()),
                "could not read '/tmp/x': denied",
            ),
            (
                CliError::Binary(PathBuf::from("/tmp/x.png")),
                "'/tmp/x.png' is not a CSV file: it holds binary data",
            ),
        ];
        for (error, message) in cases {
            assert_eq!(error.message(&english), message);
            assert_ne!(error.message(&portuguese), message);
        }
        assert_eq!(
            CliError::NotAFile(PathBuf::from("/tmp/x")).message(&portuguese),
            "'/tmp/x' não é um arquivo"
        );
    }

    #[test]
    fn files_are_checked_in_order() {
        let read = |path: &Path| match path.to_str() {
            Some("a.csv") => Ok(b"id\n1\n".to_vec()),
            Some("b.png") => Ok(b"\x89PNG\0".to_vec()),
            _ => Err(io::Error::other("denied")),
        };
        let files = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(check_files(&files(&[]), read), Ok(()));
        assert_eq!(check_files(&files(&["a.csv", "a.csv"]), read), Ok(()));
        assert_eq!(
            check_files(&files(&["a.csv", "b.png", "c.csv"]), read),
            Err(CliError::Binary(PathBuf::from("b.png")))
        );
        assert_eq!(
            check_files(&files(&["c.csv", "b.png"]), read),
            Err(CliError::Unreadable(
                PathBuf::from("c.csv"),
                "denied".to_owned()
            ))
        );
    }

    #[test]
    fn usage_lists_the_options_and_the_shortcuts() {
        let text = usage(&Strings::new(Language::EnUs));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], format!("csview {}", env!("CARGO_PKG_VERSION")));
        assert_eq!(
            lines[1],
            "A fast viewer and editor for very large CSV files."
        );
        assert_eq!(lines[2], "");
        assert_eq!(lines[3], "Usage:");
        assert_eq!(lines[4], "  csview [options] [file ...]");
        assert_eq!(lines[6], "Options:");
        assert!(text.contains("\n  --no-header             The first row is data, not a header\n"));
        assert!(text.contains("\n\nShortcuts:\n"));
        // The widest keys set the column.
        assert!(text.contains("\n  Alt+Enter / Ctrl+Enter  New line in the cell\n"));
        assert!(text.contains("\n  Ctrl+Home / Ctrl+End    First or last cell\n"));
        assert!(text.ends_with("  F1                      Shortcut help\n"));
        assert_eq!(lines.len(), 7 + OPTIONS.len() + 2 + SHORTCUTS.len());
    }

    #[test]
    fn usage_is_translated() {
        let text = usage(&Strings::new(Language::PtBr));
        assert!(text.contains("\nOpções:\n"));
        assert!(text.contains("  Ctrl+O                  Abrir arquivo\n"));
    }
}
