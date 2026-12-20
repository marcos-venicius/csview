//! Splitting bytes into CSV records with csv-core (RFC 4180 quoting).
//!
//! The same reader builds the row index and reads the rows shown on screen,
//! so both always agree on where a record starts and ends.

use csv_core::{ReadRecordResult, Reader, ReaderBuilder};

use super::dialect::Encoding;

/// Where a record lies in the bytes, and how many fields it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordSpan {
    /// Offset of the record's first byte (blank lines before it included).
    pub start: usize,
    /// Offset just past the record's terminator: where the next one starts.
    pub end: usize,
    /// Number of fields in the record.
    pub fields: usize,
}

/// How many field ends csv-core may report per call.
const ENDS_PER_CALL: usize = 64;
/// The starting size of the buffer fields are copied into; it doubles as needed.
const INITIAL_OUTPUT: usize = 4096;

/// Reads records one at a time from a byte slice, starting at a record
/// boundary.
#[derive(Debug)]
pub struct RecordReader<'a> {
    bytes: &'a [u8],
    position: usize,
    reader: Reader,
    output: Vec<u8>,
    field_ends: Vec<usize>,
    finished: bool,
}

impl<'a> RecordReader<'a> {
    /// A reader over `bytes` that starts at `offset`, which must be the start
    /// of a record.
    #[must_use]
    pub fn new(bytes: &'a [u8], offset: usize, delimiter: u8) -> Self {
        Self {
            bytes,
            position: offset.min(bytes.len()),
            reader: ReaderBuilder::new().delimiter(delimiter).build(),
            output: vec![0; INITIAL_OUTPUT],
            field_ends: Vec::new(),
            finished: false,
        }
    }

    /// Moves past the next record without keeping its fields.
    pub fn skip(&mut self) -> Option<RecordSpan> {
        self.advance(false)
    }

    /// Reads the next record, whose fields [`Self::fields`] then returns.
    pub fn read(&mut self) -> Option<RecordSpan> {
        self.advance(true)
    }

    /// The raw fields of the record last returned by [`Self::read`].
    pub fn fields(&self) -> impl Iterator<Item = &[u8]> {
        let starts = std::iter::once(0).chain(self.field_ends.iter().copied());
        starts
            .zip(self.field_ends.iter().copied())
            .map(|(start, end)| &self.output[start..end])
    }

    /// The fields of the record last returned by [`Self::read`], decoded.
    #[must_use]
    pub fn decode(&self, encoding: Encoding) -> Vec<String> {
        self.fields().map(|field| encoding.decode(field)).collect()
    }

    fn advance(&mut self, keep: bool) -> Option<RecordSpan> {
        if self.finished {
            return None;
        }
        let start = self.position;
        let mut written = 0;
        let mut fields = 0;
        let mut ends = [0; ENDS_PER_CALL];
        self.field_ends.clear();
        loop {
            let (result, read, wrote, ended) = self.reader.read_record(
                &self.bytes[self.position..],
                &mut self.output[written..],
                &mut ends,
            );
            self.position += read;
            fields += ended;
            if keep {
                // csv-core counts field ends from the start of the record, not
                // from the start of this call's output.
                self.field_ends.extend_from_slice(&ends[..ended]);
                written += wrote;
            }
            match result {
                ReadRecordResult::InputEmpty | ReadRecordResult::OutputEndsFull => {}
                ReadRecordResult::OutputFull => {
                    if keep {
                        self.output.resize(self.output.len() * 2, 0);
                    }
                }
                ReadRecordResult::Record => {
                    return Some(RecordSpan {
                        start,
                        end: self.position,
                        fields,
                    });
                }
                ReadRecordResult::End => {
                    self.finished = true;
                    return None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UTF8: Encoding = Encoding::Utf8 { bom: false };

    fn read_all(bytes: &[u8], offset: usize, delimiter: u8) -> Vec<(RecordSpan, Vec<String>)> {
        let mut reader = RecordReader::new(bytes, offset, delimiter);
        let mut records = Vec::new();
        while let Some(span) = reader.read() {
            records.push((span, reader.decode(UTF8)));
        }
        records
    }

    fn spans(bytes: &[u8], offset: usize, delimiter: u8) -> Vec<RecordSpan> {
        let mut reader = RecordReader::new(bytes, offset, delimiter);
        std::iter::from_fn(|| reader.skip()).collect()
    }

    fn span(start: usize, end: usize, fields: usize) -> RecordSpan {
        RecordSpan { start, end, fields }
    }

    #[test]
    fn reads_records_and_their_spans() {
        let records = read_all(b"a,b\nc,d,e\n", 0, b',');
        assert_eq!(
            records,
            [
                (span(0, 4, 2), vec!["a".to_owned(), "b".to_owned()]),
                (
                    span(4, 10, 3),
                    vec!["c".to_owned(), "d".to_owned(), "e".to_owned()]
                ),
            ]
        );
    }

    #[test]
    fn reads_the_last_record_without_a_terminator() {
        assert_eq!(spans(b"a,b\nc", 0, b','), [span(0, 4, 2), span(4, 5, 1)]);
    }

    #[test]
    fn reads_nothing_from_empty_input() {
        assert_eq!(spans(b"", 0, b','), []);
        assert_eq!(read_all(b"", 0, b','), []);
    }

    #[test]
    fn returns_nothing_more_after_the_end() {
        let mut reader = RecordReader::new(b"a\n", 0, b',');
        assert!(reader.read().is_some());
        assert_eq!(reader.read(), None);
        assert_eq!(reader.read(), None);
        assert_eq!(reader.skip(), None);
    }

    #[test]
    fn follows_rfc_4180_quoting() {
        let bytes = b"\"x,y\",\"line\nbreak\",\"say \"\"hi\"\"\"\nz\n";
        let records = read_all(bytes, 0, b',');
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].0, span(0, 32, 3));
        assert_eq!(records[0].1, ["x,y", "line\nbreak", "say \"hi\""]);
        assert_eq!(records[1].1, ["z"]);
    }

    #[test]
    fn handles_crlf() {
        // csv-core ends a record at "\r" and takes the "\n" as the start of
        // the next one; either offset is a valid place to resume.
        let records = read_all(b"a,b\r\nc,d\r\n", 0, b',');
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].0, span(0, 4, 2));
        assert_eq!(records[1].0, span(4, 9, 2));
        assert_eq!(records[1].1, ["c", "d"]);
        let resumed = read_all(b"a,b\r\nc,d\r\n", 5, b',');
        assert_eq!(resumed[0].1, ["c", "d"]);
    }

    #[test]
    fn counts_blank_lines_into_the_next_record() {
        assert_eq!(
            spans(b"a\n\n\nb\n", 0, b','),
            [span(0, 2, 1), span(2, 6, 1)]
        );
    }

    #[test]
    fn uses_the_given_delimiter() {
        let records = read_all(b"1,5;2,5\n", 0, b';');
        assert_eq!(records[0].1, ["1,5", "2,5"]);
    }

    #[test]
    fn starts_at_an_offset() {
        let records = read_all(b"a,b\nc,d\n", 4, b',');
        assert_eq!(
            records,
            [(span(4, 8, 2), vec!["c".to_owned(), "d".to_owned()])]
        );
    }

    #[test]
    fn clamps_an_offset_past_the_end() {
        assert_eq!(spans(b"a\n", 10, b','), []);
    }

    #[test]
    fn skip_and_read_agree_on_spans() {
        let bytes = b"a,\"b\nc\",d\r\n\ne,f\ng";
        let read: Vec<RecordSpan> = read_all(bytes, 0, b',').into_iter().map(|r| r.0).collect();
        assert_eq!(read, spans(bytes, 0, b','));
        assert_eq!(read.len(), 3);
    }

    #[test]
    fn keeps_fields_larger_than_the_initial_buffer() {
        let big = "x".repeat(INITIAL_OUTPUT * 3 + 17);
        let bytes = format!("{big},small,{big}\nnext\n");
        let records = read_all(bytes.as_bytes(), 0, b',');
        assert_eq!(records[0].1, [big.as_str(), "small", big.as_str()]);
        assert_eq!(records[1].1, ["next"]);
    }

    #[test]
    fn grows_the_buffer_by_doubling() {
        // Growing by a constant would make reading a large field quadratic.
        let bytes = format!("{}\n", "z".repeat(INITIAL_OUTPUT * 5));
        let mut reader = RecordReader::new(bytes.as_bytes(), 0, b',');
        reader.read();
        assert_eq!(reader.output.len(), INITIAL_OUTPUT * 8);
    }

    #[test]
    fn keeps_more_fields_than_one_call_reports() {
        let fields: Vec<String> = (0..ENDS_PER_CALL * 2 + 5).map(|i| i.to_string()).collect();
        let bytes = format!("{}\n", fields.join(","));
        let records = read_all(bytes.as_bytes(), 0, b',');
        assert_eq!(records[0].0.fields, fields.len());
        assert_eq!(records[0].1, fields);
    }

    #[test]
    fn counts_fields_when_skipping_wide_records() {
        let fields = vec!["v"; ENDS_PER_CALL * 3 + 1];
        let bytes = format!("{}\n", fields.join(","));
        assert_eq!(spans(bytes.as_bytes(), 0, b',')[0].fields, fields.len());
    }

    #[test]
    fn skipping_large_fields_does_not_grow_the_buffer() {
        let bytes = format!("{}\n", "y".repeat(INITIAL_OUTPUT * 4));
        let mut reader = RecordReader::new(bytes.as_bytes(), 0, b',');
        assert_eq!(reader.skip(), Some(span(0, bytes.len(), 1)));
        assert_eq!(reader.output.len(), INITIAL_OUTPUT);
    }

    #[test]
    fn decodes_with_the_given_encoding() {
        let mut reader = RecordReader::new(b"S\xE3o,\x80\n", 0, b',');
        reader.read();
        assert_eq!(reader.decode(Encoding::Windows1252), ["São", "€"]);
    }

    #[test]
    fn fields_are_those_of_the_last_record_read() {
        let mut reader = RecordReader::new(b"a,b\nc\n", 0, b',');
        reader.read();
        reader.read();
        let fields: Vec<&[u8]> = reader.fields().collect();
        assert_eq!(fields, [b"c"]);
    }

    #[test]
    fn keeps_empty_fields() {
        let records = read_all(b",a,,\n", 0, b',');
        assert_eq!(records[0].1, ["", "a", "", ""]);
    }
}
