//! WCAG 2.x relative luminance, contrast ratio, and theme floor validation.
//!
//! All functions in this module are pure and never panic; callers validate custom
//! or built-in [`Theme`]s via [`assert_wcag_floors`], which returns
//! `Result<(), WcagError>` listing every failing pair.

use core::fmt;

use crate::color::{Ground, Rgb};
use crate::roles::{Fill, Syntax, Tone};
use crate::theme::Theme;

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

/// A single contrast floor violation discovered by [`assert_wcag_floors`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WcagViolation {
    pub ground: Ground,
    pub role: &'static str,
    pub against: &'static str,
    pub actual: f64,
    pub floor: f64,
}

impl fmt::Display for WcagViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?}: {} against {} measured {:.2}:1 (floor {:.2}:1)",
            self.ground, self.role, self.against, self.actual, self.floor
        )
    }
}

/// Collection of contrast floor violations returned by [`assert_wcag_floors`].
#[derive(Debug, Clone, PartialEq)]
pub struct WcagError {
    pub violations: Vec<WcagViolation>,
}

impl fmt::Display for WcagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WCAG contrast floor check failed: ")?;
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

fn tone_name(tone: Tone) -> &'static str {
    match tone {
        Tone::Plain => "Tone::Plain",
        Tone::Strong => "Tone::Strong",
        Tone::Command => "Tone::Command",
        Tone::Muted => "Tone::Muted",
        Tone::Faint => "Tone::Faint",
        Tone::Done => "Tone::Done",
        Tone::Failed => "Tone::Failed",
        Tone::Running => "Tone::Running",
        Tone::NeedsYou => "Tone::NeedsYou",
        Tone::Caution => "Tone::Caution",
        Tone::Added => "Tone::Added",
        Tone::Removed => "Tone::Removed",
        Tone::Code(syntax) => syntax_name(syntax),
    }
}

fn syntax_name(syntax: Syntax) -> &'static str {
    match syntax {
        Syntax::Keyword => "Syntax::Keyword",
        Syntax::Type => "Syntax::Type",
        Syntax::Function => "Syntax::Function",
        Syntax::Text => "Syntax::Text",
        Syntax::Number => "Syntax::Number",
        Syntax::Comment => "Syntax::Comment",
        Syntax::Attribute => "Syntax::Attribute",
        Syntax::Macro => "Syntax::Macro",
    }
}

fn check_min(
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
            role,
            against,
            actual,
            floor,
        });
    }
}

/// Verifies all Surco WCAG 2.x contrast floors for `theme` without panicking.
///
/// Checked floors:
/// - `Page::ink` on `Page::ground` >= `4.3`
/// - Every colored tone in [`Tone::COLORED`] on `Page::ground` >= `4.3`
/// - Every colored tone in [`Tone::COLORED`] on `Fill::{Tint, Selection, Code}` >= `3.8`
/// - `Tone::Added` on `Fill::Added` >= `3.8` and `Tone::Removed` on `Fill::Removed` >= `3.8`
/// - `FillColors::pill_ink` on all 9 colored tones >= `4.5`
/// - `Syntax::Comment` on `Page::ground` >= `2.5` and on `Fill::Code` >= `2.5`
/// - All other 7 [`Syntax`] variants on `Page::ground` >= `4.3` and on `Fill::Code` >= `3.8`
/// - `Tone::Faint` on `Page::ground` >= `1.6`, and strictly less than every colored tone's contrast on `Page::ground`
#[must_use = "WCAG validation result must be checked"]
pub fn assert_wcag_floors(theme: &Theme) -> Result<(), WcagError> {
    let mut violations = Vec::new();
    let ground = theme.ground;
    let page_ground = theme.page.ground;

    check_min(
        &mut violations,
        ground,
        "Page::ink",
        "Page::ground",
        theme.page.ink,
        page_ground,
        4.3,
    );

    let faint_contrast = contrast(theme.tones.faint, page_ground);
    if faint_contrast < 1.6 {
        violations.push(WcagViolation {
            ground,
            role: "Tone::Faint",
            against: "Page::ground",
            actual: faint_contrast,
            floor: 1.6,
        });
    }

    for colored in Tone::COLORED {
        if let Some(fg) = theme.tone_rgb(colored) {
            let role = tone_name(colored);
            let on_ground = contrast(fg, page_ground);
            if on_ground < 4.3 {
                violations.push(WcagViolation {
                    ground,
                    role,
                    against: "Page::ground",
                    actual: on_ground,
                    floor: 4.3,
                });
            }
            if on_ground <= faint_contrast {
                violations.push(WcagViolation {
                    ground,
                    role,
                    against: "Page::ground (> Tone::Faint)",
                    actual: on_ground,
                    floor: faint_contrast,
                });
            }

            for (fill, fill_name) in [
                (Fill::Tint, "Fill::Tint"),
                (Fill::Selection, "Fill::Selection"),
                (Fill::Code, "Fill::Code"),
            ] {
                if let Some(bg) = theme.fill_rgb(fill) {
                    check_min(&mut violations, ground, role, fill_name, fg, bg, 3.8);
                }
            }

            check_min(
                &mut violations,
                ground,
                "FillColors::pill_ink",
                role,
                theme.fills.pill_ink,
                fg,
                4.5,
            );
        }
    }

    check_min(
        &mut violations,
        ground,
        "Tone::Added",
        "Fill::Added",
        theme.tones.added,
        theme.fills.added,
        3.8,
    );
    check_min(
        &mut violations,
        ground,
        "Tone::Removed",
        "Fill::Removed",
        theme.tones.removed,
        theme.fills.removed,
        3.8,
    );

    for syntax in Syntax::ALL {
        let fg = theme.syntax_rgb(syntax);
        let role = syntax_name(syntax);
        let (ground_floor, code_floor) = match syntax {
            Syntax::Comment => (2.5, 2.5),
            _ => (4.3, 3.8),
        };
        check_min(
            &mut violations,
            ground,
            role,
            "Page::ground",
            fg,
            page_ground,
            ground_floor,
        );
        check_min(
            &mut violations,
            ground,
            role,
            "Fill::Code",
            fg,
            theme.fills.code,
            code_floor,
        );
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(WcagError { violations })
    }
}
