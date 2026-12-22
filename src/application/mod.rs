//! The use cases: opening a file, filtering, sorting, editing, undoing, saving
//! and changing settings.
//!
//! They drive the [`domain`](crate::domain) through ports (traits) that the
//! [`infrastructure`](crate::infrastructure) implements, and own background
//! work: progress and cancellation.

pub mod counting;
pub mod disk;
pub mod document;
pub mod editing;
pub mod filtering;
pub mod finding;
pub mod options;
pub mod ports;
pub mod recent;
pub mod saving;
pub mod scan;
pub mod selecting;
pub mod settings;
pub mod sorting;
pub mod state;
pub mod tabs;
pub mod zoom;
