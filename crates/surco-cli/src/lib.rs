//! Pure terminal and CLI rendering surface for Surco.
//!
//! `surco-cli` renders [`surco_core::Doc`] documents, [`surco_core::Block`]s,
//! [`surco_core::Element`] trees, and [`surco_core::Screen`] regions as painted
//! terminal lines across 24-bit dark (`#15131a`), 24-bit light (`#fbfaf6`),
//! 16-color ANSI, plain `NO_COLOR`, Unicode, and ASCII streams.
//!
//! When the default `interact` feature is enabled, `interact` adds
//! synchronous inline terminal prompts and live regions over `crossterm`
//! while keeping `--no-default-features` free of terminal-control dependencies.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod env;
#[cfg(feature = "interact")]
pub mod interact;
pub mod paint;
pub mod surface;

pub use env::{EnvNames, TerminalEnv};
#[cfg(feature = "clap")]
pub use paint::clap_styles;
pub use paint::{
    ColorPolicy, ColorWhen, Links, LookChoice, PaintExt, ground_of, look_of, strip_sgr,
};
pub use surco_core::{
    Ansi, Color, Depth, Doc, Fill, Glyphs, Ground, Layer, Look, Motion, Paint, Style, Surface,
    Theme, Tone, Width,
};
pub use surface::{BoxSize, Paned, Placed, Terminal, said_whole};
