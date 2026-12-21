//! Cells copied as TSV (FR-44), which Google Sheets and `LibreOffice` paste
//! as cells: a tab between cells and a line break between rows. A cell that
//! holds a tab, a line break or a quote is put in quotes, its quotes doubled,
//! as both of them do when they copy. Text pasted is read back the same way.

/// Rows of cells written as TSV.
#[derive(Debug, Default)]
pub struct Tsv {
    text: String,
    rows: usize,
}

impl Tsv {
    /// Adds a row of `cells`.
    pub fn push_row<'a>(&mut self, cells: impl IntoIterator<Item = &'a str>) {
        self.push_row_with(|text| push_row(text, cells));
    }

    /// Adds a row that `write` writes, as [`push_row`] does.
    pub fn push_row_with(&mut self, write: impl FnOnce(&mut String)) {
        if self.rows > 0 {
            self.text.push('\n');
        }
        self.rows += 1;
        write(&mut self.text);
    }

    /// How many rows it holds.
    #[must_use]
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The text: no line break after the last row, like a copy from a
    /// spreadsheet.
    #[must_use]
    pub fn into_text(self) -> String {
        self.text
    }
}

/// Writes a row of `cells` at the end of `text`, with no line break.
pub fn push_row<'a>(text: &mut String, cells: impl IntoIterator<Item = &'a str>) {
    for (index, cell) in cells.into_iter().enumerate() {
        if index > 0 {
            text.push('\t');
        }
        push_cell(text, cell);
    }
}

fn push_cell(text: &mut String, cell: &str) {
    if !cell.contains(['\t', '\n', '\r', '"']) {
        text.push_str(cell);
        return;
    }
    text.push('"');
    text.push_str(&cell.replace('"', "\"\""));
    text.push('"');
}

/// The rows of cells in `text`, TSV as csview and spreadsheets copy it: a
/// cell in quotes may hold tabs, line breaks and doubled quotes. A line
/// break at the end ends the last row, and adds none. Empty text holds no
/// rows.
#[must_use]
pub fn parse(text: &str) -> Vec<Vec<String>> {
    let text = text
        .strip_suffix('\n')
        .map_or(text, |text| text.strip_suffix('\r').unwrap_or(text));
    if text.is_empty() {
        return Vec::new();
    }
    let mut rows = vec![Vec::new()];
    let mut cell = String::new();
    let mut starting = true;
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '"' if starting => {
                while let Some(quoted) = chars.next() {
                    if quoted != '"' {
                        cell.push(quoted);
                    } else if chars.next_if_eq(&'"').is_some() {
                        cell.push('"');
                    } else {
                        break;
                    }
                }
                starting = false;
            }
            '\t' | '\n' => {
                if let Some(row) = rows.last_mut() {
                    row.push(std::mem::take(&mut cell));
                }
                if character == '\n' {
                    rows.push(Vec::new());
                }
                starting = true;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            other => {
                cell.push(other);
                starting = false;
            }
        }
    }
    if let Some(row) = rows.last_mut() {
        row.push(cell);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tsv(rows: &[&[&str]]) -> String {
        let mut tsv = Tsv::default();
        for row in rows {
            tsv.push_row(row.iter().copied());
        }
        tsv.into_text()
    }

    #[test]
    fn tabs_between_cells_and_breaks_between_rows() {
        assert_eq!(tsv(&[]), "");
        let mut two = Tsv::default();
        two.push_row(["a"]);
        two.push_row_with(|text| text.push('b'));
        assert_eq!(two.rows(), 2);
        assert_eq!(tsv(&[&["a"]]), "a");
        assert_eq!(tsv(&[&["a", "b"], &["", "d"]]), "a\tb\n\td");
        assert_eq!(tsv(&[&[""], &[""]]), "\n");
    }

    #[test]
    fn quotes_what_would_break_the_layout() {
        assert_eq!(tsv(&[&["a\tb", "c"]]), "\"a\tb\"\tc");
        assert_eq!(tsv(&[&["two\nlines"]]), "\"two\nlines\"");
        assert_eq!(tsv(&[&["cr\r"]]), "\"cr\r\"");
        assert_eq!(tsv(&[&["say \"hi\""]]), "\"say \"\"hi\"\"\"");
        assert_eq!(tsv(&[&["São, SP"]]), "São, SP");
    }

    fn parsed(text: &str) -> Vec<Vec<&str>> {
        // Leaked for the test's comparisons only.
        parse(text)
            .into_iter()
            .map(|row| row.into_iter().map(|cell| &*cell.leak()).collect())
            .collect()
    }

    #[test]
    fn pasted_text_is_read_back_as_cells() {
        assert_eq!(parsed(""), Vec::<Vec<&str>>::new());
        assert_eq!(parsed("a"), [["a"]]);
        assert_eq!(parsed("a\tb\nc\td\n"), [["a", "b"], ["c", "d"]]);
        assert_eq!(parsed("a\r\nb\r\n"), [["a"], ["b"]]);
        assert_eq!(parsed("a\t\n\tb"), [vec!["a", ""], vec!["", "b"]]);
        assert_eq!(parsed("\n"), Vec::<Vec<&str>>::new());
        assert_eq!(parsed("\n\n"), [[""], [""]]);
    }

    #[test]
    fn quoted_cells_hold_tabs_breaks_and_quotes() {
        assert_eq!(parsed("\"a\tb\"\tc"), [["a\tb", "c"]]);
        assert_eq!(
            parsed("\"two\nlines\"\n\"say \"\"hi\"\"\""),
            [["two\nlines"], ["say \"hi\""]]
        );
        assert_eq!(
            parsed("x\"y\""),
            [["x\"y\""]],
            "quotes inside a cell are kept"
        );
        assert_eq!(parsed("\"open"), [["open"]]);
        assert_eq!(parsed("\"a\"b"), [["ab"]]);
        assert_eq!(parsed("a\rb"), [["a\rb"]]);
    }

    #[test]
    fn what_is_copied_is_pasted_back() {
        let rows: &[&[&str]] = &[&["a\tb", "\"q\""], &["line\nbreak", ""]];
        assert_eq!(parsed(&tsv(rows)), rows);
    }
}
