//! The pure model and rules of a CSV file: its dialect, the row index, cells,
//! the edit overlay, and filter and sort specifications.
//!
//! Nothing here performs I/O, spawns threads or knows about the UI.

pub mod collate;
pub mod columns;
pub mod detect;
pub mod dialect;
pub mod edits;
pub mod filter;
pub mod find;
pub mod index;
pub mod layout;
pub mod options;
pub mod order;
pub mod records;
pub mod rows;
pub mod sort;
pub mod tally;
pub mod tsv;
pub mod types;
pub mod values;
pub mod write;
