//! The messages the page sends to Rust, as JSON objects with a `type`.

use serde::Deserialize;

/// A message from the page.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Message {
    /// The page has loaded and can be shown.
    Ready,
    /// The user asked for a file to open.
    Pick,
}

/// The message in `body`, or `None` for anything that is not one.
#[must_use]
pub fn decode(body: &str) -> Option<Message> {
    serde_json::from_str(body).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_each_message() {
        assert_eq!(decode(r#"{"type":"ready"}"#), Some(Message::Ready));
        assert_eq!(decode(r#"{"type":"pick"}"#), Some(Message::Pick));
    }

    #[test]
    fn ignores_anything_else() {
        assert_eq!(decode(r#"{"type":"explode"}"#), None);
        assert_eq!(decode("ready"), None);
        assert_eq!(decode("{}"), None);
    }
}
