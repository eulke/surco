//! ANSI SGR painting, OSC 8 hyperlinks, color policy, and terminal control
//! sequences.
//!
//! Colors and style roles are resolved through [`surco_tokens`], while this
//! module owns encoding them into ANSI escape sequences (and stripping them for
//! comparison or tests).

pub mod control;
pub mod policy;

#[cfg(feature = "clap")]
mod help;

pub use control::*;
#[cfg(feature = "clap")]
pub use help::clap_styles;
pub use policy::{
    ColorPolicy, ColorWhen, HYPERLINKS_VAR, LOOK_VAR, Links, LookChoice, ground_of, look_of,
};

pub use surco_core::{Glyphs, Look, Motion, Paint, Surface, Width};
pub use surco_tokens::{
    Ansi, Color, Fill, Ground, Layer, Style, Theme, Tone, ansi_style, erase, page, style,
};

use surco_core::{Line, Span};

/// Extension trait adding ANSI line and word painting methods to [`Paint`].
pub trait PaintExt {
    /// Paints `line` using Surco's built-in theme for the paint's ground.
    fn line(self, line: &Line) -> String;

    /// Paints `text` in `tone` using Surco's built-in theme for the paint's ground.
    fn word(self, tone: Tone, text: &str) -> String;

    /// Paints `line` using an explicit [`Theme`] (when 24-bit color is active).
    fn line_with_theme(self, theme: &Theme, line: &Line) -> String;

    /// Paints `text` in `tone` using an explicit [`Theme`].
    fn word_with_theme(self, theme: &Theme, tone: Tone, text: &str) -> String;
}

impl PaintExt for Paint {
    fn line(self, line_arg: &Line) -> String {
        line(self, line_arg)
    }

    fn word(self, tone: Tone, text: &str) -> String {
        word(self, tone, text)
    }

    fn line_with_theme(self, theme: &Theme, line_arg: &Line) -> String {
        line_with_theme(theme, self, line_arg)
    }

    fn word_with_theme(self, theme: &Theme, tone: Tone, text: &str) -> String {
        word_with_theme(theme, self, tone, text)
    }
}

/// Paints `line` using Surco's built-in dark or light theme.
#[must_use]
pub fn line(paint: Paint, line: &Line) -> String {
    let ground = match paint {
        Paint::Color {
            layer: Layer::Truecolor(ground),
            ..
        } => ground,
        _ => Ground::Dark,
    };
    line_with_theme(&Theme::for_ground(ground), paint, line)
}

/// Paints `text` in `tone` using Surco's built-in dark or light theme.
#[must_use]
pub fn word(paint: Paint, tone: Tone, text: &str) -> String {
    let ground = match paint {
        Paint::Color {
            layer: Layer::Truecolor(ground),
            ..
        } => ground,
        _ => Ground::Dark,
    };
    word_with_theme(&Theme::for_ground(ground), paint, tone, text)
}

/// Paints `line` using an explicit `theme`: each span in its tone (and OSC 8
/// hyperlink when links are enabled), and any line fill erased to the row's edge
/// with `\x1b[K` rather than trailing spaces.
#[must_use]
pub fn line_with_theme(theme: &Theme, paint: Paint, line: &Line) -> String {
    let fill = line.fill();
    let painted: String = line
        .spans()
        .iter()
        .map(|s| span(theme, paint, s, fill))
        .collect();
    match erase_seq(theme, paint, fill) {
        Some(seq) => format!("{painted}{seq}"),
        None => painted,
    }
}

/// Paints `text` in `tone` using an explicit `theme`.
#[must_use]
pub fn word_with_theme(theme: &Theme, paint: Paint, tone: Tone, text: &str) -> String {
    let text = harmless(text);
    match paint {
        Paint::Plain => text,
        Paint::Color { layer, .. } => escaped(theme.style(layer, tone, None, None), &text),
    }
}

fn span(theme: &Theme, paint: Paint, span: &Span, line_fill: Option<Fill>) -> String {
    let text = harmless(&span.text);
    let rendered = match paint {
        Paint::Plain => text,
        Paint::Color { layer, .. } => {
            escaped(theme.style(layer, span.tone, span.fill, line_fill), &text)
        }
    };
    match (paint, span.link.as_deref().and_then(sanitize_url)) {
        (Paint::Color { links: true, .. }, Some(target)) => {
            format!("\x1b]8;;{target}\x1b\\{rendered}\x1b]8;;\x1b\\")
        }
        _ => rendered,
    }
}

fn sanitize_url(raw: &str) -> Option<&str> {
    if raw.chars().any(char::is_control) {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|ch| ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | '`' | '\\'))
    {
        return None;
    }
    let delim = trimmed.find([':', '/', '?', '#'])?;
    if trimmed.as_bytes().get(delim) != Some(&b':') {
        return None;
    }
    let scheme = &trimmed[..delim];
    let rest = &trimmed[delim + 1..];
    if scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http") {
        let after_slashes = rest.strip_prefix("//")?;
        if after_slashes.is_empty() || after_slashes.starts_with(['/', '?', '#']) {
            return None;
        }
        Some(trimmed)
    } else if scheme.eq_ignore_ascii_case("mailto") {
        (!rest.is_empty()).then_some(trimmed)
    } else if scheme.eq_ignore_ascii_case("file") {
        let after_slashes = rest.strip_prefix("//")?;
        (!after_slashes.is_empty()).then_some(trimmed)
    } else {
        None
    }
}

fn erase_seq(theme: &Theme, paint: Paint, line_fill: Option<Fill>) -> Option<String> {
    match paint {
        Paint::Plain => None,
        Paint::Color { layer, .. } => {
            let background = color_parameter(BACKGROUND, theme.erase(layer, line_fill)?);
            Some(format!("\x1b[{background}m\x1b[K\x1b[0m"))
        }
    }
}

/// Sanitizes `text` for safe terminal output by replacing control characters
/// (except `\n` and `\t`) with spaces so untrusted strings cannot inject
/// escape sequences or move the cursor.
#[must_use]
pub fn harmless(text: &str) -> String {
    text.replace(
        |sign: char| sign.is_control() && !matches!(sign, '\n' | '\t'),
        " ",
    )
}

const TEXT: u8 = 38;
const BACKGROUND: u8 = 48;

fn escaped(style: Style, text: &str) -> String {
    let parameters: Vec<String> = [
        style.bold.then(|| "1".to_string()),
        style.dim.then(|| "2".to_string()),
        style.fg.map(|color| color_parameter(TEXT, color)),
        style.bg.map(|color| color_parameter(BACKGROUND, color)),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parameters.is_empty() {
        return text.to_string();
    }
    format!("\x1b[{}m{text}\x1b[0m", parameters.join(";"))
}

fn color_parameter(target: u8, color: Color) -> String {
    match color {
        Color::Ansi(ansi) => (ansi_code(ansi) + target - TEXT).to_string(),
        Color::Rgb(red, green, blue) => format!("{target};2;{red};{green};{blue}"),
    }
}

fn ansi_code(ansi: Ansi) -> u8 {
    match ansi {
        Ansi::Red => 31,
        Ansi::Green => 32,
        Ansi::Yellow => 33,
        Ansi::Magenta => 35,
        Ansi::Cyan => 36,
    }
}

/// Strips every SGR escape, erase-to-end-of-line, and OSC 8 hyperlink sequence
/// from `text`, returning the visible text alone.
#[must_use]
pub fn strip_sgr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\x1b') {
        out.push_str(&rest[..at]);
        rest = skip_escape(&rest[at..]);
    }
    out.push_str(rest);
    out
}

fn skip_escape(escape: &str) -> &str {
    let mut bytes = escape.char_indices().skip(1);
    match bytes.next() {
        Some((_, ']')) => {
            let after_intro = &escape[2..];
            let bel = after_intro.find('\x07').map(|end| end + 1);
            let st = after_intro.find("\x1b\\").map(|end| end + 2);
            match (bel, st) {
                (Some(a), Some(b)) => &after_intro[a.min(b)..],
                (Some(a), None) | (None, Some(a)) => &after_intro[a..],
                (None, None) => "",
            }
        }
        Some((_, '[')) => bytes
            .find(|(_, c)| ('@'..='~').contains(c))
            .map_or("", |(end, _)| &escape[end + 1..]),
        _ => &escape[1..],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_refuses_osc8_for_empty_and_control_bearing_links() {
        let theme = Theme::dark();
        let linked = Paint::Color {
            layer: Layer::Ansi16,
            links: true,
        };
        for bad in [
            "",
            "https://evil.com/\x1b\\PWNED\x1b[31m",
            "https://evil.com/\x07PWNED",
            "https://evil.com/\u{9c}PWNED",
            "https://evil.com/\nPWNED",
            "https://evil.com/\rPWNED",
            "https://evil.com/\tPWNED",
            "https://evil.com/\x7fPWNED",
        ] {
            let s = Span {
                text: "click".to_string(),
                tone: Tone::Plain,
                link: Some(bad.to_string()),
                fill: None,
            };
            let out = span(&theme, linked, &s, None);
            assert!(!out.contains("\x1b]8;;"), "unexpected OSC 8 for {bad:?}");
            assert!(!out.contains("PWNED"), "injected payload for {bad:?}");
            assert_eq!(strip_sgr(&out), "click");
        }
    }
}
