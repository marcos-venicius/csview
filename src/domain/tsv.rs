//! Cells copied as TSV (FR-44), which Google Sheets and `LibreOffice` paste
//! as cells: a tab between cells and a line break between rows. A cell that
//! holds a tab, a line break or a quote is put in quotes, its quotes doubled,
//! as both of them do when they copy.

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
}
