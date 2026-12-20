//! The user's settings (FR-60, FR-62): the interface language and the theme.

use serde::{Deserialize, Serialize};

use super::options::FileOptions;

/// A language the interface is translated into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    /// Brazilian Portuguese.
    #[serde(rename = "pt-BR")]
    PtBr,
    /// American English, also used when the system's language is neither.
    #[serde(rename = "en-US")]
    EnUs,
}

/// The environment variables that name the system's language, in the order
/// gettext reads them. `LANGUAGE` may hold a list separated by colons.
const LOCALE_VARIABLES: [&str; 4] = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"];

impl Language {
    /// The language's tag, as the page and the translation files name it.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::PtBr => "pt-BR",
            Self::EnUs => "en-US",
        }
    }

    /// The language of a POSIX locale such as `pt_BR.UTF-8`, matched on the
    /// language alone: every Portuguese locale gets pt-BR and every English
    /// one en-US. `None` for any other language, and for `C` and `POSIX`.
    #[must_use]
    pub fn from_locale(locale: &str) -> Option<Self> {
        let language = locale
            .split(['_', '-', '.', '@'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match language.as_str() {
            "pt" => Some(Self::PtBr),
            "en" => Some(Self::EnUs),
            _ => None,
        }
    }

    /// The system's language, from the environment variables `lookup` reads,
    /// or en-US when none of them names a known one (FR-60).
    pub fn from_environment(lookup: impl Fn(&str) -> Option<String>) -> Self {
        LOCALE_VARIABLES
            .iter()
            .filter_map(|name| lookup(name))
            .flat_map(|value| {
                value
                    .split(':')
                    .filter(|locale| !locale.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .find_map(|locale| Self::from_locale(&locale))
            .unwrap_or(Self::EnUs)
    }
}

/// The colour theme (FR-60, FR-63).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    /// Sereno Light or Sereno Dark, following the system as it changes.
    #[default]
    System,
    /// Sereno Dark.
    SerenoDark,
    /// Sereno Light.
    SerenoLight,
}

impl Theme {
    /// The page's `data-theme` value, or `None` to follow the system.
    #[must_use]
    pub const fn attribute(self) -> Option<&'static str> {
        match self {
            Self::System => None,
            Self::SerenoDark => Some("sereno-dark"),
            Self::SerenoLight => Some("sereno-light"),
        }
    }
}

/// What `config.toml` holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// The interface language, or `None` to follow the system's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// The colour theme.
    pub theme: Theme,
    /// How to read every file, unless the command line or the file's own
    /// choice says otherwise.
    #[serde(skip_serializing_if = "FileOptions::is_empty")]
    pub files: FileOptions,
}

impl Settings {
    /// The language to show, given the system's.
    #[must_use]
    pub fn language_or(self, system: Language) -> Language {
        self.language.unwrap_or(system)
    }

    /// These settings with what the user just chose: a language, a theme,
    /// how to read files, or several. A language once chosen stays chosen.
    #[must_use]
    pub fn with(
        self,
        language: Option<Language>,
        theme: Option<Theme>,
        files: Option<FileOptions>,
    ) -> Self {
        Self {
            language: language.or(self.language),
            theme: theme.unwrap_or(self.theme),
            files: files.unwrap_or(self.files),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEMICOLON: FileOptions = FileOptions {
        header: None,
        delimiter: Some(';'),
        encoding: None,
    };

    #[test]
    fn a_choice_changes_only_what_it_names() {
        let start = Settings::default();
        let pt = start.with(Some(Language::PtBr), None, None);
        assert_eq!(
            pt,
            Settings {
                language: Some(Language::PtBr),
                ..Settings::default()
            }
        );
        let dark = pt.with(None, Some(Theme::SerenoDark), None);
        assert_eq!(
            dark,
            Settings {
                language: Some(Language::PtBr),
                theme: Theme::SerenoDark,
                files: FileOptions::default(),
            }
        );
        assert_eq!(dark.with(None, None, None), dark);
        let semicolon = dark.with(None, None, Some(SEMICOLON));
        assert_eq!(
            semicolon,
            Settings {
                files: SEMICOLON,
                ..dark
            }
        );
        assert_eq!(
            semicolon.with(
                Some(Language::EnUs),
                Some(Theme::SerenoLight),
                Some(FileOptions::default())
            ),
            Settings {
                language: Some(Language::EnUs),
                theme: Theme::SerenoLight,
                files: FileOptions::default(),
            }
        );
    }

    #[test]
    fn written_with_how_to_read_files_only_when_chosen() {
        let plain = Settings::default();
        assert_eq!(toml::to_string(&plain).unwrap(), "theme = \"system\"\n");
        let chosen = Settings {
            files: SEMICOLON,
            ..plain
        };
        let text = toml::to_string(&chosen).unwrap();
        assert_eq!(text, "theme = \"system\"\n\n[files]\ndelimiter = \";\"\n");
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), chosen);
    }

    fn environment(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|&(name, value)| (name.to_owned(), value.to_owned()))
            .collect();
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        }
    }

    #[test]
    fn tags() {
        assert_eq!(Language::PtBr.tag(), "pt-BR");
        assert_eq!(Language::EnUs.tag(), "en-US");
    }

    #[test]
    fn reads_the_language_of_a_locale() {
        assert_eq!(Language::from_locale("pt_BR.UTF-8"), Some(Language::PtBr));
        assert_eq!(Language::from_locale("pt_PT"), Some(Language::PtBr));
        assert_eq!(Language::from_locale("PT"), Some(Language::PtBr));
        assert_eq!(Language::from_locale("pt-BR"), Some(Language::PtBr));
        assert_eq!(Language::from_locale("en_GB.UTF-8"), Some(Language::EnUs));
        assert_eq!(Language::from_locale("en@euro"), Some(Language::EnUs));
        assert_eq!(Language::from_locale("en"), Some(Language::EnUs));
    }

    #[test]
    fn other_locales_have_no_language() {
        assert_eq!(Language::from_locale("fr_FR.UTF-8"), None);
        assert_eq!(Language::from_locale("C"), None);
        assert_eq!(Language::from_locale("POSIX"), None);
        assert_eq!(Language::from_locale(""), None);
        assert_eq!(Language::from_locale("ptx"), None);
    }

    #[test]
    fn the_environment_is_read_in_gettext_order() {
        let lookup = environment(&[("LANG", "en_US.UTF-8"), ("LC_MESSAGES", "pt_BR.UTF-8")]);
        assert_eq!(Language::from_environment(lookup), Language::PtBr);

        let lookup = environment(&[("LANG", "pt_BR.UTF-8"), ("LC_ALL", "en_US.UTF-8")]);
        assert_eq!(Language::from_environment(lookup), Language::EnUs);

        let lookup = environment(&[("LC_ALL", "en_US.UTF-8"), ("LANGUAGE", "pt_BR")]);
        assert_eq!(Language::from_environment(lookup), Language::PtBr);
    }

    #[test]
    fn unknown_languages_fall_through_to_the_next_variable() {
        let lookup = environment(&[("LC_ALL", "C"), ("LANG", "pt_BR.UTF-8")]);
        assert_eq!(Language::from_environment(lookup), Language::PtBr);
    }

    #[test]
    fn the_language_list_is_read_in_order() {
        let lookup = environment(&[("LANGUAGE", "fr::pt_BR:en_US"), ("LANG", "en_US")]);
        assert_eq!(Language::from_environment(lookup), Language::PtBr);
    }

    #[test]
    fn english_when_nothing_is_known() {
        assert_eq!(Language::from_environment(environment(&[])), Language::EnUs);
        let lookup = environment(&[("LANG", "de_DE.UTF-8")]);
        assert_eq!(Language::from_environment(lookup), Language::EnUs);
    }

    #[test]
    fn theme_attributes() {
        assert_eq!(Theme::System.attribute(), None);
        assert_eq!(Theme::SerenoDark.attribute(), Some("sereno-dark"));
        assert_eq!(Theme::SerenoLight.attribute(), Some("sereno-light"));
    }

    #[test]
    fn settings_default_to_the_system() {
        let settings = Settings::default();
        assert_eq!(settings.theme, Theme::System);
        assert_eq!(settings.language_or(Language::PtBr), Language::PtBr);
        let chosen = Settings {
            language: Some(Language::EnUs),
            ..Settings::default()
        };
        assert_eq!(chosen.language_or(Language::PtBr), Language::EnUs);
    }

    #[test]
    fn settings_read_from_toml() {
        let settings: Settings =
            toml::from_str("language = \"pt-BR\"\ntheme = \"sereno-dark\"\n").unwrap();
        assert_eq!(
            settings,
            Settings {
                language: Some(Language::PtBr),
                theme: Theme::SerenoDark,
                ..Settings::default()
            }
        );
        let settings: Settings = toml::from_str("theme = \"sereno-light\"\n").unwrap();
        assert_eq!(settings.language, None);
        assert_eq!(settings.theme, Theme::SerenoLight);
        assert!(toml::from_str::<Settings>("colour = \"red\"\n").is_err());
    }

    #[test]
    fn settings_write_to_toml() {
        let text = toml::to_string(&Settings {
            language: Some(Language::EnUs),
            theme: Theme::System,
            ..Settings::default()
        })
        .unwrap();
        assert_eq!(text, "language = \"en-US\"\ntheme = \"system\"\n");
        let text = toml::to_string(&Settings::default()).unwrap();
        assert_eq!(text, "theme = \"system\"\n");
    }
}
