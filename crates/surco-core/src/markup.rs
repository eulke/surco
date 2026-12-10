//! Context and escaping helpers for drawing pieces in the GitHub-Flavored Markdown medium.

use crate::glyphs::Glyphs;
use crate::line::{Line, Tone};
use crate::link::Target;

/// How a diagram is written in Markdown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Diagrams {
    /// Fenced `mermaid` block for forges and docs.
    #[default]
    Mermaid,
    /// Plain bulleted outline for chat channels that do not render Mermaid.
    Outline,
}

/// How a collapsible fold is written in Markdown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Folds {
    /// `<details><summary>…</summary>…</details>` HTML block.
    #[default]
    Details,
    /// Titled plain Markdown section (no HTML tags) for chat channels.
    Titled,
}

/// What compact description forms may omit while stating what was omitted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Leaves {
    /// Full Markdown output.
    #[default]
    Everything,
    /// Omit code lines beyond summaries.
    NoCodeLines,
    /// Omit folded bodies.
    NoFolds,
}

/// What a piece is told when it draws GitHub-Flavored Markdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Markup {
    pub diagrams: Diagrams,
    pub folds: Folds,
    pub code: Leaves,
    /// Heading level (`1..=6`) to use for section headings at the current nesting depth.
    pub heading: u8,
    /// True when rendering a forge PR/issue description (below an external title).
    pub description: bool,
    /// True when currently inside an HTML `<details>` fold.
    pub folded: bool,
    /// True for the opening block of a top-level document.
    pub first: bool,
}

impl Default for Markup {
    fn default() -> Self {
        Self::forge()
    }
}

impl Markup {
    /// Standard forge/PR Markdown: Mermaid diagrams, HTML `<details>`, full code.
    #[must_use]
    pub const fn forge() -> Self {
        Self {
            diagrams: Diagrams::Mermaid,
            folds: Folds::Details,
            code: Leaves::Everything,
            heading: 2,
            description: false,
            folded: false,
            first: true,
        }
    }

    /// Chat-safe Markdown: outlined diagrams, titled folds (no raw HTML), full code.
    #[must_use]
    pub const fn chat() -> Self {
        Self {
            diagrams: Diagrams::Outline,
            folds: Folds::Titled,
            code: Leaves::Everything,
            heading: 2,
            description: false,
            folded: false,
            first: true,
        }
    }

    /// Forge PR/issue description omitting optional `leaves` to stay within a byte budget.
    #[must_use]
    pub const fn description(leaves: Leaves) -> Self {
        Self {
            code: leaves,
            description: true,
            ..Self::forge()
        }
    }

    /// Returns a child context one heading level deeper (clamped at 6) and no longer first.
    #[must_use]
    pub const fn under_heading(&self) -> Self {
        let next = if self.heading < 6 {
            self.heading + 1
        } else {
            6
        };
        Self {
            heading: next,
            first: false,
            ..*self
        }
    }

    /// Returns a child context marked as inside a fold.
    #[must_use]
    pub const fn in_fold(&self) -> Self {
        Self {
            folded: true,
            first: false,
            ..*self
        }
    }

    /// Returns a sibling context for non-opening pieces in a document.
    #[must_use]
    pub const fn following(&self) -> Self {
        Self {
            first: false,
            ..*self
        }
    }

    /// Returns the Markdown `#` prefix for `level` (clamped `1..=6`).
    #[must_use]
    pub const fn hashes_for(level: u8) -> &'static str {
        match level {
            0 | 1 => "#",
            2 => "##",
            3 => "###",
            4 => "####",
            5 => "#####",
            _ => "######",
        }
    }

    /// Returns the Markdown `#` prefix for the current heading level.
    #[must_use]
    pub const fn hashes(&self) -> &'static str {
        Self::hashes_for(self.heading)
    }

    /// Glyph set used in Markdown output (Unicode).
    #[must_use]
    pub const fn glyphs(&self) -> Glyphs {
        Glyphs::Unicode
    }
}

/// Shortest backtick fence that cannot be closed by any backtick run in `body`.
#[must_use]
pub fn fence(body: &str) -> String {
    let run = body
        .lines()
        .map(|l| l.trim_start().bytes().take_while(|&b| b == b'`').count())
        .max()
        .unwrap_or(0);
    "`".repeat(run.max(2) + 1)
}

/// Ensures any unclosed fenced code block in raw Markdown is closed.
#[must_use]
pub fn close_fences(text: &str) -> String {
    let normalized = normalize_newlines(text);
    match crate::code::fence_left_open(&normalized) {
        Some(closer) => format!("{normalized}\n{closer}"),
        None => normalized,
    }
}

/// Normalizes CRLF/CR line endings to LF and strips unsafe control characters.
#[must_use]
pub fn normalize_newlines(text: &str) -> String {
    if !text
        .chars()
        .any(|ch| ch == '\r' || (ch.is_control() && !matches!(ch, '\n' | '\t')))
    {
        return text.to_string();
    }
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
            ch if ch.is_control() && !matches!(ch, '\n' | '\t') => {}
            other => out.push(other),
        }
    }
    out
}

/// Escapes text for a single GFM table cell.
#[must_use]
pub fn cell(text: &str) -> String {
    let plain = plain_text(&crate::text::one_line(text));
    let mut out = String::with_capacity(plain.len());
    for (at, part) in plain.split('|').enumerate() {
        if at > 0 {
            push_escape(&mut out, "\\|");
        }
        out.push_str(part);
    }
    out
}

/// Escapes text as an inline code span inside a GFM table cell.
#[must_use]
pub fn cell_code_span(text: &str) -> String {
    let one = crate::text::one_line(text);
    let mut out = String::with_capacity(one.len());
    for (at, part) in one.split('|').enumerate() {
        if at > 0 {
            push_escape(&mut out, "\\|");
        }
        out.push_str(part);
    }
    code_span(&out)
}

/// Formats `text` as a Markdown inline code span with a safe backtick delimiter.
#[must_use]
pub fn code_span(text: &str) -> String {
    let normalized = normalize_newlines(text);
    let run = normalized
        .split(|sign: char| sign != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat(run + 1);
    let spaced = normalized.starts_with(' ')
        && normalized.ends_with(' ')
        && !normalized.trim_matches(' ').is_empty();
    let pad = if normalized.starts_with('`') || normalized.ends_with('`') || spaced {
        " "
    } else {
        ""
    };
    format!("{fence}{pad}{normalized}{pad}{fence}")
}

/// Escapes literal text so Markdown punctuation does not trigger emphasis/links/HTML.
#[must_use]
pub fn literal(text: &str) -> String {
    let normalized = normalize_newlines(text);
    let signs: Vec<char> = normalized.chars().collect();
    let mut out = String::with_capacity(normalized.len());
    for (at, &sign) in signs.iter().enumerate() {
        let inert = sign == '_' && joined(&signs, at);
        if matches!(sign, '\\' | '`' | '*' | '_' | '~' | '[' | ']' | '<' | '&') && !inert {
            out.push('\\');
        }
        out.push(sign);
    }
    out
}

/// Escapes plain prose text (preserving balanced inline code spans and escaping raw `<`).
#[must_use]
pub fn plain_text(text: &str) -> String {
    let normalized = normalize_newlines(text);
    let mut out = String::with_capacity(normalized.len());
    let mut rest = normalized.as_str();
    while let Some(at) = rest.find('`') {
        push_words(&mut out, &rest[..at]);
        rest = &rest[at..];
        let run = leading_backticks(rest);
        match close_backticks(rest, run) {
            Some(end) => {
                double_held(&mut out);
                out.push_str(&rest[..end]);
                rest = &rest[end..];
            }
            None => {
                for _ in 0..run {
                    push_escape(&mut out, "\\`");
                }
                rest = &rest[run..];
            }
        }
    }
    push_words(&mut out, rest);
    double_held(&mut out);
    out
}

/// Formats a list or blockquote item across multiple lines.
#[must_use]
pub fn item(first: &str, rest: &str, text: &str) -> String {
    let normalized = normalize_newlines(text);
    let mut lines = normalized.split('\n');
    let head = lines.next().unwrap_or_default();
    std::iter::once(prefixed(first, head))
        .chain(lines.map(|line| prefixed(rest, line)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Formats one toned [`Line`] as inline Markdown (respecting typed [`crate::Link`] rules).
#[must_use]
pub fn line(line: &Line) -> String {
    line.spans()
        .iter()
        .map(|span| {
            let link_dest: Option<String> = span
                .link
                .as_ref()
                .filter(|_| !span.text.trim().is_empty())
                .and_then(|link| match link.target() {
                    Target::Web(url) | Target::Mail(url) => Some(url.to_string()),
                    Target::Within(anchor) => Some(format!("#{anchor}")),
                    // Local machine file paths stay plain text in Markdown.
                    Target::File(_) => None,
                });
            let source = if link_dest.is_some() {
                std::borrow::Cow::Owned(collapse_line_breaks(&span.text))
            } else {
                std::borrow::Cow::Borrowed(span.text.as_str())
            };
            let rendered = match span.tone {
                Tone::Strong if !source.trim().is_empty() => {
                    format!("**{}**", strong_inner(source.trim()))
                }
                Tone::Command if !source.trim().is_empty() => code_span(source.trim()),
                _ => plain_text(&source),
            };
            match link_dest {
                Some(target) if !rendered.trim().is_empty() => {
                    let label = if span.tone == Tone::Command {
                        rendered
                    } else {
                        escape_link_label(&rendered)
                    };
                    format!("[{label}]({})", escape_link_destination(&target))
                }
                _ => rendered,
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Formats multiple [`Line`]s joined by Markdown hard line breaks.
#[must_use]
pub fn rows(lines: &[Line]) -> String {
    lines.iter().map(line).collect::<Vec<_>>().join("  \n")
}

fn prefixed(prefix: &str, line: &str) -> String {
    if line.trim().is_empty() {
        prefix.trim_end().to_string()
    } else {
        format!("{prefix}{line}")
    }
}

fn push_words(out: &mut String, words: &str) {
    for sign in words.chars() {
        match sign {
            '<' => push_escape(out, "\\<"),
            '\r' | '\n' => {
                double_held(out);
                out.push(sign);
            }
            _ => out.push(sign),
        }
    }
}

fn double_held(out: &mut String) {
    let held = out.len() - out.trim_end_matches('\\').len();
    out.push_str(&"\\".repeat(held));
}

fn push_escape(out: &mut String, escape: &str) {
    double_held(out);
    out.push_str(escape);
}

fn joined(signs: &[char], at: usize) -> bool {
    let worded = |beside: Option<&char>| beside.is_some_and(|sign| sign.is_alphanumeric());
    worded(signs[..at].iter().rev().find(|before| **before != '_'))
        && worded(signs[at..].iter().find(|after| **after != '_'))
}

fn close_backticks(rest: &str, run: usize) -> Option<usize> {
    let mut from = run;
    while let Some(found) = rest[from..].find('`') {
        let start = from + found;
        let len = leading_backticks(&rest[start..]);
        if len == run {
            return Some(start + len);
        }
        from = start + len;
    }
    None
}

fn leading_backticks(text: &str) -> usize {
    text.len() - text.trim_start_matches('`').len()
}

fn collapse_line_breaks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_break = false;
    for ch in text.chars() {
        if matches!(ch, '\r' | '\n') {
            if !in_break {
                out.push(' ');
                in_break = true;
            }
        } else {
            in_break = false;
            out.push(ch);
        }
    }
    out
}

fn strong_inner(text: &str) -> String {
    let plain = plain_text(text);
    escape_outside_code_spans(&plain, |out, words| {
        for ch in words.chars() {
            match ch {
                '*' => push_escape(out, "\\*"),
                other => out.push(other),
            }
        }
    })
}

fn escape_link_label(label: &str) -> String {
    escape_outside_code_spans(label, |out, words| {
        for ch in words.chars() {
            match ch {
                '[' => push_escape(out, "\\["),
                ']' => push_escape(out, "\\]"),
                other => out.push(other),
            }
        }
    })
}

fn escape_outside_code_spans(text: &str, mut push_words: impl FnMut(&mut String, &str)) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('`') {
        let prefix = &rest[..at];
        let backslashes = prefix.len() - prefix.trim_end_matches('\\').len();
        push_words(&mut out, prefix);
        rest = &rest[at..];
        if backslashes % 2 == 1 {
            out.push('`');
            rest = &rest[1..];
            continue;
        }
        let run = leading_backticks(rest);
        match close_backticks(rest, run) {
            Some(end) => {
                out.push_str(&rest[..end]);
                rest = &rest[end..];
            }
            None => {
                out.push_str(&rest[..run]);
                rest = &rest[run..];
            }
        }
    }
    push_words(&mut out, rest);
    out
}

fn escape_link_destination(target: &str) -> String {
    let mut out = String::with_capacity(target.len());
    for ch in target.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            ' ' => out.push_str("%20"),
            '"' => out.push_str("%22"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            other => out.push(other),
        }
    }
    out
}
