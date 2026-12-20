//! A column's type as the user chose it in the column menu, over the one
//! found in the file (FR-18). The choice lasts while the file is open, as
//! filters do, and is never saved.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::filters::FormatRequest;
use crate::application::document::ColumnProfile;
use crate::application::settings::Language;
use crate::domain::collate::Collation;
use crate::domain::types::{AMERICAN, BRAZILIAN, ColumnType, Convention, DayOrder};

/// A type the user can choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KindRequest {
    /// Anything.
    Text,
    /// Numbers.
    Number,
    /// Dates.
    Date,
}

/// The type the user chose for a column, and its format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypeChoice {
    /// The type.
    pub kind: KindRequest,
    /// The format of numbers and dates.
    pub format: FormatRequest,
}

impl TypeChoice {
    const fn column_type(self) -> ColumnType {
        let convention = match self.format {
            FormatRequest::Brazilian => Convention::Brazilian,
            FormatRequest::American => Convention::American,
        };
        match self.kind {
            KindRequest::Text => ColumnType::Text,
            KindRequest::Number => ColumnType::Number(convention),
            KindRequest::Date => ColumnType::Date(convention),
        }
    }
}

/// The columns' profiles with the user's choices put over the types found:
/// `None` until the file has been looked at.
#[must_use]
pub fn effective(
    found: Option<&[ColumnProfile]>,
    choices: &BTreeMap<usize, TypeChoice>,
) -> Option<Vec<ColumnProfile>> {
    let found = found?;
    Some(
        found
            .iter()
            .enumerate()
            .map(|(column, profile)| ColumnProfile {
                kind: choices
                    .get(&column)
                    .map_or(profile.kind, |choice| choice.column_type()),
                options: profile.options.clone(),
            })
            .collect(),
    )
}

/// How the values of a column of type `kind` are ordered, an ambiguous
/// format read as `language` writes.
#[must_use]
pub fn collation(kind: ColumnType, language: Language) -> Collation {
    let brazilian = |convention| match convention {
        Convention::Brazilian => true,
        Convention::American => false,
        Convention::Either => matches!(language, Language::PtBr),
    };
    match kind {
        ColumnType::Text => Collation::Text,
        ColumnType::Number(convention) => Collation::Number(if brazilian(convention) {
            BRAZILIAN
        } else {
            AMERICAN
        }),
        ColumnType::Date(convention) => Collation::Date(if brazilian(convention) {
            DayOrder::DayFirst
        } else {
            DayOrder::MonthFirst
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(kind: ColumnType) -> ColumnProfile {
        ColumnProfile {
            kind,
            options: Some(vec!["a".to_owned()]),
        }
    }

    #[test]
    fn choices_go_over_what_was_found() {
        let found = [
            profile(ColumnType::Text),
            profile(ColumnType::Number(Convention::Either)),
            profile(ColumnType::Date(Convention::Brazilian)),
        ];
        let choices = BTreeMap::from([
            (
                0,
                TypeChoice {
                    kind: KindRequest::Number,
                    format: FormatRequest::American,
                },
            ),
            (
                2,
                TypeChoice {
                    kind: KindRequest::Text,
                    format: FormatRequest::Brazilian,
                },
            ),
            (
                9,
                TypeChoice {
                    kind: KindRequest::Date,
                    format: FormatRequest::Brazilian,
                },
            ),
        ]);
        let kinds: Vec<ColumnType> = effective(Some(&found), &choices)
            .unwrap()
            .iter()
            .map(|profile| profile.kind)
            .collect();
        assert_eq!(
            kinds,
            [
                ColumnType::Number(Convention::American),
                ColumnType::Number(Convention::Either),
                ColumnType::Text,
            ]
        );
        assert_eq!(
            effective(Some(&found), &choices).unwrap()[0].options,
            found[0].options
        );
        assert_eq!(effective(None, &choices), None);
    }

    #[test]
    fn every_choice() {
        let kind = |kind, format| TypeChoice { kind, format }.column_type();
        assert_eq!(
            kind(KindRequest::Text, FormatRequest::American),
            ColumnType::Text
        );
        assert_eq!(
            kind(KindRequest::Number, FormatRequest::Brazilian),
            ColumnType::Number(Convention::Brazilian)
        );
        assert_eq!(
            kind(KindRequest::Date, FormatRequest::American),
            ColumnType::Date(Convention::American)
        );
        let choice: TypeChoice =
            serde_json::from_str(r#"{"kind":"date","format":"brazilian"}"#).unwrap();
        assert_eq!(
            choice.column_type(),
            ColumnType::Date(Convention::Brazilian)
        );
    }

    #[test]
    fn collations() {
        use Convention::{American, Brazilian, Either};
        use Language::{EnUs, PtBr};
        assert_eq!(collation(ColumnType::Text, PtBr), Collation::Text);
        assert_eq!(
            collation(ColumnType::Number(Brazilian), EnUs),
            Collation::Number(BRAZILIAN)
        );
        assert_eq!(
            collation(ColumnType::Number(American), PtBr),
            Collation::Number(AMERICAN)
        );
        assert_eq!(
            collation(ColumnType::Number(Either), PtBr),
            Collation::Number(BRAZILIAN)
        );
        assert_eq!(
            collation(ColumnType::Number(Either), EnUs),
            Collation::Number(AMERICAN)
        );
        assert_eq!(
            collation(ColumnType::Date(Brazilian), EnUs),
            Collation::Date(DayOrder::DayFirst)
        );
        assert_eq!(
            collation(ColumnType::Date(Either), EnUs),
            Collation::Date(DayOrder::MonthFirst)
        );
        assert_eq!(
            collation(ColumnType::Date(American), PtBr),
            Collation::Date(DayOrder::MonthFirst)
        );
    }
}
