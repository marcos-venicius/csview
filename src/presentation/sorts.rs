//! The sort as the page sends it (FR-27): a list of columns and directions,
//! in priority order, turned into criteria that compare each column's
//! values by its type (FR-29).

use serde::{Deserialize, Serialize};

use super::choices::collation;
use crate::application::document::ColumnProfile;
use crate::application::settings::Language;
use crate::domain::sort::{Criterion, Direction};
use crate::domain::types::ColumnType;

/// Which way, as the page names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DirectionRequest {
    /// A to Z.
    Ascending,
    /// Z to A.
    Descending,
}

/// One criterion, as the page sends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SortRequest {
    /// The column, from 0.
    pub column: usize,
    /// Which way.
    pub direction: DirectionRequest,
}

/// The criteria `requests` make, each column's values compared by its type
/// in `profiles` (text for a column it does not reach), an ambiguous format
/// read as `language` writes.
#[must_use]
pub fn criteria(
    requests: &[SortRequest],
    profiles: &[ColumnProfile],
    language: Language,
) -> Vec<Criterion> {
    requests
        .iter()
        .map(|request| {
            let kind = profiles
                .get(request.column)
                .map_or(ColumnType::Text, |profile| profile.kind);
            Criterion {
                column: request.column,
                direction: match request.direction {
                    DirectionRequest::Ascending => Direction::Ascending,
                    DirectionRequest::Descending => Direction::Descending,
                },
                collation: collation(kind, language),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::domain::collate::Collation;
    use crate::domain::types::{BRAZILIAN, Convention};

    #[test]
    fn criteria_by_the_columns_types() {
        let profiles = [
            ColumnProfile {
                kind: ColumnType::Text,
                options: None,
            },
            ColumnProfile {
                kind: ColumnType::Number(Convention::Either),
                options: None,
            },
        ];
        let requests: Vec<SortRequest> = serde_json::from_value(json!([
            { "column": 1, "direction": "descending" },
            { "column": 0, "direction": "ascending" },
            { "column": 7, "direction": "ascending" },
        ]))
        .unwrap();
        assert_eq!(
            criteria(&requests, &profiles, Language::PtBr),
            [
                Criterion {
                    column: 1,
                    direction: Direction::Descending,
                    collation: Collation::Number(BRAZILIAN),
                },
                Criterion {
                    column: 0,
                    direction: Direction::Ascending,
                    collation: Collation::Text,
                },
                Criterion {
                    column: 7,
                    direction: Direction::Ascending,
                    collation: Collation::Text,
                },
            ]
        );
        assert_eq!(
            serde_json::to_value(requests[0]).unwrap(),
            json!({ "column": 1, "direction": "descending" })
        );
    }

    #[test]
    fn unknown_fields_and_directions_are_refused() {
        assert!(
            serde_json::from_value::<SortRequest>(json!({ "column": 1, "direction": "up" }))
                .is_err()
        );
        assert!(
            serde_json::from_value::<SortRequest>(
                json!({ "column": 1, "direction": "ascending", "x": 1 })
            )
            .is_err()
        );
    }
}
