//! Design tokens for Surco: dark and light palettes, semantic roles, typography,
//! unitless spacing and radius steps, motion durations, and contrast validation.
//!
//! `surco-tokens` has zero external dependencies, emits no ANSI escape sequences
//! or HTML strings, holds no pixel or terminal cell units, and never panics in
//! non-test library code.

#![deny(unsafe_code)]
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
pub mod v2;
pub mod wcag;

pub use color::{Ansi, Color, Ground, Layer, Rgb, Style};
pub use roles::{ColoredFill, ColoredTone, Fill, Page, Syntax, Tone};
pub use scale::{
    Face, MotionScale, MotionToken, Radius, RadiusStep, Space, Spacing, TypeRole, TypeScale,
    TypeStyle, TypeWeight,
};
pub use theme::{FillColors, SyntaxColors, Theme, ToneColors, ansi_style, erase, page, style};
pub use wcag::{
    WcagError, WcagViolation, assert_wcag_aa_floors, assert_wcag_floors, contrast, luminance,
};

#[cfg(test)]
mod tests;
