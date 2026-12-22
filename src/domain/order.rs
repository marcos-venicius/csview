//! The columns of a file as the user arranged them (FR-38, FR-39): which
//! columns of the file are still there, in their order, and where the
//! columns added sit among them. The file is never touched before saving.
//!
//! A column is named by a key that never changes: a column of the file by
//! its number in the file (from 0), a column added by a number from
//! [`ADDED`] on. A column's position is where it is now, from 0. A column
//! added as a copy of another (duplicated) reads the file's field that the
//! copied one read, if any, so that copying a column costs nothing however
//! many rows the file has.
//!
//! Fields of a row past the columns arranged (a row longer than the rest)
//! follow them, in order, as the file has them.

use std::collections::BTreeMap;

pub use super::layout::ADDED;

/// The columns, as arranged: `None` in [`super::edits::Edits`] while they
/// are those of the file, as it has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    /// The key of the column at each position.
    keys: Vec<usize>,
    /// The file's field each column added as a copy reads.
    sources: BTreeMap<usize, usize>,
    /// How many columns of the file were arranged: fields from there on
    /// follow the columns arranged.
    width: usize,
    /// How many fields a row of the file has when it has every column of
    /// the header: such a row has every column added, as an empty field.
    full: usize,
    /// How many columns were ever added: the next one is `ADDED + added`.
    added: usize,
}

/// A field of a row, as [`Order::slots`] arranges them: the column with
/// `key`, reading the file's field `field`, if it reads one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    /// The column's key, which its changes are kept by.
    pub key: usize,
    /// The field of the file it reads.
    pub field: Option<usize>,
}

impl Order {
    /// The columns of a file of `width` columns, as it has them, where a
    /// row of `full` fields has every column of the header.
    #[must_use]
    pub fn new(width: usize, full: usize) -> Self {
        Self {
            keys: (0..width).collect(),
            sources: BTreeMap::new(),
            width,
            full,
            added: 0,
        }
    }

    /// How many columns there are, for a file whose longest row has
    /// `columns` fields.
    #[must_use]
    pub fn len(&self, columns: usize) -> usize {
        self.keys.len() + columns.saturating_sub(self.width)
    }

    /// The key of the column at `position`.
    #[must_use]
    pub fn key(&self, position: usize) -> usize {
        self.keys
            .get(position)
            .copied()
            .unwrap_or_else(|| self.width + (position - self.keys.len()))
    }

    /// Where the column with `key` is, if it is still there.
    #[must_use]
    pub fn position(&self, key: usize) -> Option<usize> {
        self.keys.iter().position(|&each| each == key).or_else(|| {
            (self.width..ADDED)
                .contains(&key)
                .then(|| self.keys.len() + (key - self.width))
        })
    }

    /// The field of the file the column with `key` reads, if it reads one.
    #[must_use]
    pub fn field(&self, key: usize) -> Option<usize> {
        if key < ADDED {
            Some(key)
        } else {
            self.sources.get(&key).copied()
        }
    }

    /// The field of the file the column at `position` reads, if any.
    #[must_use]
    pub fn source(&self, position: usize) -> Option<usize> {
        self.field(self.key(position))
    }

    /// The columns a row of `fields` fields of the file has, in order: the
    /// columns arranged, then its fields past them, up to `reach` (past its
    /// last field, where a change was written). A column it has no field of
    /// comes only where a later one needs it, unless `written` says it holds
    /// a change; a column added comes for a row with every column of the
    /// header.
    #[must_use]
    pub fn slots(&self, fields: usize, reach: usize, written: impl Fn(usize) -> bool) -> Vec<Slot> {
        let mut slots: Vec<Slot> = self
            .keys
            .iter()
            .map(|&key| Slot {
                key,
                field: self.field(key),
            })
            .chain((self.width..fields.max(reach)).map(|field| Slot {
                key: field,
                field: Some(field),
            }))
            .collect();
        let has = |slot: &Slot| {
            let read = match slot.field {
                Some(field) => field < fields,
                None => fields >= self.full,
            };
            read || written(slot.key)
        };
        let len = slots.iter().rposition(has).map_or(0, |last| last + 1);
        slots.truncate(len);
        slots
    }

    /// Adds `count` empty columns at `position`, before the column there.
    /// Gives their keys.
    pub fn insert(&mut self, position: usize, count: usize) -> Vec<usize> {
        let keys: Vec<usize> = (0..count).map(|n| ADDED + self.added + n).collect();
        self.added += count;
        self.place(position, &keys);
        keys
    }

    /// Adds a copy of each column of `keys` at `position`, each reading the
    /// field the column copied reads. Gives the keys of the copies.
    pub fn copy(&mut self, position: usize, keys: &[usize]) -> Vec<usize> {
        let copies = self.insert(position, keys.len());
        for (&copy, &key) in copies.iter().zip(keys) {
            if let Some(field) = self.field(key) {
                self.sources.insert(copy, field);
            }
        }
        copies
    }

    /// Deletes the columns at `positions`. Gives their keys.
    pub fn delete(&mut self, positions: &[usize]) -> Vec<usize> {
        self.arrange_to(positions.iter().max().map_or(0, |last| last + 1));
        let keys: Vec<usize> = positions
            .iter()
            .map(|&position| self.key(position))
            .collect();
        self.keys.retain(|key| !keys.contains(key));
        keys
    }

    /// Moves the columns at `positions` so that they stand, in the order
    /// of `positions`, before the column now at `to` (at the end for the
    /// number of columns).
    pub fn r#move(&mut self, positions: &[usize], to: usize) {
        self.arrange_to(positions.iter().max().map_or(to, |last| to.max(last + 1)));
        let keys: Vec<usize> = positions
            .iter()
            .map(|&position| self.key(position))
            .collect();
        let before = (to..self.keys.len())
            .map(|at| self.keys[at])
            .find(|key| !keys.contains(key));
        self.keys.retain(|key| !keys.contains(key));
        let at = before.map_or(self.keys.len(), |key| {
            self.position(key).unwrap_or(self.keys.len())
        });
        self.place(at, &keys);
    }

    /// Puts `keys` at `position`, arranging the fields past the columns up
    /// to it first.
    fn place(&mut self, position: usize, keys: &[usize]) {
        self.arrange_to(position);
        self.keys.splice(position..position, keys.iter().copied());
    }

    /// Arranges the columns up to `position`: those past the columns
    /// arranged, fields of a longer row, join them, in order.
    fn arrange_to(&mut self, position: usize) {
        while self.keys.len() < position {
            self.keys.push(self.width);
            self.width += 1;
        }
    }
}

/// Where columns went from the order `before` to the order `after` (none
/// for the file's own), for a file whose longest row has `columns` fields:
/// for each position before, its position after, if the column is still
/// there.
#[must_use]
pub fn moves(before: Option<&Order>, after: Option<&Order>, columns: usize) -> Vec<Option<usize>> {
    let count = before.map_or(columns, |order| order.len(columns));
    (0..count)
        .map(|position| {
            let key = before.map_or(position, |order| order.key(position));
            match after {
                Some(order) => order.position(key),
                None => (key < ADDED).then_some(key),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(order: &Order, columns: usize) -> Vec<usize> {
        (0..order.len(columns))
            .map(|position| order.key(position))
            .collect()
    }

    fn fields(slots: &[Slot]) -> Vec<Option<usize>> {
        slots.iter().map(|slot| slot.field).collect()
    }

    #[test]
    fn a_new_order_is_the_file_s() {
        let order = Order::new(3, 3);
        assert_eq!(order.len(3), 3);
        assert_eq!(keys(&order, 3), [0, 1, 2]);
        assert_eq!(order.len(5), 5, "a longer row's fields follow");
        assert_eq!(order.key(4), 4);
        assert_eq!(order.source(1), Some(1));
        assert_eq!(
            fields(&order.slots(3, 3, |_| false)),
            [Some(0), Some(1), Some(2)]
        );
        assert_eq!(
            fields(&order.slots(5, 5, |_| false)),
            [Some(0), Some(1), Some(2), Some(3), Some(4)]
        );
    }

    #[test]
    fn columns_inserted_are_empty_and_new() {
        let mut order = Order::new(3, 3);
        let added = order.insert(1, 2);
        assert_eq!(added, [ADDED, ADDED + 1]);
        assert_eq!(keys(&order, 3), [0, ADDED, ADDED + 1, 1, 2]);
        assert_eq!(order.source(1), None);
        assert_eq!(order.source(3), Some(1));
        assert_eq!(order.position(1), Some(3));
        assert_eq!(order.insert(0, 1), [ADDED + 2], "keys are never reused");
    }

    #[test]
    fn a_full_row_has_every_column_added() {
        let mut order = Order::new(2, 2);
        order.insert(2, 1);
        assert_eq!(
            fields(&order.slots(2, 2, |_| false)),
            [Some(0), Some(1), None]
        );
    }

    #[test]
    fn a_short_row_keeps_its_fields_with_empty_ones_only_between() {
        let mut order = Order::new(3, 3);
        order.insert(3, 1);
        assert_eq!(fields(&order.slots(2, 2, |_| false)), [Some(0), Some(1)]);
        assert_eq!(fields(&order.slots(0, 0, |_| false)), []);
        // Its last field moved first: the columns before it are empty.
        order.r#move(&[1], 0);
        assert_eq!(fields(&order.slots(2, 2, |_| false)), [Some(1), Some(0)]);
        order.r#move(&[0], 4);
        assert_eq!(
            fields(&order.slots(2, 2, |_| false)),
            [Some(0), Some(2), None, Some(1)]
        );
        // A change written in a column the row has no field of keeps it.
        assert_eq!(
            fields(&order.slots(1, 1, |key| key == ADDED)),
            [Some(0), Some(2), None]
        );
    }

    #[test]
    fn a_copy_reads_the_field_the_column_copied_reads() {
        let mut order = Order::new(2, 2);
        let copies = order.copy(1, &[0]);
        assert_eq!(copies, [ADDED]);
        assert_eq!(
            fields(&order.slots(2, 2, |_| false)),
            [Some(0), Some(0), Some(1)]
        );
        let empty = order.insert(0, 1)[0];
        let again = order.copy(4, &[ADDED, empty]);
        assert_eq!(order.field(again[0]), Some(0), "a copy of a copy");
        assert_eq!(order.field(again[1]), None, "a copy of an empty column");
    }

    #[test]
    fn columns_deleted_are_gone() {
        let mut order = Order::new(4, 4);
        assert_eq!(order.delete(&[3, 1]), [3, 1]);
        assert_eq!(keys(&order, 4), [0, 2]);
        assert_eq!(order.position(1), None);
        assert_eq!(fields(&order.slots(4, 4, |_| false)), [Some(0), Some(2)]);
    }

    #[test]
    fn columns_moved_stand_before_the_column_they_were_dropped_on() {
        let mut order = Order::new(5, 5);
        order.r#move(&[0], 3);
        assert_eq!(keys(&order, 5), [1, 2, 0, 3, 4]);
        order.r#move(&[3, 4], 0);
        assert_eq!(keys(&order, 5), [3, 4, 1, 2, 0]);
        order.r#move(&[0], 5);
        assert_eq!(keys(&order, 5), [4, 1, 2, 0, 3], "to the end");
        // Dropped on one of the columns moved: before the next one that is
        // not, which is where they are.
        order.r#move(&[1, 2], 2);
        assert_eq!(keys(&order, 5), [4, 1, 2, 0, 3]);
        order.r#move(&[1, 2], 0);
        assert_eq!(keys(&order, 5), [1, 2, 4, 0, 3]);
    }

    #[test]
    fn a_column_past_those_arranged_is_arranged_when_needed() {
        let mut order = Order::new(2, 2);
        order.insert(3, 1);
        assert_eq!(keys(&order, 2), [0, 1, 2, ADDED]);
        assert_eq!(keys(&order, 4), [0, 1, 2, ADDED, 3]);
        assert_eq!(order.position(3), Some(4));
        assert_eq!(order.position(5), Some(6), "two past those arranged");
        assert_eq!(order.position(ADDED + 1), None);
        // Deleting or moving one of those arranges it first.
        assert_eq!(order.delete(&[4]), [3]);
        assert_eq!(keys(&order, 4), [0, 1, 2, ADDED]);
        let mut wide = Order::new(2, 2);
        wide.r#move(&[3], 0);
        assert_eq!(keys(&wide, 4), [3, 0, 1, 2]);
        let mut wider = Order::new(2, 2);
        wider.r#move(&[0], 4);
        assert_eq!(keys(&wider, 4), [1, 2, 3, 0]);
    }

    #[test]
    fn where_columns_went() {
        let before = Order::new(3, 3);
        let mut after = before.clone();
        after.delete(&[0]);
        after.insert(1, 1);
        assert_eq!(
            moves(Some(&before), Some(&after), 3),
            [None, Some(0), Some(2)]
        );
        assert_eq!(
            moves(None, Some(&after), 4),
            [None, Some(0), Some(2), Some(3)]
        );
        assert_eq!(
            moves(Some(&after), None, 3),
            [Some(1), None, Some(2)],
            "undone: the column added goes"
        );
        assert_eq!(moves(None, None, 2), [Some(0), Some(1)]);
    }
}
