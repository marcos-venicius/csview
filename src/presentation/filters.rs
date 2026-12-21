//! The column filters as the page asks for them, and how they become the
//! domain's filters: numbers and dates typed by the user are read in the
//! column's format, the one chosen for it, else the one found in the file,
//! else the interface language's.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::i18n::Strings;
use crate::application::document::ColumnProfile;
use crate::application::settings::Language;
use crate::domain::dialect::Encoding;
use crate::domain::filter::{
    Comparison, DateBound, Filter, FilterError, Matcher, Order, Rule, TextTest,
};
use crate::domain::types::{
    AMERICAN, BRAZILIAN, ColumnType, Convention, DayOrder, date, number_value,
};

/// One column's filter, as the page sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilterRequest {
    /// The column, from 0.
    pub column: usize,
    /// What its cells must be.
    pub rule: RuleRequest,
}

/// How a text condition compares, as the page names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextRequest {
    /// Holds the text.
    Contains,
    /// Does not hold the text.
    NotContains,
    /// Is the text.
    Equals,
    /// Is not the text.
    NotEquals,
    /// Starts with the text.
    StartsWith,
    /// Ends with the text.
    EndsWith,
}

/// How a number or a date compares, as the page names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OrderRequest {
    /// `>`
    Gt,
    /// `<`
    Lt,
    /// `≥`
    Ge,
    /// `≤`
    Le,
    /// `=`
    Eq,
    /// `≠`
    Ne,
    /// From `value` to `to`, both included.
    Between,
}

/// A way of writing numbers and dates, as the page names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FormatRequest {
    /// "1.234,56" and day/month/year.
    Brazilian,
    /// "1,234.56" and month/day/year.
    American,
}

/// What a column's cells must be, as the page sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum RuleRequest {
    /// Keep these values, and the blank cells when `blanks`.
    Values {
        /// The values, as written.
        values: Vec<String>,
        /// Whether blank cells are kept.
        blanks: bool,
    },
    /// A text condition.
    Text {
        /// How.
        test: TextRequest,
        /// With what.
        text: String,
        /// Whether case and accents count.
        sensitive: bool,
    },
    /// Blank cells.
    Empty,
    /// Cells that are not blank.
    NotEmpty,
    /// A regular expression.
    Regex {
        /// The expression.
        pattern: String,
        /// Whether case and accents count.
        sensitive: bool,
    },
    /// A number condition.
    Number {
        /// How.
        order: OrderRequest,
        /// The bound, as the user typed it.
        value: String,
        /// The second bound, for `between`.
        to: Option<String>,
        /// The column's format, when the user chose one.
        format: Option<FormatRequest>,
    },
    /// A date condition.
    Date {
        /// How.
        order: OrderRequest,
        /// The bound, as the user typed it.
        value: String,
        /// The second bound, for `between`.
        to: Option<String>,
        /// The column's format, when the user chose one.
        format: Option<FormatRequest>,
    },
}

/// Why the page's filters cannot be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestError {
    /// A bound of the filter on this column is not a number in its format.
    NotANumber(usize),
    /// A bound of the filter on this column is not a date in its format.
    NotADate(usize),
    /// The `between` filter on this column has no second bound.
    NoSecondBound(usize),
}

/// The way column `column` writes numbers and dates: as chosen, else as
/// found in the file, else as the interface language does.
fn convention(
    format: Option<FormatRequest>,
    profiles: Option<&[ColumnProfile]>,
    column: usize,
    language: Language,
) -> Convention {
    let found =
        profiles
            .and_then(|profiles| profiles.get(column))
            .and_then(|profile| match profile.kind {
                ColumnType::Number(convention) | ColumnType::Date(convention) => Some(convention),
                ColumnType::Text => None,
            });
    match (format, found) {
        (Some(FormatRequest::Brazilian), _) => Convention::Brazilian,
        (Some(FormatRequest::American), _) => Convention::American,
        (None, Some(convention @ (Convention::Brazilian | Convention::American))) => convention,
        (None, Some(Convention::Either) | None) => match language {
            Language::PtBr => Convention::Brazilian,
            Language::EnUs => Convention::American,
        },
    }
}

/// The comparison `order` asks for, with bounds read by `read`.
fn comparison<T>(
    order: OrderRequest,
    value: &str,
    to: Option<&str>,
    read: impl Fn(&str) -> Option<T>,
) -> Result<Option<Comparison<T>>, ()> {
    let bound = read(value).ok_or(())?;
    let order = match order {
        OrderRequest::Gt => Order::Greater,
        OrderRequest::Lt => Order::Less,
        OrderRequest::Ge => Order::AtLeast,
        OrderRequest::Le => Order::AtMost,
        OrderRequest::Eq => Order::Equal,
        OrderRequest::Ne => Order::NotEqual,
        OrderRequest::Between => {
            let Some(to) = to else {
                return Ok(None);
            };
            return Ok(Some(Comparison::Between(bound, read(to).ok_or(())?)));
        }
    };
    Ok(Some(Comparison::Order(order, bound)))
}

/// The domain's filters for `requests`, reading typed bounds in each
/// column's format (see [`convention`]).
///
/// # Errors
///
/// When a bound is not a number or a date, or `between` has one bound.
pub fn filters(
    requests: Vec<FilterRequest>,
    profiles: Option<&[ColumnProfile]>,
    language: Language,
) -> Result<Vec<Filter>, RequestError> {
    requests
        .into_iter()
        .map(|request| {
            let column = request.column;
            let rule = match request.rule {
                RuleRequest::Values { values, blanks } => Rule::Values {
                    values: values.into_iter().collect::<HashSet<_>>(),
                    blanks,
                },
                RuleRequest::Text {
                    test,
                    text,
                    sensitive,
                } => Rule::Text {
                    test: match test {
                        TextRequest::Contains => TextTest::Contains,
                        TextRequest::NotContains => TextTest::NotContains,
                        TextRequest::Equals => TextTest::Equals,
                        TextRequest::NotEquals => TextTest::NotEquals,
                        TextRequest::StartsWith => TextTest::StartsWith,
                        TextRequest::EndsWith => TextTest::EndsWith,
                    },
                    text,
                    sensitive,
                },
                RuleRequest::Empty => Rule::Empty,
                RuleRequest::NotEmpty => Rule::NotEmpty,
                RuleRequest::Regex { pattern, sensitive } => Rule::Regex { pattern, sensitive },
                RuleRequest::Number {
                    order,
                    value,
                    to,
                    format,
                } => {
                    let separators = match convention(format, profiles, column, language) {
                        Convention::Brazilian => BRAZILIAN,
                        _ => AMERICAN,
                    };
                    let read = |text: &str| number_value(text.as_bytes(), separators);
                    let comparison = comparison(order, &value, to.as_deref(), read)
                        .map_err(|()| RequestError::NotANumber(column))?
                        .ok_or(RequestError::NoSecondBound(column))?;
                    Rule::Number {
                        comparison,
                        separators,
                    }
                }
                RuleRequest::Date {
                    order,
                    value,
                    to,
                    format,
                } => {
                    let day_order = match convention(format, profiles, column, language) {
                        Convention::Brazilian => DayOrder::DayFirst,
                        _ => DayOrder::MonthFirst,
                    };
                    let read = |text: &str| {
                        date(text.as_bytes(), day_order).map(|at| DateBound {
                            at,
                            with_time: text.contains(':'),
                        })
                    };
                    let comparison = comparison(order, &value, to.as_deref(), read)
                        .map_err(|()| RequestError::NotADate(column))?
                        .ok_or(RequestError::NoSecondBound(column))?;
                    Rule::Date {
                        comparison,
                        order: day_order,
                    }
                }
            };
            Ok(Filter { column, rule })
        })
        .collect()
}

/// Why the page's filters cannot be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// A bound is wrong.
    Request(RequestError),
    /// A regular expression is not valid.
    Filter(FilterError),
}

/// The page's filters, ready to run on cells written in `encoding`, or
/// `None` when there are none.
///
/// # Errors
///
/// When a bound is wrong or a regular expression is not valid.
pub fn matcher(
    requests: Vec<FilterRequest>,
    profiles: Option<&[ColumnProfile]>,
    language: Language,
    encoding: Encoding,
) -> Result<Option<Matcher>, Problem> {
    if requests.is_empty() {
        return Ok(None);
    }
    let filters = filters(requests, profiles, language).map_err(Problem::Request)?;
    Matcher::new(filters, encoding)
        .map(Some)
        .map_err(Problem::Filter)
}

/// What is wrong with a regular expression, as the regex crate says it,
/// in one line: the crate draws the pattern and a caret over several lines
/// before saying what is wrong, and only that is kept.
#[must_use]
pub fn regex_reason(reason: &str) -> &str {
    reason
        .lines()
        .last()
        .map_or("", |last| last.trim_start_matches("error: "))
}

/// What the status bar says of `problem`, naming the column by its title in
/// `titles`.
#[must_use]
pub fn problem_text(strings: &Strings, problem: &Problem, titles: &[String]) -> String {
    let (key, column, reason) = match problem {
        Problem::Request(RequestError::NotANumber(column)) => ("filter.error.number", *column, ""),
        Problem::Request(RequestError::NotADate(column)) => ("filter.error.date", *column, ""),
        Problem::Request(RequestError::NoSecondBound(column)) => {
            ("filter.error.between", *column, "")
        }
        Problem::Filter(FilterError::Regex { column, reason }) => {
            ("filter.error.regex", *column, regex_reason(reason))
        }
    };
    let title = titles.get(column).map_or("", String::as_str);
    strings.fill(key, &[("column", title), ("reason", reason)])
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::domain::types::DateTime;

    fn request(column: usize, rule: &serde_json::Value) -> FilterRequest {
        serde_json::from_value(json!({ "column": column, "rule": rule })).unwrap()
    }

    fn one(
        rule: &serde_json::Value,
        profiles: Option<&[ColumnProfile]>,
        language: Language,
    ) -> Result<Rule, RequestError> {
        filters(vec![request(1, rule)], profiles, language)
            .map(|mut filters| filters.remove(0).rule)
    }

    fn profile(kind: ColumnType) -> ColumnProfile {
        ColumnProfile {
            kind,
            options: None,
        }
    }

    #[test]
    fn text_values_and_blanks() {
        use Language::PtBr;
        for (test, expected) in [
            ("contains", TextTest::Contains),
            ("not-contains", TextTest::NotContains),
            ("equals", TextTest::Equals),
            ("not-equals", TextTest::NotEquals),
            ("starts-with", TextTest::StartsWith),
            ("ends-with", TextTest::EndsWith),
        ] {
            assert_eq!(
                one(
                    &json!({"kind": "text", "test": test, "text": "sp", "sensitive": true}),
                    None,
                    PtBr
                ),
                Ok(Rule::Text {
                    test: expected,
                    text: "sp".to_owned(),
                    sensitive: true
                })
            );
        }
        assert_eq!(
            one(
                &json!({"kind": "values", "values": ["SP", "RJ", "SP"], "blanks": true}),
                None,
                PtBr
            ),
            Ok(Rule::Values {
                values: ["SP".to_owned(), "RJ".to_owned()].into_iter().collect(),
                blanks: true
            })
        );
        assert_eq!(one(&json!({"kind": "empty"}), None, PtBr), Ok(Rule::Empty));
        assert_eq!(
            one(&json!({"kind": "not-empty"}), None, PtBr),
            Ok(Rule::NotEmpty)
        );
        assert_eq!(
            one(
                &json!({"kind": "regex", "pattern": "^a", "sensitive": false}),
                None,
                PtBr
            ),
            Ok(Rule::Regex {
                pattern: "^a".to_owned(),
                sensitive: false
            })
        );
        let filters = filters(vec![request(3, &json!({"kind": "empty"}))], None, PtBr).unwrap();
        assert_eq!(filters[0].column, 3);
    }

    fn number(
        order: &str,
        value: &str,
        to: Option<&str>,
        format: Option<&str>,
    ) -> serde_json::Value {
        json!({"kind": "number", "order": order, "value": value, "to": to, "format": format})
    }

    #[test]
    fn number_orders() {
        for (order, expected) in [
            ("gt", Order::Greater),
            ("lt", Order::Less),
            ("ge", Order::AtLeast),
            ("le", Order::AtMost),
            ("eq", Order::Equal),
            ("ne", Order::NotEqual),
        ] {
            assert_eq!(
                one(&number(order, "1.234,5", None, None), None, Language::PtBr),
                Ok(Rule::Number {
                    comparison: Comparison::Order(expected, 1234.5),
                    separators: BRAZILIAN
                })
            );
        }
        assert_eq!(
            one(
                &number("between", "1", Some("2,5"), None),
                None,
                Language::PtBr
            ),
            Ok(Rule::Number {
                comparison: Comparison::Between(1.0, 2.5),
                separators: BRAZILIAN
            })
        );
        assert_eq!(
            one(&number("between", "1", None, None), None, Language::PtBr),
            Err(RequestError::NoSecondBound(1))
        );
        assert_eq!(
            one(
                &number("between", "1", Some("x"), None),
                None,
                Language::PtBr
            ),
            Err(RequestError::NotANumber(1))
        );
        assert_eq!(
            one(&number("gt", "abc", None, None), None, Language::PtBr),
            Err(RequestError::NotANumber(1))
        );
    }

    #[test]
    fn the_format_is_chosen_else_found_else_the_language() {
        use Convention::{American, Brazilian, Either};
        let separators = |rule: Result<Rule, RequestError>| match rule {
            Ok(Rule::Number { separators, .. }) => Some(separators),
            _ => None,
        };
        let american = [
            profile(ColumnType::Text),
            profile(ColumnType::Number(American)),
        ];
        let brazilian = [
            profile(ColumnType::Text),
            profile(ColumnType::Date(Brazilian)),
        ];
        let either = [
            profile(ColumnType::Text),
            profile(ColumnType::Number(Either)),
        ];
        let text = [profile(ColumnType::Text), profile(ColumnType::Text)];
        let rule = |format| number("eq", "1", None, format);
        // Chosen.
        assert_eq!(
            separators(one(
                &rule(Some("brazilian")),
                Some(&american),
                Language::EnUs
            )),
            Some(BRAZILIAN)
        );
        assert_eq!(
            separators(one(
                &rule(Some("american")),
                Some(&brazilian),
                Language::PtBr
            )),
            Some(AMERICAN)
        );
        // Found.
        assert_eq!(
            separators(one(&rule(None), Some(&american), Language::PtBr)),
            Some(AMERICAN)
        );
        assert_eq!(
            separators(one(&rule(None), Some(&brazilian), Language::EnUs)),
            Some(BRAZILIAN)
        );
        // The language.
        for profiles in [
            Some(either.as_slice()),
            Some(text.as_slice()),
            Some(&text[..1]),
            None,
        ] {
            assert_eq!(
                separators(one(&rule(None), profiles, Language::PtBr)),
                Some(BRAZILIAN)
            );
            assert_eq!(
                separators(one(&rule(None), profiles, Language::EnUs)),
                Some(AMERICAN)
            );
        }
    }

    const fn day(year: u16, month: u8, day: u8, seconds: u32) -> DateTime {
        DateTime {
            year,
            month,
            day,
            seconds,
        }
    }

    #[test]
    fn dates() {
        let rule = |order: &str, value: &str, to: Option<&str>, format: Option<&str>| json!({"kind": "date", "order": order, "value": value, "to": to, "format": format});
        assert_eq!(
            one(&rule("eq", "01/02/2024", None, None), None, Language::PtBr),
            Ok(Rule::Date {
                comparison: Comparison::Order(
                    Order::Equal,
                    DateBound {
                        at: day(2024, 2, 1, 0),
                        with_time: false
                    }
                ),
                order: DayOrder::DayFirst
            })
        );
        assert_eq!(
            one(
                &rule(
                    "between",
                    "01/02/2024 10:00",
                    Some("2024-03-01"),
                    Some("american")
                ),
                None,
                Language::PtBr
            ),
            Ok(Rule::Date {
                comparison: Comparison::Between(
                    DateBound {
                        at: day(2024, 1, 2, 36_000),
                        with_time: true
                    },
                    DateBound {
                        at: day(2024, 3, 1, 0),
                        with_time: false
                    }
                ),
                order: DayOrder::MonthFirst
            })
        );
        assert_eq!(
            one(&rule("gt", "31/12", None, None), None, Language::PtBr),
            Err(RequestError::NotADate(1))
        );
        assert_eq!(
            one(
                &rule("between", "2024-01-01", None, None),
                None,
                Language::PtBr
            ),
            Err(RequestError::NoSecondBound(1))
        );
    }

    #[test]
    fn a_matcher_for_the_requests() {
        let utf8 = Encoding::Utf8 { bom: false };
        assert!(matches!(
            matcher(Vec::new(), None, Language::PtBr, utf8),
            Ok(None)
        ));
        let empty = vec![request(0, &json!({"kind": "empty"}))];
        let matcher_for = |requests| matcher(requests, None, Language::PtBr, utf8);
        let ready = matcher_for(empty).unwrap().unwrap();
        assert!(ready.passes(|_| b" ".as_slice()));
        assert!(!ready.passes(|_| b"x".as_slice()));
        let bad_number = vec![request(0, &number("gt", "x", None, None))];
        assert_eq!(
            matcher_for(bad_number).map(|_| ()),
            Err(Problem::Request(RequestError::NotANumber(0)))
        );
        let bad_regex = vec![request(
            4,
            &json!({"kind": "regex", "pattern": "(", "sensitive": true}),
        )];
        assert!(matches!(
            matcher_for(bad_regex),
            Err(Problem::Filter(FilterError::Regex { column: 4, .. }))
        ));
    }

    #[test]
    fn problems_name_the_column() {
        let strings = Strings::new(Language::EnUs);
        let titles = ["id".to_owned(), "price".to_owned()];
        let text = |problem| problem_text(&strings, &problem, &titles);
        assert_eq!(
            text(Problem::Request(RequestError::NotANumber(1))),
            "The filter on price needs a number."
        );
        assert_eq!(
            text(Problem::Request(RequestError::NotADate(0))),
            "The filter on id needs a date."
        );
        assert_eq!(
            text(Problem::Request(RequestError::NoSecondBound(1))),
            "The filter on price needs both bounds."
        );
        assert_eq!(
            text(Problem::Filter(FilterError::Regex {
                column: 0,
                reason: "regex parse error:\n    (\n    ^\nerror: unclosed group".to_owned()
            })),
            "The regular expression on id is not valid: unclosed group"
        );
        assert_eq!(
            text(Problem::Filter(FilterError::Regex {
                column: 0,
                reason: String::new()
            })),
            "The regular expression on id is not valid: "
        );
        assert_eq!(
            text(Problem::Request(RequestError::NotANumber(9))),
            "The filter on  needs a number."
        );
    }

    #[test]
    fn requests_go_back_as_they_came() {
        let rule =
            json!({"kind": "number", "order": "between", "value": "1", "to": "2", "format": null});
        let sent = json!({ "column": 2, "rule": rule });
        let request: FilterRequest = serde_json::from_value(sent.clone()).unwrap();
        assert_eq!(serde_json::to_value(&request).unwrap(), sent);
        let values =
            json!({ "column": 0, "rule": {"kind": "values", "values": ["a"], "blanks": false} });
        let request: FilterRequest = serde_json::from_value(values.clone()).unwrap();
        assert_eq!(serde_json::to_value(&request).unwrap(), values);
    }

    #[test]
    fn unknown_fields_are_refused() {
        let bad = json!({ "column": 0, "rule": {"kind": "regex", "pattern": "a", "sensitive": true, "x": 1} });
        assert!(serde_json::from_value::<FilterRequest>(bad).is_err());
        let bad = json!({ "column": 0, "rule": {"kind": "number", "order": "gt", "value": "1"} });
        assert!(
            serde_json::from_value::<FilterRequest>(bad).is_ok(),
            "to and format may be left out"
        );
    }
}
