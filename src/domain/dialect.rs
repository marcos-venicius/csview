//! How a CSV file is written: its delimiter, its text encoding and whether its
//! first record is a header.

/// The byte order mark a UTF-8 file may start with.
pub const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// The text encoding of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// UTF-8; `bom` tells whether the file starts with a byte order mark.
    Utf8 { bom: bool },
    /// Windows-1252, which also covers ISO-8859-1 (Latin-1).
    Windows1252,
}

impl Encoding {
    /// How many bytes at the start of the file belong to the encoding (the
    /// byte order mark) rather than to the data.
    #[must_use]
    pub fn preamble_len(self) -> usize {
        match self {
            Self::Utf8 { bom: true } => UTF8_BOM.len(),
            Self::Utf8 { bom: false } | Self::Windows1252 => 0,
        }
    }

    /// Decodes the bytes of one field. Invalid sequences become U+FFFD.
    #[must_use]
    pub fn decode(self, bytes: &[u8]) -> String {
        match self {
            Self::Utf8 { .. } => String::from_utf8_lossy(bytes).into_owned(),
            Self::Windows1252 => encoding_rs::WINDOWS_1252
                .decode_without_bom_handling(bytes)
                .0
                .into_owned(),
        }
    }

    /// `text` written in this encoding, or the characters it cannot hold,
    /// each once, in the order they come.
    ///
    /// # Errors
    ///
    /// The characters this encoding has no byte for.
    pub fn encode(self, text: &str) -> Result<Vec<u8>, Vec<char>> {
        let mut missing = Vec::new();
        let bytes = self.encode_with(text, |character| {
            if !missing.contains(&character) {
                missing.push(character);
            }
        });
        if missing.is_empty() {
            Ok(bytes)
        } else {
            Err(missing)
        }
    }

    /// `text` with each character this encoding cannot hold written as "?".
    #[must_use]
    pub fn replace_missing(self, text: &str) -> String {
        self.decode(&self.encode_lossy(text))
    }

    /// `text` in this encoding, with `missing` told of each character it
    /// cannot hold, which is written as "?".
    fn encode_with(self, text: &str, mut missing: impl FnMut(char)) -> Vec<u8> {
        match self {
            Self::Utf8 { .. } => text.as_bytes().to_vec(),
            Self::Windows1252 => text
                .chars()
                .map(|character| {
                    windows_1252_byte(character).unwrap_or_else(|| {
                        missing(character);
                        b'?'
                    })
                })
                .collect(),
        }
    }

    /// `text` in this encoding, with "?" for each character it cannot hold,
    /// as [`Encoding::replace_missing`] writes it.
    #[must_use]
    pub fn encode_lossy(self, text: &str) -> Vec<u8> {
        self.encode_with(text, |_| {})
    }
}

/// The Windows-1252 byte for `character`, if it has one.
fn windows_1252_byte(character: char) -> Option<u8> {
    if character.is_ascii() {
        return u8::try_from(character).ok();
    }
    (0x80..=0xFF_u8).find(|&byte| {
        encoding_rs::WINDOWS_1252
            .decode_without_bom_handling(&[byte])
            .0
            .starts_with(character)
    })
}

/// Everything needed to read a CSV file's bytes as records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dialect {
    /// The byte between fields.
    pub delimiter: u8,
    /// The text encoding.
    pub encoding: Encoding,
    /// Whether the first record names the columns.
    pub has_header: bool,
}

/// Whether `byte` can separate fields: any ASCII character but the quote
/// and the line breaks, which CSV gives other meanings.
#[must_use]
pub const fn is_delimiter(byte: u8) -> bool {
    byte.is_ascii() && !matches!(byte, b'"' | b'\r' | b'\n')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_what_the_encoding_holds() {
        let utf8 = Encoding::Utf8 { bom: false };
        assert_eq!(
            utf8.encode("ação → 😀"),
            Ok("ação → 😀".as_bytes().to_vec())
        );
        let latin = Encoding::Windows1252;
        assert_eq!(latin.encode("ação €"), Ok(b"a\xe7\xe3o \x80".to_vec()));
        assert_eq!(latin.encode(""), Ok(Vec::new()));
        assert_eq!(latin.encode("a → b → ✓"), Err(vec!['→', '✓']));
    }

    #[test]
    fn writes_what_the_encoding_does_not_hold_as_a_question_mark() {
        let latin = Encoding::Windows1252;
        assert_eq!(latin.replace_missing("é → ü"), "é ? ü");
        assert_eq!(latin.encode_lossy("é → ü"), b"\xe9 ? \xfc");
        let utf8 = Encoding::Utf8 { bom: true };
        assert_eq!(utf8.replace_missing("é → ü"), "é → ü");
        assert_eq!(utf8.encode_lossy("→"), "→".as_bytes());
    }

    #[test]
    fn delimiters() {
        for byte in [b',', b';', b'\t', b'|', b'=', b' ', b'a', 0x7F] {
            assert!(is_delimiter(byte), "{byte}");
        }
        for byte in [b'"', b'\r', b'\n', 0x80, 0xE9] {
            assert!(!is_delimiter(byte), "{byte}");
        }
    }

    #[test]
    fn only_a_utf8_bom_is_a_preamble() {
        assert_eq!(Encoding::Utf8 { bom: true }.preamble_len(), 3);
        assert_eq!(Encoding::Utf8 { bom: false }.preamble_len(), 0);
        assert_eq!(Encoding::Windows1252.preamble_len(), 0);
    }

    #[test]
    fn decodes_utf8() {
        let decoded = Encoding::Utf8 { bom: false }.decode("São Paulo".as_bytes());
        assert_eq!(decoded, "São Paulo");
    }

    #[test]
    fn decodes_invalid_utf8_lossily() {
        assert_eq!(Encoding::Utf8 { bom: true }.decode(b"a\xFFb"), "a\u{FFFD}b");
    }

    #[test]
    fn decodes_windows_1252() {
        // 0xE3 is "ã" and 0x80 is the euro sign, which Latin-1 lacks.
        assert_eq!(Encoding::Windows1252.decode(b"S\xE3o \x80"), "São €");
    }
}
