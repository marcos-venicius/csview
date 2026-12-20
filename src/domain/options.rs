//! Columns with fixed options: a few values, each used again and again, as a
//! status, a state or a category. Whether a column has them does not depend
//! on its type: a column of numbers can have fixed options too.

use std::collections::HashSet;
use std::hash::{BuildHasherDefault, Hasher};

use super::dialect::Encoding;
use super::types::trimmed;

/// The most distinct values a column with fixed options has.
pub const MAX_OPTIONS: usize = 50;

/// How many times more filled cells than distinct values a column with
/// fixed options has, so that a short column of names, all different, is
/// not taken for one.
pub const MIN_REPEATS: usize = 10;

/// The distinct values of one column, while there are few enough.
#[derive(Debug, Clone, Default)]
struct Distinct {
    /// `None` once the column has more than [`MAX_OPTIONS`] values.
    values: Option<HashSet<Box<[u8]>, BuildHasherDefault<Fnv>>>,
    /// The cells that are not blank.
    filled: usize,
}

impl Distinct {
    fn new() -> Self {
        Self {
            values: Some(HashSet::default()),
            filled: 0,
        }
    }

    fn observe(&mut self, value: &[u8]) {
        // A column past the limit has no options, however filled it is.
        let Some(values) = &mut self.values else {
            return;
        };
        if trimmed(value).is_empty() {
            return;
        }
        self.filled += 1;
        if !values.contains(value) {
            if values.len() == MAX_OPTIONS {
                self.values = None;
                return;
            }
            values.insert(value.into());
        }
    }

    fn options(&self, encoding: Encoding) -> Option<Vec<String>> {
        let values = self.values.as_ref()?;
        if values.is_empty() || self.filled < values.len() * MIN_REPEATS {
            return None;
        }
        let mut sorted: Vec<&[u8]> = values.iter().map(AsRef::as_ref).collect();
        sorted.sort_unstable();
        Some(
            sorted
                .into_iter()
                .map(|value| encoding.decode(value))
                .collect(),
        )
    }
}

/// FNV-1a: for the short values of a column with options, several times
/// faster than the standard library's hasher, whose resistance to chosen
/// collisions buys nothing for a set capped at [`MAX_OPTIONS`] values.
#[derive(Debug, Clone, Copy)]
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// The fixed options of a file's columns, worked out a record at a time.
#[derive(Debug, Clone, Default)]
pub struct OptionGuess {
    columns: Vec<Distinct>,
}

impl OptionGuess {
    /// A guess that has seen no record yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes one record's fields into account. Blank cells are no option.
    pub fn observe<'a>(&mut self, fields: impl IntoIterator<Item = &'a [u8]>) {
        for (column, value) in fields.into_iter().enumerate() {
            if column == self.columns.len() {
                self.columns.push(Distinct::new());
            }
            self.columns[column].observe(value);
        }
    }

    /// Each column's options, decoded and in byte order, or `None` for a
    /// column without fixed options.
    #[must_use]
    pub fn options(&self, encoding: Encoding) -> Vec<Option<Vec<String>>> {
        self.columns
            .iter()
            .map(|column| column.options(encoding))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UTF8: Encoding = Encoding::Utf8 { bom: false };

    /// The options of one column that holds `values`, each `times` times.
    fn options_of(values: &[&str], times: usize) -> Option<Vec<String>> {
        let mut guess = OptionGuess::new();
        for _ in 0..times {
            for value in values {
                guess.observe([value.as_bytes()]);
            }
        }
        guess.options(UTF8).remove(0)
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|&value| value.to_owned()).collect()
    }

    #[test]
    fn few_values_used_again_and_again() {
        assert_eq!(
            options_of(&["SP", "RJ", "MG"], 10),
            Some(strings(&["MG", "RJ", "SP"]))
        );
        assert_eq!(options_of(&["sim"], 10), Some(strings(&["sim"])));
        assert_eq!(
            options_of(&["1", "2", "3"], 10),
            Some(strings(&["1", "2", "3"]))
        );
    }

    #[test]
    fn each_value_must_be_used_ten_times_on_average() {
        assert_eq!(options_of(&["a", "b"], 9), None);
        assert_eq!(options_of(&["a", "b"], 10), Some(strings(&["a", "b"])));
        // 19 filled cells for 2 values: one short.
        let mut guess = OptionGuess::new();
        for _ in 0..9 {
            guess.observe([b"a".as_slice()]);
            guess.observe([b"b".as_slice()]);
        }
        guess.observe([b"a".as_slice()]);
        assert_eq!(guess.options(UTF8), [None]);
        guess.observe([b"b".as_slice()]);
        assert_eq!(guess.options(UTF8), [Some(strings(&["a", "b"]))]);
    }

    #[test]
    fn at_most_fifty_values() {
        let names: Vec<String> = (0..=MAX_OPTIONS).map(|i| format!("v{i:02}")).collect();
        let fifty: Vec<&str> = names[..MAX_OPTIONS].iter().map(String::as_str).collect();
        assert_eq!(
            options_of(&fifty, 10).map(|options| options.len()),
            Some(MAX_OPTIONS)
        );
        let more: Vec<&str> = names.iter().map(String::as_str).collect();
        assert_eq!(options_of(&more, 10), None);
        // A value seen again does not count twice against the limit.
        let mut guess = OptionGuess::new();
        for _ in 0..20 {
            for value in &fifty {
                guess.observe([value.as_bytes()]);
            }
        }
        assert_eq!(
            guess.options(UTF8)[0].as_ref().map(Vec::len),
            Some(MAX_OPTIONS)
        );
    }

    #[test]
    fn blank_cells_are_no_option() {
        let mut guess = OptionGuess::new();
        for _ in 0..10 {
            guess.observe([b"x".as_slice(), b"".as_slice()]);
            guess.observe([b"".as_slice(), b" ".as_slice()]);
            guess.observe([b" \t".as_slice()]);
        }
        assert_eq!(guess.options(UTF8), [Some(strings(&["x"])), None]);
    }

    #[test]
    fn values_are_kept_as_written() {
        let options = options_of(&["SP", "sp", "SP "], 10);
        assert_eq!(options, Some(strings(&["SP", "SP ", "sp"])));
    }

    #[test]
    fn options_are_decoded() {
        let mut guess = OptionGuess::new();
        for _ in 0..10 {
            guess.observe([b"S\xe3o Paulo".as_slice()]);
        }
        assert_eq!(
            guess.options(Encoding::Windows1252),
            [Some(strings(&["São Paulo"]))]
        );
    }

    #[test]
    fn fnv_1a_reference_values() {
        let hash = |bytes: &[u8]| {
            let mut fnv = Fnv::default();
            fnv.write(bytes);
            fnv.finish()
        };
        assert_eq!(hash(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(hash(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(hash(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn short_and_long_records() {
        let mut guess = OptionGuess::new();
        for _ in 0..10 {
            guess.observe([b"a".as_slice()]);
            guess.observe([b"a".as_slice(), b"b".as_slice()]);
        }
        assert_eq!(
            guess.options(UTF8),
            [Some(strings(&["a"])), Some(strings(&["b"]))]
        );
        assert_eq!(OptionGuess::new().options(UTF8), []);
    }
}
