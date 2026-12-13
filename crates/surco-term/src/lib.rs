//! Pure, zero-IO, `wasm32`-clean terminal layout engine, cell grid compositor,
//! and perceptual OKLCH-to-ANSI color quantizer for Surco.
//!
//! `surco-term` translates [`surco_core::v1::Node`] and [`surco_core::v1::Shell`]
//! trees into bounded [`CellGrid`] buffers alongside exact [`HitMap`] geometry,
//! keyboard [`FocusOrder`], and hardware [`CaretState`] positions. Raw terminal
//! escape emission and OS TTY I/O stay isolated inside `surco-tty`.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod color;
pub mod glyph;
pub mod graph;
pub mod grid;
pub mod layout;
pub mod render;
mod widgets;

pub use color::{
    Ansi16, CellBg, CellStyle, ColorDepth, ResolvedTermStyle, TermBorderPalette, TermColor,
    TermControlPalette, TermDiffPalette, TermInkPalette, TermPalette, TermSemanticTones,
    TermSurfacePalette, TermSyntaxPalette, TermToneTriplet, nearest_ansi16, nearest_ansi256,
    quantize, resolve_cell_style,
};
pub use glyph::{
    GlyphSet, grapheme_width, icon_glyph, sanitize_inline_text, truncate_graphemes, wrap_graphemes,
};
pub use grid::{Cell, CellGrid, Rect};
pub use layout::{
    ActivePane, CaretState, FocusOrder, HitMap, RenderOptions, RenderResult, ScrollbarMetrics,
    measure_node_height, render_node, render_shell,
};
pub use render::{TermOptions, render_document, render_graph, render_plain};

#[cfg(test)]
mod doc_tests;
#[cfg(test)]
mod tests;
