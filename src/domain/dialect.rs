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
