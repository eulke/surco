//! W3C Design Tokens Community Group (2025.10) JSON exporter.

use core::fmt::Write;

use crate::v2::color::{Oklch, Rgb, Rgba};
use crate::v2::export::{
    FONT_MONO_FAMILIES, FONT_SANS_FAMILIES, alpha_milli, write_fixed, write_milli, write_rgb_hex,
    write_scaled_int,
};
use crate::v2::roles::ToneTriplet;
use crate::v2::scale::{
    CubicBezier, Density, ElevationShadow, Face, ShadowLayer, Space, TypeStyle,
};
use crate::v2::theme::Theme;

fn push_indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn write_color_value(out: &mut String, rgba: Rgba, level: usize) {
    let r = f64::from(rgba.0) / 255.0;
    let g = f64::from(rgba.1) / 255.0;
    let b = f64::from(rgba.2) / 255.0;

    out.push_str("{\n");
    push_indent(out, level + 1);
    out.push_str("\"colorSpace\": \"srgb\",\n");
    push_indent(out, level + 1);
    out.push_str("\"components\": [");
    write_fixed(out, r, 4);
    out.push_str(", ");
    write_fixed(out, g, 4);
    out.push_str(", ");
    write_fixed(out, b, 4);
    out.push_str("],\n");
    push_indent(out, level + 1);
    out.push_str("\"alpha\": ");
    write_milli(out, alpha_milli(rgba.3));
    out.push_str(",\n");
    push_indent(out, level + 1);
    out.push_str("\"hex\": \"");
    write_rgb_hex(out, rgba.rgb());
    out.push_str("\"\n");
    push_indent(out, level);
    out.push('}');
}

fn write_color_token(out: &mut String, key: &str, rgba: Rgba, level: usize, trailing_comma: bool) {
    let oklch = Oklch::from_srgb(rgba.rgb());
    push_indent(out, level);
    let _ = writeln!(out, "\"{key}\": {{");
    push_indent(out, level + 1);
    out.push_str("\"$type\": \"color\",\n");
    push_indent(out, level + 1);
    out.push_str("\"$value\": ");
    write_color_value(out, rgba, level + 1);
    out.push_str(",\n");
    push_indent(out, level + 1);
    out.push_str("\"$extensions\": {\n");
    push_indent(out, level + 2);
    out.push_str("\"surco.oklch\": {\n");
    push_indent(out, level + 3);
    out.push_str("\"l\": ");
    write_fixed(out, f64::from(oklch.l), 4);
    out.push_str(",\n");
    push_indent(out, level + 3);
    out.push_str("\"c\": ");
    write_fixed(out, f64::from(oklch.c), 4);
    out.push_str(",\n");
    push_indent(out, level + 3);
    out.push_str("\"h\": ");
    let hue_centideg = if oklch.h.is_finite() {
        ((f64::from(oklch.h) * 100.0).round() as i64).rem_euclid(36_000)
    } else {
        0
    };
    write_scaled_int(out, hue_centideg, 2);
    out.push('\n');
    push_indent(out, level + 2);
    out.push_str("}\n");
    push_indent(out, level + 1);
    out.push_str("}\n");
    push_indent(out, level);
    out.push('}');
    if trailing_comma {
        out.push(',');
    }
    out.push('\n');
}

fn write_rgb_token(out: &mut String, key: &str, rgb: Rgb, level: usize, trailing_comma: bool) {
    write_color_token(out, key, Rgba::from_rgb(rgb, 255), level, trailing_comma);
}

fn write_tone_triplet(
    out: &mut String,
    key: &str,
    triplet: ToneTriplet,
    level: usize,
    trailing_comma: bool,
) {
    push_indent(out, level);
    let _ = writeln!(out, "\"{key}\": {{");
    write_rgb_token(out, "solid", triplet.solid, level + 1, true);
    write_rgb_token(out, "fg", triplet.fg, level + 1, true);
    write_rgb_token(out, "bg", triplet.bg, level + 1, true);
    write_rgb_token(out, "border", triplet.border, level + 1, false);
    push_indent(out, level);
    out.push('}');
    if trailing_comma {
        out.push(',');
    }
    out.push('\n');
}

fn write_shadow_layer(out: &mut String, layer: ShadowLayer, level: usize, trailing_comma: bool) {
    push_indent(out, level);
    out.push_str("{\n");
    push_indent(out, level + 1);
    out.push_str("\"color\": ");
    write_color_value(out, layer.color, level + 1);
    out.push_str(",\n");
    push_indent(out, level + 1);
    out.push_str("\"offsetX\": { \"value\": 0, \"unit\": \"px\" },\n");
    push_indent(out, level + 1);
    let _ = writeln!(
        out,
        "\"offsetY\": {{ \"value\": {}, \"unit\": \"px\" }},",
        layer.offset_y
    );
    push_indent(out, level + 1);
    let _ = writeln!(
        out,
        "\"blur\": {{ \"value\": {}, \"unit\": \"px\" }},",
        layer.blur
    );
    push_indent(out, level + 1);
    let _ = writeln!(
        out,
        "\"spread\": {{ \"value\": {}, \"unit\": \"px\" }}",
        layer.spread
    );
    push_indent(out, level);
    out.push('}');
    if trailing_comma {
        out.push(',');
    }
    out.push('\n');
}

fn write_shadow_token(
    out: &mut String,
    key: &str,
    shadow: ElevationShadow,
    level: usize,
    trailing_comma: bool,
) {
    push_indent(out, level);
    let _ = writeln!(out, "\"{key}\": {{");
    push_indent(out, level + 1);
    out.push_str("\"$type\": \"shadow\",\n");
    push_indent(out, level + 1);
    out.push_str("\"$value\": [\n");
    write_shadow_layer(out, shadow.layers[0], level + 2, true);
    write_shadow_layer(out, shadow.layers[1], level + 2, false);
    push_indent(out, level + 1);
    out.push_str("]\n");
    push_indent(out, level);
    out.push('}');
    if trailing_comma {
        out.push(',');
    }
    out.push('\n');
}

fn write_theme_group(out: &mut String, key: &str, theme: &Theme, level: usize, trailing: bool) {
    push_indent(out, level);
    let _ = writeln!(out, "\"{key}\": {{");

    // surfaces
    push_indent(out, level + 1);
    out.push_str("\"surfaces\": {\n");
    write_rgb_token(out, "canvas", theme.surfaces.canvas, level + 2, true);
    write_rgb_token(out, "base", theme.surfaces.base, level + 2, true);
    write_rgb_token(out, "subtle", theme.surfaces.subtle, level + 2, true);
    write_rgb_token(out, "raised", theme.surfaces.raised, level + 2, true);
    write_rgb_token(out, "overlay", theme.surfaces.overlay, level + 2, true);
    write_color_token(out, "scrim", theme.surfaces.scrim, level + 2, false);
    push_indent(out, level + 1);
    out.push_str("},\n");

    // ink
    push_indent(out, level + 1);
    out.push_str("\"ink\": {\n");
    write_rgb_token(out, "primary", theme.ink.primary, level + 2, true);
    write_rgb_token(out, "body", theme.ink.body, level + 2, true);
    write_rgb_token(out, "muted", theme.ink.muted, level + 2, true);
    write_rgb_token(out, "disabled", theme.ink.disabled, level + 2, true);
    write_rgb_token(out, "inverse", theme.ink.inverse, level + 2, false);
    push_indent(out, level + 1);
    out.push_str("},\n");

    // borders
    push_indent(out, level + 1);
    out.push_str("\"borders\": {\n");
    write_rgb_token(out, "subtle", theme.borders.subtle, level + 2, true);
    write_rgb_token(out, "default", theme.borders.default, level + 2, true);
    write_rgb_token(out, "strong", theme.borders.strong, level + 2, true);
    write_rgb_token(out, "focus", theme.borders.focus, level + 2, false);
    push_indent(out, level + 1);
    out.push_str("},\n");

    // controls
    push_indent(out, level + 1);
    out.push_str("\"controls\": {\n");
    write_rgb_token(out, "highlight", theme.controls.highlight, level + 2, true);
    write_rgb_token(out, "active", theme.controls.active, level + 2, true);
    write_rgb_token(out, "selected", theme.controls.selected, level + 2, true);
    write_rgb_token(
        out,
        "selectedBorder",
        theme.controls.selected_border,
        level + 2,
        true,
    );
    write_rgb_token(
        out,
        "disabledBg",
        theme.controls.disabled_bg,
        level + 2,
        true,
    );
    write_rgb_token(out, "primaryBg", theme.controls.primary_bg, level + 2, true);
    write_rgb_token(
        out,
        "primaryHighlight",
        theme.controls.primary_highlight,
        level + 2,
        true,
    );
    write_rgb_token(
        out,
        "primaryActive",
        theme.controls.primary_active,
        level + 2,
        true,
    );
    write_rgb_token(
        out,
        "primaryInk",
        theme.controls.primary_ink,
        level + 2,
        false,
    );
    push_indent(out, level + 1);
    out.push_str("},\n");

    // tones
    push_indent(out, level + 1);
    out.push_str("\"tones\": {\n");
    write_tone_triplet(out, "accent", theme.tones.accent, level + 2, true);
    write_tone_triplet(out, "success", theme.tones.success, level + 2, true);
    write_tone_triplet(out, "warning", theme.tones.warning, level + 2, true);
    write_tone_triplet(out, "danger", theme.tones.danger, level + 2, true);
    write_tone_triplet(out, "info", theme.tones.info, level + 2, false);
    push_indent(out, level + 1);
    out.push_str("},\n");

    // diff
    push_indent(out, level + 1);
    out.push_str("\"diff\": {\n");
    write_rgb_token(out, "addedFg", theme.diff.added_fg, level + 2, true);
    write_rgb_token(out, "addedBg", theme.diff.added_bg, level + 2, true);
    write_rgb_token(
        out,
        "addedEmphasis",
        theme.diff.added_emphasis,
        level + 2,
        true,
    );
    write_rgb_token(out, "removedFg", theme.diff.removed_fg, level + 2, true);
    write_rgb_token(out, "removedBg", theme.diff.removed_bg, level + 2, true);
    write_rgb_token(
        out,
        "removedEmphasis",
        theme.diff.removed_emphasis,
        level + 2,
        false,
    );
    push_indent(out, level + 1);
    out.push_str("},\n");

    // dataviz
    push_indent(out, level + 1);
    out.push_str("\"dataviz\": {\n");
    push_indent(out, level + 2);
    out.push_str("\"series\": {\n");
    const SERIES_KEYS: [&str; 8] = ["0", "1", "2", "3", "4", "5", "6", "7"];
    for (idx, (&slot, &color)) in SERIES_KEYS
        .iter()
        .zip(theme.dataviz.series.iter())
        .enumerate()
    {
        write_rgb_token(out, slot, color, level + 3, idx < 7);
    }
    push_indent(out, level + 2);
    out.push_str("}\n");
    push_indent(out, level + 1);
    out.push_str("},\n");

    // syntax
    push_indent(out, level + 1);
    out.push_str("\"syntax\": {\n");
    write_rgb_token(out, "keyword", theme.syntax.keyword, level + 2, true);
    write_rgb_token(out, "type", theme.syntax.ty, level + 2, true);
    write_rgb_token(out, "function", theme.syntax.function, level + 2, true);
    write_rgb_token(out, "string", theme.syntax.string, level + 2, true);
    write_rgb_token(out, "number", theme.syntax.number, level + 2, true);
    write_rgb_token(out, "comment", theme.syntax.comment, level + 2, true);
    write_rgb_token(out, "attribute", theme.syntax.attribute, level + 2, true);
    write_rgb_token(out, "macro", theme.syntax.macro_name, level + 2, false);
    push_indent(out, level + 1);
    out.push_str("},\n");

    // polarity-specific shadows
    push_indent(out, level + 1);
    out.push_str("\"shadows\": {\n");
    write_shadow_token(out, "sm", theme.shadows.sm, level + 2, true);
    write_shadow_token(out, "md", theme.shadows.md, level + 2, true);
    write_shadow_token(out, "lg", theme.shadows.lg, level + 2, false);
    push_indent(out, level + 1);
    out.push_str("}\n");

    push_indent(out, level);
    out.push('}');
    if trailing {
        out.push(',');
    }
    out.push('\n');
}

fn write_dimension_token(
    out: &mut String,
    key: &str,
    value: u32,
    level: usize,
    trailing_comma: bool,
) {
    push_indent(out, level);
    let _ = writeln!(out, "\"{key}\": {{");
    push_indent(out, level + 1);
    out.push_str("\"$type\": \"dimension\",\n");
    push_indent(out, level + 1);
    let _ = writeln!(
        out,
        "\"$value\": {{ \"value\": {value}, \"unit\": \"px\" }}"
    );
    push_indent(out, level);
    out.push('}');
    if trailing_comma {
        out.push(',');
    }
    out.push('\n');
}

fn write_duration_token(out: &mut String, key: &str, ms: u16, level: usize, trailing_comma: bool) {
    push_indent(out, level);
    let _ = writeln!(out, "\"{key}\": {{");
    push_indent(out, level + 1);
    out.push_str("\"$type\": \"duration\",\n");
    push_indent(out, level + 1);
    let _ = writeln!(out, "\"$value\": {{ \"value\": {ms}, \"unit\": \"ms\" }}");
    push_indent(out, level);
    out.push('}');
    if trailing_comma {
        out.push(',');
    }
    out.push('\n');
}

fn write_bezier_token(
    out: &mut String,
    key: &str,
    curve: CubicBezier,
    level: usize,
    trailing_comma: bool,
) {
    let pts = curve.as_f32s();
    push_indent(out, level);
    let _ = writeln!(out, "\"{key}\": {{");
    push_indent(out, level + 1);
    out.push_str("\"$type\": \"cubicBezier\",\n");
    push_indent(out, level + 1);
    out.push_str("\"$value\": [");
    for (idx, pt) in pts.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        write_fixed(out, f64::from(*pt), 3);
    }
    out.push_str("]\n");
    push_indent(out, level);
    out.push('}');
    if trailing_comma {
        out.push(',');
    }
    out.push('\n');
}

fn write_typography_token(
    out: &mut String,
    key: &str,
    style: TypeStyle,
    level: usize,
    trailing_comma: bool,
) {
    let families = match style.face {
        Face::Sans => &FONT_SANS_FAMILIES,
        Face::Mono => &FONT_MONO_FAMILIES,
    };
    let font_size_px = f64::from(style.size_from(14.0));
    let letter_spacing_px = font_size_px * f64::from(style.tracking_em());

    push_indent(out, level);
    let _ = writeln!(out, "\"{key}\": {{");
    push_indent(out, level + 1);
    out.push_str("\"$type\": \"typography\",\n");
    push_indent(out, level + 1);
    out.push_str("\"$value\": {\n");
    push_indent(out, level + 2);
    out.push_str("\"fontFamily\": [");
    for (idx, family) in families.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "\"{family}\"");
    }
    out.push_str("],\n");
    push_indent(out, level + 2);
    out.push_str("\"fontSize\": { \"value\": ");
    write_fixed(out, font_size_px, 2);
    out.push_str(", \"unit\": \"px\" },\n");
    push_indent(out, level + 2);
    let _ = writeln!(out, "\"fontWeight\": {},", style.weight.numeric());
    push_indent(out, level + 2);
    out.push_str("\"letterSpacing\": { \"value\": ");
    write_fixed(out, letter_spacing_px, 3);
    out.push_str(", \"unit\": \"px\" },\n");
    push_indent(out, level + 2);
    out.push_str("\"lineHeight\": ");
    write_milli(out, i32::from(style.line_height_milli));
    out.push('\n');
    push_indent(out, level + 1);
    out.push_str("}\n");
    push_indent(out, level);
    out.push('}');
    if trailing_comma {
        out.push(',');
    }
    out.push('\n');
}

fn write_scales_group(out: &mut String, base: &Theme, level: usize) {
    push_indent(out, level);
    out.push_str("\"scales\": {\n");

    // typography
    push_indent(out, level + 1);
    out.push_str("\"typography\": {\n");
    write_typography_token(out, "title1", base.typography.title1, level + 2, true);
    write_typography_token(out, "title2", base.typography.title2, level + 2, true);
    write_typography_token(out, "title3", base.typography.title3, level + 2, true);
    write_typography_token(out, "body", base.typography.body, level + 2, true);
    write_typography_token(out, "label", base.typography.label, level + 2, true);
    write_typography_token(out, "caption", base.typography.caption, level + 2, true);
    write_typography_token(out, "code", base.typography.code, level + 2, false);
    push_indent(out, level + 1);
    out.push_str("},\n");

    // spacing
    push_indent(out, level + 1);
    out.push_str("\"spacing\": {\n");
    let steps = [
        ("none", Space::None),
        ("xxs", Space::Xxs),
        ("xs", Space::Xs),
        ("sm", Space::Sm),
        ("md", Space::Md),
        ("lg", Space::Lg),
        ("xl", Space::Xl),
        ("xxl", Space::Xxl),
    ];
    for (name, step) in steps {
        write_dimension_token(
            out,
            name,
            u32::from(base.spacing.units(step)) * 2,
            level + 2,
            true,
        );
    }
    push_indent(out, level + 2);
    out.push_str("\"density\": {\n");
    for (idx, (name, density)) in [
        ("compact", Density::Compact),
        ("default", Density::Default),
        ("comfortable", Density::Comfortable),
    ]
    .iter()
    .enumerate()
    {
        push_indent(out, level + 3);
        let _ = writeln!(out, "\"{name}\": {{");
        push_indent(out, level + 4);
        out.push_str("\"$type\": \"number\",\n");
        push_indent(out, level + 4);
        out.push_str("\"$value\": ");
        write_scaled_int(out, i64::from(density.factor_milli()), 3);
        out.push('\n');
        push_indent(out, level + 3);
        out.push('}');
        if idx < 2 {
            out.push(',');
        }
        out.push('\n');
    }
    push_indent(out, level + 2);
    out.push_str("}\n");
    push_indent(out, level + 1);
    out.push_str("},\n");

    // radius
    push_indent(out, level + 1);
    out.push_str("\"radius\": {\n");
    write_dimension_token(out, "none", u32::from(base.radius.none), level + 2, true);
    write_dimension_token(out, "xs", u32::from(base.radius.xs), level + 2, true);
    write_dimension_token(out, "sm", u32::from(base.radius.sm), level + 2, true);
    write_dimension_token(out, "md", u32::from(base.radius.md), level + 2, true);
    write_dimension_token(out, "lg", u32::from(base.radius.lg), level + 2, true);
    write_dimension_token(out, "full", u32::from(base.radius.full), level + 2, false);
    push_indent(out, level + 1);
    out.push_str("},\n");

    // motion
    push_indent(out, level + 1);
    out.push_str("\"motion\": {\n");
    push_indent(out, level + 2);
    out.push_str("\"duration\": {\n");
    write_duration_token(out, "instant", base.motion.instant_ms, level + 3, true);
    write_duration_token(out, "fast", base.motion.fast_ms, level + 3, true);
    write_duration_token(out, "normal", base.motion.normal_ms, level + 3, true);
    write_duration_token(out, "slow", base.motion.slow_ms, level + 3, false);
    push_indent(out, level + 2);
    out.push_str("},\n");
    push_indent(out, level + 2);
    out.push_str("\"easing\": {\n");
    write_bezier_token(out, "standard", base.motion.standard, level + 3, true);
    write_bezier_token(out, "enter", base.motion.enter, level + 3, true);
    write_bezier_token(out, "exit", base.motion.exit, level + 3, false);
    push_indent(out, level + 2);
    out.push_str("}\n");
    push_indent(out, level + 1);
    out.push_str("}\n");

    push_indent(out, level);
    out.push_str("}\n");
}

/// Exports four [`Theme`] presets and shared scales as pretty-printed W3C DTCG
/// 2025.10 JSON.
///
/// Polarity-specific shadows live inside each theme under `themes.<mode>.shadows`;
/// shared typography, spacing, radius, and motion scales are exported from `light`
/// under `scales`.
#[must_use]
pub fn export_dtcg_json(light: &Theme, dark: &Theme, hc_light: &Theme, hc_dark: &Theme) -> String {
    let mut out = String::with_capacity(64 * 1024);
    out.push_str("{\n");
    out.push_str("  \"$description\": \"Surco perceptual design tokens (W3C DTCG 2025.10)\",\n");
    out.push_str("  \"themes\": {\n");
    write_theme_group(&mut out, "light", light, 2, true);
    write_theme_group(&mut out, "dark", dark, 2, true);
    write_theme_group(&mut out, "highContrastLight", hc_light, 2, true);
    write_theme_group(&mut out, "highContrastDark", hc_dark, 2, false);
    out.push_str("  },\n");
    write_scales_group(&mut out, light, 1);
    out.push_str("}\n");
    out
}

/// Exports Surco's four built-in WCAG-verified presets as W3C DTCG 2025.10 JSON.
#[must_use]
pub fn export_default_dtcg_json() -> String {
    export_dtcg_json(
        &Theme::light(),
        &Theme::dark(),
        &Theme::high_contrast_light(),
        &Theme::high_contrast_dark(),
    )
}
