//! Working out a file's dialect from a sample of its first bytes.

use super::dialect::{Dialect, Encoding, UTF8_BOM};
use super::records::RecordReader;

/// How much of the start of the file the detection looks at.
pub const SAMPLE_LEN: usize = 1 << 20;
/// How many records the delimiter detection compares.
const SAMPLE_RECORDS: usize = 100;
/// The delimiters tried, in order of preference when several fit equally
/// well: a tab or a semicolon that splits every record the same way is more
/// telling than a comma, which also appears in Brazilian decimals.
pub const DELIMITERS: [u8; 4] = *b"\t;|,";
/// The delimiter assumed when none splits the records.
pub const DEFAULT_DELIMITER: u8 = b',';

/// Parts of the dialect given by the user, which detection must not change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Overrides {
    /// The delimiter to use.
    pub delimiter: Option<u8>,
    /// The encoding to use. For UTF-8 the byte order mark is still looked for.
    pub encoding: Option<Encoding>,
    /// Whether the first record is a header.
    pub has_header: Option<bool>,
}

/// Detects the dialect of `bytes`, the whole file, keeping what `overrides`
/// sets.
#[must_use]
pub fn detect(bytes: &[u8], overrides: &Overrides) -> Dialect {
    let sample = &bytes[..bytes.len().min(SAMPLE_LEN)];
    let has_bom = sample.starts_with(&UTF8_BOM);
    let encoding = match overrides.encoding {
        Some(Encoding::Utf8 { .. }) => Encoding::Utf8 { bom: has_bom },
        Some(Encoding::Windows1252) => Encoding::Windows1252,
        None => detect_encoding(sample),
    };
    let data = &sample[encoding.preamble_len()..];
    let whole_file = sample.len() == bytes.len();
    let delimiter = overrides
        .delimiter
        .unwrap_or_else(|| detect_delimiter(data, whole_file));
    let has_header = overrides.has_header.unwrap_or_else(|| {
        let mut reader = RecordReader::new(data, 0, delimiter);
        reader.read().is_some() && looks_like_header(&reader.decode(encoding))
    });
    Dialect {
        delimiter,
        encoding,
        has_header,
    }
}

/// UTF-8 when the sample has a byte order mark or is valid UTF-8 (a sequence
/// cut off at the end of the sample is allowed); Windows-1252 otherwise.
#[must_use]
pub fn detect_encoding(sample: &[u8]) -> Encoding {
    if sample.starts_with(&UTF8_BOM) {
        return Encoding::Utf8 { bom: true };
    }
    match std::str::from_utf8(sample) {
        Ok(_) => Encoding::Utf8 { bom: false },
        Err(error) if error.error_len().is_none() => Encoding::Utf8 { bom: false },
        Err(_) => Encoding::Windows1252,
    }
}

/// The delimiter that splits most of the sample's first records into the
/// same number of fields, at least two. `whole_file` tells whether the sample
/// is the whole file; when it is not, its last record may be cut off and is
/// left out.
#[must_use]
pub fn detect_delimiter(sample: &[u8], whole_file: bool) -> u8 {
    let mut best = DEFAULT_DELIMITER;
    let mut best_agreeing = 0;
    for delimiter in DELIMITERS {
        let mut reader = RecordReader::new(sample, 0, delimiter);
        let counts: Vec<usize> = std::iter::from_fn(|| reader.skip())
            .filter(|span| whole_file || span.end < sample.len())
            .take(SAMPLE_RECORDS)
            .map(|span| span.fields)
            .collect();
        let (fields, agreeing) = most_common(&counts);
        if fields >= 2 && agreeing > best_agreeing {
            best = delimiter;
            best_agreeing = agreeing;
        }
    }
    best
}

/// The most common value and how often it occurs; the larger value wins a
/// tie. `(0, 0)` for no values.
fn most_common(values: &[usize]) -> (usize, usize) {
    values
        .iter()
        .map(|&value| {
            (
                values.iter().filter(|&&other| other == value).count(),
                value,
            )
        })
        .max()
        .map_or((0, 0), |(count, value)| (value, count))
}

/// Whether a first record reads as column names: no empty cell, no two cells
/// alike, and no cell that looks like data (digits and no letters, as in
/// numbers and dates).
#[must_use]
pub fn looks_like_header(cells: &[String]) -> bool {
    let names: Vec<String> = cells
        .iter()
        .map(|cell| cell.trim().to_lowercase())
        .collect();
    !names.is_empty()
        && names.iter().all(|name| !name.is_empty())
        && names
            .iter()
            .enumerate()
            .all(|(i, name)| !names[..i].contains(name))
        && !names.iter().any(|name| looks_like_data(name))
}

fn looks_like_data(cell: &str) -> bool {
    cell.chars().any(|c| c.is_ascii_digit()) && !cell.chars().any(char::is_alphabetic)
}

/// The share of control characters above which a sample is taken for
/// binary data rather than text: one in a hundred bytes.
const MAX_CONTROL_SHARE: usize = 100;

/// Whether `sample`, the start of a file, holds binary data rather than text
/// (FR-20): it has a NUL byte, which no CSV in a supported encoding has, or
/// more than one byte in a hundred is a control character other than tab,
/// line feed, form feed, carriage return and escape.
#[must_use]
pub fn looks_binary(sample: &[u8]) -> bool {
    let controls = sample
        .iter()
        .filter(|&&byte| {
            (byte < 0x20 && !matches!(byte, b'\t' | b'\n' | 0x0c | b'\r' | 0x1b)) || byte == 0x7f
        })
        .count();
    sample.contains(&0) || controls * MAX_CONTROL_SHARE > sample.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const UTF8: Encoding = Encoding::Utf8 { bom: false };

    fn cells(names: &[&str]) -> Vec<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    // --- encoding ---

    #[test]
    fn a_bom_means_utf8() {
        assert_eq!(
            detect_encoding(b"\xEF\xBB\xBFa,b"),
            Encoding::Utf8 { bom: true }
        );
    }

    #[test]
    fn valid_utf8_is_utf8() {
        assert_eq!(detect_encoding("ação,é".as_bytes()), UTF8);
        assert_eq!(detect_encoding(b""), UTF8);
    }

    #[test]
    fn a_sequence_cut_off_at_the_end_is_still_utf8() {
        let bytes = "aé".as_bytes();
        assert_eq!(detect_encoding(&bytes[..bytes.len() - 1]), UTF8);
    }

    #[test]
    fn invalid_utf8_is_windows_1252() {
        assert_eq!(detect_encoding(b"S\xE3o Paulo"), Encoding::Windows1252);
        assert_eq!(detect_encoding(b"\xE3o, mais texto"), Encoding::Windows1252);
    }

    // --- delimiter ---

    #[test]
    fn finds_each_delimiter() {
        for delimiter in DELIMITERS {
            let d = char::from(delimiter);
            let sample = format!("a{d}b{d}c\n1{d}2{d}3\n4{d}5{d}6\n");
            assert_eq!(
                detect_delimiter(sample.as_bytes(), true),
                delimiter,
                "{d:?}"
            );
        }
    }

    #[test]
    fn prefers_semicolon_over_decimal_commas() {
        assert_eq!(detect_delimiter(b"x;y\n1,5;2,5\n3,5;4,5\n", true), b';');
    }

    #[test]
    fn prefers_tab_over_commas_and_semicolons() {
        assert_eq!(detect_delimiter(b"a;b,c\td\ne;f,g\th\n", true), b'\t');
    }

    #[test]
    fn prefers_the_delimiter_most_records_agree_on() {
        // Commas split all four records in two; semicolons only two of them.
        let sample = b"a,b;c\nd,e;f\ng,h\ni,j\n";
        assert_eq!(detect_delimiter(sample, true), b',');
    }

    #[test]
    fn ignores_delimiters_inside_quotes() {
        let sample = b"name,city\n\"Ana\",\"Rio; RJ\"\n\"Bia\",\"Recife; PE\"\n";
        assert_eq!(detect_delimiter(sample, true), b',');
    }

    #[test]
    fn needs_two_fields() {
        assert_eq!(
            detect_delimiter(b"just one column\nsecond\n", true),
            DEFAULT_DELIMITER
        );
        assert_eq!(detect_delimiter(b"", true), DEFAULT_DELIMITER);
    }

    #[test]
    fn a_single_record_is_enough() {
        assert_eq!(detect_delimiter(b"a|b", true), b'|');
    }

    #[test]
    fn leaves_out_a_record_cut_off_by_the_sample() {
        // Cut off, the last record has three tab-separated fields, as many as
        // the first; whole, it would have one.
        let sample = b"a\tb\tc\n1;2\n3;4\nx\ty\tz";
        assert_eq!(detect_delimiter(sample, true), b'\t');
        assert_eq!(detect_delimiter(sample, false), b';');
    }

    #[test]
    fn compares_only_the_first_records() {
        let mut sample = String::new();
        for _ in 0..SAMPLE_RECORDS {
            sample.push_str("a;b\n");
        }
        for _ in 0..SAMPLE_RECORDS * 2 {
            sample.push_str("a,b\n");
        }
        assert_eq!(detect_delimiter(sample.as_bytes(), true), b';');
    }

    #[test]
    fn most_common_prefers_frequency_then_size() {
        assert_eq!(most_common(&[]), (0, 0));
        assert_eq!(most_common(&[2, 3, 3, 2, 3]), (3, 3));
        assert_eq!(most_common(&[2, 4, 4, 2]), (4, 2));
        assert_eq!(most_common(&[4, 2, 2, 4]), (4, 2));
    }

    // --- header ---

    #[test]
    fn names_make_a_header() {
        assert!(looks_like_header(&cells(&[
            "id",
            "name",
            "São Paulo",
            "total 2024"
        ])));
    }

    #[test]
    fn a_header_needs_cells() {
        assert!(!looks_like_header(&[]));
    }

    #[test]
    fn an_empty_cell_is_not_a_name() {
        assert!(!looks_like_header(&cells(&["id", "", "name"])));
        assert!(!looks_like_header(&cells(&["id", "  "])));
    }

    #[test]
    fn repeated_names_are_not_a_header() {
        assert!(!looks_like_header(&cells(&["name", "city", "name"])));
        assert!(!looks_like_header(&cells(&["Name", " name "])));
    }

    #[test]
    fn data_is_not_a_header() {
        for data in [
            "42",
            "1.234,56",
            "-3",
            "2024-01-31",
            "12:30",
            "(11) 9999-0000",
        ] {
            assert!(!looks_like_header(&cells(&["id", data])), "{data}");
        }
    }

    #[test]
    fn text_without_digits_is_a_name() {
        assert!(looks_like_header(&cells(&["-", "n/a", "ação"])));
    }

    // --- whole detection ---

    #[test]
    fn detects_a_whole_dialect() {
        let bytes = b"\xEF\xBB\xBFnome;cidade\nAna;Rio\nBia;Recife\n";
        assert_eq!(
            detect(bytes, &Overrides::default()),
            Dialect {
                delimiter: b';',
                encoding: Encoding::Utf8 { bom: true },
                has_header: true
            }
        );
    }

    #[test]
    fn detects_no_header_in_data() {
        let dialect = detect(b"1,2\n3,4\n", &Overrides::default());
        assert!(!dialect.has_header);
        assert_eq!(dialect.delimiter, b',');
    }

    #[test]
    fn an_empty_file_has_no_header() {
        let dialect = detect(b"", &Overrides::default());
        assert_eq!(
            dialect,
            Dialect {
                delimiter: DEFAULT_DELIMITER,
                encoding: UTF8,
                has_header: false
            }
        );
    }

    #[test]
    fn decodes_the_header_with_the_detected_encoding() {
        // Decoded as UTF-8, both cells would become U+FFFD and look alike.
        let dialect = detect(b"\xE3,\xE9\n1,2\n", &Overrides::default());
        assert_eq!(dialect.encoding, Encoding::Windows1252);
        assert!(dialect.has_header);
    }

    #[test]
    fn the_header_is_read_after_the_bom() {
        // With the BOM taken as part of the first cell, the two cells would
        // differ and pass for names.
        let dialect = detect(b"\xEF\xBB\xBFa,a\nb,c\n", &Overrides::default());
        assert!(!dialect.has_header);
    }

    #[test]
    fn keeps_the_overrides() {
        let overrides = Overrides {
            delimiter: Some(b'|'),
            encoding: Some(Encoding::Windows1252),
            has_header: Some(false),
        };
        assert_eq!(
            detect(b"a,b\nc,d\n", &overrides),
            Dialect {
                delimiter: b'|',
                encoding: Encoding::Windows1252,
                has_header: false
            }
        );
    }

    #[test]
    fn a_utf8_override_still_finds_the_bom() {
        let overrides = Overrides {
            encoding: Some(Encoding::Utf8 { bom: false }),
            ..Overrides::default()
        };
        let with_bom = detect(b"\xEF\xBB\xBFa,b\n", &overrides);
        assert_eq!(with_bom.encoding, Encoding::Utf8 { bom: true });
        let overrides = Overrides {
            encoding: Some(Encoding::Utf8 { bom: true }),
            ..Overrides::default()
        };
        let without = detect(b"a\xE3,b\n", &overrides);
        assert_eq!(without.encoding, UTF8);
    }

    #[test]
    fn a_header_override_wins_over_the_data() {
        let overrides = Overrides {
            has_header: Some(true),
            ..Overrides::default()
        };
        assert!(detect(b"1,2\n3,4\n", &overrides).has_header);
    }

    #[test]
    fn looks_only_at_the_sample() {
        let mut bytes = "a,b\n".repeat(SAMPLE_LEN / 4).into_bytes();
        bytes.extend_from_slice(b"\xE3;\xE3;\xE3\n".repeat(1000).as_slice());
        let dialect = detect(&bytes, &Overrides::default());
        assert_eq!(dialect.encoding, UTF8);
        assert_eq!(dialect.delimiter, b',');
    }

    #[test]
    fn a_sample_cut_inside_a_record_is_not_the_whole_file() {
        // The sample ends inside the second record. Counted in, its three
        // tab-separated fields would tie with the first record's two
        // semicolon-separated ones, and the tab would win.
        let mut bytes = b"a;b\nx\ty\tz".to_vec();
        bytes.extend_from_slice(format!("{};w\n", "q".repeat(SAMPLE_LEN)).as_bytes());
        let dialect = detect(&bytes, &Overrides::default());
        assert_eq!(dialect.delimiter, b';');
    }

    // --- binary data ---

    #[test]
    fn text_is_not_binary() {
        assert!(!looks_binary(b""));
        assert!(!looks_binary(b"id,name\r\n1,Ana\tB\n"));
        assert!(!looks_binary("nome;cidade\nJoão;Belém\n".as_bytes()));
        assert!(!looks_binary(b"caf\xe9,a\x0c\x1b[0m\n"));
    }

    #[test]
    fn a_nul_byte_is_binary() {
        assert!(looks_binary(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"));
        assert!(looks_binary(
            &[b'a'; 1000].iter().copied().chain([0]).collect::<Vec<u8>>()
        ));
        // UTF-16 is not a supported encoding, and every ASCII letter in it
        // comes with a NUL.
        assert!(looks_binary(b"\xff\xfei\0d\0"));
    }

    #[test]
    fn more_than_one_control_byte_in_a_hundred_is_binary() {
        let mut sample = vec![b'a'; 99];
        sample.push(0x01);
        assert!(!looks_binary(&sample), "exactly one in a hundred");
        sample.pop();
        sample.pop();
        sample.push(0x01);
        assert!(looks_binary(&sample), "one in ninety-nine");
        for control in [0x01, 0x08, 0x0b, 0x0e, 0x1a, 0x1f, 0x7f] {
            assert!(looks_binary(&[b'a', control]), "{control:#x}");
        }
        for allowed in [b'\t', b'\n', 0x0c, b'\r', 0x1b, b' ', 0x80, 0xff] {
            assert!(!looks_binary(&[b'a', allowed]), "{allowed:#x}");
        }
    }
}
