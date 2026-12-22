//! What Rust tells the page about an open file, as the JSON the page reads.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use super::choices::TypeChoice;
use super::filters::FilterRequest;
use super::sorts::SortRequest;
use crate::application::counting::CountProgress;
use crate::application::disk::Disk;
use crate::application::document::{ColumnProfile, Progress};
use crate::application::filtering::FilterProgress;
use crate::application::finding::FindProgress;
use crate::application::options::FileOptions;
use crate::application::recent::Recent;
use crate::application::selecting::SelectionProgress;
use crate::application::settings::{Language, Settings};
use crate::application::sorting::SortProgress;
use crate::domain::columns::{column_letters, column_titles};
use crate::domain::dialect::{Dialect, Encoding};
use crate::domain::tally::Tally;
use crate::domain::types::{ColumnType, Convention};
use crate::domain::values::ValueCounts;

/// What the page is told of an open file.
#[derive(Debug, Clone, Copy)]
pub struct Description<'a> {
    /// How the file is read.
    pub dialect: Dialect,
    /// The header's names, when the file has one.
    pub header: Option<&'a [String]>,
    /// The key of each column, once the columns were arranged (FR-38):
    /// otherwise a column's key is its position.
    pub keys: Option<&'a [usize]>,
    /// For each column, the width the user set, if any, and whether it is
    /// hidden (FR-40, FR-42); a column past them has neither.
    pub looks: &'a [(Option<u32>, bool)],
    /// Whether the first column is frozen (FR-41).
    pub frozen: bool,
    /// How far indexing and the column scan have got.
    pub progress: &'a Progress,
    /// What the column scan found, once done.
    pub found: Option<&'a [ColumnProfile]>,
    /// The same, with the types the user chose put over those found.
    pub profiles: Option<&'a [ColumnProfile]>,
    /// The columns whose type the user chose.
    pub choices: &'a BTreeMap<usize, TypeChoice>,
    /// How far the filter has got, when there is one.
    pub filter: Option<&'a FilterProgress>,
    /// The filters, as the page sent them.
    pub filters: &'a [FilterRequest],
    /// The sort, as the page sent it.
    pub sort: &'a [SortRequest],
    /// How far the sort has got, while one is going on.
    pub sorting: Option<&'a SortProgress>,
    /// How far the search has got, and how many cells match once it is
    /// done, while there is one.
    pub find: Option<(&'a FindProgress, u64)>,
    /// How the user chose to read the file.
    pub options: FileOptions,
    /// Which change of filter this is.
    pub generation: u64,
    /// Where editing stands.
    pub editing: Editing,
}

/// Where editing stands, for the page: which change of the cells this is,
/// so that it reads its rows again, whether there are changes not saved,
/// and whether there is something to undo and to redo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Editing {
    /// Counts the changes to the cells.
    pub revision: u64,
    /// Whether there are changes not saved (FR-12, FR-51).
    pub modified: bool,
    /// Whether there is a change to undo.
    pub undo: bool,
    /// Whether there is a change to redo.
    pub redo: bool,
    /// Whether the cells can change now.
    pub lock: Lock,
    /// What there is to say of the file on disk (FR-52).
    pub disk: Disk,
}

/// Whether a file's cells can change now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lock {
    /// They can.
    #[default]
    Open,
    /// Not while the file is being saved (FR-50).
    Saving,
    /// Not ever: the file is read-only (FR-47).
    ReadOnly,
}

impl Lock {
    /// What the page calls it.
    const fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Saving => "saving",
            Self::ReadOnly => "readonly",
        }
    }
}

/// The file as the grid, the status bar and the column menu need it:
/// - its columns: their types, as found and as used, the format of their
///   numbers and dates (null when either way), whether the user chose the
///   type, and their fixed options (types and options null until known, and
///   options null for a column without them);
/// - how many rows it has (or is expected to have, while indexing), how far
///   indexing and the column scan have got, its dialect and how many rows
///   are ragged;
/// - the filters, and how far they have got: how many rows they found so
///   far, and which change of filter this is.
#[must_use]
pub fn document(description: &Description<'_>) -> Value {
    let Description {
        dialect,
        header,
        keys,
        looks,
        frozen,
        progress,
        found,
        profiles,
        choices,
        filter,
        filters,
        sort,
        sorting,
        find,
        options,
        generation,
        editing,
    } = *description;
    let titles = column_titles(header, progress.columns);
    let columns: Vec<Value> = titles
        .into_iter()
        .enumerate()
        .map(|(index, title)| {
            let profile = profiles.map(|profiles| profiles.get(index));
            let (width, hidden) = looks.get(index).copied().unwrap_or_default();
            json!({
                // As text: the keys of columns added are past the integers a
                // number of the page holds exactly.
                "key": keys.map_or(index, |keys| keys.get(index).copied().unwrap_or(index)).to_string(),
                "title": title,
                "letter": column_letters(index),
                "type": profile.map(type_name),
                "detected": found.map(|found| type_name(found.get(index))),
                "format": profile.flatten().and_then(format_name),
                "chosen": choices.contains_key(&index),
                "options": profile.flatten().and_then(|profile| profile.options.as_deref()),
                "width": width,
                "hidden": hidden,
            })
        })
        .collect();
    json!({
        "columns": columns,
        "frozen": frozen,
        "rows": progress.rows,
        "estimatedRows": progress.estimated_rows(),
        "bytes": progress.bytes_total,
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
        "header": dialect.has_header,
        "edits": {
            "revision": editing.revision,
            "modified": editing.modified,
            "undo": editing.undo,
            "redo": editing.redo,
            "lock": editing.lock.name(),
            "disk": editing.disk.name(),
        },
        "options": options,
        "raggedRows": progress.ragged_rows,
        "filter": filter.map(|filter| json!({
            "rows": filter.found,
            "percent": percent(filter.scanned, progress.bytes_total, filter.complete),
            "complete": filter.complete,
        })),
        "filters": filters,
        "sort": sort,
        "find": find.map(|(find, total)| json!({
            "percent": percent(find.scanned, progress.bytes_total, find.complete),
            "complete": find.complete,
            "total": total,
        })),
        "sorting": sorting.map(|sorting| json!({
            "percent": percent(sorting.scanned, progress.bytes_total, sorting.complete),
        })),
        "generation": generation,
    })
}

/// How a column writes its numbers or dates, as the page names it: null
/// for text, and for a column whose values read either way.
const fn format_name(profile: &ColumnProfile) -> Option<&'static str> {
    match profile.kind {
        ColumnType::Number(Convention::Brazilian) | ColumnType::Date(Convention::Brazilian) => {
            Some("brazilian")
        }
        ColumnType::Number(Convention::American) | ColumnType::Date(Convention::American) => {
            Some("american")
        }
        ColumnType::Number(Convention::Either)
        | ColumnType::Date(Convention::Either)
        | ColumnType::Text => None,
    }
}

/// The count of a column's values as the column menu shows it: how far it
/// has got, and once done, each value with how many rows hold it, the
/// blanks, and whether there were too many to list.
#[must_use]
pub fn values(
    column: usize,
    progress: &CountProgress,
    total: usize,
    counts: Option<&ValueCounts>,
) -> Value {
    json!({
        "column": column,
        "percent": percent(progress.scanned, total, progress.complete),
        "complete": progress.complete,
        "values": counts.map(|counts| &counts.values),
        "blanks": counts.map(|counts| counts.blanks),
        "tooMany": counts.map(|counts| counts.too_many),
    })
}

/// The count and the sum of the selection the page numbers `id` (FR-56):
/// how far the count has got, and once done, how many cells are not blank
/// and the sum of the numbers among them, written plainly ("-1234.5"), or
/// `null` when there are none.
#[must_use]
pub fn selection(
    id: u64,
    progress: &SelectionProgress,
    total: usize,
    tally: Option<&Tally>,
) -> Value {
    json!({
        "id": id,
        "percent": percent(progress.scanned, total, progress.complete),
        "count": tally.map(|tally| tally.count),
        "sum": tally.and_then(|tally| tally.sum.text()),
    })
}

/// How far a copy of the selection has got (FR-44).
#[must_use]
pub fn job_progress(progress: &SelectionProgress, total: usize) -> Value {
    json!({ "percent": percent(progress.scanned, total, progress.complete) })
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
#[must_use]
pub const fn encoding_name(encoding: Encoding) -> &'static str {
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
        "files": settings.files,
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
    use crate::application::zoom::Zoom;
    use crate::presentation::choices::KindRequest;
    use crate::presentation::filters::FormatRequest;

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

    const NO_CHOICES: &BTreeMap<usize, TypeChoice> = &BTreeMap::new();

    /// A description of a file with no filter and no type found yet.
    fn plain(progress: &Progress) -> Description<'_> {
        Description {
            dialect: DIALECT,
            header: None,
            keys: None,
            looks: &[],
            frozen: false,
            progress,
            found: None,
            profiles: None,
            choices: NO_CHOICES,
            filter: None,
            filters: &[],
            sort: &[],
            sorting: None,
            find: None,
            options: FileOptions::default(),
            generation: 0,
            editing: Editing::default(),
        }
    }

    #[test]
    fn describes_the_file() {
        let header = vec!["id".to_owned(), "nome".to_owned()];
        let progress = progress(250, false);
        let value = document(&Description {
            header: Some(&header),
            ..plain(&progress)
        });
        assert_eq!(
            value,
            json!({
                "columns": [
                    {
                        "key": "0", "title": "id", "letter": "A", "type": null,
                        "detected": null, "format": null, "chosen": false, "options": null,
                        "width": null, "hidden": false,
                    },
                    {
                        "key": "1", "title": "nome", "letter": "B", "type": null,
                        "detected": null, "format": null, "chosen": false, "options": null,
                        "width": null, "hidden": false,
                    },
                    {
                        "key": "2", "title": "C", "letter": "C", "type": null,
                        "detected": null, "format": null, "chosen": false, "options": null,
                        "width": null, "hidden": false,
                    },
                ],
                "frozen": false,
                "rows": 10,
                "estimatedRows": 40,
                "bytes": 1000,
                "complete": false,
                "percent": 25,
                "profileComplete": false,
                "profilePercent": 10,
                "delimiter": ";",
                "encoding": "utf-8-bom",
                "header": true,
                "options": {},
                "raggedRows": 2,
                "filter": null,
                "filters": [],
                "sort": [],
                "sorting": null,
                "find": null,
                "generation": 0,
                "edits": {
                    "revision": 0, "modified": false, "undo": false, "redo": false,
                    "lock": "open", "disk": null,
                },
            })
        );
    }

    #[test]
    fn a_column_is_named_by_its_key_once_arranged() {
        let progress = progress(250, false);
        let keys = [2, 1 << 62];
        let value = document(&Description {
            keys: Some(&keys),
            ..plain(&progress)
        });
        let keys: Vec<&Value> = (0..3)
            .map(|index| &value["columns"][index]["key"])
            .collect();
        assert_eq!(
            keys,
            ["2", "4611686018427387904", "2"]
                .map(Value::from)
                .each_ref()
        );
    }

    #[test]
    fn describes_how_the_columns_are_seen() {
        let progress = progress(250, false);
        let looks = [(Some(120), false), (None, true)];
        let value = document(&Description {
            looks: &looks,
            frozen: true,
            ..plain(&progress)
        });
        let looked: Vec<(Value, Value)> = (0..3)
            .map(|index| {
                let column = &value["columns"][index];
                (column["width"].clone(), column["hidden"].clone())
            })
            .collect();
        assert_eq!(
            looked,
            [
                (json!(120), json!(false)),
                (Value::Null, json!(true)),
                (Value::Null, json!(false)),
            ]
        );
        assert_eq!(value["frozen"], true);
    }

    #[test]
    fn describes_where_editing_stands() {
        let progress = progress(250, false);
        let value = document(&Description {
            editing: Editing {
                revision: 7,
                modified: true,
                undo: true,
                redo: false,
                lock: Lock::Open,
                disk: Disk::Changed,
            },
            ..plain(&progress)
        });
        assert_eq!(
            value["edits"],
            json!({
                "revision": 7, "modified": true, "undo": true, "redo": false,
                "lock": "open", "disk": "changed",
            })
        );
        let value = document(&Description {
            editing: Editing {
                revision: 8,
                modified: false,
                undo: false,
                redo: true,
                lock: Lock::Saving,
                disk: Disk::Gone,
            },
            ..plain(&progress)
        });
        assert_eq!(
            value["edits"],
            json!({
                "revision": 8, "modified": false, "undo": false, "redo": true,
                "lock": "saving", "disk": "gone",
            })
        );
        let value = document(&Description {
            editing: Editing {
                lock: Lock::ReadOnly,
                ..Editing::default()
            },
            ..plain(&progress)
        });
        assert_eq!(value["edits"]["lock"], "readonly");
    }

    #[test]
    fn describes_the_filter() {
        let filter = FilterProgress {
            found: 7,
            scanned: 500,
            complete: false,
        };
        let done = progress(1000, true);
        let requests: Vec<FilterRequest> =
            serde_json::from_value(json!([{ "column": 1, "rule": { "kind": "empty" } }])).unwrap();
        let value = document(&Description {
            filter: Some(&filter),
            filters: &requests,
            generation: 3,
            ..plain(&done)
        });
        assert_eq!(
            value["filters"],
            json!([{ "column": 1, "rule": { "kind": "empty" } }])
        );
        assert_eq!(
            value["filter"],
            json!({ "rows": 7, "percent": 50, "complete": false })
        );
        assert_eq!(value["generation"], 3);
        let finished = FilterProgress {
            complete: true,
            ..filter
        };
        let value = document(&Description {
            filter: Some(&finished),
            ..plain(&done)
        });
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
        let value = document(&Description {
            profiles: Some(&profiles),
            ..plain(&complete)
        });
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
    fn types_found_chosen_and_their_formats() {
        use crate::domain::types::Convention::{American, Brazilian, Either};
        let profile = |kind| ColumnProfile {
            kind,
            options: None,
        };
        let found = [
            profile(ColumnType::Text),
            profile(ColumnType::Number(Either)),
            profile(ColumnType::Date(Brazilian)),
            profile(ColumnType::Number(American)),
        ];
        let used = [
            profile(ColumnType::Date(American)),
            profile(ColumnType::Number(Either)),
            profile(ColumnType::Date(Brazilian)),
            profile(ColumnType::Text),
        ];
        let choice = TypeChoice {
            kind: KindRequest::Date,
            format: FormatRequest::American,
        };
        let choices = BTreeMap::from([(0, choice), (3, choice)]);
        let complete = Progress {
            columns: 5,
            ..progress(1000, true)
        };
        let value = document(&Description {
            found: Some(&found),
            profiles: Some(&used),
            choices: &choices,
            ..plain(&complete)
        });
        let field = |name: &str| -> Vec<Value> {
            (0..5)
                .map(|index| value["columns"][index][name].clone())
                .collect()
        };
        assert_eq!(field("type"), ["date", "number", "date", "text", "text"]);
        assert_eq!(
            field("detected"),
            ["text", "number", "date", "number", "text"]
        );
        assert_eq!(
            field("format"),
            [
                json!("american"),
                Value::Null,
                json!("brazilian"),
                Value::Null,
                Value::Null
            ]
        );
        assert_eq!(field("chosen"), [true, false, false, true, false]);
        let american = [profile(ColumnType::Date(American))];
        let value = document(&Description {
            profiles: Some(&american),
            ..plain(&complete)
        });
        assert_eq!(value["columns"][0]["format"], "american");
        assert_eq!(value["columns"][0]["detected"], Value::Null);
        let brazilian = [profile(ColumnType::Number(Brazilian))];
        let value = document(&Description {
            profiles: Some(&brazilian),
            ..plain(&complete)
        });
        assert_eq!(value["columns"][0]["format"], "brazilian");
    }

    #[test]
    fn value_counts() {
        let counting = CountProgress {
            scanned: 250,
            complete: false,
        };
        assert_eq!(
            values(2, &counting, 1000, None),
            json!({
                "column": 2, "percent": 25, "complete": false,
                "values": null, "blanks": null, "tooMany": null,
            })
        );
        let counts = ValueCounts {
            values: vec![("RJ".to_owned(), 1), ("SP".to_owned(), 3)],
            blanks: 2,
            too_many: false,
        };
        let done = CountProgress {
            scanned: 1000,
            complete: true,
        };
        assert_eq!(
            values(2, &done, 1000, Some(&counts)),
            json!({
                "column": 2, "percent": 100, "complete": true,
                "values": [["RJ", 1], ["SP", 3]], "blanks": 2, "tooMany": false,
            })
        );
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
    fn describes_the_sort() {
        let progress = progress(1000, true);
        let requests: Vec<SortRequest> =
            serde_json::from_value(json!([{ "column": 2, "direction": "descending" }])).unwrap();
        let sorting = SortProgress {
            scanned: 400,
            complete: false,
        };
        let value = document(&Description {
            sort: &requests,
            sorting: Some(&sorting),
            ..plain(&progress)
        });
        assert_eq!(
            value["sort"],
            json!([{ "column": 2, "direction": "descending" }])
        );
        assert_eq!(value["sorting"], json!({ "percent": 40 }));
    }

    #[test]
    fn describes_the_search() {
        let progress = progress(1000, true);
        let running = FindProgress {
            scanned: 250,
            complete: false,
        };
        let value = document(&Description {
            find: Some((&running, 0)),
            ..plain(&progress)
        });
        assert_eq!(
            value["find"],
            json!({ "percent": 25, "complete": false, "total": 0 })
        );
        let done = FindProgress {
            scanned: 1000,
            complete: true,
        };
        let value = document(&Description {
            find: Some((&done, 12)),
            ..plain(&progress)
        });
        assert_eq!(
            value["find"],
            json!({ "percent": 100, "complete": true, "total": 12 })
        );
    }

    #[test]
    fn how_the_file_is_read() {
        let progress = progress(1000, true);
        let value = document(&Description {
            dialect: Dialect {
                has_header: false,
                ..DIALECT
            },
            options: FileOptions {
                header: Some(false),
                delimiter: Some(';'),
                encoding: None,
            },
            ..plain(&progress)
        });
        assert_eq!(value["header"], false);
        assert_eq!(
            value["options"],
            json!({ "header": false, "delimiter": ";" })
        );
    }

    #[test]
    fn a_tab_is_sent_as_a_tab() {
        let tab = Dialect {
            delimiter: b'\t',
            ..DIALECT
        };
        let progress = progress(1000, true);
        let value = document(&Description {
            dialect: tab,
            ..plain(&progress)
        });
        assert_eq!(value["delimiter"], "\t");
        assert_eq!(value["columns"][0]["title"], "A");
    }

    #[test]
    fn settings_as_the_screen_shows_them() {
        use crate::application::settings::Theme;

        assert_eq!(
            settings(Settings::default(), Language::PtBr),
            json!({ "language": "pt-BR", "chosen": false, "theme": "system", "files": {} })
        );
        let chosen = Settings {
            language: Some(Language::EnUs),
            theme: Theme::SerenoDark,
            files: FileOptions {
                header: Some(false),
                delimiter: Some('\t'),
                encoding: None,
            },
        };
        assert_eq!(
            settings(chosen, Language::PtBr),
            json!({
                "language": "en-US", "chosen": true, "theme": "sereno-dark",
                "files": { "header": false, "delimiter": "\t" },
            })
        );
    }

    #[test]
    fn recent_files_as_the_start_screen_lists_them() {
        let list = [
            Recent {
                path: "/data/sales.csv".into(),
                opened: 20,
                options: FileOptions::default(),
                zoom: Zoom::default(),
            },
            Recent {
                path: "/data/locked.csv".into(),
                opened: 10,
                options: FileOptions::default(),
                zoom: Zoom::default(),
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
