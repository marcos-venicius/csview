//! The selection (FR-43) as the page sends it, to count (FR-56) or copy
//! (FR-44).

use serde::{Deserialize, Serialize};

use crate::application::selecting::Range;

/// A block of cells: rows by their place among the rows shown (from 0),
/// `lastRow` `null` for "to the last row shown", and columns (from 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RangeRequest {
    /// The first row.
    pub first_row: usize,
    /// The last row, or `None` for the last one shown.
    pub last_row: Option<usize>,
    /// The first column.
    pub first_column: usize,
    /// The last column.
    pub last_column: usize,
}

impl From<RangeRequest> for Range {
    fn from(request: RangeRequest) -> Self {
        Self {
            first_row: request.first_row,
            last_row: request.last_row,
            first_column: request.first_column,
            last_column: request.last_column,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_a_block() {
        let request: RangeRequest = serde_json::from_value(
            json!({ "firstRow": 2, "lastRow": null, "firstColumn": 1, "lastColumn": 3 }),
        )
        .unwrap();
        assert_eq!(
            Range::from(request),
            Range {
                first_row: 2,
                last_row: None,
                first_column: 1,
                last_column: 3,
            }
        );
        let request: Result<RangeRequest, _> = serde_json::from_value(
            json!({ "firstRow": 0, "lastRow": 1, "firstColumn": 0, "lastColumn": 0, "x": 1 }),
        );
        assert!(request.is_err());
    }
}
