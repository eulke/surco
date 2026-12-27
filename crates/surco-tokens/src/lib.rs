//! Zero-dependency perceptual design tokens, WCAG-verified themes, and
//! deterministic multi-platform exporters.
//!
//! `surco-tokens` is the single visual source of truth shared across terminal,
//! CLI, Markdown, static HTML5+SVG, desktop, and web surfaces. Every token type
//! is pure value data (`Copy + PartialEq + Eq + Hash` on [`Theme`]) with zero
//! external dependencies and clean `wasm32-unknown-unknown` compilation.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod color;
pub mod export;
pub mod roles;
pub mod scale;
pub mod theme;
pub mod wcag;

pub use color::{Ground, Oklch, Rgb, Rgba};
pub use roles::{
    BorderPalette, ControlPalette, DataVizPalette, DiffPalette, InkPalette, SemanticTones,
    SurfacePalette, Syntax, SyntaxPalette, Tone, ToneTriplet,
};
pub use scale::{
    CubicBezier, Density, ElevationShadow, Face, MotionScale, MotionToken, Radius, RadiusStep,
    ShadowLayer, ShadowScale, Space, Spacing, TypeRole, TypeScale, TypeStyle, TypeWeight,
};
pub use theme::{TONE_SOFT_PERCENT, Theme};
pub use wcag::{
    MIN_SELECTION_LIGHTNESS_DELTA, ViolationKind, WcagError, WcagViolation, assert_wcag_aa_floors,
    contrast, luminance, oklch_lightness_delta,
};

#[cfg(test)]
mod tests;
