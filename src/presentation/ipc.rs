//! The messages the page sends to Rust, as JSON objects with a `type`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::choices::TypeChoice;
use super::filters::FilterRequest;
use super::finds::{FindRequest, StepRequest};
use super::selections::RangeRequest;
use super::sorts::SortRequest;
use crate::application::editing::Unheld;
use crate::application::options::FileOptions;
use crate::application::settings::{Language, Theme};
use crate::application::tabs::Scope;
use crate::application::zoom::ZoomChange;
use crate::domain::dialect::Encoding;

/// Where the user was in a tab's grid, so that coming back to the tab finds
/// it as it was left (FR-11). The page reports it as it changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// The first row on screen, with a fraction for one cut in half.
    pub top: f64,
    /// How far the grid is scrolled to the right, in pixels.
    pub left: f64,
    /// The active cell's row (counted from 0).
    pub row: usize,
    /// The active cell's column (counted from 0).
    pub column: usize,
}

/// A message from the page. A tab is named by its place in the strip when
/// the user pointed at it, and by its id when the page reports on it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Message {
    /// The page has loaded and can be shown.
    Ready,
    /// The user asked for a file to open.
    Pick,
    /// The grid of tab `tab` needs `count` rows from row `first` (from 0).
    Rows {
        /// The tab's id.
        tab: u64,
        /// The first row.
        first: usize,
        /// How many rows.
        count: usize,
    },
    /// Where the user now is in tab `tab`.
    View {
        /// The tab's id.
        tab: u64,
        /// Where they are.
        view: View,
    },
    /// A new, empty tab, shown.
    NewTab,
    /// A new file, not on disk (FR-65): in the empty tab shown when
    /// `here`, otherwise in a new tab.
    NewFile {
        /// Whether it goes in the empty tab shown.
        #[serde(default)]
        here: bool,
    },
    /// Show the tab at this place in the strip.
    SelectTab {
        /// Its place.
        index: usize,
    },
    /// Close tabs, counted from the one at this place in the strip.
    CloseTabs {
        /// Its place.
        index: usize,
        /// Which ones.
        scope: Scope,
    },
    /// A tab dragged from one place in the strip to another.
    MoveTab {
        /// Where it was.
        from: usize,
        /// Where it landed.
        to: usize,
    },
    /// Show only the rows of tab `tab` that pass `filters`, one per column;
    /// none shows every row.
    Filter {
        /// The tab's id.
        tab: u64,
        /// The filters.
        filters: Vec<FilterRequest>,
    },
    /// Look for `query` in the rows tab `tab` shows, or stop looking with
    /// none.
    Find {
        /// The tab's id.
        tab: u64,
        /// What to look for.
        query: Option<FindRequest>,
    },
    /// Go from the cell at `position` (among the rows shown) and `column`
    /// of tab `tab` to a match, as `step` says.
    FindStep {
        /// The tab's id.
        tab: u64,
        /// The row's place among the rows shown.
        position: usize,
        /// The column.
        column: usize,
        /// Which way.
        step: StepRequest,
    },
    /// Go to row `row` of the file (from 0) in tab `tab`.
    GoToRow {
        /// The tab's id.
        tab: u64,
        /// The row.
        row: usize,
    },
    /// Count and sum the cells `range` selects in tab `tab`, the selection
    /// the page numbers `id`, or forget the selection with none.
    Select {
        /// The tab's id.
        tab: u64,
        /// The page's number for the selection, which the count comes back
        /// with.
        id: u64,
        /// The cells.
        range: Option<RangeRequest>,
    },
    /// Copy the cells `range` selects in tab `tab` as TSV.
    Copy {
        /// The tab's id.
        tab: u64,
        /// The cells.
        range: RangeRequest,
    },
    /// Copy the cells `range` selects in tab `tab` as TSV, then clear them
    /// (FR-44).
    Cut {
        /// The tab's id.
        tab: u64,
        /// The cells.
        range: RangeRequest,
    },
    /// Paste `text`, or what the clipboard holds without it, into `range`
    /// in tab `tab` (FR-44). Characters the file's encoding cannot hold
    /// are dealt with as `unheld` says, once the user chose.
    Paste {
        /// The tab's id.
        tab: u64,
        /// Where: from its first cell, or the whole of it for one value or
        /// a block that repeats.
        range: RangeRequest,
        /// The text, once read from the clipboard.
        #[serde(default)]
        text: Option<String>,
        /// What to do with characters the encoding cannot hold.
        #[serde(default)]
        unheld: Option<Unheld>,
    },
    /// Add as many empty rows as `range` selects in tab `tab`, above it or
    /// `below` it (FR-36).
    InsertRows {
        /// The tab's id.
        tab: u64,
        /// The rows selected.
        range: RangeRequest,
        /// Whether below the last row selected, rather than above the
        /// first.
        #[serde(default)]
        below: bool,
    },
    /// Delete the rows `range` selects in tab `tab` (FR-36).
    DeleteRows {
        /// The tab's id.
        tab: u64,
        /// The rows selected.
        range: RangeRequest,
    },
    /// Add a copy of the rows `range` selects in tab `tab` below them
    /// (FR-36).
    DuplicateRows {
        /// The tab's id.
        tab: u64,
        /// The rows selected.
        range: RangeRequest,
    },
    /// Add `count` empty columns in tab `tab` before the column `first`, or
    /// after the `count` columns from it when `right` (FR-38).
    InsertColumns {
        /// The tab's id.
        tab: u64,
        /// The first column selected.
        first: usize,
        /// How many columns are selected.
        count: usize,
        /// Whether to the right of the columns selected.
        #[serde(default)]
        right: bool,
    },
    /// Delete the `count` columns from `first` in tab `tab` (FR-38).
    DeleteColumns {
        /// The tab's id.
        tab: u64,
        /// The first column selected.
        first: usize,
        /// How many columns are selected.
        count: usize,
    },
    /// Add a copy of the `count` columns from `first` in tab `tab` right
    /// after them (FR-38).
    DuplicateColumns {
        /// The tab's id.
        tab: u64,
        /// The first column selected.
        first: usize,
        /// How many columns are selected.
        count: usize,
    },
    /// Move the `count` columns from `first` in tab `tab` before the column
    /// now at `to`, or past the last one (FR-39).
    MoveColumns {
        /// The tab's id.
        tab: u64,
        /// The first column moved.
        first: usize,
        /// How many columns are moved.
        count: usize,
        /// The column they go before.
        to: usize,
    },
    /// Hide the `count` columns from `first` in tab `tab` (FR-42).
    HideColumns {
        /// The tab's id.
        tab: u64,
        /// The first column.
        first: usize,
        /// How many columns.
        count: usize,
    },
    /// Show again the `count` columns from `first` in tab `tab`, or every
    /// column without `first` (FR-42).
    ShowColumns {
        /// The tab's id.
        tab: u64,
        /// The first column.
        #[serde(default)]
        first: Option<usize>,
        /// How many columns.
        #[serde(default)]
        count: usize,
    },
    /// Set the widths of columns of tab `tab`: each column's position and
    /// its width, in pixels at 100% (FR-40).
    Widths {
        /// The tab's id.
        tab: u64,
        /// The columns and their widths.
        widths: Vec<(usize, u32)>,
    },
    /// Freeze the first column of tab `tab`, or let it go (FR-41).
    Freeze {
        /// The tab's id.
        tab: u64,
        /// Whether it is frozen.
        frozen: bool,
    },
    /// Rename the title of `column` in tab `tab` to `text` (FR-35).
    /// Characters the file's encoding cannot hold are dealt with as
    /// `unheld` says, once the user chose.
    Rename {
        /// The tab's id.
        tab: u64,
        /// The column.
        column: usize,
        /// The new title.
        text: String,
        /// What to do with characters the encoding cannot hold.
        #[serde(default)]
        unheld: Option<Unheld>,
    },
    /// Read tab `tab`'s file again from disk, dropping its changes only when
    /// `discard` says the user agreed (FR-52, FR-53).
    Reload {
        /// The tab's id.
        tab: u64,
        /// Whether the changes not saved may go.
        #[serde(default)]
        discard: bool,
    },
    /// Keep tab `tab`'s changes over its file changed on disk, or close the
    /// notice: nothing more is said until it changes again (FR-52).
    KeepDisk {
        /// The tab's id.
        tab: u64,
    },
    /// Stop the copy going on in tab `tab`.
    CancelCopy {
        /// The tab's id.
        tab: u64,
    },
    /// Sort the rows of tab `tab` by `sort`, in priority order; none puts
    /// them back in the file's order.
    Sort {
        /// The tab's id.
        tab: u64,
        /// The criteria.
        sort: Vec<SortRequest>,
    },
    /// Read the values of column `column` of tab `tab` as `choice` says, or
    /// as found in the file with `null`.
    SetType {
        /// The tab's id.
        tab: u64,
        /// The column.
        column: usize,
        /// The type and its format.
        choice: Option<TypeChoice>,
    },
    /// Count the values of column `column` of tab `tab` for the filter by
    /// values, or stop counting with `null`.
    CountValues {
        /// The tab's id.
        tab: u64,
        /// The column.
        column: Option<usize>,
    },
    /// Open a file the start screen offered again.
    Open {
        /// The file.
        path: PathBuf,
    },
    /// Take one file off the recent files.
    ForgetRecent {
        /// The file.
        path: PathBuf,
    },
    /// Forget the files opened recently.
    ClearRecent,
    /// The user chose a language or a theme in the settings.
    Settings {
        /// The language chosen, if that is what changed.
        #[serde(default)]
        language: Option<Language>,
        /// The theme chosen, if that is what changed.
        #[serde(default)]
        theme: Option<Theme>,
        /// How to read every file, if that is what changed.
        #[serde(default)]
        files: Option<FileOptions>,
    },
    /// Read tab `tab`'s file again, as `options` says from now on.
    Reopen {
        /// The tab's id.
        tab: u64,
        /// How to read it.
        options: FileOptions,
        /// Whether the user agreed to drop the tab's unsaved changes.
        #[serde(default)]
        discard: bool,
    },
    /// Write `text` into the cell at `column` of the row at `row` among
    /// those shown in tab `tab` (FR-33). Characters the file's encoding
    /// cannot hold are dealt with as `unheld` says, once the user chose.
    Edit {
        /// The tab's id.
        tab: u64,
        /// The row's place among those shown.
        row: usize,
        /// The column.
        column: usize,
        /// What to write.
        text: String,
        /// What to do with characters the encoding cannot hold.
        #[serde(default)]
        unheld: Option<Unheld>,
    },
    /// Clear the cells of `range` in tab `tab` (FR-33).
    Clear {
        /// The tab's id.
        tab: u64,
        /// The cells.
        range: RangeRequest,
    },
    /// Take back tab `tab`'s last change (FR-45).
    Undo {
        /// The tab's id.
        tab: u64,
    },
    /// Make again tab `tab`'s last change undone.
    Redo {
        /// The tab's id.
        tab: u64,
    },
    /// Save tab `tab`'s file over itself (FR-48).
    Save {
        /// The tab's id.
        tab: u64,
    },
    /// Ask where to save tab `tab`'s file, then save it there with
    /// `delimiter` and `encoding` (FR-48, FR-19).
    SaveAs {
        /// The tab's id.
        tab: u64,
        /// The character between fields.
        delimiter: char,
        /// The text encoding.
        encoding: SaveEncoding,
    },
    /// What the user chose when asked about closing files with unsaved
    /// changes (FR-12).
    CloseAnswer {
        /// Save them, drop their changes, or leave them open.
        choice: CloseChoice,
    },
    /// Draw tab `tab`'s grid larger, smaller or at 100% (FR-57).
    Zoom {
        /// The tab's id.
        tab: u64,
        /// Which way.
        change: ZoomChange,
    },
}

/// The message in `body`, or `None` for anything that is not one.
#[must_use]
pub fn decode(body: &str) -> Option<Message> {
    serde_json::from_str(body).ok()
}

/// The encodings a file can be saved in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveEncoding {
    /// UTF-8.
    #[serde(rename = "utf-8")]
    Utf8,
    /// UTF-8 starting with a byte order mark.
    #[serde(rename = "utf-8-bom")]
    Utf8Bom,
    /// Windows-1252 (Latin-1).
    #[serde(rename = "windows-1252")]
    Windows1252,
}

impl SaveEncoding {
    /// How the page names `encoding`.
    #[must_use]
    pub const fn of(encoding: Encoding) -> Self {
        match encoding {
            Encoding::Utf8 { bom: false } => Self::Utf8,
            Encoding::Utf8 { bom: true } => Self::Utf8Bom,
            Encoding::Windows1252 => Self::Windows1252,
        }
    }

    /// The encoding.
    #[must_use]
    pub const fn encoding(self) -> Encoding {
        match self {
            Self::Utf8 => Encoding::Utf8 { bom: false },
            Self::Utf8Bom => Encoding::Utf8 { bom: true },
            Self::Windows1252 => Encoding::Windows1252,
        }
    }
}

/// What to do with files that have unsaved changes when they are closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CloseChoice {
    /// Save them, then close.
    Save,
    /// Close them, dropping the changes.
    Discard,
    /// Leave them open.
    Cancel,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::options::EncodingChoice;

    #[test]
    fn decodes_each_message() {
        assert_eq!(decode(r#"{"type":"ready"}"#), Some(Message::Ready));
        assert_eq!(decode(r#"{"type":"pick"}"#), Some(Message::Pick));
        assert_eq!(
            decode(r#"{"type":"rows","tab":3,"first":10,"count":128}"#),
            Some(Message::Rows {
                tab: 3,
                first: 10,
                count: 128
            })
        );
        assert_eq!(
            decode(r#"{"type":"view","tab":2,"view":{"top":4.5,"left":80,"row":7,"column":1}}"#),
            Some(Message::View {
                tab: 2,
                view: View {
                    top: 4.5,
                    left: 80.0,
                    row: 7,
                    column: 1
                }
            })
        );
        assert_eq!(decode(r#"{"type":"new-tab"}"#), Some(Message::NewTab));
        assert_eq!(
            decode(r#"{"type":"new-file"}"#),
            Some(Message::NewFile { here: false })
        );
        assert_eq!(
            decode(r#"{"type":"new-file","here":true}"#),
            Some(Message::NewFile { here: true })
        );
        assert_eq!(
            decode(r#"{"type":"select-tab","index":2}"#),
            Some(Message::SelectTab { index: 2 })
        );
        assert_eq!(
            decode(r#"{"type":"move-tab","from":0,"to":3}"#),
            Some(Message::MoveTab { from: 0, to: 3 })
        );
    }

    #[test]
    fn decodes_filters() {
        use super::super::filters::RuleRequest;
        assert_eq!(
            decode(r#"{"type":"filter","tab":2,"filters":[{"column":1,"rule":{"kind":"empty"}}]}"#),
            Some(Message::Filter {
                tab: 2,
                filters: vec![FilterRequest {
                    column: 1,
                    rule: RuleRequest::Empty
                }]
            })
        );
        assert_eq!(
            decode(r#"{"type":"filter","tab":2,"filters":[]}"#),
            Some(Message::Filter {
                tab: 2,
                filters: vec![]
            })
        );
        assert_eq!(decode(r#"{"type":"filter","tab":2}"#), None);
    }

    #[test]
    fn decodes_finding() {
        use super::super::finds::StepRequest;
        assert_eq!(
            decode(
                r#"{"type":"find","tab":1,"query":{"text":"a","regex":false,"sensitive":true}}"#
            ),
            Some(Message::Find {
                tab: 1,
                query: Some(FindRequest {
                    text: "a".to_owned(),
                    regex: false,
                    sensitive: true
                })
            })
        );
        assert_eq!(
            decode(r#"{"type":"find","tab":1,"query":null}"#),
            Some(Message::Find {
                tab: 1,
                query: None
            })
        );
        assert_eq!(
            decode(r#"{"type":"find-step","tab":1,"position":5,"column":2,"step":"previous"}"#),
            Some(Message::FindStep {
                tab: 1,
                position: 5,
                column: 2,
                step: StepRequest::Previous
            })
        );
        assert_eq!(
            decode(r#"{"type":"go-to-row","tab":1,"row":41}"#),
            Some(Message::GoToRow { tab: 1, row: 41 })
        );
    }

    #[test]
    fn decodes_edits() {
        assert_eq!(
            decode(r#"{"type":"edit","tab":3,"row":5,"column":1,"text":"a\nb"}"#),
            Some(Message::Edit {
                tab: 3,
                row: 5,
                column: 1,
                text: "a\nb".to_owned(),
                unheld: None,
            })
        );
        assert_eq!(
            decode(r#"{"type":"edit","tab":3,"row":5,"column":1,"text":"→","unheld":"switch"}"#),
            Some(Message::Edit {
                tab: 3,
                row: 5,
                column: 1,
                text: "→".to_owned(),
                unheld: Some(Unheld::Switch),
            })
        );
        assert_eq!(
            decode(r#"{"type":"edit","tab":3,"row":5,"column":1,"text":"→","unheld":"keep"}"#).map(
                |message| matches!(
                    message,
                    Message::Edit {
                        unheld: Some(Unheld::Keep),
                        ..
                    }
                )
            ),
            Some(true)
        );
        let json = r#"{"firstRow":1,"lastRow":2,"firstColumn":0,"lastColumn":0}"#;
        assert_eq!(
            decode(&format!(r#"{{"type":"clear","tab":3,"range":{json}}}"#)),
            Some(Message::Clear {
                tab: 3,
                range: RangeRequest {
                    first_row: 1,
                    last_row: Some(2),
                    first_column: 0,
                    last_column: 0,
                },
            })
        );
        assert_eq!(
            decode(r#"{"type":"undo","tab":3}"#),
            Some(Message::Undo { tab: 3 })
        );
        assert_eq!(
            decode(r#"{"type":"redo","tab":3}"#),
            Some(Message::Redo { tab: 3 })
        );
    }

    #[test]
    fn decodes_saving() {
        assert_eq!(
            decode(r#"{"type":"save","tab":3}"#),
            Some(Message::Save { tab: 3 })
        );
        assert_eq!(
            decode(r#"{"type":"save-as","tab":3,"delimiter":";","encoding":"utf-8-bom"}"#),
            Some(Message::SaveAs {
                tab: 3,
                delimiter: ';',
                encoding: SaveEncoding::Utf8Bom,
            })
        );
        assert_eq!(
            decode(r#"{"type":"save-as","tab":3,"delimiter":"\t","encoding":"windows-1252"}"#),
            Some(Message::SaveAs {
                tab: 3,
                delimiter: '\t',
                encoding: SaveEncoding::Windows1252,
            })
        );
        assert_eq!(
            decode(r#"{"type":"save-as","tab":3,"delimiter":",","encoding":"utf-16"}"#),
            None
        );
        for (name, choice) in [
            ("save", CloseChoice::Save),
            ("discard", CloseChoice::Discard),
            ("cancel", CloseChoice::Cancel),
        ] {
            assert_eq!(
                decode(&format!(r#"{{"type":"close-answer","choice":"{name}"}}"#)),
                Some(Message::CloseAnswer { choice })
            );
        }
    }

    #[test]
    fn decodes_changes_to_columns() {
        assert_eq!(
            decode(r#"{"type":"insert-columns","tab":1,"first":2,"count":3}"#),
            Some(Message::InsertColumns {
                tab: 1,
                first: 2,
                count: 3,
                right: false
            })
        );
        assert_eq!(
            decode(r#"{"type":"insert-columns","tab":1,"first":2,"count":3,"right":true}"#),
            Some(Message::InsertColumns {
                tab: 1,
                first: 2,
                count: 3,
                right: true
            })
        );
        assert_eq!(
            decode(r#"{"type":"delete-columns","tab":1,"first":2,"count":1}"#),
            Some(Message::DeleteColumns {
                tab: 1,
                first: 2,
                count: 1
            })
        );
        assert_eq!(
            decode(r#"{"type":"duplicate-columns","tab":1,"first":0,"count":2}"#),
            Some(Message::DuplicateColumns {
                tab: 1,
                first: 0,
                count: 2
            })
        );
        assert_eq!(
            decode(r#"{"type":"move-columns","tab":1,"first":0,"count":2,"to":5}"#),
            Some(Message::MoveColumns {
                tab: 1,
                first: 0,
                count: 2,
                to: 5
            })
        );
    }

    #[test]
    fn decodes_how_columns_are_seen() {
        assert_eq!(
            decode(r#"{"type":"hide-columns","tab":1,"first":2,"count":3}"#),
            Some(Message::HideColumns {
                tab: 1,
                first: 2,
                count: 3
            })
        );
        assert_eq!(
            decode(r#"{"type":"show-columns","tab":1,"first":2,"count":3}"#),
            Some(Message::ShowColumns {
                tab: 1,
                first: Some(2),
                count: 3
            })
        );
        assert_eq!(
            decode(r#"{"type":"show-columns","tab":1}"#),
            Some(Message::ShowColumns {
                tab: 1,
                first: None,
                count: 0
            })
        );
        assert_eq!(
            decode(r#"{"type":"widths","tab":1,"widths":[[0,120],[3,64]]}"#),
            Some(Message::Widths {
                tab: 1,
                widths: vec![(0, 120), (3, 64)]
            })
        );
        assert_eq!(
            decode(r#"{"type":"freeze","tab":1,"frozen":true}"#),
            Some(Message::Freeze {
                tab: 1,
                frozen: true
            })
        );
    }

    #[test]
    fn decodes_changes_on_disk() {
        assert_eq!(
            decode(r#"{"type":"reload","tab":2}"#),
            Some(Message::Reload {
                tab: 2,
                discard: false
            })
        );
        assert_eq!(
            decode(r#"{"type":"reload","tab":2,"discard":true}"#),
            Some(Message::Reload {
                tab: 2,
                discard: true
            })
        );
        assert_eq!(
            decode(r#"{"type":"keep-disk","tab":2}"#),
            Some(Message::KeepDisk { tab: 2 })
        );
    }

    #[test]
    fn decodes_changes_to_rows_and_titles() {
        let range = RangeRequest {
            first_row: 2,
            last_row: Some(4),
            first_column: 0,
            last_column: 1,
        };
        let json = r#""range":{"firstRow":2,"lastRow":4,"firstColumn":0,"lastColumn":1}"#;
        assert_eq!(
            decode(&format!(
                r#"{{"type":"insert-rows","tab":1,{json},"below":true}}"#
            )),
            Some(Message::InsertRows {
                tab: 1,
                range,
                below: true
            })
        );
        assert_eq!(
            decode(&format!(r#"{{"type":"insert-rows","tab":1,{json}}}"#)),
            Some(Message::InsertRows {
                tab: 1,
                range,
                below: false
            })
        );
        assert_eq!(
            decode(&format!(r#"{{"type":"delete-rows","tab":1,{json}}}"#)),
            Some(Message::DeleteRows { tab: 1, range })
        );
        assert_eq!(
            decode(&format!(r#"{{"type":"duplicate-rows","tab":1,{json}}}"#)),
            Some(Message::DuplicateRows { tab: 1, range })
        );
        assert_eq!(
            decode(&format!(r#"{{"type":"cut","tab":1,{json}}}"#)),
            Some(Message::Cut { tab: 1, range })
        );
        assert_eq!(
            decode(&format!(r#"{{"type":"paste","tab":1,{json}}}"#)),
            Some(Message::Paste {
                tab: 1,
                range,
                text: None,
                unheld: None
            })
        );
        assert_eq!(
            decode(&format!(
                r#"{{"type":"paste","tab":1,{json},"text":"a\tb","unheld":"keep"}}"#
            )),
            Some(Message::Paste {
                tab: 1,
                range,
                text: Some("a\tb".to_owned()),
                unheld: Some(Unheld::Keep)
            })
        );
        assert_eq!(
            decode(r#"{"type":"rename","tab":1,"column":2,"text":"name"}"#),
            Some(Message::Rename {
                tab: 1,
                column: 2,
                text: "name".to_owned(),
                unheld: None
            })
        );
    }

    #[test]
    fn names_the_encodings_to_save_in() {
        assert_eq!(SaveEncoding::Utf8.encoding(), Encoding::Utf8 { bom: false });
        assert_eq!(
            SaveEncoding::Utf8Bom.encoding(),
            Encoding::Utf8 { bom: true }
        );
        assert_eq!(SaveEncoding::Windows1252.encoding(), Encoding::Windows1252);
        for each in [
            SaveEncoding::Utf8,
            SaveEncoding::Utf8Bom,
            SaveEncoding::Windows1252,
        ] {
            assert_eq!(SaveEncoding::of(each.encoding()), each);
        }
        assert_eq!(
            serde_json::to_value(SaveEncoding::Utf8Bom).expect("named"),
            "utf-8-bom"
        );
    }

    #[test]
    fn decodes_the_zoom() {
        assert_eq!(
            decode(r#"{"type":"zoom","tab":3,"change":"in"}"#),
            Some(Message::Zoom {
                tab: 3,
                change: ZoomChange::In
            })
        );
        assert_eq!(decode(r#"{"type":"zoom","tab":3,"change":"up"}"#), None);
    }

    #[test]
    fn decodes_the_selection() {
        let range = RangeRequest {
            first_row: 1,
            last_row: None,
            first_column: 0,
            last_column: 2,
        };
        let json = r#"{"firstRow":1,"lastRow":null,"firstColumn":0,"lastColumn":2}"#;
        assert_eq!(
            decode(&format!(
                r#"{{"type":"select","tab":3,"id":7,"range":{json}}}"#
            )),
            Some(Message::Select {
                tab: 3,
                id: 7,
                range: Some(range)
            })
        );
        assert_eq!(
            decode(r#"{"type":"select","tab":3,"id":8,"range":null}"#),
            Some(Message::Select {
                tab: 3,
                id: 8,
                range: None
            })
        );
        assert_eq!(
            decode(&format!(r#"{{"type":"copy","tab":3,"range":{json}}}"#)),
            Some(Message::Copy { tab: 3, range })
        );
        assert_eq!(
            decode(r#"{"type":"cancel-copy","tab":3}"#),
            Some(Message::CancelCopy { tab: 3 })
        );
    }

    #[test]
    fn decodes_sorts() {
        use super::super::sorts::DirectionRequest;
        assert_eq!(
            decode(r#"{"type":"sort","tab":2,"sort":[{"column":1,"direction":"ascending"}]}"#),
            Some(Message::Sort {
                tab: 2,
                sort: vec![SortRequest {
                    column: 1,
                    direction: DirectionRequest::Ascending
                }]
            })
        );
        assert_eq!(
            decode(r#"{"type":"sort","tab":2,"sort":[]}"#),
            Some(Message::Sort {
                tab: 2,
                sort: vec![]
            })
        );
        assert_eq!(decode(r#"{"type":"sort","tab":2}"#), None);
    }

    #[test]
    fn decodes_reopening() {
        assert_eq!(
            decode(r#"{"type":"reopen","tab":3,"options":{"delimiter":";"}}"#),
            Some(Message::Reopen {
                tab: 3,
                options: FileOptions {
                    delimiter: Some(';'),
                    ..FileOptions::default()
                },
                discard: false,
            })
        );
        assert_eq!(
            decode(r#"{"type":"reopen","tab":3,"options":{},"discard":true}"#),
            Some(Message::Reopen {
                tab: 3,
                options: FileOptions::default(),
                discard: true,
            })
        );
        assert_eq!(
            decode(r#"{"type":"reopen","tab":3,"options":{"delimiter":";;"}}"#),
            None
        );
        assert_eq!(decode(r#"{"type":"reopen","tab":3}"#), None);
    }

    #[test]
    fn decodes_types_and_counts() {
        use super::super::choices::KindRequest;
        use super::super::filters::FormatRequest;
        assert_eq!(
            decode(
                r#"{"type":"set-type","tab":1,"column":3,"choice":{"kind":"number","format":"american"}}"#
            ),
            Some(Message::SetType {
                tab: 1,
                column: 3,
                choice: Some(TypeChoice {
                    kind: KindRequest::Number,
                    format: FormatRequest::American
                })
            })
        );
        assert_eq!(
            decode(r#"{"type":"set-type","tab":1,"column":3,"choice":null}"#),
            Some(Message::SetType {
                tab: 1,
                column: 3,
                choice: None
            })
        );
        assert_eq!(
            decode(r#"{"type":"set-type","tab":1,"column":3,"choice":{"kind":"number"}}"#),
            None
        );
        assert_eq!(
            decode(r#"{"type":"count-values","tab":4,"column":0}"#),
            Some(Message::CountValues {
                tab: 4,
                column: Some(0)
            })
        );
        assert_eq!(
            decode(r#"{"type":"count-values","tab":4,"column":null}"#),
            Some(Message::CountValues {
                tab: 4,
                column: None
            })
        );
    }

    #[test]
    fn decodes_recent_files() {
        assert_eq!(
            decode(r#"{"type":"open","path":"/data/a.csv"}"#),
            Some(Message::Open {
                path: PathBuf::from("/data/a.csv")
            })
        );
        assert_eq!(
            decode(r#"{"type":"clear-recent"}"#),
            Some(Message::ClearRecent)
        );
        assert_eq!(
            decode(r#"{"type":"forget-recent","path":"/data/a.csv"}"#),
            Some(Message::ForgetRecent {
                path: PathBuf::from("/data/a.csv")
            })
        );
        assert_eq!(decode(r#"{"type":"open"}"#), None);
    }

    #[test]
    fn decodes_settings() {
        assert_eq!(
            decode(r#"{"type":"settings","language":"pt-BR"}"#),
            Some(Message::Settings {
                language: Some(Language::PtBr),
                theme: None,
                files: None,
            })
        );
        assert_eq!(
            decode(r#"{"type":"settings","theme":"sereno-light"}"#),
            Some(Message::Settings {
                language: None,
                theme: Some(Theme::SerenoLight),
                files: None,
            })
        );
        assert_eq!(
            decode(r#"{"type":"settings","files":{"header":false,"encoding":"utf-8"}}"#),
            Some(Message::Settings {
                language: None,
                theme: None,
                files: Some(FileOptions {
                    header: Some(false),
                    delimiter: None,
                    encoding: Some(EncodingChoice::Utf8),
                }),
            })
        );
        assert_eq!(
            decode(r#"{"type":"settings","files":{"encoding":"ascii"}}"#),
            None
        );
        assert_eq!(decode(r#"{"type":"settings","theme":"neon"}"#), None);
        assert_eq!(decode(r#"{"type":"settings","language":"fr-FR"}"#), None);
    }

    #[test]
    fn decodes_every_scope() {
        for (name, scope) in [
            ("this", Scope::This),
            ("others", Scope::Others),
            ("right", Scope::Right),
            ("left", Scope::Left),
            ("all", Scope::All),
        ] {
            assert_eq!(
                decode(&format!(
                    r#"{{"type":"close-tabs","index":1,"scope":"{name}"}}"#
                )),
                Some(Message::CloseTabs { index: 1, scope }),
                "{name}"
            );
        }
    }

    #[test]
    fn ignores_anything_else() {
        assert_eq!(decode(r#"{"type":"explode"}"#), None);
        assert_eq!(decode("ready"), None);
        assert_eq!(decode("{}"), None);
        assert_eq!(
            decode(r#"{"type":"rows","tab":1,"first":-1,"count":1}"#),
            None
        );
        assert_eq!(decode(r#"{"type":"rows","first":1,"count":1}"#), None);
        assert_eq!(
            decode(r#"{"type":"close-tabs","index":1,"scope":"everything"}"#),
            None
        );
        assert_eq!(
            decode(r#"{"type":"view","tab":1,"view":{"top":0,"left":0,"row":0}}"#),
            None
        );
        assert_eq!(
            decode(r#"{"type":"view","tab":1,"view":{"top":0,"left":0,"row":0,"column":0,"x":1}}"#),
            None
        );
    }
}
