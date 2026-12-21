//! Column filters (FR-21 to FR-23): what a row must hold to be shown.
//!
//! A filter is one rule on one column: a condition, or a set of values to
//! keep. A row is shown when it passes the filters of every column (AND).
//! Text is compared ignoring case and accents unless a filter says
//! otherwise; numbers and dates are compared as such, and a cell that is
//! blank or not of the type never passes a number or date condition.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashSet;

use regex::{Regex, RegexBuilder};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::dialect::Encoding;
use super::types::{DateTime, DayOrder, Separators, date, number_value, trimmed};

/// How a text condition compares the cell with its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTest {
    /// The cell holds the text somewhere.
    Contains,
    /// The cell does not hold the text anywhere.
    NotContains,
    /// The cell is the text.
    Equals,
    /// The cell is anything but the text.
    NotEquals,
    /// The cell starts with the text.
    StartsWith,
    /// The cell ends with the text.
    EndsWith,
}

/// How a number or a date compares with a bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// `>`
    Greater,
    /// `<`
    Less,
    /// `≥`
    AtLeast,
    /// `≤`
    AtMost,
    /// `=`
    Equal,
    /// `≠`
    NotEqual,
}

impl Order {
    /// Whether a value that compares with the bound as `ordering` passes.
    const fn admits(self, ordering: Ordering) -> bool {
        match self {
            Self::Greater => ordering.is_gt(),
            Self::Less => ordering.is_lt(),
            Self::AtLeast => ordering.is_ge(),
            Self::AtMost => ordering.is_le(),
            Self::Equal => ordering.is_eq(),
            Self::NotEqual => ordering.is_ne(),
        }
    }
}

/// A comparison of a number or a date with one bound, or two.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Comparison<T> {
    /// With one bound.
    Order(Order, T),
    /// From the first bound to the second, both included.
    Between(T, T),
}

impl<T: Copy> Comparison<T> {
    /// Whether a value passes, `compare` telling how it compares with a bound.
    fn admits(self, compare: impl Fn(T) -> Ordering) -> bool {
        match self {
            Self::Order(order, bound) => order.admits(compare(bound)),
            Self::Between(low, high) => compare(low).is_ge() && compare(high).is_le(),
        }
    }
}

/// A date that a date condition compares with. Written without a time, it
/// stands for its whole day: "= 20/12/2024" finds every time of that day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateBound {
    /// The date, and the time if written.
    pub at: DateTime,
    /// Whether a time was written.
    pub with_time: bool,
}

impl DateBound {
    /// How `value` compares with this bound.
    fn compare(self, value: DateTime) -> Ordering {
        if self.with_time {
            value.cmp(&self.at)
        } else {
            let day = |at: DateTime| (at.year, at.month, at.day);
            day(value).cmp(&day(self.at))
        }
    }
}

/// What a column's cells must be.
#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    /// Keep the cells that are one of `values`, as written, and the blank
    /// ones when `blanks`.
    Values {
        /// The values to keep.
        values: HashSet<String>,
        /// Whether blank cells are kept.
        blanks: bool,
    },
    /// Compare the cell's text with `text`.
    Text {
        /// How.
        test: TextTest,
        /// With what.
        text: String,
        /// Whether case and accents count (FR-23).
        sensitive: bool,
    },
    /// The cell holds nothing but spaces.
    Empty,
    /// The cell holds something else than spaces.
    NotEmpty,
    /// The regular expression finds something in the cell.
    Regex {
        /// The expression.
        pattern: String,
        /// Whether case and accents count (FR-23).
        sensitive: bool,
    },
    /// The cell is a number, written with `separators`, that passes.
    Number {
        /// The comparison.
        comparison: Comparison<f64>,
        /// How the column writes numbers.
        separators: Separators,
    },
    /// The cell is a date, written in `order`, that passes.
    Date {
        /// The comparison.
        comparison: Comparison<DateBound>,
        /// How the column writes dates.
        order: DayOrder,
    },
}

/// One column's filter.
#[derive(Debug, Clone, PartialEq)]
pub struct Filter {
    /// The column, from 0.
    pub column: usize,
    /// What its cells must be.
    pub rule: Rule,
}

/// Why filters cannot be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterError {
    /// The regular expression of the filter on `column` is not valid.
    Regex {
        /// The column.
        column: usize,
        /// What is wrong with it, as the regex crate says.
        reason: String,
    },
}

/// `text` without accents: each letter split from its marks (NFD), and the
/// marks dropped.
#[must_use]
pub fn without_accents(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        return Cow::Borrowed(text);
    }
    Cow::Owned(text.nfd().filter(|&c| !is_combining_mark(c)).collect())
}

/// `text` as compared when case and accents do not count: in lower case and
/// without accents.
#[must_use]
pub fn folded(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        if text.bytes().any(|byte| byte.is_ascii_uppercase()) {
            return Cow::Owned(text.to_ascii_lowercase());
        }
        return Cow::Borrowed(text);
    }
    Cow::Owned(without_accents(text).to_lowercase())
}

/// A filter made ready to run on many cells.
#[derive(Debug, Clone)]
enum Test {
    Values {
        values: HashSet<String>,
        blanks: bool,
    },
    Text {
        test: TextTest,
        text: String,
        sensitive: bool,
    },
    Blank(bool),
    Regex {
        regex: Regex,
        sensitive: bool,
    },
    Number {
        comparison: Comparison<f64>,
        separators: Separators,
    },
    Date {
        comparison: Comparison<DateBound>,
        order: DayOrder,
    },
}

impl Test {
    fn new(filter: Filter) -> Result<Self, FilterError> {
        Ok(match filter.rule {
            Rule::Values { values, blanks } => Self::Values { values, blanks },
            Rule::Text {
                test,
                text,
                sensitive,
            } => Self::Text {
                text: if sensitive {
                    text
                } else {
                    folded(&text).into_owned()
                },
                test,
                sensitive,
            },
            Rule::Empty => Self::Blank(true),
            Rule::NotEmpty => Self::Blank(false),
            Rule::Regex { pattern, sensitive } => {
                let pattern = if sensitive {
                    pattern
                } else {
                    without_accents(&pattern).into_owned()
                };
                let regex = RegexBuilder::new(&pattern)
                    .case_insensitive(!sensitive)
                    .build()
                    .map_err(|error| FilterError::Regex {
                        column: filter.column,
                        reason: error.to_string(),
                    })?;
                Self::Regex { regex, sensitive }
            }
            Rule::Number {
                comparison,
                separators,
            } => Self::Number {
                comparison,
                separators,
            },
            Rule::Date { comparison, order } => Self::Date { comparison, order },
        })
    }

    fn passes(&self, cell: &[u8], encoding: Encoding) -> bool {
        match self {
            Self::Values { values, blanks } => {
                if trimmed(cell).is_empty() {
                    *blanks
                } else {
                    values.contains(&encoding.decode(cell))
                }
            }
            Self::Text {
                test,
                text,
                sensitive,
            } => {
                let cell = encoding.decode(cell);
                let cell = if *sensitive {
                    Cow::Borrowed(cell.as_str())
                } else {
                    folded(&cell)
                };
                match test {
                    TextTest::Contains => cell.contains(text.as_str()),
                    TextTest::NotContains => !cell.contains(text.as_str()),
                    TextTest::Equals => *cell == *text,
                    TextTest::NotEquals => *cell != *text,
                    TextTest::StartsWith => cell.starts_with(text.as_str()),
                    TextTest::EndsWith => cell.ends_with(text.as_str()),
                }
            }
            Self::Blank(blank) => trimmed(cell).is_empty() == *blank,
            Self::Regex { regex, sensitive } => {
                let cell = encoding.decode(cell);
                if *sensitive {
                    regex.is_match(&cell)
                } else {
                    regex.is_match(&without_accents(&cell))
                }
            }
            Self::Number {
                comparison,
                separators,
            } => number_value(cell, *separators).is_some_and(|value| {
                comparison.admits(|bound| value.partial_cmp(&bound).unwrap_or(Ordering::Less))
            }),
            Self::Date { comparison, order } => date(cell, *order)
                .is_some_and(|value| comparison.admits(|bound| bound.compare(value))),
        }
    }
}

/// One rule made ready to run on many cells of any column, such as what
/// Find looks for (FR-31).
#[derive(Debug, Clone)]
pub struct CellTest {
    test: Test,
    encoding: Encoding,
}

impl CellTest {
    /// Makes `rule` ready to run on cells written in `encoding`.
    ///
    /// # Errors
    ///
    /// When a regular expression is not valid; the error names column 0.
    pub fn new(rule: Rule, encoding: Encoding) -> Result<Self, FilterError> {
        let test = Test::new(Filter { column: 0, rule })?;
        Ok(Self { test, encoding })
    }

    /// Whether `cell`, raw bytes, passes.
    #[must_use]
    pub fn passes(&self, cell: &[u8]) -> bool {
        self.test.passes(cell, self.encoding)
    }
}

/// Filters made ready to run on every row of a file.
#[derive(Debug, Clone)]
pub struct Matcher {
    tests: Vec<(usize, Test)>,
    encoding: Encoding,
}

impl Matcher {
    /// Makes `filters` ready to run on cells written in `encoding`.
    ///
    /// # Errors
    ///
    /// When a regular expression is not valid.
    pub fn new(filters: Vec<Filter>, encoding: Encoding) -> Result<Self, FilterError> {
        let tests = filters
            .into_iter()
            .map(|filter| Ok((filter.column, Test::new(filter)?)))
            .collect::<Result<_, _>>()?;
        Ok(Self { tests, encoding })
    }

    /// Whether a row passes every filter. `cell` gives the raw bytes of a
    /// column's cell, empty where the row is too short to have it.
    pub fn passes<'a>(&self, cell: impl Fn(usize) -> &'a [u8]) -> bool {
        self.tests
            .iter()
            .all(|(column, test)| test.passes(cell(*column), self.encoding))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{AMERICAN, BRAZILIAN};

    const UTF8: Encoding = Encoding::Utf8 { bom: false };

    #[test]
    fn one_rule_on_its_own() {
        let rule = Rule::Text {
            test: TextTest::Contains,
            text: "acao".to_owned(),
            sensitive: false,
        };
        let test = CellTest::new(rule, UTF8).unwrap();
        assert!(test.passes("Ação".as_bytes()));
        assert!(!test.passes(b"aco"));
        let cedilla = Rule::Text {
            test: TextTest::Equals,
            text: "ç".to_owned(),
            sensitive: true,
        };
        let latin = CellTest::new(cedilla, Encoding::Windows1252).unwrap();
        assert!(latin.passes(b"\xe7"), "read in the file's encoding");
        let error = CellTest::new(
            Rule::Regex {
                pattern: "(".to_owned(),
                sensitive: true,
            },
            UTF8,
        )
        .unwrap_err();
        assert!(matches!(error, FilterError::Regex { column: 0, .. }));
    }

    /// Which of `cells` pass `rule`, applied to column 0.
    fn kept<'a>(rule: Rule, cells: &[&'a str]) -> Vec<&'a str> {
        let matcher = Matcher::new(vec![Filter { column: 0, rule }], UTF8).unwrap();
        cells
            .iter()
            .copied()
            .filter(|cell| matcher.passes(|_| cell.as_bytes()))
            .collect()
    }

    fn text(how: TextTest, wanted: &str, sensitive: bool) -> Rule {
        Rule::Text {
            test: how,
            text: wanted.to_owned(),
            sensitive,
        }
    }

    const CITIES: [&str; 6] = ["São Paulo", "SAO PAULO", "Paulo Afonso", "Belém", "", "  "];

    #[test]
    fn folding() {
        assert_eq!(folded("Ação"), "acao");
        assert_eq!(folded("ÁÉÍÓÚ ÂÊÔ ÃÕ Ç Ü"), "aeiou aeo ao c u");
        assert_eq!(folded("plain"), "plain");
        assert!(matches!(folded("plain"), Cow::Borrowed(_)));
        assert_eq!(folded("MiXeD"), "mixed");
        assert_eq!(without_accents("São Paulo"), "Sao Paulo");
        assert!(matches!(without_accents("Sao"), Cow::Borrowed(_)));
    }

    #[test]
    fn text_conditions_ignore_case_and_accents() {
        use TextTest::{Contains, EndsWith, Equals, NotContains, NotEquals, StartsWith};
        assert_eq!(
            kept(text(Contains, "sao", false), &CITIES),
            ["São Paulo", "SAO PAULO"]
        );
        assert_eq!(
            kept(text(Contains, "SÃO", false), &CITIES),
            ["São Paulo", "SAO PAULO"]
        );
        assert_eq!(
            kept(text(NotContains, "paulo", false), &CITIES),
            ["Belém", "", "  "]
        );
        assert_eq!(kept(text(Equals, "belem", false), &CITIES), ["Belém"]);
        assert_eq!(
            kept(text(NotEquals, "belem", false), &CITIES),
            ["São Paulo", "SAO PAULO", "Paulo Afonso", "", "  "]
        );
        assert_eq!(
            kept(text(StartsWith, "paulo", false), &CITIES),
            ["Paulo Afonso"]
        );
        assert_eq!(
            kept(text(EndsWith, "PAULO", false), &CITIES),
            ["São Paulo", "SAO PAULO"]
        );
    }

    #[test]
    fn text_conditions_can_count_case_and_accents() {
        use TextTest::{Contains, Equals};
        assert_eq!(kept(text(Contains, "São", true), &CITIES), ["São Paulo"]);
        assert_eq!(
            kept(text(Contains, "sao", true), &CITIES),
            Vec::<&str>::new()
        );
        assert_eq!(
            kept(text(Equals, "SAO PAULO", true), &CITIES),
            ["SAO PAULO"]
        );
    }

    #[test]
    fn empty_and_not_empty() {
        assert_eq!(kept(Rule::Empty, &CITIES), ["", "  "]);
        assert_eq!(
            kept(Rule::NotEmpty, &CITIES),
            ["São Paulo", "SAO PAULO", "Paulo Afonso", "Belém"]
        );
    }

    #[test]
    fn values() {
        let rule = |values: &[&str], blanks| Rule::Values {
            values: values.iter().map(|&value| value.to_owned()).collect(),
            blanks,
        };
        assert_eq!(
            kept(rule(&["Belém", "SAO PAULO"], false), &CITIES),
            ["SAO PAULO", "Belém"]
        );
        assert_eq!(kept(rule(&["Belém"], true), &CITIES), ["Belém", "", "  "]);
        assert_eq!(
            kept(rule(&["belém"], false), &CITIES),
            Vec::<&str>::new(),
            "as written"
        );
    }

    #[test]
    fn regular_expressions() {
        let regex = |pattern: &str, sensitive| Rule::Regex {
            pattern: pattern.to_owned(),
            sensitive,
        };
        assert_eq!(
            kept(regex("^s.o ", false), &CITIES),
            ["São Paulo", "SAO PAULO"]
        );
        assert_eq!(
            kept(regex("são", false), &CITIES),
            ["São Paulo", "SAO PAULO"]
        );
        assert_eq!(kept(regex("^S.o ", true), &CITIES), ["São Paulo"]);
        assert_eq!(
            kept(regex(r"\D{5}$", true), &CITIES),
            ["São Paulo", "SAO PAULO", "Paulo Afonso", "Belém"]
        );
        assert_eq!(
            Matcher::new(
                vec![Filter {
                    column: 2,
                    rule: regex("(", false)
                }],
                UTF8
            )
            .map(|_| ())
            .map_err(|FilterError::Regex { column, .. }| column),
            Err(2)
        );
    }

    fn number(comparison: Comparison<f64>) -> Rule {
        Rule::Number {
            comparison,
            separators: BRAZILIAN,
        }
    }

    const AMOUNTS: [&str; 7] = ["1.234,5", "10", "-3", "10,0", "", "N/D", "1e3"];

    #[test]
    fn number_conditions() {
        use Order::{AtLeast, AtMost, Equal, Greater, Less, NotEqual};
        let order = |order, bound| number(Comparison::Order(order, bound));
        assert_eq!(kept(order(Greater, 10.0), &AMOUNTS), ["1.234,5"]);
        assert_eq!(
            kept(order(AtLeast, 10.0), &AMOUNTS),
            ["1.234,5", "10", "10,0"]
        );
        assert_eq!(kept(order(Less, 10.0), &AMOUNTS), ["-3"]);
        assert_eq!(kept(order(AtMost, 10.0), &AMOUNTS), ["10", "-3", "10,0"]);
        assert_eq!(kept(order(Equal, 10.0), &AMOUNTS), ["10", "10,0"]);
        // Blanks and values that are not numbers never pass, ≠ included.
        assert_eq!(kept(order(NotEqual, 10.0), &AMOUNTS), ["1.234,5", "-3"]);
        assert_eq!(
            kept(number(Comparison::Between(-3.0, 10.0)), &AMOUNTS),
            ["10", "-3", "10,0"]
        );
        assert_eq!(
            kept(number(Comparison::Between(10.0, -3.0)), &AMOUNTS),
            Vec::<&str>::new()
        );
        let american = Rule::Number {
            comparison: Comparison::Order(Greater, 1000.0),
            separators: AMERICAN,
        };
        assert_eq!(kept(american, &["1,234.5", "1.234,5"]), ["1,234.5"]);
    }

    fn day(year: u16, month: u8, day: u8, seconds: u32) -> DateTime {
        DateTime {
            year,
            month,
            day,
            seconds,
        }
    }

    const DATES: [&str; 6] = [
        "20/12/2024",
        "20/12/2024 14:30",
        "21/12/2024",
        "19/12/2024 23:59",
        "",
        "amanhã",
    ];

    #[test]
    fn date_conditions() {
        use Order::{AtLeast, Equal, Greater, Less, NotEqual};
        let whole_day = DateBound {
            at: day(2024, 12, 20, 0),
            with_time: false,
        };
        let noon = DateBound {
            at: day(2024, 12, 20, 12 * 3600),
            with_time: true,
        };
        let rule = |comparison| Rule::Date {
            comparison,
            order: DayOrder::DayFirst,
        };
        let order = |order, bound| rule(Comparison::Order(order, bound));
        assert_eq!(
            kept(order(Equal, whole_day), &DATES),
            ["20/12/2024", "20/12/2024 14:30"]
        );
        assert_eq!(kept(order(Greater, whole_day), &DATES), ["21/12/2024"]);
        assert_eq!(kept(order(Less, whole_day), &DATES), ["19/12/2024 23:59"]);
        assert_eq!(
            kept(order(NotEqual, whole_day), &DATES),
            ["21/12/2024", "19/12/2024 23:59"]
        );
        assert_eq!(
            kept(order(Greater, noon), &DATES),
            ["20/12/2024 14:30", "21/12/2024"]
        );
        assert_eq!(
            kept(order(AtLeast, noon), &DATES),
            ["20/12/2024 14:30", "21/12/2024"]
        );
        assert_eq!(kept(order(Equal, noon), &DATES), Vec::<&str>::new());
        let first = DateBound {
            at: day(2024, 12, 19, 0),
            with_time: false,
        };
        assert_eq!(
            kept(rule(Comparison::Between(first, whole_day)), &DATES),
            ["20/12/2024", "20/12/2024 14:30", "19/12/2024 23:59"]
        );
        let month_first = Rule::Date {
            comparison: Comparison::Order(Equal, whole_day),
            order: DayOrder::MonthFirst,
        };
        assert_eq!(
            kept(month_first, &["12/20/2024", "20/12/2024"]),
            ["12/20/2024"]
        );
    }

    #[test]
    fn every_filter_must_pass() {
        let matcher = Matcher::new(
            vec![
                Filter {
                    column: 0,
                    rule: text(TextTest::Contains, "a", false),
                },
                Filter {
                    column: 2,
                    rule: Rule::NotEmpty,
                },
            ],
            UTF8,
        )
        .unwrap();
        let row = |cells: &'static [&'static str]| {
            matcher.passes(|column| {
                cells
                    .get(column)
                    .map_or(b"".as_slice(), |cell| cell.as_bytes())
            })
        };
        assert!(row(&["Ana", "", "x"]));
        assert!(!row(&["Ana", "", ""]));
        assert!(!row(&["Bob", "", "x"]));
        assert!(!row(&["Ana"]), "a short row has empty cells");
        let none = Matcher::new(Vec::new(), UTF8).unwrap();
        assert!(none.passes(|_| b"".as_slice()));
    }

    #[test]
    fn cells_are_decoded() {
        let matcher = Matcher::new(
            vec![Filter {
                column: 0,
                rule: text(TextTest::Equals, "sao", false),
            }],
            Encoding::Windows1252,
        )
        .unwrap();
        assert!(matcher.passes(|_| b"S\xe3o".as_slice()));
    }
}
