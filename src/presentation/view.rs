//! What Rust tells the page about an open file, as the JSON the page reads.

use std::path::Path;

use serde_json::{Value, json};

use crate::application::document::{ColumnProfile, Progress};
use crate::application::filtering::FilterProgress;
use crate::application::recent::Recent;
use crate::application::settings::{Language, Settings};
use crate::domain::columns::{column_letters, column_titles};
use crate::domain::dialect::{Dialect, Encoding};
use crate::domain::types::ColumnType;

/// The file as the grid and the status bar need it: its columns, their
/// types and fixed options (null until known, and options null for a column
/// without them), how many rows it has (or is expected to have,
/// while indexing), how far indexing and the type scan have got, its dialect
/// and how many rows are ragged; and the filter, if any: how many rows it
/// found so far and how far it has got, and which change of filter this is.
#[must_use]
pub fn document(
    dialect: Dialect,
    header: Option<&[String]>,
    progress: &Progress,
    profiles: Option<&[ColumnProfile]>,
    filter: Option<&FilterProgress>,
    generation: u64,
) -> Value {
    let titles = column_titles(header, progress.columns);
    let columns: Vec<Value> = titles
        .into_iter()
        .enumerate()
        .map(|(index, title)| {
            json!({
                "title": title,
                "letter": column_letters(index),
                "type": profiles.map(|profiles| type_name(profiles.get(index))),
                "options": profiles
                    .and_then(|profiles| profiles.get(index)?.options.as_deref()),
            })
        })
        .collect();
    json!({
        "columns": columns,
        "rows": progress.rows,
        "estimatedRows": progress.estimated_rows(),
        "complete": progress.complete,
        "percent": percent(progress.bytes_scanned, progress.bytes_total, progress.complete),
        "profileComplete": progress.profile_complete,
        "profilePercent": percent(
            progress.profile_scanned,
            progress.bytes_total,
            progress.profile_complete
        ),
        "delimiter": char::from(dialect.delimiter).to_string(),
        "encoding": encoding_name(dialect.encoding),
        "raggedRows": progress.ragged_rows,
        "filter": filter.map(|filter| json!({
            "rows": filter.found,
            "percent": percent(filter.scanned, progress.bytes_total, filter.complete),
            "complete": filter.complete,
        })),
        "generation": generation,
    })
}

/// How much of the file a scan has looked at, from 0 to 100. 100 only once
/// the scan is complete, so the status bar never shows 100% while waiting.
fn percent(scanned: usize, total: usize, complete: bool) -> usize {
    if complete {
        return 100;
    }
    if total == 0 {
        return 0;
    }
    (scanned.saturating_mul(100) / total).min(99)
}

/// A column's type as the page names it. A column with nothing found for
/// it (the header names it, but no row reaches it) holds nothing but text.
fn type_name(profile: Option<&ColumnProfile>) -> &'static str {
    match profile.map(|profile| profile.kind) {
        Some(ColumnType::Number(_)) => "number",
        Some(ColumnType::Date(_)) => "date",
        Some(ColumnType::Text) | None => "text",
    }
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
            profile_scanned: 100,
            profile_complete: false,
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
        let value = document(DIALECT, Some(&header), &progress(250, false), None, None, 0);
        assert_eq!(
            value,
            json!({
                "columns": [
                    { "title": "id", "letter": "A", "type": null, "options": null },
                    { "title": "nome", "letter": "B", "type": null, "options": null },
                    { "title": "C", "letter": "C", "type": null, "options": null },
                ],
                "rows": 10,
                "estimatedRows": 40,
                "complete": false,
                "percent": 25,
                "profileComplete": false,
                "profilePercent": 10,
                "delimiter": ";",
                "encoding": "utf-8-bom",
                "raggedRows": 2,
                "filter": null,
                "generation": 0,
            })
        );
    }

    #[test]
    fn describes_the_filter() {
        let filter = FilterProgress {
            found: 7,
            scanned: 500,
            complete: false,
        };
        let value = document(DIALECT, None, &progress(1000, true), None, Some(&filter), 3);
        assert_eq!(
            value["filter"],
            json!({ "rows": 7, "percent": 50, "complete": false })
        );
        assert_eq!(value["generation"], 3);
        let done = FilterProgress {
            complete: true,
            ..filter
        };
        let value = document(DIALECT, None, &progress(1000, true), None, Some(&done), 4);
        assert_eq!(value["filter"]["percent"], 100);
        assert_eq!(value["filter"]["complete"], true);
    }

    #[test]
    fn column_types() {
        use crate::domain::types::Convention::{American, Brazilian};
        let profile = |kind, options: Option<&[&str]>| ColumnProfile {
            kind,
            options: options.map(|options| options.iter().map(|&o| o.to_owned()).collect()),
        };
        let profiles = [
            profile(ColumnType::Number(Brazilian), None),
            profile(ColumnType::Date(American), None),
            profile(ColumnType::Text, Some(&["RJ", "SP"])),
        ];
        let complete = Progress {
            columns: 4,
            profile_scanned: 1000,
            profile_complete: true,
            ..progress(1000, true)
        };
        let value = document(DIALECT, None, &complete, Some(&profiles), None, 0);
        let names: Vec<&Value> = (0..4)
            .map(|index| &value["columns"][index]["type"])
            .collect();
        assert_eq!(names, ["number", "date", "text", "text"]);
        let options: Vec<&Value> = (0..4)
            .map(|index| &value["columns"][index]["options"])
            .collect();
        assert_eq!(
            options,
            [
                &Value::Null,
                &Value::Null,
                &json!(["RJ", "SP"]),
                &Value::Null
            ]
        );
        assert_eq!(value["profileComplete"], true);
        assert_eq!(value["profilePercent"], 100);
    }

    #[test]
    fn percentages() {
        assert_eq!(percent(0, 1000, false), 0);
        assert_eq!(percent(999, 1000, false), 99);
        assert_eq!(percent(1000, 1000, false), 99);
        assert_eq!(percent(1000, 1000, true), 100);
        assert_eq!(percent(0, 0, false), 0);
        assert_eq!(percent(0, 0, true), 100);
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
        let value = document(tab, None, &progress(1000, true), None, None, 0);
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
