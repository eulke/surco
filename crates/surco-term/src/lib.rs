//! Pure, `wasm32`-clean terminal document & graph renderer, UAX #29 cell grid,
//! semantic glyph mapping, and perceptual OKLCH→ANSI color quantizer.
//!
//! `surco-term` emits **zero** raw ANSI escape sequences (`\x1b[`); all SGR and
//! OSC 8 serialization lives exclusively in `surco-tty::paint`.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

mod bars;
pub mod color;
pub mod glyph;
pub mod graph;
pub mod grid;
pub mod meter;
pub mod render;
mod text;

pub use color::{
    Ansi16, CellBg, CellStyle, ColorDepth, ResolvedTermStyle, TermBorderPalette, TermColor,
    TermControlPalette, TermDiffPalette, TermInkPalette, TermPalette, TermSemanticTones,
    TermSurfacePalette, TermSyntaxPalette, TermToneTriplet, nearest_ansi16, nearest_ansi256,
    quantize, resolve_cell_style,
};
pub use glyph::{
    GlyphSet, display_width, grapheme_width, icon_glyph, truncate_graphemes, wrap_graphemes,
};
pub use grid::{Cell, CellGrid, Rect};
pub use meter::{meter_sign, render_meter_bar};
pub use render::{TermOptions, render_document, render_graph, render_plain};

#[cfg(test)]
mod doc_tests;
