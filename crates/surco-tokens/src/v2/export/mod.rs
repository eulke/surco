//! Zero-dependency multi-platform design token exporters.
//!
//! Serializes [`Theme`](crate::v2::Theme) presets deterministically via
//! [`core::fmt::Write`] with zero external dependencies into:
//! - [`css`]: CSS Custom Properties (with optional Tailwind CSS v4 `@theme inline` mapping).
//! - [`dtcg`]: W3C Design Tokens Community Group (2025.10) JSON.
//! - [`ts`]: Strict TypeScript 7 constants and type definitions.

pub mod css;
pub mod dtcg;
pub mod ts;

pub use css::{CssExportOptions, export_css_bundle, export_default_css_bundle, theme_to_css_vars};
pub use dtcg::{export_default_dtcg_json, export_dtcg_json};
pub use ts::{export_default_ts_tokens, export_ts_tokens};

#[cfg(test)]
mod tests;

use core::fmt::Write;

use crate::v2::color::{Rgb, Rgba};
use crate::v2::scale::{CubicBezier, ElevationShadow, ShadowLayer};

pub(crate) const FONT_SANS_CSS: &str = r#"ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif"#;
pub(crate) const FONT_MONO_CSS: &str =
    r#"ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace"#;

pub(crate) const FONT_SANS_FAMILIES: [&str; 7] = [
    "ui-sans-serif",
    "system-ui",
    "-apple-system",
    "BlinkMacSystemFont",
    "Segoe UI",
    "Roboto",
    "sans-serif",
];
pub(crate) const FONT_MONO_FAMILIES: [&str; 7] = [
    "ui-monospace",
    "SFMono-Regular",
    "Menlo",
    "Monaco",
    "Consolas",
    "Liberation Mono",
    "monospace",
];

/// Appends lowercase `#rrggbb` for `rgb`.
pub(crate) fn write_rgb_hex(out: &mut String, Rgb(r, g, b): Rgb) {
    let _ = write!(out, "#{r:02x}{g:02x}{b:02x}");
}

/// Appends an integer milli-unit value (`1000` = `1`) with trailing fractional
/// zeros stripped cleanly (e.g. `1500` -> `1.5`, `-25` -> `-0.025`, `0` -> `0`).
pub(crate) fn write_milli(out: &mut String, value: i32) {
    write_scaled_int(out, i64::from(value), 3);
}

/// Appends a signed integer scaled by `10^decimals` with trailing fractional
/// zeros stripped cleanly. Zero is always formatted as `0` (never `-0`).
pub(crate) fn write_scaled_int(out: &mut String, scaled: i64, decimals: u32) {
    if scaled == 0 {
        out.push('0');
        return;
    }
    if scaled < 0 {
        out.push('-');
    }
    let abs = scaled.unsigned_abs();
    let scale = 10_u64.pow(decimals);
    let whole = abs / scale;
    let frac = abs % scale;
    let _ = write!(out, "{whole}");
    if frac == 0 {
        return;
    }
    out.push('.');
    let mut digits = [b'0'; 10];
    let width = (decimals as usize).min(digits.len());
    let mut rem = frac;
    for slot in digits[..width].iter_mut().rev() {
        *slot = b'0' + (rem % 10) as u8;
        rem /= 10;
    }
    let mut end = width;
    while end > 0 && digits[end - 1] == b'0' {
        end -= 1;
    }
    for &b in &digits[..end] {
        out.push(char::from(b));
    }
}

/// Appends a finite `f64` rounded to `decimals` places, stripping trailing zeros.
/// Non-finite values and `-0.0` format deterministically as `0`.
pub(crate) fn write_fixed(out: &mut String, value: f64, decimals: u32) {
    if !value.is_finite() {
        out.push('0');
        return;
    }
    let clamped_decimals = decimals.min(9);
    let scale = 10_u64.pow(clamped_decimals) as f64;
    let scaled = (value * scale).round();
    if !scaled.is_finite() || scaled == 0.0 {
        out.push('0');
        return;
    }
    write_scaled_int(out, scaled as i64, clamped_decimals);
}

/// Converts an 8-bit alpha channel (`0..=255`) into thousandths (`0..=1000`).
pub(crate) const fn alpha_milli(alpha: u8) -> i32 {
    ((alpha as u32 * 1000 + 127) / 255) as i32
}

/// Appends modern CSS Color 4 syntax `rgb(r g b / a)` with 3-decimal alpha
/// precision and trailing zeros stripped.
pub(crate) fn write_rgba_css(out: &mut String, Rgba(r, g, b, a): Rgba) {
    let _ = write!(out, "rgb({r} {g} {b} / ");
    write_milli(out, alpha_milli(a));
    out.push(')');
}

/// Appends a single CSS `box-shadow` layer (`0 <offset_y> <blur> <spread> rgb(...)`).
fn write_shadow_layer_css(out: &mut String, layer: ShadowLayer) {
    out.push_str("0 ");
    write_px_i8(out, layer.offset_y);
    out.push(' ');
    write_px_u8(out, layer.blur);
    out.push(' ');
    write_px_i8(out, layer.spread);
    out.push(' ');
    write_rgba_css(out, layer.color);
}

fn write_px_i8(out: &mut String, value: i8) {
    if value == 0 {
        out.push('0');
    } else {
        let _ = write!(out, "{value}px");
    }
}

fn write_px_u8(out: &mut String, value: u8) {
    if value == 0 {
        out.push('0');
    } else {
        let _ = write!(out, "{value}px");
    }
}

/// Appends a two-layer CSS `box-shadow` value string.
pub(crate) fn write_shadow_css(out: &mut String, shadow: ElevationShadow) {
    write_shadow_layer_css(out, shadow.layers[0]);
    out.push_str(", ");
    write_shadow_layer_css(out, shadow.layers[1]);
}

/// Appends CSS `cubic-bezier(x1, y1, x2, y2)` from signed milli-unit control points.
pub(crate) fn write_cubic_bezier_css(out: &mut String, bezier: CubicBezier) {
    out.push_str("cubic-bezier(");
    write_milli(out, i32::from(bezier.0));
    out.push_str(", ");
    write_milli(out, i32::from(bezier.1));
    out.push_str(", ");
    write_milli(out, i32::from(bezier.2));
    out.push_str(", ");
    write_milli(out, i32::from(bezier.3));
    out.push(')');
}
