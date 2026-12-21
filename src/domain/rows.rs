//! The rows that a filter keeps, in file order, kept as runs of consecutive
//! rows: a filter that keeps nearly everything, or a block of the file,
//! takes a few runs instead of one number per row.

/// Consecutive rows, and how many rows the runs before it hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    /// The first row.
    start: usize,
    /// How many rows.
    len: usize,
    /// How many rows the runs before this one hold.
    before: usize,
}

/// Row numbers in ascending order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowSet {
    runs: Vec<Run>,
}

impl RowSet {
    /// A set with no rows.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `row`, which comes after every row already in the set.
    pub fn push(&mut self, row: usize) {
        if let Some(last) = self.runs.last_mut()
            && last.start + last.len == row
        {
            last.len += 1;
            return;
        }
        let before = self.count();
        self.runs.push(Run {
            start: row,
            len: 1,
            before,
        });
    }

    /// How many rows the set holds.
    #[must_use]
    pub fn count(&self) -> usize {
        self.runs.last().map_or(0, |run| run.before + run.len)
    }

    /// The rows at positions `first` to `first + count` (fewer where the
    /// set ends sooner), as runs of consecutive rows: (first row, count).
    /// The first row of the set that is `row` or comes after it, with its
    /// position in the set: (position, row). `None` when none does.
    #[must_use]
    pub fn at_or_after(&self, row: usize) -> Option<(usize, usize)> {
        let index = self.runs.partition_point(|run| run.start + run.len <= row);
        let run = self.runs.get(index)?;
        let row = row.max(run.start);
        Some((run.before + row - run.start, row))
    }

    #[must_use]
    pub fn runs(&self, first: usize, count: usize) -> Vec<(usize, usize)> {
        let end = (first + count).min(self.count());
        let mut position = first;
        let mut runs = Vec::new();
        let index = self
            .runs
            .partition_point(|run| run.before + run.len <= first);
        for run in &self.runs[index..] {
            if position >= end {
                break;
            }
            let offset = position - run.before;
            let len = (run.len - offset).min(end - position);
            runs.push((run.start + offset, len));
            position += len;
        }
        runs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(rows: &[usize]) -> RowSet {
        let mut set = RowSet::new();
        for &row in rows {
            set.push(row);
        }
        set
    }

    #[test]
    fn consecutive_rows_make_one_run() {
        let rows = set(&[3, 4, 5, 9, 10, 20]);
        assert_eq!(rows.count(), 6);
        assert_eq!(rows.runs.len(), 3);
        assert_eq!(rows.runs(0, 6), [(3, 3), (9, 2), (20, 1)]);
        assert_eq!(rows.runs[2].before, 5);
    }

    #[test]
    fn the_first_row_at_or_after_one() {
        let rows = set(&[3, 4, 5, 9, 10, 20]);
        assert_eq!(rows.at_or_after(0), Some((0, 3)));
        assert_eq!(rows.at_or_after(3), Some((0, 3)));
        assert_eq!(rows.at_or_after(5), Some((2, 5)));
        assert_eq!(rows.at_or_after(6), Some((3, 9)));
        assert_eq!(rows.at_or_after(10), Some((4, 10)));
        assert_eq!(rows.at_or_after(11), Some((5, 20)));
        assert_eq!(rows.at_or_after(20), Some((5, 20)));
        assert_eq!(rows.at_or_after(21), None);
        assert_eq!(RowSet::new().at_or_after(0), None);
    }

    #[test]
    fn a_window_of_positions() {
        let rows = set(&[3, 4, 5, 9, 10, 20]);
        assert_eq!(rows.runs(1, 3), [(4, 2), (9, 1)]);
        assert_eq!(rows.runs(3, 1), [(9, 1)]);
        assert_eq!(rows.runs(4, 1), [(10, 1)]);
        assert_eq!(rows.runs(4, 100), [(10, 1), (20, 1)]);
        assert_eq!(rows.runs(5, 1), [(20, 1)]);
        assert_eq!(rows.runs(6, 10), []);
        assert_eq!(rows.runs(2, 0), []);
    }

    #[test]
    fn empty() {
        let rows = RowSet::new();
        assert_eq!(rows.count(), 0);
        assert_eq!(rows.runs(0, 10), []);
        assert_eq!(set(&[0]).runs(0, 1), [(0, 1)]);
    }

    #[test]
    fn many_runs() {
        let rows: Vec<usize> = (0..1000).map(|i| i * 2).collect();
        let rows = set(&rows);
        assert_eq!(rows.count(), 1000);
        assert_eq!(rows.runs(500, 2), [(1000, 1), (1002, 1)]);
        assert_eq!(rows.runs(999, 5), [(1998, 1)]);
    }
}
