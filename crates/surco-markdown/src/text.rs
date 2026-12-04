//! How text is escaped for Markdown: words keep a sign HTML would read as a tag
//! escaped and never escape or pair with what is written after them, text read
//! as written keeps every sign Markdown reads, a code span keeps its text as
//! written, and a table cell stays on one line.

use surco_core::{Line, Tone};

/// Text for one table cell: on one line, as `plain_text` writes it, and with
/// the pipe that would end the cell escaped.
pub(super) fn cell(text: &str) -> String {
    let plain = plain_text(&surco_core::text::one_line(text));
    let mut out = String::with_capacity(plain.len());
    for (at, part) in plain.split('|').enumerate() {
        if at > 0 {
            push_escape(&mut out, "\\|");
        }
        out.push_str(part);
    }
    out
}

/// Text for one table cell as a code span: on one line, with each pipe
/// escaped, since a table ends its cell at a pipe even inside a span.
pub(super) fn cell_code_span(text: &str) -> String {
    let one = surco_core::text::one_line(text);
    let mut out = String::with_capacity(one.len());
    for (at, part) in one.split('|').enumerate() {
        if at > 0 {
            push_escape(&mut out, "\\|");
        }
        out.push_str(part);
    }
    code_span(&out)
}

/// `text` as a code span, kept as written: fenced by a run of backticks one
/// longer than the longest run in `text`, so no run inside closes it, and
/// padded by a space each side when `text` needs one.
pub(super) fn code_span(text: &str) -> String {
    let normalized = normalize_newlines(text);
    let fence = "`".repeat(longest_run(&normalized) + 1);
    let pad = match needs_pad(&normalized) {
        true => " ",
        false => "",
    };
    format!("{fence}{pad}{normalized}{pad}{fence}")
}

/// Whether a code span of `text` needs a space each side: a backtick at an end
/// would run into the fence, and a space at each end, with text between them,
/// would lose one to Markdown.
fn needs_pad(text: &str) -> bool {
    let spaced = text.starts_with(' ') && text.ends_with(' ') && !text.trim_matches(' ').is_empty();
    text.starts_with('`') || text.ends_with('`') || spaced
}

/// The longest run of backticks in `text`, zero when it has none.
fn longest_run(text: &str) -> usize {
    text.split(|sign: char| sign != '`')
        .map(str::len)
        .max()
        .unwrap_or_default()
}

/// Normalizes CRLF/CR line endings to LF and strips unsafe control characters
/// (preserving only `\n` and `\t`) so stray carriage returns or ANSI escapes
/// never leak into Markdown output.
pub(super) fn normalize_newlines(text: &str) -> String {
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

/// `text` as Markdown says it as written, with a backslash before each sign
/// Markdown would read as markup inside a line. A run of underscores
/// between two letters or digits opens and closes nothing, so a name or a
/// path keeps the ones it is most often written with.
pub(super) fn literal(text: &str) -> String {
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

/// `text` as plain text, read as written. Each `<` gets a backslash before it,
/// so no sign opens a tag. A backslash that ends the words, ends a line or comes
/// before a `<` is doubled, so it escapes nothing written after it. A code span
/// is a run of backticks closed by a run of the same length, and keeps its text
/// as written, line ends included; a run that nothing closes has a backslash
/// before each of its backticks, so it cannot pair with a backtick written
/// beside it.
pub(super) fn plain_text(text: &str) -> String {
    let normalized = normalize_newlines(text);
    let mut out = String::with_capacity(normalized.len());
    let mut rest = normalized.as_str();
    while let Some(at) = rest.find('`') {
        push_words(&mut out, &rest[..at]);
        rest = &rest[at..];
        let run = leading_backticks(rest);
        match close(rest, run) {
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

/// Writes `words`, text outside a code span, to `out` as `plain_text` reads
/// it: each `<` is escaped, and a line end is written after the backslashes
/// before it are doubled, so a backslash at the end of a line escapes nothing.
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

/// Doubles the backslashes `out` ends with, so Markdown reads each as a
/// backslash of its own. What is written after them, a `**` closing bold, a
/// backtick opening a code span or the end of the words, would otherwise
/// escape them or read them as a line break.
fn double_held(out: &mut String) {
    let held = out.len() - out.trim_end_matches('\\').len();
    out.push_str(&"\\".repeat(held));
}

/// Writes `escape`, the backslash and sign that keep a sign as written, to
/// `out`. The backslashes `out` already ends with are doubled first, so
/// Markdown reads each as a backslash of its own, and the sign after them as
/// escaped, rather than reading the pair as the start of a tag or a cell end.
fn push_escape(out: &mut String, escape: &str) {
    double_held(out);
    out.push_str(escape);
}

/// Whether the underscore at `at` in `signs` sits between two letters or
/// digits, where Markdown opens and closes nothing with it.
fn joined(signs: &[char], at: usize) -> bool {
    let worded = |beside: Option<&char>| beside.is_some_and(|sign| sign.is_alphanumeric());
    worded(signs[..at].iter().rev().find(|before| **before != '_'))
        && worded(signs[at..].iter().find(|after| **after != '_'))
}

/// Where the code span that `rest` opens with `run` backticks ends: after the
/// next run of as many backticks, or `None` when no run closes it.
fn close(rest: &str, run: usize) -> Option<usize> {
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

/// How many backticks `text` begins with.
fn leading_backticks(text: &str) -> usize {
    text.len() - text.trim_start_matches('`').len()
}

/// `text` as the lines of one item of a list or a quote: its first line after
/// `first`, each later line after `rest`, and a blank line written as its
/// prefix with the trailing spaces trimmed, so a quote keeps its `>` on a
/// blank line and no blank line ends in a space.
pub(super) fn item(first: &str, rest: &str, text: &str) -> String {
    let normalized = normalize_newlines(text);
    let mut lines = normalized.split('\n');
    let head = lines.next().unwrap_or_default();
    std::iter::once(prefixed(first, head))
        .chain(lines.map(|line| prefixed(rest, line)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `line` after `prefix`, or `prefix` alone with its trailing spaces trimmed
/// when `line` is blank.
fn prefixed(prefix: &str, line: &str) -> String {
    match line.trim().is_empty() {
        true => prefix.trim_end().to_string(),
        false => format!("{prefix}{line}"),
    }
}

/// One line of spans, its strong parts in bold and its command parts in code,
/// as written, with links wrapped as `[label](target)` when valid; every other
/// part is words, written as `plain_text` writes them.
pub(super) fn line(line: &Line) -> String {
    line.spans()
        .iter()
        .map(|span| {
            let safe_target = span
                .link
                .as_deref()
                .and_then(sanitize_link_target)
                .filter(|_| !span.text.trim().is_empty());
            let source = if safe_target.is_some() {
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
            match safe_target {
                Some(target) if !rendered.trim().is_empty() => {
                    let label = if span.tone == Tone::Command {
                        rendered
                    } else {
                        escape_link_label(&rendered)
                    };
                    format!("[{label}]({})", escape_link_destination(target))
                }
                _ => rendered,
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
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

fn sanitize_link_target(target: &str) -> Option<&str> {
    if target.chars().any(char::is_control) {
        return None;
    }
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().any(|ch| {
        (ch.is_whitespace() && ch != ' ') || matches!(ch, '"' | '\'' | '<' | '>' | '`' | '\\')
    }) {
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
        return Some(trimmed);
    }
    let delim = trimmed.find([':', '/', '?', '#'])?;
    if trimmed.as_bytes().get(delim) != Some(&b':') {
        return None;
    }
    let scheme = &trimmed[..delim];
    let rest = &trimmed[delim + 1..];
    if scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http") {
        let after_slashes = rest.strip_prefix("//")?;
        if after_slashes.is_empty() || after_slashes.starts_with(['/', '?', '#', ' ']) {
            return None;
        }
        Some(trimmed)
    } else if scheme.eq_ignore_ascii_case("mailto") {
        (!rest.is_empty() && !rest.chars().any(char::is_whitespace)).then_some(trimmed)
    } else if scheme.eq_ignore_ascii_case("file") {
        let after_slashes = rest.strip_prefix("//")?;
        (!after_slashes.is_empty() && !after_slashes.starts_with(' ')).then_some(trimmed)
    } else {
        None
    }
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
    escape_outside_code_spans(label, push_link_label_words)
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
        match close(rest, run) {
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

fn push_link_label_words(out: &mut String, words: &str) {
    for ch in words.chars() {
        match ch {
            '[' => push_escape(out, "\\["),
            ']' => push_escape(out, "\\]"),
            other => out.push(other),
        }
    }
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

/// Lines a surface composed, each as [`line()`] writes it, one to a row: a hard
/// break ends each but the last.
pub(super) fn rows(lines: &[Line]) -> String {
    lines.iter().map(line).collect::<Vec<_>>().join("  \n")
}
