//! Hardened ANSI / `␛`-encoded terminal stream to XSS-safe HTML converter.
//!
//! Parses SGR sequences (`0`, `1`, `2`, `22`, `31..=36`, `39`, `49`,
//! `38;2;r;g;b`, `48;2;r;g;b`), erase-to-end-of-line fills (`\x1b[K`), and
//! OSC 8 hyperlinks (`\x1b]8;;<uri>\x1b\\...`), strictly escaping all text
//! payloads and validating every link URI through [`surco_web::sanitize_url`].

use std::fmt::Write as _;

use surco_core::glyphs::ESCAPE;
use surco_core::{Line, Paint, Theme};

/// Escapes untrusted text for safe insertion into HTML body or attribute values.
#[must_use]
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\r' => {}
            c if c.is_control() && c != '\n' && c != '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Escapes serialized JSON for safe embedding inside an inline `<script>` tag.
///
/// Prevents `</script>` breakouts (`<`, `>`, `&`) and JS line-separator syntax
/// errors (`U+2028`, `U+2029`).
#[must_use]
pub fn escape_script_json(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for ch in json.chars() {
        match ch {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct SgrState {
    bold: bool,
    dim: bool,
    fg_ansi: Option<u8>,
    fg_rgb: Option<(u8, u8, u8)>,
    bg_rgb: Option<(u8, u8, u8)>,
    link: Option<String>,
}

impl SgrState {
    fn reset_style(&mut self) {
        self.bold = false;
        self.dim = false;
        self.fg_ansi = None;
        self.fg_rgb = None;
        self.bg_rgb = None;
    }

    fn is_plain(&self) -> bool {
        !self.bold
            && !self.dim
            && self.fg_ansi.is_none()
            && self.fg_rgb.is_none()
            && self.bg_rgb.is_none()
    }

    fn apply_sgr(&mut self, params: &str) {
        if params.is_empty() {
            self.reset_style();
            return;
        }
        let mut parts = params.split(';').peekable();
        while let Some(part) = parts.next() {
            let Ok(code) = part.parse::<u16>() else {
                continue;
            };
            match code {
                0 => self.reset_style(),
                1 => self.bold = true,
                2 => self.dim = true,
                22 => {
                    self.bold = false;
                    self.dim = false;
                }
                31..=36 => {
                    self.fg_rgb = None;
                    self.fg_ansi = Some(code as u8);
                }
                39 => {
                    self.fg_ansi = None;
                    self.fg_rgb = None;
                }
                49 => {
                    self.bg_rgb = None;
                }
                38 if parts.peek().copied() == Some("2") => {
                    let _ = parts.next();
                    if let (Some(r), Some(g), Some(b)) = (
                        next_u8(&mut parts),
                        next_u8(&mut parts),
                        next_u8(&mut parts),
                    ) {
                        self.fg_ansi = None;
                        self.fg_rgb = Some((r, g, b));
                    }
                }
                48 if parts.peek().copied() == Some("2") => {
                    let _ = parts.next();
                    if let (Some(r), Some(g), Some(b)) = (
                        next_u8(&mut parts),
                        next_u8(&mut parts),
                        next_u8(&mut parts),
                    ) {
                        self.bg_rgb = Some((r, g, b));
                    }
                }
                _ => {}
            }
        }
    }

    fn class_attr(&self) -> String {
        let mut classes = Vec::new();
        if self.bold {
            classes.push("s-bold");
        }
        if self.dim {
            classes.push("s-dim");
        }
        if let Some(ansi) = self.fg_ansi {
            let cls = match ansi {
                31 => Some("s-a31"),
                32 => Some("s-a32"),
                33 => Some("s-a33"),
                34 => Some("s-a34"),
                35 => Some("s-a35"),
                36 => Some("s-a36"),
                _ => None,
            };
            if let Some(cls) = cls {
                classes.push(cls);
            }
        }
        classes.join(" ")
    }

    fn style_attr(&self) -> String {
        let mut styles = String::new();
        if let Some((r, g, b)) = self.fg_rgb {
            let _ = write!(styles, "color:rgb({r},{g},{b});");
        }
        if let Some((r, g, b)) = self.bg_rgb {
            let _ = write!(styles, "background:rgb({r},{g},{b});");
        }
        styles
    }
}

fn next_u8<'a>(parts: &mut impl Iterator<Item = &'a str>) -> Option<u8> {
    parts.next()?.parse::<u8>().ok()
}

/// Converts raw ANSI (or `␛`-encoded golden) terminal text into XSS-safe HTML.
#[must_use]
pub fn ansi_to_html(input: &str) -> String {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let raw_lines: Vec<&str> = normalized.split('\n').collect();
    let mut rendered_lines = Vec::with_capacity(raw_lines.len());
    let mut state = SgrState::default();

    for raw_line in raw_lines {
        rendered_lines.push(render_single_line(raw_line, &mut state));
    }
    rendered_lines.join("\n")
}

/// Paints logical [`Line`]s using `theme` and `paint` and converts them to HTML.
#[must_use]
pub fn lines_to_html(lines: &[Line], paint: Paint, theme: &Theme) -> String {
    let mut rendered = Vec::with_capacity(lines.len());
    for line in lines {
        let ansi = surco_cli::paint::line_with_theme(theme, paint, line);
        let mut state = SgrState::default();
        rendered.push(render_single_line(&ansi, &mut state));
    }
    rendered.join("\n")
}

fn render_single_line(raw: &str, state: &mut SgrState) -> String {
    let mut body = String::new();
    let mut line_fill_bg: Option<(u8, u8, u8)> = None;
    let mut rest = raw;

    while let Some(esc_at) = find_next_escape(rest) {
        let (prefix, after_prefix) = rest.split_at(esc_at);
        push_styled_text(&mut body, prefix, state);

        let esc_len = if after_prefix.starts_with('\x1b') {
            1
        } else {
            ESCAPE.len_utf8()
        };
        let seq = &after_prefix[esc_len..];

        if let Some(csi) = seq.strip_prefix('[') {
            if let Some((final_idx, final_byte)) = find_csi_terminator(csi) {
                let params = &csi[..final_idx];
                match final_byte {
                    'm' => state.apply_sgr(params),
                    'K' => {
                        if let Some(bg) = state.bg_rgb {
                            line_fill_bg = Some(bg);
                        }
                    }
                    _ => {}
                }
                rest = &csi[final_idx + 1..];
            } else {
                rest = "";
            }
        } else if let Some(osc) = seq.strip_prefix(']') {
            if let Some((payload, remainder)) = split_osc(osc) {
                if let Some(target) = payload.strip_prefix("8;;") {
                    if target.is_empty() {
                        state.link = None;
                    } else {
                        state.link = surco_web::sanitize_url(target);
                    }
                }
                rest = remainder;
            } else {
                rest = "";
            }
        } else {
            rest = seq;
        }
    }

    push_styled_text(&mut body, rest, state);

    match line_fill_bg {
        Some((r, g, b)) => {
            format!(
                "<span class=\"s-line s-line-fill\" style=\"background:rgb({r},{g},{b})\">{body}</span>"
            )
        }
        None => format!("<span class=\"s-line\">{body}</span>"),
    }
}

fn find_next_escape(s: &str) -> Option<usize> {
    let raw = s.find('\x1b');
    let vis = s.find(ESCAPE);
    match (raw, vis) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn find_csi_terminator(csi: &str) -> Option<(usize, char)> {
    csi.char_indices().find(|(_, ch)| ('@'..='~').contains(ch))
}

fn split_osc(osc: &str) -> Option<(&str, &str)> {
    let st_raw = osc.find("\x1b\\");
    let st_vis = osc.find(&format!("{ESCAPE}\\"));
    let bel = osc.find('\x07');

    let mut best: Option<(usize, usize)> = None;
    for candidate in [
        st_raw.map(|i| (i, 2)),
        st_vis.map(|i| (i, ESCAPE.len_utf8() + 1)),
        bel.map(|i| (i, 1)),
    ]
    .into_iter()
    .flatten()
    {
        if best.is_none_or(|cur| candidate.0 < cur.0) {
            best = Some(candidate);
        }
    }

    best.map(|(idx, term_len)| (&osc[..idx], &osc[idx + term_len..]))
}

fn push_styled_text(out: &mut String, text: &str, state: &SgrState) {
    if text.is_empty() {
        return;
    }
    let escaped = escape_html(text);
    let inner = if state.is_plain() {
        escaped
    } else {
        let cls = state.class_attr();
        let sty = state.style_attr();
        match (cls.is_empty(), sty.is_empty()) {
            (false, false) => format!("<span class=\"{cls}\" style=\"{sty}\">{escaped}</span>"),
            (false, true) => format!("<span class=\"{cls}\">{escaped}</span>"),
            (true, false) => format!("<span style=\"{sty}\">{escaped}</span>"),
            (true, true) => escaped,
        }
    };

    if let Some(href) = &state.link {
        let safe_href = escape_html(href);
        let _ = write!(
            out,
            "<a class=\"s-link\" href=\"{safe_href}\" target=\"_blank\" rel=\"noopener noreferrer\">{inner}</a>"
        );
    } else {
        out.push_str(&inner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ansi_to_html_escapes_xss_and_rejects_javascript_osc8() {
        let payload = "\x1b[38;2;143;206;155m<script>alert(1)</script>\x1b[0m \x1b]8;;javascript:alert(1)\x1b\\click\x1b]8;;\x1b\\";
        let html = ansi_to_html(payload);
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("javascript:"));
        assert!(!html.contains("<a "));
        assert!(html.contains("click"));
    }

    #[test]
    fn ansi_to_html_preserves_safe_osc8_and_line_fill() {
        let payload = "␛[38;2;231;227;220;48;2;26;24;31m42 │ fn ok()␛[48;2;26;24;31m␛[K␛[0m \x1b]8;;https://example.com/docs\x1b\\docs\x1b]8;;\x1b\\";
        let html = ansi_to_html(payload);
        assert!(html.contains("s-line-fill"));
        assert!(html.contains("background:rgb(26,24,31)"));
        assert!(html.contains("href=\"https://example.com/docs\""));
    }

    #[test]
    fn escape_script_json_prevents_script_breakout() {
        let raw = r#"{"text":"</script><img onerror=alert(1)>&\u2028"}"#;
        let escaped = escape_script_json(raw);
        assert!(!escaped.contains("</script>"));
        assert!(!escaped.contains('<'));
        assert!(!escaped.contains('>'));
        assert!(!escaped.contains('&'));
    }
}
