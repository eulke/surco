//! Design tokens for Surco: WCAG-verified dark and light palettes, semantic roles,
//! layer styles, spacing, corner radii, and motion scales.
//!
//! `surco-tokens` has zero external runtime dependencies by default (with optional
//! `serde` support behind the `serde` feature), emits no ANSI escape sequences or
//! HTML strings, and never panics in non-test library code.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod color;
pub mod roles;
pub mod scale;
pub mod theme;
pub mod wcag;

pub use color::{Ansi, Color, Ground, Layer, Rgb, Style};
pub use roles::{Fill, Page, Syntax, Tone};
pub use scale::{MotionScale, MotionToken, Radius, Spacing};
pub use theme::{FillColors, SyntaxColors, Theme, ToneColors, ansi_style, erase, page, style};
pub use wcag::{WcagError, WcagViolation, assert_wcag_floors, contrast, luminance};

#[cfg(test)]
mod tests;
