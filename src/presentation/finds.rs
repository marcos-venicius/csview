//! Find and go to row (FR-31, FR-32) as the page asks for them.

use serde::{Deserialize, Serialize};

use crate::domain::find::{Query, Step};

/// What to look for, as the page sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindRequest {
    /// The text, or the regular expression.
    pub text: String,
    /// Whether `text` is a regular expression.
    pub regex: bool,
    /// Whether case and accents count.
    pub sensitive: bool,
}

impl From<FindRequest> for Query {
    fn from(request: FindRequest) -> Self {
        Self {
            text: request.text,
            regex: request.regex,
            sensitive: request.sensitive,
        }
    }
}

/// Which way to go, as the page names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StepRequest {
    /// To the first match at the active cell or after it.
    Here,
    /// To the next match.
    Next,
    /// To the previous match.
    Previous,
}

impl From<StepRequest> for Step {
    fn from(request: StepRequest) -> Self {
        match request {
            StepRequest::Here => Self::Here,
            StepRequest::Next => Self::Next,
            StepRequest::Previous => Self::Previous,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_a_query() {
        let request: FindRequest =
            serde_json::from_value(json!({ "text": "SP", "regex": true, "sensitive": false }))
                .unwrap();
        assert_eq!(
            Query::from(request),
            Query {
                text: "SP".to_owned(),
                regex: true,
                sensitive: false,
            }
        );
        assert!(
            serde_json::from_value::<FindRequest>(json!({ "text": "SP", "regex": true })).is_err()
        );
    }

    #[test]
    fn reads_steps() {
        let steps: Vec<StepRequest> =
            serde_json::from_value(json!(["here", "next", "previous"])).unwrap();
        let steps: Vec<Step> = steps.into_iter().map(Step::from).collect();
        assert_eq!(steps, [Step::Here, Step::Next, Step::Previous]);
    }
}
