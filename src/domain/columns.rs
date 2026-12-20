//! Column names for columns the file does not name.

/// The spreadsheet-style name of the column at `index`: A, B, …, Z, AA, AB, …
#[must_use]
pub fn column_letters(index: usize) -> String {
    let mut letters = Vec::new();
    let mut rest = index + 1;
    while rest > 0 {
        let digit = (rest - 1) % 26;
        letters.push(b'A' + u8::try_from(digit).unwrap_or_default());
        rest = (rest - 1) / 26;
    }
    letters.reverse();
    String::from_utf8(letters).unwrap_or_default()
}

/// The titles of `count` columns: the header's names where it has one,
/// and the column's letters for any column the header does not name (a file
/// without a header, or rows longer than the header).
#[must_use]
pub fn column_titles(header: Option<&[String]>, count: usize) -> Vec<String> {
    let header = header.unwrap_or_default();
    (0..count.max(header.len()))
        .map(|index| {
            header
                .get(index)
                .cloned()
                .unwrap_or_else(|| column_letters(index))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_columns_like_a_spreadsheet() {
        let names: Vec<String> = [0, 1, 25, 26, 27, 51, 52, 701, 702, 18_277, 18_278]
            .into_iter()
            .map(column_letters)
            .collect();
        assert_eq!(
            names,
            [
                "A", "B", "Z", "AA", "AB", "AZ", "BA", "ZZ", "AAA", "ZZZ", "AAAA"
            ]
        );
    }

    fn names(values: &[&str]) -> Vec<String> {
        values.iter().map(|&value| value.to_owned()).collect()
    }

    #[test]
    fn titles_come_from_the_header() {
        let header = names(&["id", "name"]);
        assert_eq!(column_titles(Some(&header), 2), header);
    }

    #[test]
    fn columns_the_header_does_not_name_get_letters() {
        let header = names(&["id", "name"]);
        assert_eq!(
            column_titles(Some(&header), 4),
            names(&["id", "name", "C", "D"])
        );
        assert_eq!(column_titles(None, 3), names(&["A", "B", "C"]));
    }

    #[test]
    fn a_longer_header_is_kept_whole() {
        let header = names(&["a", "b", "c"]);
        assert_eq!(column_titles(Some(&header), 1), header);
        assert_eq!(column_titles(None, 0), Vec::<String>::new());
    }
}
