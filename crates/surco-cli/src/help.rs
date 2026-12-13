//! Styles `clap` draws its help and usage errors in, matching Surco's
//! semantic theme tones across `Plain`, `Ansi16`, `Ansi256`, and `Truecolor`.

use surco_term::{Ansi16, CellStyle, ColorDepth, TermColor, resolve_cell_style};
use surco_tokens::{Theme, Tone};

/// Builds `clap::builder::Styles` matching `theme` and `depth`.
#[must_use]
pub fn clap_styles(theme: &Theme, depth: ColorDepth) -> clap::builder::Styles {
    if depth == ColorDepth::Plain {
        return clap::builder::Styles::plain();
    }
    clap::builder::Styles::styled()
        .header(tone_style(theme, depth, Tone::Muted, false, true))
        .usage(tone_style(theme, depth, Tone::Muted, false, true))
        .literal(tone_style(theme, depth, Tone::Accent, true, false))
        .placeholder(tone_style(theme, depth, Tone::Muted, false, false))
        .error(tone_style(theme, depth, Tone::Danger, true, false))
        .valid(tone_style(theme, depth, Tone::Success, false, false))
        .invalid(tone_style(theme, depth, Tone::Warning, false, false))
}

fn tone_style(
    theme: &Theme,
    depth: ColorDepth,
    tone: Tone,
    bold: bool,
    dim: bool,
) -> clap::builder::styling::Style {
    let resolved = resolve_cell_style(CellStyle::plain().tone(tone), theme, depth);
    let color = to_clap_color(resolved.fg);
    let mut style = clap::builder::styling::Style::new().fg_color(color);
    if bold || resolved.bold {
        style = style.bold();
    }
    if dim || resolved.dim {
        style = style.dimmed();
    }
    style
}

fn to_clap_color(color: TermColor) -> Option<clap::builder::styling::Color> {
    use clap::builder::styling::{Ansi256Color, AnsiColor, Color as ClapColor, RgbColor};
    match color {
        TermColor::Default => None,
        TermColor::Ansi16(c) => Some(ClapColor::Ansi(match c {
            Ansi16::Black => AnsiColor::Black,
            Ansi16::Red => AnsiColor::Red,
            Ansi16::Green => AnsiColor::Green,
            Ansi16::Yellow => AnsiColor::Yellow,
            Ansi16::Blue => AnsiColor::Blue,
            Ansi16::Magenta => AnsiColor::Magenta,
            Ansi16::Cyan => AnsiColor::Cyan,
            Ansi16::White => AnsiColor::White,
            Ansi16::BrightBlack => AnsiColor::BrightBlack,
            Ansi16::BrightRed => AnsiColor::BrightRed,
            Ansi16::BrightGreen => AnsiColor::BrightGreen,
            Ansi16::BrightYellow => AnsiColor::BrightYellow,
            Ansi16::BrightBlue => AnsiColor::BrightBlue,
            Ansi16::BrightMagenta => AnsiColor::BrightMagenta,
            Ansi16::BrightCyan => AnsiColor::BrightCyan,
            Ansi16::BrightWhite => AnsiColor::BrightWhite,
        })),
        TermColor::Ansi256(n) => Some(ClapColor::Ansi256(Ansi256Color(n))),
        TermColor::Rgb(r, g, b) => Some(ClapColor::Rgb(RgbColor(r, g, b))),
    }
}
