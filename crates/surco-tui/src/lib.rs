//! Full-screen terminal UI application engine and Ratatui layout bridge for Surco.
//!
//! `surco-tui` renders [`surco_core::Screen`] values onto Ratatui frames using
//! [`surco_tokens`] colors and [`surco_cli`] pure line layout (`default-features = false`,
//! never pulling `surco-cli::interact`), while holding and restoring the host terminal
//! safely across normal exit, `Ctrl-C`, `Ctrl-Z` suspend, `Drop`, and panics.
//!
//! By default (`default = []`), `surco-tui` runs a synchronous event loop with zero
//! `tokio` dependencies. Enabling the optional `async` feature adds `run_async` and
//! `Application::run_async`.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod app;
pub mod cells;
pub mod drawn;
pub mod full_screen;
pub mod keys;
pub mod layout;

#[cfg(feature = "async")]
pub use app::run_async;
pub use app::{
    Action, App, Application, Exit, HeadlessApp, Outcome, Room, RunConfig, Synchronized,
    TerminalFailure, TuiEvent, draw_screen_ansi, run, run_with_stop,
};
pub use drawn::{default_room_needed, drawn, drawn_with, drawn_with_room_needed};
pub use full_screen::{FullScreen, WindowTitle};
