//! Column types (FR-18): whether every value of a column is a number or a
//! date, and whether it is written the Brazilian or the American way.
//!
//! Values are looked at as raw bytes: numbers and dates are plain ASCII in
//! every encoding csview reads, so nothing needs decoding. Spaces and tabs
//! around a value are ignored. An empty value fits every type.

/// Which way a column writes its numbers or dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Convention {
    /// "1.234,56" and day/month/year.
    Brazilian,
    /// "1,234.56" and month/day/year.
    American,
    /// Every value reads either way, so the interface language decides.
    Either,
}

/// What a column holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnType {
    /// Anything: the column is not wholly numbers or dates.
    Text,
    /// Every value is a number.
    Number(Convention),
    /// Every value is a date, with or without a time of day.
    Date(Convention),
}

/// The thousands and decimal separators of a way of writing numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Separators {
    /// Between groups of three digits: optional.
    pub group: u8,
    /// Before the decimal part.
    pub decimal: u8,
}

/// "1.234,56".
pub const BRAZILIAN: Separators = Separators {
    group: b'.',
    decimal: b',',
};

/// "1,234.56".
pub const AMERICAN: Separators = Separators {
    group: b',',
    decimal: b'.',
};

/// Which comes first in a date written with slashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayOrder {
    /// 20/12/2024.
    DayFirst,
    /// 12/20/2024.
    MonthFirst,
}

/// A date and the time of day, as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DateTime {
    /// The year, four digits.
    pub year: u16,
    /// 1 to 12.
    pub month: u8,
    /// 1 to the month's last day.
    pub day: u8,
    /// Seconds since midnight; 0 when no time is written.
    pub seconds: u32,
}

/// `value` without the spaces and tabs around it.
pub(crate) fn trimmed(value: &[u8]) -> &[u8] {
    let blank = |byte: &u8| *byte == b' ' || *byte == b'\t';
    let start = value
        .iter()
        .position(|byte| !blank(byte))
        .unwrap_or(value.len());
    let end = value
        .iter()
        .rposition(|byte| !blank(byte))
        .map_or(start, |last| last + 1);
    &value[start..end]
}

/// How many ASCII digits `bytes` starts with.
fn digits(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count()
}

/// Whether `value` is a plain number written with `separators`: an optional
/// sign, the whole part, plain ("1234") or in groups of three ("1.234"), and
/// an optional decimal part ("1.234,5"). Currency, percentages and
/// scientific notation are not numbers.
#[must_use]
pub fn is_number(value: &[u8], separators: Separators) -> bool {
    let value = trimmed(value);
    let mut rest = match value.first() {
        Some(b'+' | b'-') => &value[1..],
        _ => value,
    };
    let lead = digits(rest);
    if lead == 0 {
        return false;
    }
    rest = &rest[lead..];
    if lead <= 3 {
        while rest.first() == Some(&separators.group) && digits(&rest[1..]) == 3 {
            rest = &rest[4..];
        }
    }
    if rest.first() == Some(&separators.decimal) {
        let fraction = digits(&rest[1..]);
        if fraction == 0 {
            return false;
        }
        rest = &rest[1 + fraction..];
    }
    rest.is_empty()
}

/// The value of `value`, when it is a number written with `separators`
/// (see [`is_number`]).
#[must_use]
pub fn number_value(value: &[u8], separators: Separators) -> Option<f64> {
    if !is_number(value, separators) {
        return None;
    }
    let plain: String = trimmed(value)
        .iter()
        .filter(|&&byte| byte != separators.group)
        .map(|&byte| {
            if byte == separators.decimal {
                '.'
            } else {
                char::from(byte)
            }
        })
        .collect();
    plain.parse().ok()
}

/// The number that the `len` digits at the start of `bytes` make, if they
/// are all digits.
fn number_at(bytes: &[u8], len: usize) -> Option<u32> {
    let part = bytes.get(..len)?;
    part.iter().try_fold(0, |total: u32, byte| {
        byte.is_ascii_digit()
            .then(|| total * 10 + u32::from(byte - b'0'))
    })
}

/// The number written at the start of `bytes` in one or two digits, and
/// how many digits it took.
fn short_number(bytes: &[u8]) -> Option<(u32, usize)> {
    let len = digits(bytes).min(3);
    matches!(len, 1 | 2).then(|| (number_at(bytes, len).unwrap_or_default(), len))
}

/// The last day of `month` in `year`, in the Gregorian calendar.
const fn month_days(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The seconds since midnight in a time of day, "14:30" or "14:30:05",
/// when that is all of `bytes`.
fn time_of_day(bytes: &[u8]) -> Option<u32> {
    let (hours, len) = short_number(bytes)?;
    let rest = &bytes[len..];
    if rest.first() != Some(&b':') {
        return None;
    }
    let minutes = number_at(&rest[1..], 2)?;
    let rest = &rest[3..];
    let seconds = match rest {
        [] => 0,
        [b':', tail @ ..] if tail.len() == 2 => number_at(tail, 2)?,
        _ => return None,
    };
    (hours < 24 && minutes < 60 && seconds < 60).then_some(hours * 3600 + minutes * 60 + seconds)
}

/// The date in `value`: "2024-12-20" (ISO), or "20/12/2024" read in
/// `order`, with the year in four digits, and optionally followed by a time
/// of day ("14:30" or "14:30:05") after a space, or after a "T" in ISO.
#[must_use]
pub fn date(value: &[u8], order: DayOrder) -> Option<DateTime> {
    let value = trimmed(value);
    let (year, month, day, rest) = if value.get(4) == Some(&b'-') {
        if value.get(7) != Some(&b'-') {
            return None;
        }
        let year = number_at(value, 4)?;
        let month = number_at(&value[5..], 2)?;
        let day = number_at(value.get(8..)?, 2)?;
        let rest = &value[10..];
        let rest = match rest {
            [b'T' | b' ', time @ ..] => Some(time),
            [] => None,
            _ => return None,
        };
        (year, month, day, rest)
    } else {
        let (first, len) = short_number(value)?;
        let value = value[len..].strip_prefix(b"/")?;
        let (second, len) = short_number(value)?;
        let value = value[len..].strip_prefix(b"/")?;
        let year = number_at(value, 4)?;
        let rest = match &value[4..] {
            [b' ', time @ ..] => Some(time),
            [] => None,
            _ => return None,
        };
        let (day, month) = match order {
            DayOrder::DayFirst => (first, second),
            DayOrder::MonthFirst => (second, first),
        };
        (year, month, day, rest)
    };
    if !(1..=12).contains(&month) || day == 0 || day > month_days(year, month) {
        return None;
    }
    let seconds = match rest {
        Some(time) => time_of_day(time)?,
        None => 0,
    };
    Some(DateTime {
        year: u16::try_from(year).ok()?,
        month: u8::try_from(month).ok()?,
        day: u8::try_from(day).ok()?,
        seconds,
    })
}

/// Which ways of writing a type every value seen so far fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ways {
    brazilian: bool,
    american: bool,
}

impl Ways {
    const BOTH: Self = Self {
        brazilian: true,
        american: true,
    };

    /// Keeps the ways the next value fits too. A way already ruled out is
    /// not checked again.
    fn keep(&mut self, brazilian: impl FnOnce() -> bool, american: impl FnOnce() -> bool) {
        self.brazilian = self.brazilian && brazilian();
        self.american = self.american && american();
    }

    const fn convention(self) -> Option<Convention> {
        match (self.brazilian, self.american) {
            (true, true) => Some(Convention::Either),
            (true, false) => Some(Convention::Brazilian),
            (false, true) => Some(Convention::American),
            (false, false) => None,
        }
    }
}

/// What one column could still be, after the values seen so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Candidates {
    /// Some value was not empty.
    seen: bool,
    number: Ways,
    date: Ways,
}

impl Candidates {
    const NEW: Self = Self {
        seen: false,
        number: Ways::BOTH,
        date: Ways::BOTH,
    };

    fn observe(&mut self, value: &[u8]) {
        if trimmed(value).is_empty() {
            return;
        }
        self.seen = true;
        self.number.keep(
            || is_number(value, BRAZILIAN),
            || is_number(value, AMERICAN),
        );
        self.date.keep(
            || date(value, DayOrder::DayFirst).is_some(),
            || date(value, DayOrder::MonthFirst).is_some(),
        );
    }

    fn column_type(self) -> ColumnType {
        if !self.seen {
            return ColumnType::Text;
        }
        if let Some(convention) = self.number.convention() {
            return ColumnType::Number(convention);
        }
        self.date
            .convention()
            .map_or(ColumnType::Text, ColumnType::Date)
    }
}

/// The types of a file's columns, worked out a record at a time.
#[derive(Debug, Clone, Default)]
pub struct TypeGuess {
    columns: Vec<Candidates>,
}

impl TypeGuess {
    /// A guess that has seen no record yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes one record's fields into account. A record shorter than others
    /// leaves the missing cells empty, which fit every type.
    pub fn observe<'a>(&mut self, fields: impl IntoIterator<Item = &'a [u8]>) {
        for (column, value) in fields.into_iter().enumerate() {
            if column == self.columns.len() {
                self.columns.push(Candidates::NEW);
            }
            self.columns[column].observe(value);
        }
    }

    /// The type of each column seen so far.
    #[must_use]
    pub fn types(&self) -> Vec<ColumnType> {
        self.columns
            .iter()
            .map(|candidates| candidates.column_type())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(value: &str) -> (bool, bool) {
        (
            is_number(value.as_bytes(), BRAZILIAN),
            is_number(value.as_bytes(), AMERICAN),
        )
    }

    #[test]
    fn plain_numbers_read_both_ways() {
        for value in [
            "0",
            "7",
            "1234",
            "-12",
            "+3",
            "007",
            "123456789",
            " 42 ",
            "\t5",
        ] {
            assert_eq!(number(value), (true, true), "{value}");
        }
    }

    #[test]
    fn separators_tell_the_way_apart() {
        assert_eq!(number("1.234,56"), (true, false));
        assert_eq!(number("1,234.56"), (false, true));
        assert_eq!(number("0,5"), (true, false));
        assert_eq!(number("12.5"), (false, true));
        assert_eq!(number("1.234.567"), (true, false));
        assert_eq!(number("1,234,567.5"), (false, true));
        assert_eq!(number("-1.234,5"), (true, false));
        assert_eq!(number("999,999"), (true, true));
        // Three digits after one separator read either way.
        assert_eq!(number("1.234"), (true, true));
        assert_eq!(number("1,234"), (true, true));
    }

    #[test]
    fn what_is_not_a_number() {
        for value in [
            "",
            " ",
            "-",
            "+",
            "abc",
            "1a",
            "R$ 10,00",
            "15%",
            "1e5",
            "1.",
            "1,",
            ",5",
            ".5",
            "--1",
            "1 000",
            "1.23.456",
            "1234.567,8",
            "12,34,567",
            "1.234,5.6",
            "1,2,3",
            "1..234",
            "١٢",
            "1-2",
        ] {
            assert_eq!(number(value), (false, false), "{value:?}");
        }
    }

    #[test]
    fn groups_hold_three_digits_after_one_to_three() {
        assert_eq!(number("12.345"), (true, true));
        assert_eq!(number("123.456"), (true, true));
        assert_eq!(number("1234.567"), (false, true));
        assert_eq!(number("1.23"), (false, true));
        assert_eq!(number("1.2345,6"), (false, false));
        assert_eq!(number("1.2345"), (false, true));
    }

    #[test]
    fn number_values() {
        let value = |text: &str, separators| number_value(text.as_bytes(), separators);
        assert_eq!(value("1.234,56", BRAZILIAN), Some(1234.56));
        assert_eq!(value("1,234.56", AMERICAN), Some(1234.56));
        assert_eq!(value("1.234", BRAZILIAN), Some(1234.0));
        assert_eq!(value("1.234", AMERICAN), Some(1.234));
        assert_eq!(value(" -0,5 ", BRAZILIAN), Some(-0.5));
        assert_eq!(value("+7", AMERICAN), Some(7.0));
        assert_eq!(value("1.234.567,8", BRAZILIAN), Some(1_234_567.8));
        assert_eq!(value("1,5", AMERICAN), None);
        assert_eq!(value("abc", BRAZILIAN), None);
    }

    fn day_first(value: &str) -> Option<DateTime> {
        date(value.as_bytes(), DayOrder::DayFirst)
    }

    fn month_first(value: &str) -> Option<DateTime> {
        date(value.as_bytes(), DayOrder::MonthFirst)
    }

    const fn at(year: u16, month: u8, day: u8, seconds: u32) -> DateTime {
        DateTime {
            year,
            month,
            day,
            seconds,
        }
    }

    #[test]
    fn iso_dates() {
        assert_eq!(day_first("2024-12-20"), Some(at(2024, 12, 20, 0)));
        assert_eq!(month_first("2024-12-20"), Some(at(2024, 12, 20, 0)));
        assert_eq!(
            day_first("2024-12-20T14:30"),
            Some(at(2024, 12, 20, 52_200))
        );
        assert_eq!(
            day_first("2024-12-20 14:30:05"),
            Some(at(2024, 12, 20, 52_205))
        );
        assert_eq!(day_first(" 2024-01-01 "), Some(at(2024, 1, 1, 0)));
        assert_eq!(day_first("2024-02-29"), Some(at(2024, 2, 29, 0)));
    }

    #[test]
    fn slashed_dates_follow_the_order() {
        assert_eq!(day_first("20/12/2024"), Some(at(2024, 12, 20, 0)));
        assert_eq!(month_first("20/12/2024"), None);
        assert_eq!(month_first("12/20/2024"), Some(at(2024, 12, 20, 0)));
        assert_eq!(day_first("01/02/2024"), Some(at(2024, 2, 1, 0)));
        assert_eq!(month_first("01/02/2024"), Some(at(2024, 1, 2, 0)));
        assert_eq!(day_first("1/2/2024"), Some(at(2024, 2, 1, 0)));
        assert_eq!(day_first("20/12/2024 9:05"), Some(at(2024, 12, 20, 32_700)));
        assert_eq!(
            day_first("20/12/2024 23:59:59"),
            Some(at(2024, 12, 20, 86_399))
        );
        assert_eq!(day_first("31/01/2024"), Some(at(2024, 1, 31, 0)));
        assert_eq!(day_first("30/04/2024"), Some(at(2024, 4, 30, 0)));
    }

    #[test]
    fn the_calendar_is_kept() {
        assert_eq!(day_first("29/02/2023"), None);
        assert_eq!(day_first("29/02/2024"), Some(at(2024, 2, 29, 0)));
        assert_eq!(day_first("29/02/1900"), None);
        assert_eq!(day_first("29/02/2000"), Some(at(2000, 2, 29, 0)));
        assert_eq!(day_first("28/02/2023"), Some(at(2023, 2, 28, 0)));
        for value in [
            "31/04/2024",
            "31/06/2024",
            "31/09/2024",
            "31/11/2024",
            "32/01/2024",
            "00/01/2024",
            "01/00/2024",
            "01/13/2024",
            "2024-13-01",
            "2024-00-10",
            "2024-04-31",
        ] {
            assert_eq!(day_first(value), None, "{value}");
        }
        assert_eq!(day_first("31/12/2024"), Some(at(2024, 12, 31, 0)));
        assert_eq!(day_first("31/03/2024"), Some(at(2024, 3, 31, 0)));
    }

    #[test]
    fn what_is_not_a_date() {
        for value in [
            "",
            "2024",
            "2024-12",
            "2024-1-20",
            "2024-12-1",
            "24-12-20",
            "2024/12/20",
            "20/12/24",
            "20.12.2024",
            "20-12-2024",
            "20/12/2024T14:30",
            "2024-12-20X",
            "2024-12-20T",
            "2024-12-20 24:00",
            "2024-12-20 12:60",
            "2024-12-20 12:30:60",
            "2024-12-20 12",
            "2024-12-20 12:3",
            "2024-12-20 123:30",
            "2024-12-20 12:30:5",
            "2024-12-20 12:30:055",
            "2024-12-20 12:30-05",
            "20/12/20245",
            "123/12/2024",
            "20/123/2024",
            "/12/2024",
            "20//2024",
            "20/12/",
            "14:30",
            "a/b/cdef",
            "2024x12-20",
            "2024-12x20",
            "20/12x2024",
            "20x12/2024",
            "2024-12-20 12:30:",
            "2024-12-20 :30",
        ] {
            assert_eq!(day_first(value), None, "{value:?}");
        }
        // Spaces around the value are not part of it, but the time needs one.
        assert_eq!(day_first("2024-12-20 \t"), Some(at(2024, 12, 20, 0)));
    }

    fn guess(rows: &[&[&str]]) -> Vec<ColumnType> {
        let mut guess = TypeGuess::new();
        for row in rows {
            guess.observe(row.iter().map(|value| value.as_bytes()));
        }
        guess.types()
    }

    #[test]
    fn every_value_decides_the_column() {
        use Convention::{American, Brazilian, Either};
        let types = guess(&[
            &[
                "1",
                "1,5",
                "1.5",
                "1.234",
                "x",
                "20/12/2024",
                "01/02/2024",
                "12/20/2024",
                "2024-12-20",
                "",
            ],
            &[
                "2",
                "2",
                "2",
                "2.345",
                "3",
                "01/02/2024",
                "03/04/2024",
                "01/02/2024",
                "20/12/2024",
                "",
            ],
            &["", "", "", "", "", "", "", "", "", ""],
        ]);
        assert_eq!(
            types,
            [
                ColumnType::Number(Either),
                ColumnType::Number(Brazilian),
                ColumnType::Number(American),
                ColumnType::Number(Either),
                ColumnType::Text,
                ColumnType::Date(Brazilian),
                ColumnType::Date(Either),
                ColumnType::Date(American),
                ColumnType::Date(Brazilian),
                ColumnType::Text,
            ]
        );
    }

    #[test]
    fn one_value_out_of_place_makes_text() {
        assert_eq!(
            guess(&[&["1"], &["2"], &["N/A"], &["4"]]),
            [ColumnType::Text]
        );
        assert_eq!(guess(&[&["1,5"], &["1.5"]]), [ColumnType::Text]);
        assert_eq!(
            guess(&[&["2024-12-20"], &["1"]]),
            [ColumnType::Text],
            "numbers and dates together are text"
        );
        assert_eq!(guess(&[&["1"], &["2024-12-20"]]), [ColumnType::Text]);
        // Once text, a column stays text.
        assert_eq!(guess(&[&["x"], &["1"], &["2"]]), [ColumnType::Text]);
        assert_eq!(
            guess(&[&["x"], &["2024-12-20"], &["01/02/2024"]]),
            [ColumnType::Text]
        );
    }

    #[test]
    fn short_and_long_records() {
        let types = guess(&[&["1"], &["2", "2024-12-20"], &["3", "", "a"], &[]]);
        assert_eq!(
            types,
            [
                ColumnType::Number(Convention::Either),
                ColumnType::Date(Convention::Either),
                ColumnType::Text,
            ]
        );
        assert_eq!(guess(&[]), []);
        assert_eq!(guess(&[&[" "]]), [ColumnType::Text]);
    }

    #[test]
    fn non_ascii_bytes_are_text() {
        let mut guess = TypeGuess::new();
        guess.observe([b"\xe912".as_slice()]);
        assert_eq!(guess.types(), [ColumnType::Text]);
    }
}
