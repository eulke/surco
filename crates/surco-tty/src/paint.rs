//! ANSI SGR painting, OSC 8 hyperlinks, text sanitization, and escape stripping.
//!
//! Every terminal surface writes painted lines through this module so color
//! encoding, background fills, control-character sanitization, and OSC 8 link
//! safety have one single implementation.

use surco_core::{Line, Link, Span, Target};
use surco_tokens::{Ansi, Color, Fill, Ground, Layer, Style, Theme, Tone};

use crate::control::{OSC8_CLOSE, osc8_open};

/// How a terminal stream or screen paints spans and hyperlinks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Paint {
    /// No ANSI color sequences and no terminal hyperlinks.
    #[default]
    Plain,
    /// Styled output at `layer`, optionally wrapping link spans in OSC 8.
    Color { layer: Layer, links: bool },
}

impl Paint {
    /// Whether this paint mode emits ANSI color escapes.
    #[must_use]
    pub const fn colored(self) -> bool {
        matches!(self, Self::Color { .. })
    }

    /// Whether this paint mode emits OSC 8 terminal hyperlinks.
    #[must_use]
    pub const fn links(self) -> bool {
        matches!(self, Self::Color { links: true, .. })
    }

    /// Ground inferred from this paint mode (defaults to [`Ground::Dark`]).
    #[must_use]
    pub const fn ground(self) -> Ground {
        match self {
            Self::Color {
                layer: Layer::Truecolor(ground),
                ..
            } => ground,
            _ => Ground::Dark,
        }
    }

    /// Paints `line` using Surco's built-in theme for this paint's ground.
    #[must_use]
    pub fn line(self, line_arg: &Line) -> String {
        line(self, line_arg)
    }

    /// Paints `text` in `tone` using Surco's built-in theme for this paint's ground.
    #[must_use]
    pub fn word(self, tone: Tone, text: &str) -> String {
        word(self, tone, text)
    }

    /// Paints `line` using an explicit [`Theme`].
    #[must_use]
    pub fn line_with_theme(self, theme: &Theme, line_arg: &Line) -> String {
        line_with_theme(theme, self, line_arg)
    }

    /// Paints `text` in `tone` using an explicit [`Theme`].
    #[must_use]
    pub fn word_with_theme(self, theme: &Theme, tone: Tone, text: &str) -> String {
        word_with_theme(theme, self, tone, text)
    }
}

/// Paints `line` using Surco's built-in dark or light theme.
#[must_use]
pub fn line(paint: Paint, line_arg: &Line) -> String {
    line_with_theme(&Theme::for_ground(paint.ground()), paint, line_arg)
}

/// Paints `text` in `tone` using Surco's built-in dark or light theme.
#[must_use]
pub fn word(paint: Paint, tone: Tone, text: &str) -> String {
    word_with_theme(&Theme::for_ground(paint.ground()), paint, tone, text)
}

/// Paints `line` using an explicit `theme`: each span in its tone (and OSC 8
/// hyperlink when links are enabled), and any line fill erased to the row's
/// edge with `\x1b[K` rather than trailing spaces.
#[must_use]
pub fn line_with_theme(theme: &Theme, paint: Paint, line_arg: &Line) -> String {
    let fill = line_arg.fill();
    let painted: String = line_arg
        .spans()
        .iter()
        .map(|s| paint_span(theme, paint, s, fill))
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

/// Resolves a typed [`Link`] into a terminal OSC 8 URL, or `None` for
/// in-document anchors or disallowed targets.
#[must_use]
pub fn terminal_link_url(link: &Link) -> Option<String> {
    match link.target() {
        Target::Web(url) => sanitize_url(url).map(str::to_string),
        Target::Mail(addr) => sanitize_url(addr).map(str::to_string),
        Target::File(path) => {
            let encoded = Link::file_url(path);
            sanitize_url(&encoded).map(str::to_string)
        }
        Target::Within(_) => None,
    }
}

fn paint_span(theme: &Theme, paint: Paint, span: &Span, line_fill: Option<Fill>) -> String {
    let text = harmless(&span.text);
    let rendered = match paint {
        Paint::Plain => text,
        Paint::Color { layer, .. } => {
            escaped(theme.style(layer, span.tone, span.fill, line_fill), &text)
        }
    };
    match (paint, span.link.as_ref().and_then(terminal_link_url)) {
        (Paint::Color { links: true, .. }, Some(target)) => {
            format!("{}{rendered}{OSC8_CLOSE}", osc8_open(&target))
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

/// Encodes a [`Style`] as an SGR escape sequence (or empty string when default).
#[must_use]
pub fn sgr_sequence(style: Style) -> String {
    let parameters = style_parameters(style);
    if parameters.is_empty() {
        String::new()
    } else {
        format!("\x1b[{}m", parameters.join(";"))
    }
}

/// Resets SGR attributes (`ESC [ 0 m`).
pub const SGR_RESET: &str = "\x1b[0m";

fn style_parameters(style: Style) -> Vec<String> {
    [
        style.bold.then(|| "1".to_string()),
        style.dim.then(|| "2".to_string()),
        style.fg.map(|color| color_parameter(TEXT, color)),
        style.bg.map(|color| color_parameter(BACKGROUND, color)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn escaped(style: Style, text: &str) -> String {
    let parameters = style_parameters(style);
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

const fn ansi_code(ansi: Ansi) -> u8 {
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
    use std::path::Path;

    #[test]
    fn links_emit_osc8_only_when_enabled_and_within_links_stay_plain() {
        let linked = Paint::Color {
            layer: Layer::Ansi16,
            links: true,
        };
        let web_line = Line::new().push_linked(
            Tone::Plain,
            "docs",
            Link::parse("https://example.com/a").unwrap(),
        );
        let out = linked.line(&web_line);
        assert_eq!(out, "\x1b]8;;https://example.com/a\x1b\\docs\x1b]8;;\x1b\\");
        assert_eq!(strip_sgr(&out), "docs");

        let file_line = Line::new().path("src/lib.rs", Path::new("/tmp/a b.rs"));
        let file_out = linked.line(&file_line);
        assert!(file_out.contains("\x1b]8;;file:///tmp/a%20b.rs\x1b\\"));

        let within_line = Line::new().push_linked(Tone::Plain, "jump", Link::within("sec-1"));
        assert!(!linked.line(&within_line).contains("\x1b]8;;"));
    }

    #[test]
    fn line_fill_erases_to_edge_in_truecolor() {
        let tc = Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: false,
        };
        let filled = Line::new().filled(Fill::Selection).plain("row");
        let out = tc.line(&filled);
        assert!(out.contains("\x1b[K"));
        assert_eq!(strip_sgr(&out), "row");
    }
}
