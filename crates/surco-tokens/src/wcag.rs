//! Relative luminance, contrast ratio, and theme floor validation.
//!
//! All functions in this module are pure and never panic; callers validate custom
//! or built-in [`Theme`]s via [`assert_wcag_floors`] or [`assert_wcag_aa_floors`],
//! returning `Result<(), WcagError>` listing every failing pair.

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
        write!(f, "contrast floor check failed: ")?;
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

#[derive(Clone, Copy)]
struct Floors {
    ground_text: f64,
    fill_text: f64,
    comment_ground: f64,
    comment_code: f64,
    faint_ground: f64,
    focus_ground: f64,
    pill_ink: f64,
}

fn check_with_floors(theme: &Theme, floors: Floors) -> Result<(), WcagError> {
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
        floors.ground_text,
    );
    check_min(
        &mut violations,
        ground,
        "Page::focus",
        "Page::ground",
        theme.page.focus,
        page_ground,
        floors.focus_ground,
    );

    let faint_contrast = contrast(theme.tones.faint, page_ground);
    if faint_contrast < floors.faint_ground {
        violations.push(WcagViolation {
            ground,
            role: "Tone::Faint",
            against: "Page::ground",
            actual: faint_contrast,
            floor: floors.faint_ground,
        });
    }

    for colored in Tone::COLORED {
        if let Some(fg) = theme.tone_rgb(colored) {
            let role = tone_name(colored);
            let on_ground = contrast(fg, page_ground);
            if on_ground < floors.ground_text {
                violations.push(WcagViolation {
                    ground,
                    role,
                    against: "Page::ground",
                    actual: on_ground,
                    floor: floors.ground_text,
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
                    check_min(
                        &mut violations,
                        ground,
                        role,
                        fill_name,
                        fg,
                        bg,
                        floors.fill_text,
                    );
                }
            }

            check_min(
                &mut violations,
                ground,
                "FillColors::pill_ink",
                role,
                theme.fills.pill_ink,
                fg,
                floors.pill_ink,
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
        floors.fill_text,
    );
    check_min(
        &mut violations,
        ground,
        "Tone::Removed",
        "Fill::Removed",
        theme.tones.removed,
        theme.fills.removed,
        floors.fill_text,
    );

    for syntax in Syntax::ALL {
        let fg = theme.syntax_rgb(syntax);
        let role = syntax_name(syntax);
        let (ground_floor, code_floor) = match syntax {
            Syntax::Comment => (floors.comment_ground, floors.comment_code),
            _ => (floors.ground_text, floors.fill_text),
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

/// Verifies the baseline contrast floors for `theme` without panicking.
#[must_use = "contrast validation result must be checked"]
pub fn assert_wcag_floors(theme: &Theme) -> Result<(), WcagError> {
    check_with_floors(
        theme,
        Floors {
            ground_text: 4.3,
            fill_text: 3.8,
            comment_ground: 2.5,
            comment_code: 2.5,
            faint_ground: 1.6,
            focus_ground: 3.0,
            pill_ink: 4.5,
        },
    )
}

/// Verifies strict WCAG 2.x AA contrast floors for `theme`:
/// - `>= 4.5:1` for every text token (including `Tone::Muted`, `Tone::Done`,
///   and `Syntax::Comment`) on `Page::ground` and on every fill it can sit on;
/// - `>= 3.0:1` for graphical strokes (`Tone::Faint`, `Page::focus`).
#[must_use = "WCAG AA validation result must be checked"]
pub fn assert_wcag_aa_floors(theme: &Theme) -> Result<(), WcagError> {
    check_with_floors(
        theme,
        Floors {
            ground_text: 4.5,
            fill_text: 4.5,
            comment_ground: 4.5,
            comment_code: 4.5,
            faint_ground: 3.0,
            focus_ground: 3.0,
            pill_ink: 4.5,
        },
    )
}
