//! How a record is written back into a CSV file (FR-19): quotes only where
//! a field needs them, and each record ending as it ended in the file.

/// The line breaks a record ended with in the file: the `\r` and `\n` bytes
/// at its end, none for a last record with no line break.
///
/// A field that ends the record holds a line break only between quotes,
/// so the bytes after its closing quote are the record's own.
#[must_use]
pub fn terminator(record: &[u8]) -> &[u8] {
    let kept = record.len() - trailing_breaks(record);
    &record[kept..]
}

/// The blank lines before a record, which the file had and the reader
/// passes over.
#[must_use]
pub fn blank_lines(record: &[u8]) -> &[u8] {
    let blank = record.iter().take_while(|byte| is_break(**byte)).count();
    &record[..blank]
}

/// Whether `field` must be quoted to be read back as it is: it holds the
/// delimiter, a quote or a line break.
#[must_use]
pub fn needs_quotes(field: &[u8], delimiter: u8) -> bool {
    field
        .iter()
        .any(|&byte| byte == delimiter || byte == b'"' || is_break(byte))
}

/// Writes a record's `fields` to `out`, separated by `delimiter`, each
/// quoted only when it needs to be. A record of one empty field is written
/// as `""`: written bare, it would be a blank line, which is no record.
pub fn push_record<'a>(
    out: &mut Vec<u8>,
    fields: impl IntoIterator<Item = &'a [u8]>,
    delimiter: u8,
) {
    let start = out.len();
    let mut count = 0;
    for field in fields {
        if count > 0 {
            out.push(delimiter);
        }
        push_field(out, field, delimiter);
        count += 1;
    }
    if count == 1 && out.len() == start {
        out.extend_from_slice(b"\"\"");
    }
}

/// Writes one field, quoted with its quotes doubled when it needs to be.
fn push_field(out: &mut Vec<u8>, field: &[u8], delimiter: u8) {
    if !needs_quotes(field, delimiter) {
        out.extend_from_slice(field);
        return;
    }
    out.push(b'"');
    for &byte in field {
        if byte == b'"' {
            out.push(b'"');
        }
        out.push(byte);
    }
    out.push(b'"');
}

/// How many `\r` and `\n` bytes `record` ends with.
fn trailing_breaks(record: &[u8]) -> usize {
    record
        .iter()
        .rev()
        .take_while(|byte| is_break(**byte))
        .count()
}

const fn is_break(byte: u8) -> bool {
    matches!(byte, b'\r' | b'\n')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_ends_as_it_ended() {
        assert_eq!(terminator(b"a,b\r\n"), b"\r\n");
        assert_eq!(terminator(b"a,b\n"), b"\n");
        assert_eq!(terminator(b"a,b\r"), b"\r");
        assert_eq!(terminator(b"a,b"), b"");
        assert_eq!(
            terminator(b"a,\"b\n\"\n"),
            b"\n",
            "a break inside quotes is the field's"
        );
        assert_eq!(terminator(b"\n\na\n"), b"\n");
    }

    #[test]
    fn the_blank_lines_before_a_record() {
        assert_eq!(blank_lines(b"\n\r\na,b\n"), b"\n\r\n");
        assert_eq!(blank_lines(b"a,b\n"), b"");
        assert_eq!(blank_lines(b""), b"");
    }

    #[test]
    fn quotes_only_what_needs_them() {
        assert!(!needs_quotes(b"plain text", b','));
        assert!(!needs_quotes(b"", b','));
        assert!(needs_quotes(b"a,b", b','));
        assert!(!needs_quotes(b"a,b", b';'));
        assert!(needs_quotes(b"a;b", b';'));
        assert!(needs_quotes(b"say \"hi\"", b','));
        assert!(needs_quotes(b"two\nlines", b','));
        assert!(needs_quotes(b"two\rlines", b','));
    }

    fn record(fields: &[&str], delimiter: u8) -> String {
        let mut out = b"before|".to_vec();
        push_record(
            &mut out,
            fields.iter().map(|field| field.as_bytes()),
            delimiter,
        );
        String::from_utf8(out).expect("UTF-8")
    }

    #[test]
    fn writes_a_record() {
        assert_eq!(record(&["1", "Rio", ""], b','), "before|1,Rio,");
        assert_eq!(
            record(&["a,b", "say \"hi\"", "x\ny"], b','),
            "before|\"a,b\",\"say \"\"hi\"\"\",\"x\ny\""
        );
        assert_eq!(record(&["a,b", "c;d"], b';'), "before|a,b;\"c;d\"");
        assert_eq!(record(&[",", ""], b','), "before|\",\",");
    }

    #[test]
    fn a_lone_empty_field_is_not_a_blank_line() {
        assert_eq!(record(&[""], b','), "before|\"\"");
        assert_eq!(record(&["", ""], b','), "before|,");
        assert_eq!(record(&[], b','), "before|");
    }
}
