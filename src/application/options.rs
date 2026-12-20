//! How to read a file, as the user chose it (FR-13 to FR-15): whether its
//! first row is a header, its delimiter and its encoding, each one either
//! fixed or left to detection. The settings hold the choice for every file;
//! a file can have its own, remembered with it in the recent files.

use serde::{Deserialize, Serialize};

use crate::domain::detect::Overrides;
use crate::domain::dialect::{Encoding, is_delimiter};

/// An encoding the user can choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EncodingChoice {
    /// UTF-8, with or without a byte order mark.
    #[serde(rename = "utf-8")]
    Utf8,
    /// Windows-1252, which also reads Latin-1.
    #[serde(rename = "windows-1252")]
    Windows1252,
}

/// How to read a file: each choice `None` to leave it to what comes next
/// (see [`FileOptions::or`]), and in the end to detection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FileOptions {
    /// Whether the first row names the columns.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<bool>,
    /// The character between fields. One that cannot be (see
    /// [`is_delimiter`]) counts as none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delimiter: Option<char>,
    /// The encoding.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoding: Option<EncodingChoice>,
}

impl FileOptions {
    /// Whether nothing is chosen.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// These choices, and `fallback`'s where these leave one open.
    #[must_use]
    pub fn or(self, fallback: Self) -> Self {
        Self {
            header: self.header.or(fallback.header),
            delimiter: self.delimiter().map(char::from).or(fallback.delimiter),
            encoding: self.encoding.or(fallback.encoding),
        }
    }

    /// The choices as detection takes them.
    #[must_use]
    pub fn overrides(self) -> Overrides {
        Overrides {
            delimiter: self.delimiter(),
            encoding: self.encoding.map(|encoding| match encoding {
                EncodingChoice::Utf8 => Encoding::Utf8 { bom: false },
                EncodingChoice::Windows1252 => Encoding::Windows1252,
            }),
            has_header: self.header,
        }
    }

    /// The choices the command line made.
    #[must_use]
    pub fn from_overrides(overrides: Overrides) -> Self {
        Self {
            header: overrides.has_header,
            delimiter: overrides.delimiter.map(char::from),
            encoding: overrides.encoding.map(|encoding| match encoding {
                Encoding::Utf8 { .. } => EncodingChoice::Utf8,
                Encoding::Windows1252 => EncodingChoice::Windows1252,
            }),
        }
    }

    /// The delimiter, when it is one.
    fn delimiter(self) -> Option<u8> {
        let byte = u8::try_from(self.delimiter?).ok()?;
        is_delimiter(byte).then_some(byte)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEMICOLON: FileOptions = FileOptions {
        header: Some(false),
        delimiter: Some(';'),
        encoding: Some(EncodingChoice::Windows1252),
    };

    #[test]
    fn empty() {
        assert!(FileOptions::default().is_empty());
        assert!(!SEMICOLON.is_empty());
        for options in [
            FileOptions {
                header: Some(true),
                ..FileOptions::default()
            },
            FileOptions {
                delimiter: Some(','),
                ..FileOptions::default()
            },
            FileOptions {
                encoding: Some(EncodingChoice::Utf8),
                ..FileOptions::default()
            },
        ] {
            assert!(!options.is_empty(), "{options:?}");
        }
    }

    #[test]
    fn choices_fall_back_one_by_one() {
        let comma = FileOptions {
            delimiter: Some(','),
            ..FileOptions::default()
        };
        assert_eq!(
            comma.or(SEMICOLON),
            FileOptions {
                delimiter: Some(','),
                ..SEMICOLON
            }
        );
        assert_eq!(SEMICOLON.or(comma), SEMICOLON);
        assert_eq!(FileOptions::default().or(SEMICOLON), SEMICOLON);
        let quote = FileOptions {
            delimiter: Some('"'),
            ..FileOptions::default()
        };
        assert_eq!(quote.or(SEMICOLON).delimiter, Some(';'), "no delimiter");
    }

    #[test]
    fn as_detection_takes_them() {
        assert_eq!(
            SEMICOLON.overrides(),
            Overrides {
                delimiter: Some(b';'),
                encoding: Some(Encoding::Windows1252),
                has_header: Some(false),
            }
        );
        let utf8 = FileOptions {
            encoding: Some(EncodingChoice::Utf8),
            header: Some(true),
            delimiter: Some('\t'),
        };
        assert_eq!(
            utf8.overrides(),
            Overrides {
                delimiter: Some(b'\t'),
                encoding: Some(Encoding::Utf8 { bom: false }),
                has_header: Some(true),
            }
        );
        assert_eq!(FileOptions::default().overrides(), Overrides::default());
        for bad in ['"', '\n', 'é', '€'] {
            let options = FileOptions {
                delimiter: Some(bad),
                ..FileOptions::default()
            };
            assert_eq!(options.overrides().delimiter, None, "{bad:?}");
        }
    }

    #[test]
    fn from_the_command_line() {
        assert_eq!(
            FileOptions::from_overrides(SEMICOLON.overrides()),
            SEMICOLON
        );
        let bom = Overrides {
            encoding: Some(Encoding::Utf8 { bom: true }),
            ..Overrides::default()
        };
        assert_eq!(
            FileOptions::from_overrides(bom).encoding,
            Some(EncodingChoice::Utf8)
        );
        assert_eq!(
            FileOptions::from_overrides(Overrides::default()),
            FileOptions::default()
        );
    }

    #[test]
    fn written_and_read() {
        let text = toml::to_string(&SEMICOLON).unwrap();
        assert_eq!(
            text,
            "header = false\ndelimiter = \";\"\nencoding = \"windows-1252\"\n"
        );
        assert_eq!(toml::from_str::<FileOptions>(&text).unwrap(), SEMICOLON);
        assert_eq!(toml::to_string(&FileOptions::default()).unwrap(), "");
        assert!(toml::from_str::<FileOptions>("colour = 1").is_err());
    }
}
