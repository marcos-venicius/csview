//! The interface text, one translation file per language (FR-64). The same
//! files feed the page and the command line.

use std::collections::HashMap;

use crate::application::settings::Language;

/// The translation file of `language`, as JSON: a flat object of keys to
/// text, where `{name}` marks a value filled in when shown.
#[must_use]
pub const fn source(language: Language) -> &'static str {
    match language {
        Language::PtBr => include_str!("page/i18n/pt-BR.json"),
        Language::EnUs => include_str!("page/i18n/en-US.json"),
    }
}

/// The text of one language, looked up by key.
#[derive(Debug, Clone)]
pub struct Strings {
    texts: HashMap<String, String>,
}

impl Strings {
    /// The text of `language`.
    #[must_use]
    pub fn new(language: Language) -> Self {
        Self {
            texts: serde_json::from_str(source(language)).unwrap_or_default(),
        }
    }

    /// The text under `key`, or the key itself when there is none, so that a
    /// missing translation shows up instead of leaving a blank.
    #[must_use]
    pub fn text<'a>(&'a self, key: &'a str) -> &'a str {
        self.texts.get(key).map_or(key, String::as_str)
    }

    /// The text under `key` with each `{name}` replaced by its value.
    #[must_use]
    pub fn fill(&self, key: &str, values: &[(&str, &str)]) -> String {
        values
            .iter()
            .fold(self.text(key).to_owned(), |text, (name, value)| {
                text.replace(&format!("{{{name}}}"), value)
            })
    }

    /// Every key, in no particular order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.texts.keys().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_each_language() {
        assert_eq!(
            Strings::new(Language::EnUs).text("action.open"),
            "Open file"
        );
        assert_eq!(
            Strings::new(Language::PtBr).text("action.open"),
            "Abrir arquivo"
        );
    }

    #[test]
    fn a_missing_key_shows_itself() {
        assert_eq!(
            Strings::new(Language::EnUs).text("no.such.key"),
            "no.such.key"
        );
    }

    #[test]
    fn fills_in_values() {
        let strings = Strings::new(Language::EnUs);
        assert_eq!(
            strings.fill(
                "status.open_failed",
                &[("file", "a.csv"), ("reason", "gone")]
            ),
            "Could not open a.csv: gone"
        );
        assert_eq!(
            strings.fill("status.open_failed", &[]),
            "Could not open {file}: {reason}"
        );
    }

    #[test]
    fn lists_its_keys() {
        let strings = Strings::new(Language::PtBr);
        assert!(strings.keys().any(|key| key == "action.open"));
        assert_eq!(strings.keys().count(), strings.texts.len());
    }
}
