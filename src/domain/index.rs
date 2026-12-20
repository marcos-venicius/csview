//! The sparse row index: where every [`STRIDE`]-th record starts, plus what
//! was learned about the records on the way.
//!
//! Reaching record `n` means jumping to checkpoint `n / STRIDE` and skipping
//! `n % STRIDE` records from there, so the index costs one offset per
//! [`STRIDE`] records instead of one per record.

use super::records::RecordSpan;

/// How many records lie between two checkpoints.
pub const STRIDE: usize = 1024;

/// What the index knows so far. It grows while the file is scanned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowIndex {
    checkpoints: Vec<usize>,
    records: usize,
    first_record_fields: Option<usize>,
    max_fields: usize,
    ragged_records: usize,
    scanned_to: usize,
    complete: bool,
}

/// Where to start reading to reach a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    /// The offset of a record boundary at or before the record.
    pub offset: usize,
    /// How many records to skip from `offset`.
    pub skip: usize,
}

impl RowIndex {
    /// An empty index for data that starts at `data_start`.
    #[must_use]
    pub fn new(data_start: usize) -> Self {
        Self {
            checkpoints: vec![data_start],
            records: 0,
            first_record_fields: None,
            max_fields: 0,
            ragged_records: 0,
            scanned_to: data_start,
            complete: false,
        }
    }

    /// Adds the records that follow those already indexed.
    pub fn extend(&mut self, spans: &[RecordSpan]) {
        for span in spans {
            self.records += 1;
            match self.first_record_fields {
                None => self.first_record_fields = Some(span.fields),
                Some(fields) if fields != span.fields => self.ragged_records += 1,
                Some(_) => {}
            }
            self.max_fields = self.max_fields.max(span.fields);
            self.scanned_to = span.end;
            if self.records.is_multiple_of(STRIDE) {
                self.checkpoints.push(span.end);
            }
        }
    }

    /// Marks the scan as finished at `end`, the length of the data.
    pub fn finish(&mut self, end: usize) {
        self.scanned_to = end;
        self.complete = true;
    }

    /// Where to start reading to reach `record`, or `None` while the scan has
    /// not got near it yet.
    #[must_use]
    pub fn locate(&self, record: usize) -> Option<Location> {
        self.checkpoints
            .get(record / STRIDE)
            .map(|&offset| Location {
                offset,
                skip: record % STRIDE,
            })
    }

    /// How many records have been indexed.
    #[must_use]
    pub fn records(&self) -> usize {
        self.records
    }

    /// The largest number of fields any indexed record has.
    #[must_use]
    pub fn max_fields(&self) -> usize {
        self.max_fields
    }

    /// How many indexed records have a different number of fields than the
    /// first record.
    #[must_use]
    pub fn ragged_records(&self) -> usize {
        self.ragged_records
    }

    /// The offset up to which the data has been scanned.
    #[must_use]
    pub fn scanned_to(&self) -> usize {
        self.scanned_to
    }

    /// Whether the whole file has been scanned.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.complete
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `count` records of `fields` fields, each `len` bytes long, from `start`.
    fn records(start: usize, count: usize, len: usize, fields: usize) -> Vec<RecordSpan> {
        (0..count)
            .map(|i| RecordSpan {
                start: start + i * len,
                end: start + (i + 1) * len,
                fields,
            })
            .collect()
    }

    #[test]
    fn starts_empty_at_the_data_start() {
        let index = RowIndex::new(3);
        assert_eq!(index.records(), 0);
        assert_eq!(index.max_fields(), 0);
        assert_eq!(index.ragged_records(), 0);
        assert_eq!(index.scanned_to(), 3);
        assert!(!index.is_complete());
        assert_eq!(index.locate(0), Some(Location { offset: 3, skip: 0 }));
    }

    #[test]
    fn locates_records_through_checkpoints() {
        let mut index = RowIndex::new(3);
        index.extend(&records(3, STRIDE * 2 + 10, 10, 2));
        assert_eq!(index.locate(0), Some(Location { offset: 3, skip: 0 }));
        assert_eq!(index.locate(5), Some(Location { offset: 3, skip: 5 }));
        assert_eq!(
            index.locate(STRIDE - 1),
            Some(Location {
                offset: 3,
                skip: STRIDE - 1
            })
        );
        let second = 3 + STRIDE * 10;
        assert_eq!(
            index.locate(STRIDE),
            Some(Location {
                offset: second,
                skip: 0
            })
        );
        assert_eq!(
            index.locate(STRIDE * 2 + 9),
            Some(Location {
                offset: second + STRIDE * 10,
                skip: 9
            })
        );
        assert_eq!(index.locate(STRIDE * 3), None);
    }

    #[test]
    fn has_no_checkpoint_until_a_stride_is_complete() {
        let mut index = RowIndex::new(0);
        index.extend(&records(0, STRIDE - 1, 4, 1));
        assert_eq!(index.locate(STRIDE), None);
        index.extend(&records((STRIDE - 1) * 4, 1, 4, 1));
        assert_eq!(
            index.locate(STRIDE),
            Some(Location {
                offset: STRIDE * 4,
                skip: 0
            })
        );
    }

    #[test]
    fn grows_across_calls_like_in_one() {
        let all = records(0, STRIDE * 3 + 7, 5, 3);
        let mut whole = RowIndex::new(0);
        whole.extend(&all);
        let mut parts = RowIndex::new(0);
        for chunk in all.chunks(100) {
            parts.extend(chunk);
        }
        assert_eq!(whole, parts);
    }

    #[test]
    fn counts_records_and_tracks_the_scan() {
        let mut index = RowIndex::new(0);
        index.extend(&records(0, 5, 7, 2));
        assert_eq!(index.records(), 5);
        assert_eq!(index.scanned_to(), 35);
        assert!(!index.is_complete());
        index.finish(40);
        assert_eq!(index.scanned_to(), 40);
        assert!(index.is_complete());
    }

    #[test]
    fn counts_ragged_records_against_the_first() {
        let mut index = RowIndex::new(0);
        let fields = [3, 3, 2, 3, 5, 3];
        let spans: Vec<RecordSpan> = fields
            .iter()
            .enumerate()
            .map(|(i, &fields)| RecordSpan {
                start: i,
                end: i + 1,
                fields,
            })
            .collect();
        index.extend(&spans);
        assert_eq!(index.ragged_records(), 2);
        assert_eq!(index.max_fields(), 5);
    }

    #[test]
    fn a_ragged_first_record_sets_the_reference() {
        let mut index = RowIndex::new(0);
        index.extend(&records(0, 1, 1, 4));
        index.extend(&records(1, 3, 1, 2));
        assert_eq!(index.ragged_records(), 3);
        assert_eq!(index.max_fields(), 4);
    }
}
