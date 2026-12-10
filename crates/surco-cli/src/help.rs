//! Styles `clap` draws its help and usage errors in, matching Surco's tones.

use surco_tokens::{Ansi, Color, Layer, Style, Tone, style};
use surco_tty::Paint;

/// Builds `clap::builder::Styles` matching `paint`'s layer and Surco's tones.
#[must_use]
pub fn clap_styles(paint: Paint) -> clap::builder::Styles {
    match paint {
        Paint::Plain => clap::builder::Styles::plain(),
        Paint::Color { layer, .. } => clap_roles(|tone| clap_style(layer, tone)),
    }
}

fn clap_roles(style_for: impl Fn(Tone) -> clap::builder::styling::Style) -> clap::builder::Styles {
    clap::builder::Styles::styled()
        .header(style_for(Tone::Muted))
        .usage(style_for(Tone::Muted))
        .literal(style_for(Tone::Strong))
        .placeholder(style_for(Tone::Muted))
        .error(style_for(Tone::Failed))
        .valid(style_for(Tone::Done))
        .invalid(style_for(Tone::Caution))
}

fn clap_style(layer: Layer, tone: Tone) -> clap::builder::styling::Style {
    use clap::builder::styling::{AnsiColor, Color as ClapColor, RgbColor};
    let Style { bold, dim, fg, .. } = style(layer, tone, None, None);
    let color = fg.map(|color| match color {
        Color::Ansi(Ansi::Red) => ClapColor::Ansi(AnsiColor::Red),
        Color::Ansi(Ansi::Green) => ClapColor::Ansi(AnsiColor::Green),
        Color::Ansi(Ansi::Yellow) => ClapColor::Ansi(AnsiColor::Yellow),
        Color::Ansi(Ansi::Magenta) => ClapColor::Ansi(AnsiColor::Magenta),
        Color::Ansi(Ansi::Cyan) => ClapColor::Ansi(AnsiColor::Cyan),
        Color::Rgb(red, green, blue) => ClapColor::Rgb(RgbColor(red, green, blue)),
    });
    let clap = clap::builder::styling::Style::new().fg_color(color);
    let clap = if bold { clap.bold() } else { clap };
    if dim { clap.dimmed() } else { clap }
}
