//! What Rust tells the page about an open file, as the JSON the page reads.

use std::path::Path;

use serde_json::{Value, json};

use crate::application::document::Progress;
use crate::application::recent::Recent;
use crate::application::settings::{Language, Settings};
use crate::domain::columns::{column_letters, column_titles};
use crate::domain::dialect::{Dialect, Encoding};

/// The file as the grid and the status bar need it: its columns, how many
/// rows it has (or is expected to have, while indexing), how far indexing
/// has got, its dialect and how many rows are ragged.
#[must_use]
pub fn document(dialect: Dialect, header: Option<&[String]>, progress: &Progress) -> Value {
    let titles = column_titles(header, progress.columns);
    let columns: Vec<Value> = titles
        .into_iter()
        .enumerate()
        .map(|(index, title)| json!({ "title": title, "letter": column_letters(index) }))
        .collect();
    json!({
        "columns": columns,
        "rows": progress.rows,
        "estimatedRows": progress.estimated_rows(),
        "complete": progress.complete,
        "percent": percent(progress),
        "delimiter": char::from(dialect.delimiter).to_string(),
        "encoding": encoding_name(dialect.encoding),
        "raggedRows": progress.ragged_rows,
    })
}

/// How much of the file has been indexed, from 0 to 100. 100 only once
/// indexing is complete, so the status bar never shows 100% while waiting.
fn percent(progress: &Progress) -> usize {
    if progress.complete {
        return 100;
    }
    if progress.bytes_total == 0 {
        return 0;
    }
    (progress.bytes_scanned.saturating_mul(100) / progress.bytes_total).min(99)
}

/// The encoding as the page names it.
const fn encoding_name(encoding: Encoding) -> &'static str {
    match encoding {
        Encoding::Utf8 { bom: false } => "utf-8",
        Encoding::Utf8 { bom: true } => "utf-8-bom",
        Encoding::Windows1252 => "windows-1252",
    }
}

/// The settings as the settings screen shows them: the language in use,
/// whether it was chosen (or follows the system's, `system`), and the theme.
#[must_use]
pub fn settings(settings: Settings, system: Language) -> Value {
    json!({
        "language": settings.language_or(system).tag(),
        "chosen": settings.language.is_some(),
        "theme": settings.theme,
    })
}

/// The recent files as the start screen lists them: each one's path, name,
/// folder, size in bytes (as `size` tells, `null` when it cannot) and when
/// it was opened, in seconds since the Unix epoch.
#[must_use]
pub fn recent(list: &[Recent], size: impl Fn(&Path) -> Option<u64>) -> Value {
    list.iter()
        .map(|recent| {
            let path = &recent.path;
            json!({
                "path": path,
                "name": path.file_name().map(|name| name.to_string_lossy()),
                "folder": path.parent().map(Path::display).map(|folder| folder.to_string()),
                "size": size(path),
                "opened": recent.opened,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn progress(bytes_scanned: usize, complete: bool) -> Progress {
        Progress {
            bytes_scanned,
            bytes_total: 1000,
            rows: 10,
            complete,
            columns: 3,
            ragged_rows: 2,
        }
    }

    const DIALECT: Dialect = Dialect {
        delimiter: b';',
        encoding: Encoding::Utf8 { bom: true },
        has_header: true,
    };

    #[test]
    fn describes_the_file() {
        let header = vec!["id".to_owned(), "nome".to_owned()];
        let value = document(DIALECT, Some(&header), &progress(250, false));
        assert_eq!(
            value,
            json!({
                "columns": [
                    { "title": "id", "letter": "A" },
                    { "title": "nome", "letter": "B" },
                    { "title": "C", "letter": "C" },
                ],
                "rows": 10,
                "estimatedRows": 40,
                "complete": false,
                "percent": 25,
                "delimiter": ";",
                "encoding": "utf-8-bom",
                "raggedRows": 2,
            })
        );
    }

    #[test]
    fn percentages() {
        assert_eq!(percent(&progress(0, false)), 0);
        assert_eq!(percent(&progress(999, false)), 99);
        assert_eq!(percent(&progress(1000, false)), 99);
        assert_eq!(percent(&progress(1000, true)), 100);
        let empty = Progress {
            bytes_total: 0,
            ..progress(0, false)
        };
        assert_eq!(percent(&empty), 0);
        assert_eq!(
            percent(&Progress {
                bytes_total: 0,
                ..progress(0, true)
            }),
            100
        );
    }

    #[test]
    fn encodings() {
        assert_eq!(encoding_name(Encoding::Utf8 { bom: false }), "utf-8");
        assert_eq!(encoding_name(Encoding::Utf8 { bom: true }), "utf-8-bom");
        assert_eq!(encoding_name(Encoding::Windows1252), "windows-1252");
    }

    #[test]
    fn a_tab_is_sent_as_a_tab() {
        let tab = Dialect {
            delimiter: b'\t',
            ..DIALECT
        };
        let value = document(tab, None, &progress(1000, true));
        assert_eq!(value["delimiter"], "\t");
        assert_eq!(value["columns"][0]["title"], "A");
    }

    #[test]
    fn settings_as_the_screen_shows_them() {
        use crate::application::settings::Theme;

        assert_eq!(
            settings(Settings::default(), Language::PtBr),
            json!({ "language": "pt-BR", "chosen": false, "theme": "system" })
        );
        let chosen = Settings {
            language: Some(Language::EnUs),
            theme: Theme::SerenoDark,
        };
        assert_eq!(
            settings(chosen, Language::PtBr),
            json!({ "language": "en-US", "chosen": true, "theme": "sereno-dark" })
        );
    }

    #[test]
    fn recent_files_as_the_start_screen_lists_them() {
        let list = [
            Recent {
                path: "/data/sales.csv".into(),
                opened: 20,
            },
            Recent {
                path: "/data/locked.csv".into(),
                opened: 10,
            },
        ];
        let size = |path: &Path| (path == Path::new("/data/sales.csv")).then_some(1234);
        assert_eq!(
            recent(&list, size),
            json!([
                { "path": "/data/sales.csv", "name": "sales.csv", "folder": "/data",
                  "size": 1234, "opened": 20 },
                { "path": "/data/locked.csv", "name": "locked.csv", "folder": "/data",
                  "size": null, "opened": 10 },
            ])
        );
        assert_eq!(recent(&[], size), json!([]));
    }
}
