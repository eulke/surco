//! Surco Studio: interactive TUI workbench, pure `std::net::TcpListener`
//! web Storybook, Live Composer, Golden Diff Viewer, and offline static exporter.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod ansi_html;
pub mod cli;
pub mod export;
pub mod goldens;
pub mod model;
pub mod presets;
pub mod render;
pub mod server;
pub mod storybook;
pub mod tui;
pub mod web_assets;
