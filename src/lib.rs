//! csview: a fast desktop viewer and editor for very large CSV files.
//!
//! The crate is layered (see "Architecture" in `CLAUDE.md`), and dependencies
//! point inwards only:
//!
//! - [`domain`]: the pure model and rules. No I/O, no UI.
//! - [`application`]: the use cases, which drive the domain through ports.
//! - [`infrastructure`]: the adapters that implement those ports.
//! - [`presentation`]: the window, the webview and the page.

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod presentation;
