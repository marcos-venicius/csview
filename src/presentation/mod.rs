//! The window, the webview, the messages between Rust and the page, and the
//! page itself. It turns user input into application calls and application
//! state into what the page shows; it holds no business logic.

pub mod choices;
pub mod cli;
pub mod clipboard;
pub mod columnview;
#[cfg(any(target_os = "linux", windows))]
pub mod desktop;
pub mod drop;
pub mod filters;
pub mod finds;
pub mod i18n;
pub mod ipc;
pub mod protocol;
pub mod selections;
pub mod sheet;
pub mod shortcuts;
pub mod sorts;
pub mod view;
#[cfg(any(target_os = "linux", windows))]
pub mod window;
