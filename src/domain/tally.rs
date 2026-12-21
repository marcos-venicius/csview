//! The count and the sum of the selected cells (FR-56): how many are not
//! blank, and the sum of those that are numbers.
//!
//! The sum is kept exactly, as a whole number of the smallest decimal place
//! seen, so that "0,1" and "0,2" make "0,3". Past what 128 bits hold it is
//! kept as a float instead.

use super::types::{Separators, is_number, number_value, trimmed};

/// The sum of numbers written in decimal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sum {
    /// The sum as `units` × 10^-`scale`, while that fits.
    exact: Option<(i128, u32)>,
    /// The sum as a float, for when the exact one does not fit.
    approximate: f64,
    /// How many numbers were added.
    numbers: u64,
}

impl Default for Sum {
    fn default() -> Self {
        Self {
            exact: Some((0, 0)),
            approximate: 0.0,
            numbers: 0,
        }
    }
}

impl Sum {
    /// Adds `value` when it is a number written with `separators` (see
    /// [`is_number`]); says whether it was.
    pub fn add(&mut self, value: &[u8], separators: Separators) -> bool {
        if !is_number(value, separators) {
            return false;
        }
        self.approximate += number_value(value, separators).unwrap_or_default();
        self.numbers += 1;
        self.exact = self
            .exact
            .and_then(|sum| added(sum, decimal(value, separators)?));
        true
    }

    /// How many numbers were added.
    #[must_use]
    pub fn numbers(&self) -> u64 {
        self.numbers
    }

    /// The sum written plainly, a "-" before it when below zero and a "."
    /// before its decimal places: `None` when no number was added.
    #[must_use]
    pub fn text(&self) -> Option<String> {
        if self.numbers == 0 {
            return None;
        }
        Some(match self.exact {
            Some((units, scale)) => plain(units, scale),
            None => self.approximate.to_string(),
        })
    }
}

/// A number written with `separators` as `units` × 10^-`scale`, if its
/// digits fit.
fn decimal(value: &[u8], separators: Separators) -> Option<(i128, u32)> {
    let value = trimmed(value);
    // A "+" before the digits, like the group separators, is passed over.
    let (negative, digits) = match value.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, value),
    };
    let mut units: i128 = 0;
    let mut scale = 0;
    let mut fraction = false;
    for &byte in digits {
        if byte == separators.decimal {
            fraction = true;
        } else if byte.is_ascii_digit() {
            units = units
                .checked_mul(10)?
                .checked_add(i128::from(byte - b'0'))?;
            scale += u32::from(fraction);
        }
    }
    Some((if negative { -units } else { units }, scale))
}

/// `a` + `b`, at the larger of their scales, if it fits.
fn added(a: (i128, u32), b: (i128, u32)) -> Option<(i128, u32)> {
    let scale = a.1.max(b.1);
    let at = |(units, from): (i128, u32)| units.checked_mul(10i128.checked_pow(scale - from)?);
    Some((at(a)?.checked_add(at(b)?)?, scale))
}

/// `units` × 10^-`scale`, written plainly.
fn plain(units: i128, scale: u32) -> String {
    let digits = units.unsigned_abs().to_string();
    let scale = scale as usize;
    let padded = format!("{digits:0>width$}", width = scale + 1);
    let (whole, fraction) = padded.split_at(padded.len() - scale);
    let sign = if units < 0 { "-" } else { "" };
    if fraction.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{fraction}")
    }
}

/// The count and the sum of some cells.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tally {
    /// How many are not blank.
    pub count: u64,
    /// The sum of those that are numbers.
    pub sum: Sum,
}

impl Tally {
    /// Counts `cell`, and adds it to the sum when its column holds numbers
    /// written with `number`'s separators and it is one.
    pub fn observe(&mut self, cell: &[u8], number: Option<Separators>) {
        if trimmed(cell).is_empty() {
            return;
        }
        self.count += 1;
        if let Some(separators) = number {
            self.sum.add(cell, separators);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{AMERICAN, BRAZILIAN};

    fn sum(values: &[&str], separators: Separators) -> Sum {
        let mut sum = Sum::default();
        for value in values {
            sum.add(value.as_bytes(), separators);
        }
        sum
    }

    #[test]
    fn no_number_no_sum() {
        assert_eq!(Sum::default().text(), None);
        assert_eq!(sum(&["abc", "", "R$ 1"], BRAZILIAN).text(), None);
        assert_eq!(sum(&["abc"], BRAZILIAN).numbers(), 0);
    }

    #[test]
    fn adds_exactly() {
        let total = sum(&["0,1", "0,2"], BRAZILIAN);
        assert_eq!(total.text().as_deref(), Some("0.3"));
        assert_eq!(total.numbers(), 2);
        assert_eq!(
            sum(&["1.234,5", "-34,25", " 10 "], BRAZILIAN)
                .text()
                .as_deref(),
            Some("1210.25")
        );
        assert_eq!(
            sum(&["1,234.5", "+0.75"], AMERICAN).text().as_deref(),
            Some("1235.25")
        );
        assert_eq!(sum(&["7"], AMERICAN).text().as_deref(), Some("7"));
    }

    #[test]
    fn keeps_the_decimal_places() {
        assert_eq!(
            sum(&["1,50", "2,50"], BRAZILIAN).text().as_deref(),
            Some("4.00")
        );
        assert_eq!(
            sum(&["-0,05", "0,01"], BRAZILIAN).text().as_deref(),
            Some("-0.04")
        );
        assert_eq!(sum(&["-3", "1"], BRAZILIAN).text().as_deref(), Some("-2"));
        assert_eq!(sum(&["-3", "3"], BRAZILIAN).text().as_deref(), Some("0"));
    }

    #[test]
    fn only_numbers_are_added() {
        let mut total = Sum::default();
        assert!(total.add(b"12", BRAZILIAN));
        assert!(!total.add(b"1e3", BRAZILIAN));
        assert!(!total.add(b"", BRAZILIAN));
        assert_eq!(total.text().as_deref(), Some("12"));
    }

    #[test]
    fn past_128_bits_the_sum_is_a_float() {
        let huge = "9".repeat(40);
        let total = sum(&[&huge, "1"], AMERICAN);
        assert_eq!(
            total.text().as_deref(),
            Some("10000000000000000000000000000000000000000")
        );
        assert_eq!(total.numbers(), 2);
        // Fits on its own, but not at a finer scale.
        let big = "9".repeat(38);
        let total = sum(&[&big, "0.5"], AMERICAN);
        let float: f64 = big.parse().unwrap();
        assert_eq!(total.text(), Some((float + 0.5).to_string()));
        // A scale whose power of ten does not fit.
        let tiny = format!("0.{}1", "0".repeat(38));
        let total = sum(&[&tiny, "1"], AMERICAN);
        assert_eq!(total.text(), Some((1e-39 + 1.0).to_string()));
        // Fits, but not twice.
        let big = format!("1{}", "0".repeat(38));
        let total = sum(&[&big, &big], AMERICAN);
        assert_eq!(total.text(), Some(2e38.to_string()));
    }

    #[test]
    fn counts_the_cells_that_are_not_blank() {
        let mut tally = Tally::default();
        for cell in ["1", "", "  ", "x", "2,5"] {
            tally.observe(cell.as_bytes(), Some(BRAZILIAN));
        }
        assert_eq!(tally.count, 3);
        assert_eq!(tally.sum.text().as_deref(), Some("3.5"));
        let mut tally = Tally::default();
        tally.observe(b"12", None);
        assert_eq!(tally.count, 1);
        assert_eq!(tally.sum.text(), None, "not a number column");
    }
}
