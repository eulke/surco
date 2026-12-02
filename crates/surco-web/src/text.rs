//! Escaping, URL sanitization, tone/fill class mapping, and inline span rendering.

use surco_core::glyphs::Mark;
use surco_core::line::{Fill, Line, Span, Syntax, Tone};

use super::GLYPHS;

/// Escapes `text` for HTML/SVG text nodes and double-quoted attributes:
/// normalizes `\r\n`/`\r` to `\n`, strips unsafe control characters (including
/// `\x1b` ANSI ESC and DEL), and escapes `&`, `<`, `>`, `"`, `'`.
#[must_use]
pub(crate) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(sign) = chars.next() {
        match sign {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\n');
            }
            ch if ch.is_control() && ch != '\n' && ch != '\t' => {}
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Validates and normalizes a URL for safe emission in `<a href="...">`.
///
/// Allows strictly `https:`, `http:`, `mailto:`, `#` fragments, and relative
/// paths beginning with `/`, `./`, or `../`. Rejects empty targets, control
/// characters, embedded whitespace, quotes/markup breakers (`"`, `'`, `<`, `>`,
/// `` ` ``, `\`), protocol-relative `//` URLs, and unsafe schemes (`javascript:`,
/// `vbscript:`, `data:`, `file://`, etc.).
#[must_use]
pub fn sanitize_url(raw: &str) -> Option<String> {
    if raw.chars().any(char::is_control) {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | '`' | '\\'))
    {
        return None;
    }
    if trimmed.starts_with("//") {
        return None;
    }
    if trimmed.starts_with('#')
        || trimmed.starts_with('/')
        || trimmed.starts_with("./")
        || trimmed.starts_with("../")
    {
        return Some(trimmed.to_string());
    }
    let delim = trimmed.find([':', '/', '?', '#'])?;
    if trimmed.as_bytes().get(delim) != Some(&b':') {
        return None;
    }
    let scheme = trimmed[..delim].to_ascii_lowercase();
    let rest = &trimmed[delim + 1..];
    match scheme.as_str() {
        "https" | "http" => {
            let after_slashes = rest.strip_prefix("//")?;
            if after_slashes.is_empty() || after_slashes.starts_with(['/', '?', '#']) {
                return None;
            }
            Some(trimmed.to_string())
        }
        "mailto" => {
            if rest.is_empty() {
                return None;
            }
            Some(trimmed.to_string())
        }
        _ => None,
    }
}

/// Returns the CSS class name for `tone`, or `None` for tones rendered with
/// dedicated tags (`<b>`, `<code>`, `<ins>`, `<del>`) or inherited ink.
#[must_use]
pub(crate) fn class_of(tone: Tone) -> Option<&'static str> {
    match tone {
        Tone::Plain | Tone::Strong | Tone::Command | Tone::Added | Tone::Removed => None,
        Tone::Muted => Some("muted"),
        Tone::Faint => Some("faint"),
        Tone::Done => Some("done"),
        Tone::Failed => Some("failed"),
        Tone::Running => Some("running"),
        Tone::NeedsYou => Some("needs"),
        Tone::Caution => Some("caution"),
        Tone::Code(syntax) => Some(code_class(syntax)),
    }
}

/// Returns the CSS class name for a [`Fill`] background, or `None` for [`Fill::Pill`].
#[must_use]
pub(crate) fn fill_class(fill: Fill) -> Option<&'static str> {
    match fill {
        Fill::Tint => Some("fill-tint"),
        Fill::Selection => Some("fill-sel"),
        Fill::Code => Some("fill-code"),
        Fill::Added => Some("fill-added"),
        Fill::Removed => Some("fill-removed"),
        Fill::Pill => None,
    }
}

fn code_class(syntax: Syntax) -> &'static str {
    match syntax {
        Syntax::Keyword => "kw",
        Syntax::Type => "ty",
        Syntax::Function => "fn",
        Syntax::Text => "st",
        Syntax::Number => "nu",
        Syntax::Comment => "cm",
        Syntax::Attribute => "at",
        Syntax::Macro => "ma",
    }
}

/// Renders one [`Line`] as HTML spans, preserving span tones, span fills,
/// line-level fills, and sanitized links.
#[must_use]
pub(crate) fn line(line: &Line) -> String {
    let inner: String = line.spans().iter().map(|s| span(s, false)).collect();
    wrap_line_fill(inner, line.fill())
}

/// Renders a title [`Line`], converting inline backtick pairs in text spans
/// to `<code>...</code>` before wrapping any sanitized `<a href>` links.
#[must_use]
pub(crate) fn title_words(title: &Line) -> String {
    let inner: String = title.spans().iter().map(|s| span(s, true)).collect();
    wrap_line_fill(inner, title.fill())
}

fn wrap_line_fill(inner: String, fill: Option<Fill>) -> String {
    if inner.is_empty() {
        return inner;
    }
    match fill.and_then(fill_class) {
        Some(fc) => format!(r#"<span class="{fc}">{inner}</span>"#),
        None => inner,
    }
}

fn span(span: &Span, with_code_pairs: bool) -> String {
    let rendered = match span.fill {
        Some(Fill::Pill) => pill(span.tone, &span.text),
        other_fill => {
            let base = toned(span.tone, &span.text, with_code_pairs);
            match other_fill.and_then(fill_class) {
                Some(fc) if !span.text.is_empty() => format!(r#"<span class="{fc}">{base}</span>"#),
                _ => base,
            }
        }
    };
    match span.link.as_deref().and_then(sanitize_url) {
        Some(safe_url) => format!(r#"<a href="{}">{rendered}</a>"#, esc(&safe_url)),
        None => rendered,
    }
}

/// Renders `text` as a solid pill tag in `tone`.
#[must_use]
pub(crate) fn pill(tone: Tone, text: &str) -> String {
    let class = match class_of(tone) {
        Some(class) => format!("pill {class}"),
        None => "pill".to_string(),
    };
    format!(r#"<span class="{class}">{}</span>"#, esc(text))
}

fn toned(tone: Tone, text: &str, with_code_pairs: bool) -> String {
    let format_words = |raw: &str| {
        if with_code_pairs {
            code_pairs(&esc(raw))
        } else {
            esc(raw)
        }
    };
    match tone {
        Tone::Added => format!("<ins>{}</ins>", esc(without(text, GLYPHS.added()))),
        Tone::Removed => format!("<del>{}</del>", esc(without(text, GLYPHS.removed()))),
        _ if text.trim().is_empty() => esc(text),
        Tone::Plain => format_words(text),
        Tone::Strong => format!("<b>{}</b>", format_words(text)),
        Tone::Command => format!(r#"<code class="command">{}</code>"#, esc(unquoted(text))),
        _ => match class_of(tone) {
            Some(class) => format!(r#"<span class="{class}">{}</span>"#, format_words(text)),
            None => format_words(text),
        },
    }
}

fn without<'a>(text: &'a str, [open, close]: [&str; 2]) -> &'a str {
    text.strip_prefix(open)
        .and_then(|rest| rest.strip_suffix(close))
        .unwrap_or(text)
}

fn unquoted(text: &str) -> &str {
    let run = text.len() - text.trim_start_matches('`').len();
    if run == 0 {
        return text;
    }
    let fence = &text[..run];
    text.strip_prefix(fence)
        .and_then(|rest| rest.strip_suffix(fence))
        .unwrap_or(text)
}

/// Converts paired backtick spans in already-escaped text to `<code>...</code>`,
/// leaving an unmatched trailing backtick intact.
#[must_use]
pub(crate) fn code_pairs(text: &str) -> String {
    let mut parts = text.split('`');
    let mut out = parts.next().unwrap_or_default().to_string();
    while let Some(code) = parts.next() {
        match parts.next() {
            Some(after) => out.push_str(&format!("<code>{code}</code>{after}")),
            None => out.push_str(&format!("`{code}")),
        }
    }
    out
}

/// Escapes `text`, turns paired backtick spans into `<code>...</code>`, and
/// converts newlines to `<br>`.
#[must_use]
pub(crate) fn words(text: &str) -> String {
    code_pairs(&esc(text)).replace('\n', "<br>")
}

/// Renders a copyable shell command button with `data-copy`.
#[must_use]
pub(crate) fn command(command: &str) -> String {
    let said = esc(command);
    format!(
        r#"<button type="button" class="cmd" data-copy="{said}"><span class="line">{said}</span> <span class="act">copy</span></button>"#
    )
}

/// Renders a semantic status [`Mark`] glyph wrapped in its tone class.
#[must_use]
pub(crate) fn mark(mark: Mark) -> String {
    let class = class_of(mark.tone()).unwrap_or_default();
    format!(r#"<span class="mark {class}">{}</span>"#, GLYPHS.mark(mark))
}

/// Renders `(command, gloss)` follow-up steps as a `.steps` grid.
#[must_use]
pub(crate) fn steps(steps: &[(String, String)]) -> String {
    let rows: String = steps
        .iter()
        .map(|(command_text, gloss)| {
            let command_text = surco_core::text::one_line(command_text);
            format!(
                r#"{} <span class="does">{}</span>"#,
                command(&command_text),
                words(gloss)
            )
        })
        .collect();
    format!(r#"<div class="steps">{rows}</div>"#)
}
