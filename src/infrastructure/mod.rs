//! Adapters to the operating system that implement the
//! [`application`](crate::application) ports: the memory-mapped reader,
//! encoding detection, the atomic file writer, settings storage and the file
//! watcher.
//!
//! Only `main.rs` wires these in; no inner layer imports them.

pub mod appdata;
pub mod atomic_file;
pub mod mapped_file;
pub mod sample;
#[cfg(test)]
mod test_support;
pub mod toml_store;
pub mod watcher;
// Linux only: Windows keeps them under its application data folders
// (appdata).
#[cfg(not(windows))]
pub mod xdg;
