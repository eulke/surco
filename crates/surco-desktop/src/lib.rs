//! Native GPUI desktop window host with AccessKit semantics for Surco.
//!
//! Consumer crates depend on `surco-desktop` and configure windows through
//! [`Window`], [`Menu`], [`Tray`], and [`TrayHandle`] without ever naming GPUI types.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod host;
mod paint;
mod tray;
pub mod window;

pub use host::{CanvasState, DesktopHost, run};
pub use window::{
    FrameStats, Menu, MenuItem, Tray, TrayAction, TrayHandle, TrayItem, Window, WindowGeometry,
};
