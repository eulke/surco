//! Exhaustive multi-surface WCAG 2.x contrast, OKLCH lightness separation, and
//! lexical-role distinctness validation for [`Theme`].
//!
//! All functions in this module are pure and never panic; callers validate
//! built-in or custom themes via [`assert_wcag_aa_floors`], returning
//! `Result<(), WcagError>` listing every failing invariant.

use core::fmt;

/// Computes WCAG 2.x relative luminance for an sRGB triple (`0.0` for black to `1.0` for white).
#[must_use]
pub fn luminance(Rgb(red, green, blue): Rgb) -> f64 {
    let linear = |channel: u8| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
}

/// Computes the WCAG 2.x contrast ratio between two sRGB colors (`1.0` to `21.0`).
#[must_use]
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (lum_a, lum_b) = (luminance(a), luminance(b));
    (lum_a.max(lum_b) + 0.05) / (lum_a.min(lum_b) + 0.05)
}

use crate::color::{Ground, Oklch, Rgb};
use crate::roles::Syntax;
use crate::theme::Theme;

/// Minimum perceptual OKLCH lightness delta required between `controls.selected`
/// and both `surfaces.base` and `surfaces.canvas`.
pub const MIN_SELECTION_LIGHTNESS_DELTA: f64 = 0.045;

/// Classification of a theme validation failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViolationKind {
    /// WCAG 2.x contrast ratio fell below its floor (`actual:1 < floor:1`).
    ContrastRatio,
    /// Perceptual OKLCH `|ΔL|` fell below its separation floor.
    LightnessSeparation,
    /// Two roles that must remain visually distinct collapsed to identical RGB values.
    Distinctness,
}

/// A single validation violation discovered by [`assert_wcag_aa_floors`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WcagViolation {
    pub ground: Ground,
    pub kind: ViolationKind,
    pub role: &'static str,
    pub against: &'static str,
    pub actual: f64,
    pub floor: f64,
}

impl fmt::Display for WcagViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ViolationKind::ContrastRatio => write!(
                f,
                "{:?}: {} against {} measured {:.2}:1 (floor {:.2}:1)",
                self.ground, self.role, self.against, self.actual, self.floor
            ),
            ViolationKind::LightnessSeparation => write!(
                f,
                "{:?}: {} against {} measured OKLCH |ΔL|={:.4} (floor {:.3})",
                self.ground, self.role, self.against, self.actual, self.floor
            ),
            ViolationKind::Distinctness => write!(
                f,
                "{:?}: {} must remain distinct from {}",
                self.ground, self.role, self.against
            ),
        }
    }
}

/// Collection of theme contrast, separation, and distinctness violations.
#[derive(Debug, Clone, PartialEq)]
pub struct WcagError {
    pub violations: Vec<WcagViolation>,
}

impl fmt::Display for WcagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "theme WCAG check failed: ")?;
        for (idx, violation) in self.violations.iter().enumerate() {
            if idx > 0 {
                write!(f, "; ")?;
            }
            write!(f, "{violation}")?;
        }
        Ok(())
    }
}

impl std::error::Error for WcagError {}

/// Returns the absolute perceptual OKLCH lightness difference `|L(a) - L(b)|`.
#[must_use]
pub fn oklch_lightness_delta(a: Rgb, b: Rgb) -> f64 {
    let la = f64::from(Oklch::from_srgb(a).l);
    let lb = f64::from(Oklch::from_srgb(b).l);
    (la - lb).abs()
}

fn check_contrast(
    violations: &mut Vec<WcagViolation>,
    ground: Ground,
    role: &'static str,
    against: &'static str,
    fg: Rgb,
    bg: Rgb,
    floor: f64,
) {
    let actual = contrast(fg, bg);
    if actual < floor {
        violations.push(WcagViolation {
            ground,
            kind: ViolationKind::ContrastRatio,
            role,
            against,
            actual,
            floor,
        });
    }
}

fn check_lightness_delta(
    violations: &mut Vec<WcagViolation>,
    ground: Ground,
    role: &'static str,
    against: &'static str,
    a: Rgb,
    b: Rgb,
    floor: f64,
) {
    let actual = oklch_lightness_delta(a, b);
    if actual < floor {
        violations.push(WcagViolation {
            ground,
            kind: ViolationKind::LightnessSeparation,
            role,
            against,
            actual,
            floor,
        });
    }
}

fn check_distinct(
    violations: &mut Vec<WcagViolation>,
    ground: Ground,
    role: &'static str,
    against: &'static str,
    a: Rgb,
    b: Rgb,
) {
    if a == b {
        violations.push(WcagViolation {
            ground,
            kind: ViolationKind::Distinctness,
            role,
            against,
            actual: 0.0,
            floor: 1.0,
        });
    }
}

const DATAVIZ_NAMES: [&str; 8] = [
    "dataviz.series[0]",
    "dataviz.series[1]",
    "dataviz.series[2]",
    "dataviz.series[3]",
    "dataviz.series[4]",
    "dataviz.series[5]",
    "dataviz.series[6]",
    "dataviz.series[7]",
];

fn syntax_name(role: Syntax) -> &'static str {
    match role {
        Syntax::Keyword => "Syntax::Keyword",
        Syntax::Type => "Syntax::Type",
        Syntax::Function => "Syntax::Function",
        Syntax::String => "Syntax::String",
        Syntax::Number => "Syntax::Number",
        Syntax::Comment => "Syntax::Comment",
        Syntax::Attribute => "Syntax::Attribute",
        Syntax::Macro => "Syntax::Macro",
    }
}

/// Verifies all multi-surface WCAG AA (and AAA body for `high_contrast`) floors,
/// OKLCH selection separation, focus-ring distinctness, 8-way syntax
/// distinctness, and data-visualization series contrast for `theme`.
#[must_use = "WCAG validation result must be checked"]
pub fn assert_wcag_aa_floors(theme: &Theme) -> Result<(), WcagError> {
    let mut violations = Vec::new();
    let g = theme.ground;
    let body_floor = if theme.high_contrast { 7.0 } else { 4.5 };

    // 1. Ink hierarchy against all 4 content surfaces (`canvas`, `base`, `subtle`, `overlay`).
    let content_surfaces = [
        ("surfaces.canvas", theme.surfaces.canvas),
        ("surfaces.base", theme.surfaces.base),
        ("surfaces.subtle", theme.surfaces.subtle),
        ("surfaces.overlay", theme.surfaces.overlay),
    ];
    for (surface_name, bg) in content_surfaces {
        check_contrast(
            &mut violations,
            g,
            "ink.primary",
            surface_name,
            theme.ink.primary,
            bg,
            10.0,
        );
        check_contrast(
            &mut violations,
            g,
            "ink.body",
            surface_name,
            theme.ink.body,
            bg,
            body_floor,
        );
        check_contrast(
            &mut violations,
            g,
            "ink.muted",
            surface_name,
            theme.ink.muted,
            bg,
            4.5,
        );
    }

    // 2. Semantic ToneTriplet foregrounds on `base`, `subtle`, `overlay`, and their own `bg`.
    // 3. `ink.inverse` against every ToneTriplet solid and `controls.primary_bg`.
    let tone_entries = [
        (
            "tones.accent.fg",
            "tones.accent.bg",
            "tones.accent.solid",
            theme.tones.accent,
        ),
        (
            "tones.success.fg",
            "tones.success.bg",
            "tones.success.solid",
            theme.tones.success,
        ),
        (
            "tones.warning.fg",
            "tones.warning.bg",
            "tones.warning.solid",
            theme.tones.warning,
        ),
        (
            "tones.danger.fg",
            "tones.danger.bg",
            "tones.danger.solid",
            theme.tones.danger,
        ),
        (
            "tones.info.fg",
            "tones.info.bg",
            "tones.info.solid",
            theme.tones.info,
        ),
    ];
    for (fg_name, bg_name, solid_name, triplet) in tone_entries {
        for (surface_name, bg) in [
            ("surfaces.base", theme.surfaces.base),
            ("surfaces.subtle", theme.surfaces.subtle),
            ("surfaces.overlay", theme.surfaces.overlay),
        ] {
            check_contrast(
                &mut violations,
                g,
                fg_name,
                surface_name,
                triplet.fg,
                bg,
                4.5,
            );
        }
        check_contrast(
            &mut violations,
            g,
            fg_name,
            bg_name,
            triplet.fg,
            triplet.bg,
            4.5,
        );
        check_contrast(
            &mut violations,
            g,
            "ink.inverse",
            solid_name,
            theme.ink.inverse,
            triplet.solid,
            4.5,
        );
    }

    check_contrast(
        &mut violations,
        g,
        "ink.inverse",
        "controls.primary_bg",
        theme.ink.inverse,
        theme.controls.primary_bg,
        4.5,
    );
    for (bg_name, bg) in [
        ("controls.primary_bg", theme.controls.primary_bg),
        (
            "controls.primary_highlight",
            theme.controls.primary_highlight,
        ),
        ("controls.primary_active", theme.controls.primary_active),
    ] {
        check_contrast(
            &mut violations,
            g,
            "controls.primary_ink",
            bg_name,
            theme.controls.primary_ink,
            bg,
            4.5,
        );
    }

    // 4. Focus ring contrast across all 5 surfaces + `tones.accent.bg`, and semantic distinctness.
    for (bg_name, bg) in [
        ("surfaces.canvas", theme.surfaces.canvas),
        ("surfaces.base", theme.surfaces.base),
        ("surfaces.subtle", theme.surfaces.subtle),
        ("surfaces.raised", theme.surfaces.raised),
        ("surfaces.overlay", theme.surfaces.overlay),
        ("tones.accent.bg", theme.tones.accent.bg),
    ] {
        check_contrast(
            &mut violations,
            g,
            "borders.focus",
            bg_name,
            theme.borders.focus,
            bg,
            3.0,
        );
    }
    check_distinct(
        &mut violations,
        g,
        "borders.focus",
        "tones.warning.solid",
        theme.borders.focus,
        theme.tones.warning.solid,
    );
    check_distinct(
        &mut violations,
        g,
        "borders.focus",
        "tones.warning.border",
        theme.borders.focus,
        theme.tones.warning.border,
    );
    check_distinct(
        &mut violations,
        g,
        "borders.focus",
        "tones.danger.solid",
        theme.borders.focus,
        theme.tones.danger.solid,
    );
    check_distinct(
        &mut violations,
        g,
        "borders.focus",
        "tones.danger.border",
        theme.borders.focus,
        theme.tones.danger.border,
    );
    check_distinct(
        &mut violations,
        g,
        "borders.focus",
        "tones.accent.solid",
        theme.borders.focus,
        theme.tones.accent.solid,
    );
    check_distinct(
        &mut violations,
        g,
        "borders.focus",
        "tones.accent.border",
        theme.borders.focus,
        theme.tones.accent.border,
    );
    check_distinct(
        &mut violations,
        g,
        "borders.focus",
        "controls.selected_border",
        theme.borders.focus,
        theme.controls.selected_border,
    );

    // 5. Strong structural border against `surfaces.base`.
    check_contrast(
        &mut violations,
        g,
        "borders.strong",
        "surfaces.base",
        theme.borders.strong,
        theme.surfaces.base,
        3.0,
    );

    // 6. Perceptual OKLCH lightness separation for `controls.selected`.
    check_lightness_delta(
        &mut violations,
        g,
        "controls.selected",
        "surfaces.base",
        theme.controls.selected,
        theme.surfaces.base,
        MIN_SELECTION_LIGHTNESS_DELTA,
    );
    check_lightness_delta(
        &mut violations,
        g,
        "controls.selected",
        "surfaces.canvas",
        theme.controls.selected,
        theme.surfaces.canvas,
        MIN_SELECTION_LIGHTNESS_DELTA,
    );

    // 7. All 8 SyntaxPalette roles >= 4.5:1 on `surfaces.subtle` and pairwise distinct.
    for (idx, &role) in Syntax::ALL.iter().enumerate() {
        let fg = theme.syntax.color(role);
        let role_name = syntax_name(role);
        check_contrast(
            &mut violations,
            g,
            role_name,
            "surfaces.subtle",
            fg,
            theme.surfaces.subtle,
            4.5,
        );
        for &other in &Syntax::ALL[idx + 1..] {
            check_distinct(
                &mut violations,
                g,
                role_name,
                syntax_name(other),
                fg,
                theme.syntax.color(other),
            );
        }
    }

    // 8. DiffPalette foregrounds against line wash and inline emphasis fills.
    check_contrast(
        &mut violations,
        g,
        "diff.added_fg",
        "diff.added_bg",
        theme.diff.added_fg,
        theme.diff.added_bg,
        4.5,
    );
    check_contrast(
        &mut violations,
        g,
        "diff.added_fg",
        "diff.added_emphasis",
        theme.diff.added_fg,
        theme.diff.added_emphasis,
        4.5,
    );
    check_contrast(
        &mut violations,
        g,
        "diff.removed_fg",
        "diff.removed_bg",
        theme.diff.removed_fg,
        theme.diff.removed_bg,
        4.5,
    );
    check_contrast(
        &mut violations,
        g,
        "diff.removed_fg",
        "diff.removed_emphasis",
        theme.diff.removed_fg,
        theme.diff.removed_emphasis,
        4.5,
    );

    // 9. DataVizPalette series graphical contrast against `surfaces.base`
    //    (>= 3.0:1 standard, >= 4.5:1 high-contrast).
    let dataviz_floor = if theme.high_contrast { 4.5 } else { 3.0 };
    for (&series_name, &series_color) in DATAVIZ_NAMES.iter().zip(theme.dataviz.series.iter()) {
        check_contrast(
            &mut violations,
            g,
            series_name,
            "surfaces.base",
            series_color,
            theme.surfaces.base,
            dataviz_floor,
        );
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(WcagError { violations })
    }
}
