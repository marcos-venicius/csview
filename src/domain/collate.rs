//! How the values of a column compare (FR-29): numbers by their value,
//! dates in time, text ignoring case and accents. Values that are not of the
//! column's type come after those that are, compared as text.

use std::cmp::Ordering;

use super::filter::folded;
use super::types::{DayOrder, Separators, date, number_value};

/// How a column's values compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collation {
    /// As text, ignoring case and accents, then as written.
    Text,
    /// As numbers written with these separators.
    Number(Separators),
    /// As dates written in this order.
    Date(DayOrder),
}

/// How `a` compares with `b` in `collation`.
#[must_use]
pub fn compare(collation: Collation, a: &str, b: &str) -> Ordering {
    let typed = match collation {
        Collation::Text => None,
        Collation::Number(separators) => {
            let value = |text: &str| number_value(text.as_bytes(), separators);
            Some(typed(value(a), value(b), |a, b| a.total_cmp(&b)))
        }
        Collation::Date(order) => {
            let value = |text: &str| date(text.as_bytes(), order);
            Some(typed(value(a), value(b), |a, b| a.cmp(&b)))
        }
    };
    match typed {
        Some(Some(ordering)) => ordering,
        _ => folded(a).cmp(&folded(b)).then_with(|| a.cmp(b)),
    }
}

/// How two values of a type compare: by `order` when both are of it, the
/// one of it first otherwise, and `None` when neither is.
fn typed<T>(a: Option<T>, b: Option<T>, order: impl Fn(T, T) -> Ordering) -> Option<Ordering> {
    match (a, b) {
        (Some(a), Some(b)) => Some(order(a, b)),
        (Some(_), None) => Some(Ordering::Less),
        (None, Some(_)) => Some(Ordering::Greater),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{AMERICAN, BRAZILIAN};

    fn sorted(collation: Collation, values: &[&'static str]) -> Vec<&'static str> {
        let mut values = values.to_vec();
        values.sort_by(|a, b| compare(collation, a, b));
        values
    }

    #[test]
    fn text_ignores_case_and_accents() {
        assert_eq!(
            sorted(Collation::Text, &["b", "Á", "a", "B", "á", "A", "c"]),
            ["A", "a", "Á", "á", "B", "b", "c"]
        );
        assert_eq!(
            sorted(Collation::Text, &["São", "Sao", "Santos"]),
            ["Santos", "Sao", "São"]
        );
    }

    #[test]
    fn numbers_by_value() {
        assert_eq!(
            sorted(
                Collation::Number(BRAZILIAN),
                &["10", "9", "1.000", "-2", "x", "2,5", "a"]
            ),
            ["-2", "2,5", "9", "10", "1.000", "a", "x"]
        );
        assert_eq!(
            sorted(Collation::Number(AMERICAN), &["1,000", "2.5", "10"]),
            ["2.5", "10", "1,000"]
        );
        assert_eq!(
            compare(Collation::Number(BRAZILIAN), "1", "1,0"),
            Ordering::Equal
        );
    }

    #[test]
    fn dates_in_time() {
        assert_eq!(
            sorted(
                Collation::Date(DayOrder::DayFirst),
                &[
                    "02/01/2024",
                    "n/d",
                    "01/02/2024",
                    "2023-12-31",
                    "01/02/2024 10:00"
                ]
            ),
            [
                "2023-12-31",
                "02/01/2024",
                "01/02/2024",
                "01/02/2024 10:00",
                "n/d"
            ]
        );
        assert_eq!(
            sorted(
                Collation::Date(DayOrder::MonthFirst),
                &["02/01/2024", "01/02/2024"]
            ),
            ["01/02/2024", "02/01/2024"]
        );
    }
}
