//! Surface-agnostic perceptual token model with OKLCH color math, layered
//! surface/ink/border/control/semantic palettes, unitless typography/spacing/
//! radius/shadow/motion scales, high-contrast presets, exhaustive
//! multi-surface WCAG verification, and zero-dependency multi-platform
//! exporters ([`export`]).
//!
//! Zero external dependencies and full `Copy + PartialEq + Eq + Hash` value
//! semantics on [`Theme`].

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
pub use theme::Theme;
pub use wcag::{
    MIN_SELECTION_LIGHTNESS_DELTA, ViolationKind, WcagError, WcagViolation, assert_wcag_aa_floors,
    contrast, luminance, oklch_lightness_delta,
};

#[cfg(test)]
mod tests;
