//! Reusable pure validators (`check_*`) and test-assertion wrappers
//! (`assert_*`) for WCAG contrast, `ascii-80` zero-fact-loss, `InAscii`
//! roundtrips, exact-width bounds, SGR-stripping invariance, and pane row/cursor
//! bounds.

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

use surco_cli::{Paned, Terminal, strip_sgr};
use surco_core::components::{Answer, Binding, Count, Region, Screen, Tally};
use surco_core::width::cell_width;
use surco_core::{Block, Doc, Glyphs, InAscii, Look, Motion, Paint, Surface, Width};
use surco_markdown::{Description, Markdown};
use surco_tokens::{Theme, WcagError};
use surco_web::Html;

use crate::golden::{ENVIRONMENTS, RICH, visible};

/// Verifies every contrast floor in `theme` via [`surco_tokens::assert_wcag_floors`].
///
/// # Errors
/// Returns [`WcagError`] when any semantic pair fails its WCAG 2.x ratio floor.
pub fn check_wcag_floors(theme: &Theme) -> Result<(), WcagError> {
    surco_tokens::assert_wcag_floors(theme)
}

/// Panics unless `theme` satisfies all WCAG 2.x contrast floors.
#[track_caller]
#[allow(clippy::panic)]
pub fn assert_wcag_floors(theme: &Theme) {
    if let Err(err) = check_wcag_floors(theme) {
        panic!("WCAG contrast floor violation: {err}");
    }
}

/// Extracts normalized alphanumeric word tokens from plain or terminal `text`
/// after stripping ANSI SGR/OSC-8 escapes, Markdown emphasis/code markers,
/// word-diff markers, and bracket/angle delimiters.
///
/// HTML tags/entities and Markdown links/escapes/Mermaid nodes are **not**
/// decoded here so plain text on terminal surfaces stays verbatim; use
/// [`normalized_html_words`] for HTML surface output and
/// [`normalized_markdown_words`] for Markdown/Description surface output.
#[must_use]
pub fn normalized_words(text: &str) -> BTreeSet<String> {
    let no_sgr = strip_sgr(text);
    no_sgr
        .replace(['*', '`'], "")
        .replace('−', "-")
        .replace("\\<", " ")
        .replace("{+", " ")
        .replace("+}", " ")
        .replace("[-", " ")
        .replace("-]", " ")
        .replace(['<', '>', '=', '[', ']'], " ")
        .split_whitespace()
        .map(|token| {
            token.trim_matches(|c: char| {
                ('\u{2500}'..='\u{257F}').contains(&c)
                    || matches!(
                        c,
                        '_' | '|'
                            | '\u{258E}'
                            | ':'
                            | ','
                            | '['
                            | ']'
                            | '?'
                            | ';'
                            | '.'
                            | '('
                            | ')'
                            | '"'
                            | '\''
                            | '/'
                            | '\\'
                    )
            })
        })
        .filter(|token| token.chars().any(char::is_alphanumeric))
        .map(str::to_string)
        .collect()
}

/// Extracts normalized alphanumeric word tokens from Markdown or Description
/// surface output by:
/// 1. Preserving fenced code blocks verbatim (except normalizing Mermaid
///    flowchart node/edge delimiters and `#...;` text escapes inside parsed
///    `mermaid` fences).
/// 2. Unwrapping Markdown `[label](target)` links to `label` outside fenced
///    and inline code spans (respecting `\[` / `\]` escapes and balanced `()`).
/// 3. Single-pass left-to-right unescaping of Markdown backslash escapes
///    (`\\` and `\<punct>`) outside code spans (plus `\|` in GFM table cell
///    code spans) before delegating to [`normalized_words`].
#[must_use]
pub fn normalized_markdown_words(md: &str) -> BTreeSet<String> {
    let normalized = normalize_markdown_blocks(md);
    normalized_words(&normalized)
}

fn normalize_markdown_blocks(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    let mut plain_buf = String::new();
    let mut fence_buf = String::new();
    let mut fence: Option<(char, usize, bool)> = None;

    for segment in md.split_inclusive('\n') {
        let line = segment.strip_suffix('\n').unwrap_or(segment);
        let has_nl = segment.ends_with('\n');
        match fence {
            None => {
                if let Some((fch, flen, is_mermaid)) = parse_opening_fence(line) {
                    if !plain_buf.is_empty() {
                        out.push_str(&normalize_markdown_inline(&plain_buf));
                        plain_buf.clear();
                    }
                    out.push_str(segment);
                    fence = Some((fch, flen, is_mermaid));
                } else {
                    plain_buf.push_str(segment);
                }
            }
            Some((fch, flen, is_mermaid)) => {
                if is_closing_fence(line, fch, flen) {
                    if is_mermaid {
                        out.push_str(&normalize_mermaid_block(&fence_buf));
                    } else {
                        out.push_str(&fence_buf);
                    }
                    fence_buf.clear();
                    out.push_str(line);
                    if has_nl {
                        out.push('\n');
                    }
                    fence = None;
                } else {
                    fence_buf.push_str(segment);
                }
            }
        }
    }

    if !plain_buf.is_empty() {
        out.push_str(&normalize_markdown_inline(&plain_buf));
    }
    if let Some((_, _, is_mermaid)) = fence {
        if is_mermaid {
            out.push_str(&normalize_mermaid_block(&fence_buf));
        } else {
            out.push_str(&fence_buf);
        }
    }
    out
}

fn parse_opening_fence(line: &str) -> Option<(char, usize, bool)> {
    let trimmed = line.trim_start_matches(' ');
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let len = trimmed.bytes().take_while(|&b| b == first as u8).count();
    if len < 3 {
        return None;
    }
    let info = trimmed.get(len..)?.trim();
    if first == '`' && info.contains('`') {
        return None;
    }
    let is_mermaid = info.split_whitespace().next() == Some("mermaid");
    Some((first, len, is_mermaid))
}

fn is_closing_fence(line: &str, fence_char: char, min_len: usize) -> bool {
    let trimmed = line.trim_start_matches(' ');
    let len = trimmed
        .bytes()
        .take_while(|&b| b == fence_char as u8)
        .count();
    len >= min_len
        && trimmed
            .get(len..)
            .is_some_and(|rest| rest.trim().is_empty())
}

fn normalize_markdown_inline(text: &str) -> String {
    let details_normalized = normalize_markdown_details_summaries(text);
    let unwrapped = unwrap_markdown_links(&details_normalized);
    unescape_markdown(&unwrapped)
}

fn normalize_markdown_details_summaries(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'\\' {
            out.push('\\');
            i += 1;
            if let Some(ch) = input.get(i..).and_then(|s| s.chars().next()) {
                out.push(ch);
                i += ch.len_utf8();
            }
            continue;
        }
        if bytes[i] == b'`' {
            let run = leading_backticks(&bytes[i..]);
            if let Some(close_end) = find_closing_backticks(input, i + run, run) {
                if let Some(span) = input.get(i..close_end) {
                    out.push_str(span);
                }
                i = close_end;
            } else {
                if let Some(ticks) = input.get(i..i + run) {
                    out.push_str(ticks);
                }
                i += run;
            }
            continue;
        }
        if let Some(rest) = input.get(i..) {
            if let Some(after_open) = rest.strip_prefix("<summary>")
                && let Some(close_rel) = after_open.find("</summary>")
            {
                let inner = &after_open[..close_rel];
                let stripped = strip_html_tags(inner);
                let decoded = decode_html_entities_once(&stripped);
                out.push(' ');
                out.push_str(&decoded);
                out.push(' ');
                i += "<summary>".len() + close_rel + "</summary>".len();
                continue;
            }
            if let Some(tag) = ["<details>", "</details>"]
                .into_iter()
                .find(|tag| rest.starts_with(tag))
            {
                out.push(' ');
                i += tag.len();
                continue;
            }
        }
        if let Some(ch) = input.get(i..).and_then(|s| s.chars().next()) {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn unwrap_markdown_links(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'\\' {
            out.push('\\');
            i += 1;
            if let Some(ch) = input.get(i..).and_then(|s| s.chars().next()) {
                out.push(ch);
                i += ch.len_utf8();
            }
            continue;
        }
        if bytes[i] == b'`' {
            let run = leading_backticks(&bytes[i..]);
            if let Some(close_end) = find_closing_backticks(input, i + run, run) {
                if let Some(span) = input.get(i..close_end) {
                    out.push_str(span);
                }
                i = close_end;
            } else {
                if let Some(ticks) = input.get(i..i + run) {
                    out.push_str(ticks);
                }
                i += run;
            }
            continue;
        }
        if bytes[i] == b'['
            && let Some((label, next_i)) = try_parse_markdown_link(input, i)
        {
            out.push_str(label);
            i = next_i;
            continue;
        }
        if let Some(ch) = input.get(i..).and_then(|s| s.chars().next()) {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn try_parse_markdown_link(input: &str, open_bracket: usize) -> Option<(&str, usize)> {
    let bytes = input.as_bytes();
    let mut j = open_bracket + 1;
    let mut label_end = None;

    while j < bytes.len() {
        if bytes[j] == b'\\' {
            j += 1;
            if let Some(ch) = input.get(j..).and_then(|s| s.chars().next()) {
                j += ch.len_utf8();
            }
            continue;
        }
        if bytes[j] == b'`' {
            let run = leading_backticks(&bytes[j..]);
            if let Some(close_end) = find_closing_backticks(input, j + run, run) {
                j = close_end;
            } else {
                j += run;
            }
            continue;
        }
        if input
            .get(j..)
            .is_some_and(|rest| rest.starts_with("\n\n") || rest.starts_with("\r\n\r\n"))
        {
            return None;
        }
        if bytes[j] == b'[' {
            return None;
        }
        if bytes[j] == b']' {
            label_end = Some(j);
            break;
        }
        let ch = input.get(j..).and_then(|s| s.chars().next())?;
        j += ch.len_utf8();
    }

    let label_end = label_end?;
    if bytes.get(label_end + 1) != Some(&b'(') {
        return None;
    }

    let mut k = label_end + 2;
    let mut paren_depth = 1usize;
    while k < bytes.len() {
        if bytes[k] == b'\\' {
            k += 1;
            if let Some(ch) = input.get(k..).and_then(|s| s.chars().next()) {
                k += ch.len_utf8();
            }
            continue;
        }
        if bytes[k] == b'\n' || bytes[k] == b'\r' {
            return None;
        }
        if bytes[k] == b'(' {
            paren_depth += 1;
            k += 1;
        } else if bytes[k] == b')' {
            paren_depth -= 1;
            k += 1;
            if paren_depth == 0 {
                let label = input.get(open_bracket + 1..label_end)?;
                return Some((label, k));
            }
        } else {
            let ch = input.get(k..).and_then(|s| s.chars().next())?;
            k += ch.len_utf8();
        }
    }
    None
}

fn unescape_markdown(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'`' {
            let run = leading_backticks(&bytes[i..]);
            if let Some(close_end) = find_closing_backticks(input, i + run, run) {
                let content_end = close_end - run;
                if let Some(open_ticks) = input.get(i..i + run) {
                    out.push_str(open_ticks);
                }
                let mut m = i + run;
                while m < content_end {
                    if bytes[m] == b'\\' && m + 1 < content_end && bytes[m + 1] == b'|' {
                        out.push('|');
                        m += 2;
                    } else if let Some(ch) =
                        input.get(m..content_end).and_then(|s| s.chars().next())
                    {
                        out.push(ch);
                        m += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                if let Some(close_ticks) = input.get(content_end..close_end) {
                    out.push_str(close_ticks);
                }
                i = close_end;
            } else {
                if let Some(ticks) = input.get(i..i + run) {
                    out.push_str(ticks);
                }
                i += run;
            }
            continue;
        }
        if bytes[i] == b'\\' {
            if let Some(next_ch) = input.get(i + 1..).and_then(|s| s.chars().next()) {
                if next_ch.is_ascii_punctuation() {
                    out.push(next_ch);
                    i += 1 + next_ch.len_utf8();
                } else {
                    out.push('\\');
                    i += 1;
                }
            } else {
                out.push('\\');
                i += 1;
            }
            continue;
        }
        if let Some(ch) = input.get(i..).and_then(|s| s.chars().next()) {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn leading_backticks(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|&&b| b == b'`').count()
}

fn find_closing_backticks(input: &str, mut pos: usize, run: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    while pos < bytes.len() {
        if input
            .get(pos..)
            .is_some_and(|rest| rest.starts_with("\n\n") || rest.starts_with("\r\n\r\n"))
        {
            return None;
        }
        if bytes[pos] == b'`' {
            let found = leading_backticks(&bytes[pos..]);
            if found == run {
                return Some(pos + found);
            }
            pos += found;
        } else {
            pos += 1;
        }
    }
    None
}

fn normalize_mermaid_block(body: &str) -> String {
    if surco_core::diagram::flowchart(body).is_none() {
        return body.to_string();
    }
    let unwrapped: String = body
        .split_inclusive('\n')
        .map(unwrap_mermaid_node_delimiters)
        .collect();
    decode_mermaid_escapes_once(&unwrapped)
}

fn decode_mermaid_escapes_once(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while !rest.is_empty() {
        if let Some((entity, decoded)) = [
            ("<br/>", ' '),
            ("<br>", ' '),
            ("<br />", ' '),
            ("#quot;", '"'),
            ("#lt;", '<'),
            ("#gt;", '>'),
            ("#amp;", '&'),
            ("#nbsp;", ' '),
            ("#35;", '#'),
            ("#59;", ';'),
            ("#124;", '|'),
            ("#37;", '%'),
        ]
        .into_iter()
        .find(|(entity, _)| rest.starts_with(entity))
        {
            out.push(decoded);
            rest = &rest[entity.len()..];
            continue;
        }
        let next_special = rest[1..].find(['#', '<']).map_or(rest.len(), |pos| pos + 1);
        out.push_str(&rest[..next_special]);
        rest = &rest[next_special..];
    }
    out
}

fn unwrap_mermaid_node_delimiters(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'|'
            && let Some(rel_end) = line.get(i + 1..).and_then(|s| s.find('|'))
        {
            let close = i + 1 + rel_end;
            if let Some(label) = line.get(i + 1..close) {
                out.push(' ');
                out.push_str(label);
                out.push(' ');
            }
            i = close + 1;
            continue;
        }
        if let Some((label, next_i)) = match_inline_mermaid_link(line, i) {
            out.push(' ');
            out.push_str(label);
            out.push(' ');
            i = next_i;
            continue;
        }
        if let Some(next_i) = match_bare_mermaid_link(line, i) {
            out.push(' ');
            i = next_i;
            continue;
        }
        if bytes[i] == b'['
            && let Some(end) = find_matching_delim(bytes, i, b'[', b']')
        {
            if let Some(slice) = line.get(i..=end) {
                out.push_str(slice);
            }
            i = end + 1;
            continue;
        }
        if (bytes[i] == b'(' || bytes[i] == b'{')
            && line
                .get(..i)
                .and_then(|prefix| prefix.chars().next_back())
                .is_some_and(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-'))
        {
            let open = bytes[i];
            let close = if open == b'(' { b')' } else { b'}' };
            if let Some(end) = find_matching_delim(bytes, i, open, close)
                && let Some(mut inner) = line.get(i + 1..end)
            {
                while inner.len() >= 2 {
                    let ib = inner.as_bytes();
                    let pair = matches!(
                        (ib.first(), ib.last()),
                        (Some(&b'('), Some(&b')')) | (Some(&b'{'), Some(&b'}'))
                    );
                    if pair {
                        inner = &inner[1..inner.len() - 1];
                    } else {
                        break;
                    }
                }
                out.push(' ');
                out.push_str(inner);
                out.push(' ');
                i = end + 1;
                continue;
            }
        }
        if bytes[i] == b'&' {
            out.push(' ');
            i += 1;
            continue;
        }
        if bytes[i] == b';' && line.get(..i).is_some_and(|before| !ends_an_entity(before)) {
            out.push(' ');
            i += 1;
            continue;
        }
        if let Some(after) = line.get(i..).and_then(|s| s.strip_prefix(":::")) {
            let class_len = after
                .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-')))
                .unwrap_or(after.len());
            out.push(' ');
            i += 3 + class_len;
            continue;
        }
        if let Some(ch) = line.get(i..).and_then(|s| s.chars().next()) {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Whether `before` ends in the `#name` of a Mermaid character entity a `;` closes.
fn ends_an_entity(before: &str) -> bool {
    before.rfind('#').is_some_and(|hash| {
        let name = &before[hash + 1..];
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric())
    })
}

fn is_mermaid_link_boundary(line: &str, start: usize) -> bool {
    start == 0
        || line
            .get(..start)
            .and_then(|prefix| prefix.chars().next_back())
            .is_some_and(|ch| {
                ch.is_whitespace()
                    || ch.is_alphanumeric()
                    || matches!(ch, '_' | '-' | ']' | ')' | '}' | '"')
            })
}

fn match_inline_mermaid_link(line: &str, start: usize) -> Option<(&str, usize)> {
    if !is_mermaid_link_boundary(line, start) {
        return None;
    }
    let rest = line.get(start..)?;
    for (open, closes) in [
        ("-- ", &["-->", "---"][..]),
        ("-. ", &[".->", ".-"][..]),
        ("== ", &["==>", "==="][..]),
    ] {
        if let Some(after_open) = rest.strip_prefix(open) {
            for close in closes {
                if let Some(end) = after_open.find(close) {
                    return Some((&after_open[..end], start + open.len() + end + close.len()));
                }
            }
        }
    }
    None
}

fn match_bare_mermaid_link(line: &str, start: usize) -> Option<usize> {
    if !is_mermaid_link_boundary(line, start) {
        return None;
    }
    let rest = line.get(start..)?;
    let body = rest
        .find(|c: char| !matches!(c, '-' | '=' | '.'))
        .unwrap_or(rest.len());
    let points = rest[body..].starts_with('>');
    if body < 2 || (body < 3 && !points) {
        return None;
    }
    Some(start + body + usize::from(points))
}

fn find_matching_delim(bytes: &[u8], start: usize, open: u8, close: u8) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_quotes = false;
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_quotes = !in_quotes;
        } else if !in_quotes {
            if bytes[i] == open {
                depth += 1;
            } else if bytes[i] == close {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

/// Extracts normalized alphanumeric word tokens from HTML surface output by
/// stripping real HTML markup tags (preserving word boundaries), decoding HTML
/// character entities in a single left-to-right pass, and delegating to
/// [`normalized_words`].
#[must_use]
pub fn normalized_html_words(html: &str) -> BTreeSet<String> {
    let no_tags = strip_html_tags(html);
    let decoded = decode_html_entities_once(&no_tags);
    normalized_words(&decoded)
}

/// Decodes common HTML entities (`&lt;`, `&gt;`, `&quot;`, `&#39;`, `&apos;`,
/// `&amp;`) in a single left-to-right pass so double-escaped entities like
/// `&amp;lt;` decode once to `&lt;` instead of `<`.
fn decode_html_entities_once(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some(tail) = after.strip_prefix("&lt;") {
            out.push('<');
            rest = tail;
        } else if let Some(tail) = after.strip_prefix("&gt;") {
            out.push('>');
            rest = tail;
        } else if let Some(tail) = after.strip_prefix("&quot;") {
            out.push('"');
            rest = tail;
        } else if let Some(tail) = after.strip_prefix("&#39;") {
            out.push('\'');
            rest = tail;
        } else if let Some(tail) = after.strip_prefix("&apos;") {
            out.push('\'');
            rest = tail;
        } else if let Some(tail) = after.strip_prefix("&amp;") {
            out.push('&');
            rest = tail;
        } else {
            out.push('&');
            rest = &after[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Replaces HTML tags (`<!--...-->`, `<!...>`, `</name>`, `<name ...>`) with
/// empty strings for inline phrasing tags (`b`, `code`, `i`, `em`, `strong`,
/// `a` — except structural wordmark `<strong class="wm-name...">` items — plus
/// inline `Tone` `<span>` tags whose `class` is strictly one of the 7 pure
/// tone classes outside structural `<td class="bar">`, `<div class="wm-meta">`,
/// and `<header class="wordmark">` containers) and with spaces for structural,
/// block, table, and diff tags, while preserving literal angle-bracketed tokens
/// like `<ada@example.com>`.
fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let mut wm_strong_stack: Vec<bool> = Vec::new();
    let mut span_stack: Vec<bool> = Vec::new();
    let mut td_bar_stack: Vec<bool> = Vec::new();
    let mut wm_meta_stack: Vec<bool> = Vec::new();
    let mut header_wordmark_stack: Vec<bool> = Vec::new();
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(comment_rest) = after_open.strip_prefix("!--") {
            if let Some(end) = comment_rest.find("-->") {
                out.push(' ');
                rest = &comment_rest[end + 3..];
                continue;
            }
        } else if let Some((is_closing, tag_name)) = html_tag_name(after_open)
            && let Some(close) = after_open.find('>')
        {
            let tag_body = &after_open[..close];
            let self_closing = !is_closing && tag_body.trim_end().ends_with('/');
            let emit_space = if tag_name.eq_ignore_ascii_case("strong") {
                if is_closing {
                    wm_strong_stack.pop().unwrap_or(false)
                } else {
                    let is_wm = has_css_class(tag_body, "wm-name");
                    if !self_closing {
                        wm_strong_stack.push(is_wm);
                    }
                    is_wm
                }
            } else if tag_name.eq_ignore_ascii_case("span") {
                if is_closing {
                    span_stack.pop().unwrap_or(true)
                } else {
                    let in_structural_ctx = td_bar_stack.iter().any(|&b| b)
                        || wm_meta_stack.iter().any(|&b| b)
                        || header_wordmark_stack.iter().any(|&b| b);
                    let is_inline_tone = !in_structural_ctx && is_pure_tone_span(tag_body);
                    let is_structural = !is_inline_tone;
                    if !self_closing {
                        span_stack.push(is_structural);
                    }
                    is_structural
                }
            } else {
                if tag_name.eq_ignore_ascii_case("td") {
                    if is_closing {
                        td_bar_stack.pop();
                    } else if !self_closing {
                        td_bar_stack.push(has_css_class(tag_body, "bar"));
                    }
                } else if tag_name.eq_ignore_ascii_case("div") {
                    if is_closing {
                        wm_meta_stack.pop();
                    } else if !self_closing {
                        wm_meta_stack.push(has_css_class(tag_body, "wm-meta"));
                    }
                } else if tag_name.eq_ignore_ascii_case("header") {
                    if is_closing {
                        header_wordmark_stack.pop();
                    } else if !self_closing {
                        header_wordmark_stack.push(has_css_class(tag_body, "wordmark"));
                    }
                }
                !is_inline_phrasing_tag(tag_name)
            };
            if emit_space {
                out.push(' ');
            }
            rest = &after_open[close + 1..];
            continue;
        }
        out.push('<');
        rest = after_open;
    }
    out.push_str(rest);
    out
}

fn html_class_attr(tag_body: &str) -> Option<&str> {
    let mut rest = tag_body.trim_start();
    let name_end = rest
        .find(|c: char| c.is_ascii_whitespace() || c == '/')
        .unwrap_or(rest.len());
    rest = &rest[name_end..];
    loop {
        rest = rest.trim_start();
        if rest.is_empty() || rest.starts_with('/') {
            return None;
        }
        let attr_end = rest
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '=' | '/'))
            .unwrap_or(rest.len());
        let attr_name = &rest[..attr_end];
        rest = rest[attr_end..].trim_start();
        let Some(after_eq) = rest.strip_prefix('=') else {
            continue;
        };
        let after_eq = after_eq.trim_start();
        let (value, next_rest) = if let Some(quoted) = after_eq.strip_prefix('"') {
            let end = quoted.find('"')?;
            (&quoted[..end], &quoted[end + 1..])
        } else if let Some(quoted) = after_eq.strip_prefix('\'') {
            let end = quoted.find('\'')?;
            (&quoted[..end], &quoted[end + 1..])
        } else {
            let end = after_eq
                .find(|c: char| c.is_ascii_whitespace() || c == '/')
                .unwrap_or(after_eq.len());
            (&after_eq[..end], &after_eq[end..])
        };
        if attr_name.eq_ignore_ascii_case("class") {
            return Some(value);
        }
        rest = next_rest;
    }
}

fn has_css_class(tag_body: &str, target: &str) -> bool {
    html_class_attr(tag_body)
        .is_some_and(|classes| classes.split_ascii_whitespace().any(|c| c == target))
}

fn is_pure_tone_span(tag_body: &str) -> bool {
    let Some(classes) = html_class_attr(tag_body) else {
        return false;
    };
    let mut iter = classes.split_ascii_whitespace();
    let Some(first) = iter.next() else {
        return false;
    };
    if iter.next().is_some() {
        return false;
    }
    matches!(
        first,
        "done" | "failed" | "running" | "needs" | "caution" | "muted" | "faint"
    )
}

fn html_tag_name(after_open: &str) -> Option<(bool, &str)> {
    let bytes = after_open.as_bytes();
    let first = *bytes.first()?;
    if first == b'!' {
        return bytes
            .get(1)
            .is_some_and(u8::is_ascii_alphabetic)
            .then_some((false, "!"));
    }
    let is_closing = first == b'/';
    let name_start = usize::from(is_closing);
    let first_name_byte = *bytes.get(name_start)?;
    if !first_name_byte.is_ascii_alphabetic() {
        return None;
    }
    let mut i = name_start + 1;
    while let Some(&b) = bytes.get(i) {
        if b.is_ascii_alphanumeric() || b == b'-' {
            i += 1;
        } else if b.is_ascii_whitespace() || matches!(b, b'>' | b'/') {
            return after_open.get(name_start..i).map(|name| (is_closing, name));
        } else {
            return None;
        }
    }
    None
}

fn is_inline_phrasing_tag(tag_name: &str) -> bool {
    ["b", "code", "i", "em", "strong", "a"]
        .iter()
        .any(|tag| tag_name.eq_ignore_ascii_case(tag))
}

/// Verifies that:
/// 1. `ascii-80` terminal rendering emits zero ANSI escapes, fits every line
///    within 80 display cells, and drops zero words compared to Unicode at 80
///    columns.
/// 2. Markdown, Description, and HTML body rendering drop zero baseline words
///    from full-width (120-column) Unicode rendering.
///
/// # Errors
/// Returns a descriptive diagnostic message if any surface drops a word or
/// `ascii-80` exceeds 80 cells / emits an escape byte.
pub fn check_ascii_zero_fact_loss(doc: &Doc) -> Result<(), String> {
    let unicode_120 = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Plain,
        width: Width::of(Some(120), None),
        motion: Motion::Moves,
    };
    let unicode_80 = Look {
        width: Width::of(Some(80), None),
        ..unicode_120
    };
    let term_120 = strip_terminal_gutters(&Terminal::on(unicode_120).draw(doc));
    let baseline_120 = normalized_words(&term_120);
    let baseline_80 = normalized_words(&Terminal::on(unicode_80).draw(doc));

    let ascii_drawn = Terminal::on(ENVIRONMENTS[1].look()).draw(doc);
    for (idx, line) in ascii_drawn.lines().enumerate() {
        if line.contains('\x1b') {
            return Err(format!(
                "ascii-80 line {} contains ANSI escape: {line}",
                idx + 1
            ));
        }
        let w = cell_width(line);
        if w > ENVIRONMENTS[1].width {
            return Err(format!(
                "ascii-80 line {} exceeds {} cells ({w}): {line}",
                idx + 1,
                ENVIRONMENTS[1].width
            ));
        }
    }

    let ascii_words = normalized_words(&ascii_drawn);
    let ascii_lost: Vec<String> = baseline_80
        .iter()
        .filter(|token| !token.ends_with('…'))
        .filter(|token| !ascii_words.contains(*token))
        .cloned()
        .collect();
    if !ascii_lost.is_empty() {
        return Err(format!(
            "ascii-80 dropped words vs unicode-80: {ascii_lost:?}"
        ));
    }

    for (name, words) in [
        (
            "Markdown",
            normalized_markdown_words(&Markdown::new().draw(doc)),
        ),
        (
            "Description",
            normalized_markdown_words(&Description::default().draw(doc)),
        ),
    ] {
        let lost = markdown_missing_words([term_120.as_str()], &baseline_120, &words);
        if !lost.is_empty() {
            return Err(format!("{name} dropped words: {lost:?}"));
        }
    }

    let html_words = normalized_html_words(&visible(&Html::new().body(doc)));
    let html_lost: Vec<String> = baseline_120.difference(&html_words).cloned().collect();
    if !html_lost.is_empty() {
        return Err(format!("HTML dropped words: {html_lost:?}"));
    }
    Ok(())
}

fn markdown_missing_words<'a>(
    raw_sources: impl IntoIterator<Item = &'a str>,
    baseline: &BTreeSet<String>,
    md_words: &BTreeSet<String>,
) -> Vec<String> {
    let direct_lost: BTreeSet<&String> = baseline.difference(md_words).collect();
    if direct_lost.is_empty() {
        return Vec::new();
    }
    let mut reconciled = BTreeSet::new();
    for source in raw_sources {
        for raw_token in source.split_whitespace() {
            if !raw_token.contains('\\') {
                continue;
            }
            let raw_words = normalized_words(raw_token);
            if !raw_words.iter().any(|w| direct_lost.contains(w)) {
                continue;
            }
            let unescaped_words = normalized_words(&unescape_markdown(raw_token));
            if !unescaped_words.is_empty() && unescaped_words.iter().all(|w| md_words.contains(w)) {
                reconciled.extend(raw_words);
            }
        }
    }
    baseline
        .difference(md_words)
        .filter(|w| !reconciled.contains(*w))
        .cloned()
        .collect()
}

fn strip_terminal_gutters(text: &str) -> String {
    text.lines()
        .map(|line| {
            let trimmed = line.trim_start_matches(' ');
            for sep in [" │ ", " | "] {
                if let Some((num, rest)) = trimmed.split_once(sep)
                    && !num.is_empty()
                    && num.bytes().all(|b| b.is_ascii_digit())
                    && line.starts_with(' ')
                {
                    return rest;
                }
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Panics unless `doc` preserves every word across `ascii-80`, Markdown,
/// Description, and HTML.
#[track_caller]
#[allow(clippy::panic)]
pub fn assert_ascii_zero_fact_loss(doc: &Doc) {
    if let Err(err) = check_ascii_zero_fact_loss(doc) {
        panic!("{err}");
    }
}

/// Verifies that Markdown, Description, and HTML screen surfaces drop zero
/// words held by `screen`.
///
/// # Errors
/// Returns a diagnostic message naming the surface and dropped words.
pub fn check_ascii_screen_zero_fact_loss(screen: &Screen) -> Result<(), String> {
    let raw_strings = screen_strings(screen);
    let held: BTreeSet<String> = raw_strings
        .iter()
        .flat_map(|s| normalized_words(s))
        .collect();
    for (name, said) in [
        (
            "Markdown",
            normalized_markdown_words(&Markdown::new().screen(screen)),
        ),
        (
            "Description",
            normalized_markdown_words(&Description::default().screen(screen)),
        ),
    ] {
        let lost = markdown_missing_words(raw_strings.iter().map(String::as_str), &held, &said);
        if !lost.is_empty() {
            return Err(format!("{name} screen dropped words: {lost:?}"));
        }
    }
    let html_said = normalized_html_words(&visible(&Html::new().screen(screen)));
    let html_lost: Vec<String> = held.difference(&html_said).cloned().collect();
    if !html_lost.is_empty() {
        return Err(format!("HTML screen dropped words: {html_lost:?}"));
    }
    Ok(())
}

/// Panics unless every surface preserves every word held by `screen`.
#[track_caller]
#[allow(clippy::panic)]
pub fn assert_ascii_screen_zero_fact_loss(screen: &Screen) {
    if let Err(err) = check_ascii_screen_zero_fact_loss(screen) {
        panic!("{err}");
    }
}

fn screen_strings(screen: &Screen) -> Vec<String> {
    let terminal = Terminal::on(Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Plain,
        width: Width::of(Some(120), None),
        motion: Motion::Moves,
    });
    let mut strings = screen.trail.clone();
    strings.extend(match &screen.tally {
        Tally::Uncounted => Vec::new(),
        Tally::Counted(counts) if counts.is_empty() => vec!["nothing needs you".to_string()],
        Tally::Counted(counts) => counts.iter().map(Count::said).collect(),
    });
    strings.extend(
        screen
            .about
            .iter()
            .map(|doc| strip_terminal_gutters(&terminal.draw(doc))),
    );
    let side = screen.side.as_ref().map(|side| &side.region);
    for region in std::iter::once(&screen.main).chain(side) {
        strings.extend(region.title.clone());
        strings.extend(region.edge.clone());
        strings.push(strip_terminal_gutters(&terminal.draw(&region.doc)));
    }
    if let Some(noted) = &screen.noted {
        strings.push(noted.said.clone());
    } else if let Some(attention) = &screen.attention {
        strings.extend(attention.subject.clone());
        strings.push(attention.asks.clone());
        strings.push(match &attention.answer {
            Answer::Command(command) => command.clone(),
            Answer::Key(binding) => binding_words(binding),
            Answer::Elsewhere | Answer::Unkeyed => String::new(),
        });
    }
    let overlay_keys = screen.overlay.as_ref().map(|overlay| &overlay.legend);
    for legend in [&screen.legend, &screen.anywhere]
        .into_iter()
        .chain(overlay_keys)
    {
        strings.extend(legend.0.iter().map(binding_words));
    }
    if let Some(overlay) = &screen.overlay {
        strings.push(overlay.title.clone());
        strings.push(strip_terminal_gutters(&terminal.draw(&overlay.doc)));
    }
    strings
}

fn binding_words(binding: &Binding) -> String {
    format!("{} {}", binding.keys.spelled(Glyphs::Unicode), binding.does)
}

/// Verifies `doc.in_ascii()` is idempotent and produces pure ASCII lines
/// within each exact width in `widths`.
///
/// # Errors
/// Returns a diagnostic message on non-idempotence, non-ASCII characters, or
/// width overflow.
pub fn check_in_ascii_roundtrip(doc: &Doc, widths: &[usize]) -> Result<(), String> {
    let once = doc.in_ascii();
    let twice = once.in_ascii();
    if once != twice {
        return Err("Doc::in_ascii is not idempotent".to_string());
    }
    for &cells in widths {
        let look = Look {
            glyphs: Glyphs::Ascii,
            paint: Paint::Plain,
            width: Width::exact(cells),
            motion: Motion::Still,
        };
        let drawn = Terminal::on(look).draw(&once);
        for (idx, line) in drawn.lines().enumerate() {
            if !line.is_ascii() {
                return Err(format!(
                    "InAscii doc at {cells} cells emitted non-ASCII on line {}: {line}",
                    idx + 1
                ));
            }
            let w = cell_width(line);
            if w > cells {
                return Err(format!(
                    "InAscii doc at {cells} cells overflowed ({w} > {cells}) on line {}: {line}",
                    idx + 1
                ));
            }
        }
    }
    Ok(())
}

/// Panics unless `doc.in_ascii()` is idempotent and ASCII-only across `widths`.
#[track_caller]
#[allow(clippy::panic)]
pub fn assert_in_ascii_roundtrip(doc: &Doc, widths: &[usize]) {
    if let Err(err) = check_in_ascii_roundtrip(doc, widths) {
        panic!("{err}");
    }
}

/// Verifies `screen.in_ascii()` is idempotent and renders pure ASCII across
/// main pane, trail, and window title at every width in `widths`.
///
/// # Errors
/// Returns a diagnostic message on non-idempotence, non-ASCII characters, or
/// width overflow.
pub fn check_screen_in_ascii_roundtrip(screen: &Screen, widths: &[usize]) -> Result<(), String> {
    let once = screen.in_ascii();
    let twice = once.in_ascii();
    if once != twice {
        return Err("Screen::in_ascii is not idempotent".to_string());
    }
    for &cells in widths {
        let terminal = Terminal::on(Look {
            glyphs: Glyphs::Ascii,
            paint: Paint::Plain,
            width: Width::exact(cells),
            motion: Motion::Still,
        });
        let paned = terminal.pane(&once.main, 24);
        for line in &paned.lines {
            let text = line.text();
            if !text.is_ascii() {
                return Err(format!(
                    "InAscii screen pane at {cells} cells emitted non-ASCII: {text}"
                ));
            }
            if cell_width(&text) > cells {
                return Err(format!(
                    "InAscii screen pane at {cells} cells overflowed: {text}"
                ));
            }
        }
        let trail = terminal.trail(&once.trail, &once.tally).text();
        if !trail.is_ascii() {
            return Err(format!(
                "InAscii screen trail at {cells} cells emitted non-ASCII: {trail}"
            ));
        }
        if let Some(title) = terminal.window_title(&once)
            && !title.is_ascii()
        {
            return Err(format!("InAscii screen window_title is non-ASCII: {title}"));
        }
    }
    Ok(())
}

/// Panics unless `screen.in_ascii()` is idempotent and ASCII-only across `widths`.
#[track_caller]
#[allow(clippy::panic)]
pub fn assert_screen_in_ascii_roundtrip(screen: &Screen, widths: &[usize]) {
    if let Err(err) = check_screen_in_ascii_roundtrip(screen, widths) {
        panic!("{err}");
    }
}

/// Verifies `doc` renders without panics and within `cells` display width for
/// every `cells` in `min_width..max_width` in both Unicode and ASCII glyph sets.
///
/// # Errors
/// Returns a diagnostic message on panic or width overflow.
pub fn check_blocks_draw_within_exact_width(
    doc: &Doc,
    min_width: usize,
    max_width: usize,
) -> Result<(), String> {
    for (set, glyphs) in [("Unicode", Glyphs::Unicode), ("ASCII", Glyphs::Ascii)] {
        for cells in min_width..max_width {
            let look = Look {
                glyphs,
                paint: Paint::Plain,
                width: Width::exact(cells),
                motion: Motion::Moves,
            };
            let drawn = catch_unwind(AssertUnwindSafe(|| Terminal::on(look).draw(doc)))
                .map_err(|_| format!("{set} at {cells} cells: drawing panicked"))?;
            let past: Vec<&str> = drawn
                .lines()
                .filter(|line| cell_width(line) > cells)
                .collect();
            if !past.is_empty() {
                return Err(format!(
                    "{set} at {cells} cells exceeded width:\n{}",
                    past.join("\n")
                ));
            }
        }
    }
    Ok(())
}

/// Panics unless `doc` draws without panics and within every exact width in
/// `min_width..max_width`.
#[track_caller]
#[allow(clippy::panic)]
pub fn assert_blocks_draw_within_exact_width(doc: &Doc, min_width: usize, max_width: usize) {
    if let Err(err) = check_blocks_draw_within_exact_width(doc, min_width, max_width) {
        panic!("{err}");
    }
}

/// Verifies that stripping SGR/OSC-8 escapes from painted terminal output
/// yields the exact `Paint::Plain` output in both Unicode and ASCII.
///
/// # Errors
/// Returns a diagnostic message if any paint policy alters plain text content
/// or emits zero ANSI escapes when expected.
pub fn check_strip_sgr_invariant(doc: &Doc) -> Result<(), String> {
    for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
        let mut look = ENVIRONMENTS[0].look();
        look.glyphs = glyphs;
        look.paint = Paint::Plain;
        let flat = Terminal::on(look).draw(doc);
        let paints = [Paint::ANSI16, Paint::LINKED]
            .into_iter()
            .chain(RICH.map(|env| env.paint));
        for paint in paints {
            look.paint = paint;
            let painted = Terminal::on(look).draw(doc);
            if !painted.contains('\x1b') {
                return Err(format!("{glyphs:?} / {paint:?} emitted no ANSI escapes"));
            }
            let stripped = strip_sgr(&painted);
            if stripped != flat {
                return Err(format!(
                    "{glyphs:?} / {paint:?}: strip_sgr(painted) differs from Paint::Plain"
                ));
            }
        }
    }
    Ok(())
}

/// Panics unless `strip_sgr` recovers exact `Paint::Plain` text across all
/// color/link policies.
#[track_caller]
#[allow(clippy::panic)]
pub fn assert_strip_sgr_invariant(doc: &Doc) {
    if let Err(err) = check_strip_sgr_invariant(doc) {
        panic!("{err}");
    }
}

/// Verifies all five [`Terminal`] pane layout methods keep line counts `<= rows`
/// and any cursor within `paned.lines.len()` and `terminal.look.width.cells()`
/// for every `rows` in `0..=max_rows`.
///
/// # Errors
/// Returns a diagnostic message naming the pane mode, row budget, and overflow.
pub fn check_pane_within_bounds(
    terminal: &Terminal,
    region: &Region,
    instead: &[Block],
    max_rows: usize,
) -> Result<(), String> {
    let width = terminal.look.width.cells();
    for rows in 0..=max_rows {
        let drawn: [(&str, Paned); 5] = [
            ("pane", terminal.pane(region, rows)),
            ("short of rows", terminal.pane_short_of_rows(region, rows)),
            (
                "holding",
                terminal.pane_holding(region, instead, rows, false),
            ),
            (
                "holding, short of rows",
                terminal.pane_holding(region, instead, rows, true),
            ),
            (
                "in place of its title",
                terminal.pane_in_place_of_its_title(region, rows, true),
            ),
        ];
        for (way, paned) in drawn {
            if paned.lines.len() > rows {
                return Err(format!(
                    "{way} at {rows} rows returned {} lines",
                    paned.lines.len()
                ));
            }
            if let Some((r, c)) = paned.cursor
                && (r >= paned.lines.len() || c > width)
            {
                return Err(format!(
                    "{way} at {rows} rows placed cursor at ({r}, {c}) outside {}x{width}",
                    paned.lines.len()
                ));
            }
        }
    }
    Ok(())
}

/// Panics unless every pane method stays within row and cursor bounds for
/// `0..=max_rows`.
#[track_caller]
#[allow(clippy::panic)]
pub fn assert_pane_within_bounds(
    terminal: &Terminal,
    region: &Region,
    instead: &[Block],
    max_rows: usize,
) {
    if let Err(err) = check_pane_within_bounds(terminal, region, instead, max_rows) {
        panic!("{err}");
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use surco_core::components::{
        Cell, Code, Column, Diagram, Fields, Fold, Holds, Prose, Row, Section, Table,
    };
    use surco_core::diagram::{Direction, Flowchart, Link, Node, Shape};
    use surco_core::{Align, Element, Line, PanelStyle, Tone};

    use super::*;
    use crate::fixtures;

    #[test]
    fn normalized_words_preserves_plain_angle_brackets_and_entities() {
        let sample =
            "\x1b[32mAda\x1b[0m <ada@example.com> compare a<b and c>d &lt;tag&gt; {+new+} [-old-]";
        let words = normalized_words(sample);
        assert!(words.contains("Ada"), "{words:?}");
        assert!(words.contains("ada@example.com"), "{words:?}");
        assert!(words.contains("a"), "{words:?}");
        assert!(words.contains("b"), "{words:?}");
        assert!(words.contains("and"), "{words:?}");
        assert!(words.contains("c"), "{words:?}");
        assert!(words.contains("d"), "{words:?}");
        assert!(words.contains("&lt;tag&gt"), "{words:?}");
        assert!(words.contains("new"), "{words:?}");
        assert!(words.contains("old"), "{words:?}");
    }

    #[test]
    fn normalized_html_words_strips_tags_and_decodes_entities_in_single_pass() {
        let sample = "<span class=\"kw\">fn</span> <span class=\"fn\">greet</span> \
                      &lt;<span class=\"ty\">span</span>&gt;ok&lt;/<span class=\"ty\">span</span>&gt; \
                      &amp;lt;tag&amp;gt; and &amp;amp; entity";
        let words = normalized_html_words(sample);
        assert!(words.contains("fn"), "{words:?}");
        assert!(words.contains("greet"), "{words:?}");
        assert!(words.contains("span"), "{words:?}");
        assert!(words.contains("ok"), "{words:?}");
        assert!(words.contains("&lt;tag&gt"), "{words:?}");
        assert!(words.contains("&amp"), "{words:?}");
        assert!(words.contains("entity"), "{words:?}");
        assert!(!words.contains("kw"), "{words:?}");
        assert!(!words.contains("ty"), "{words:?}");
        assert!(!words.contains("class"), "{words:?}");
    }

    #[test]
    fn zero_fact_loss_passes_for_code_html_and_literal_angle_and_entity_prose() {
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(fixtures::code_html())),
            Ok(())
        );
        assert_eq!(
            check_ascii_screen_zero_fact_loss(&Screen::new(Region::new(
                Doc::new().with(fixtures::code_html()),
            ))),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(Prose::new("compare a<b and c>d carefully")),
            ),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(Prose::new("literal &lt;tag&gt; and &amp; entity")),
            ),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Code::whole(
                "a.html",
                None,
                "<p>unique_token_xyz</p>\n",
            ))),
            Ok(())
        );
    }

    #[test]
    fn normalized_words_distinguishes_dropped_words() {
        let baseline = normalized_words("compare a<b and c>d unique_token_xyz");
        for expected in ["a", "b", "and", "c", "d", "unique_token_xyz"] {
            assert!(
                baseline.contains(expected),
                "baseline missing `{expected}`: {baseline:?}"
            );
        }

        let html_missing = normalized_html_words("<p>compare a&lt;b c&gt;d</p>");
        let lost: Vec<String> = baseline.difference(&html_missing).cloned().collect();
        assert_eq!(
            lost,
            vec!["and".to_string(), "unique_token_xyz".to_string()],
            "expected dropped words to be detected"
        );
    }

    #[test]
    fn normalized_markdown_words_unwraps_links_unescapes_and_parses_mermaid_strictly() {
        let md_links = "[docs](https://example.com/a/b?x=1&y=2) \
                        [src/lib.rs](file:///tmp/src/lib.rs) \
                        [ada@example.com](mailto:ada@example.com) \
                        [api(v1)](https://example.com/fn\\(a\\)?k=(1)) \
                        [docs\\[1\\]](https://example.com) \
                        [x] done";
        let words = normalized_markdown_words(md_links);
        for expected in [
            "docs",
            "src/lib.rs",
            "ada@example.com",
            "api(v1",
            "1",
            "x",
            "done",
        ] {
            assert!(
                words.contains(expected),
                "missing `{expected}` in {words:?}"
            );
        }
        assert!(!words.contains("mailto:ada@example.com"), "{words:?}");

        let escapes = r"- glob: src/\*.rs and foo\*bar  
- url: https://example.com/a/b?x=1\&y=2
| a\|b and foo*bar |";
        let esc_words = normalized_markdown_words(escapes);
        for expected in ["src/.rs", "foobar", "1&y", "a|b", "and"] {
            assert!(
                esc_words.contains(expected),
                "missing `{expected}` in {esc_words:?}"
            );
        }

        let mermaid = "```mermaid\nflowchart LR\n  A[Start] --> B[End]\n  n0[\"Parse\"]\n  n1(\"Round\")\n  n2{\"Decide\"}\n  plan(Plan it) --> clear{Is it clear?}\n```\n";
        let diag_words = normalized_markdown_words(mermaid);
        for expected in [
            "Start", "End", "Parse", "Round", "Decide", "Plan", "it", "Is", "clear",
        ] {
            assert!(
                diag_words.contains(expected),
                "missing `{expected}` in {diag_words:?}"
            );
        }

        // Negative dropped-word check: dropping a token is strictly caught
        let baseline = normalized_words("docs src/lib.rs ada@example.com Start Parse");
        let missing = normalized_markdown_words(
            "[docs](https://example.com) [ada@example.com](mailto:ada@example.com)\n\n```mermaid\nflowchart LR\n  n0[\"Parse\"]\n```\n",
        );
        let lost: Vec<String> = baseline.difference(&missing).cloned().collect();
        assert_eq!(lost, vec!["Start".to_string(), "src/lib.rs".to_string()]);
    }

    #[test]
    fn zero_fact_loss_passes_for_challenger_r2_reproductions() {
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(vec![Line::new().link(
                Tone::Plain,
                "https://example.com/a/b?x=1&y=2",
                "docs"
            )])),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Block::Lines(vec![
                Line::new().path("src/lib.rs", Path::new("/tmp/src/lib.rs")),
                Line::new().link(Tone::Plain, "mailto:ada@example.com", "ada@example.com"),
            ]))),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(Diagram::of("flowchart LR\n  A[Start] --> B[End]\n",))
            ),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(Diagram::chain(["Parse", "Resolve", "Emit"]))
            ),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(Diagram::linked(&["Alpha", "Beta"], &[(0, 1)]))
            ),
            Ok(())
        );
        let shapes = Flowchart::new(Direction::Right)
            .with_node(Node::new("r", "Round").with_shape(Shape::Round))
            .with_node(Node::new("d", "Decide").with_shape(Shape::Decision));
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Diagram::from_flowchart(shapes))),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(
                    Fields::new()
                        .push_literal("url", "https://example.com/a/b?x=1&y=2")
                        .push_literal("glob", "src/*.rs and foo*bar"),
                ),
            ),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(
                    Table::new(vec![Column::new("expr", Holds::Words)])
                        .row(Row::new(vec![Cell::plain("a|b and foo*bar")]))
                )
            ),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(
                    Table::new(vec![Column::new("id", Holds::Id)])
                        .row(Row::new(vec![Cell::plain("a|b")]))
                )
            ),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Code::whole(
                "README.md",
                None,
                "[docs](https://example.com/raw_url)",
            ))),
            Ok(())
        );
        assert_eq!(
            check_ascii_screen_zero_fact_loss(&Screen::new(
                Region::new(Doc::new().with(Prose::new("body text"))).edge("edge_label_only"),
            )),
            Ok(())
        );
    }

    #[test]
    fn zero_fact_loss_passes_for_challenger_r3_reproductions() {
        // 1. Element::Panel with PanelStyle::default() (padding: 0)
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Element::Panel {
                title: Some("snippet".into()),
                subtitle: None,
                style: PanelStyle::default(),
                child: Box::new(Element::Text {
                    line: Line::new().link(Tone::Plain, "https://example.com/p", "panel_link"),
                    wrap: true,
                    align: Align::Start,
                }),
            })),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Element::Panel {
                title: None,
                subtitle: None,
                style: PanelStyle::accent(Tone::NeedsYou),
                child: Box::new(Element::Text {
                    line: Line::new().plain("accent_link"),
                    wrap: true,
                    align: Align::Start,
                }),
            })),
            Ok(())
        );

        // 2. Block::Fold with `&` (and `<` / `>`) in title
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Fold(Section {
                lead: None,
                title: Line::new().plain("alpha&beta"),
                blocks: vec![Block::Prose(Prose::new("inside fold"))],
            }))),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Fold(Section {
                lead: None,
                title: Line::new().plain("literal &lt;tag&gt; &amp; a<b>c"),
                blocks: vec![Block::Prose(Prose::new("inside fold"))],
            }))),
            Ok(())
        );

        // 3. Diagram::from_flowchart with `|...|` edge label containing parens
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(Diagram::from_flowchart(
                    Flowchart::new(Direction::Right)
                        .with_node(Node::new("start", "start"))
                        .with_node(Node::new("end", "end"))
                        .with_link(Link::new(0, 1).with_label("go(now)")),
                ))
            ),
            Ok(())
        );

        // 4. Diagram::from_flowchart with quoted Shape::Round unbalanced `(`
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(Diagram::from_flowchart(
                    Flowchart::new(Direction::Right)
                        .with_node(Node::new("r", "foo(bar").with_shape(Shape::Round))
                        .with_node(Node::new("b", "next")),
                ))
            ),
            Ok(())
        );

        // 5. Diagram::of with `#nbsp;` and `<br/>`
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Diagram::of(
                "flowchart LR\n  A[alpha#nbsp;beta] --> B[gamma<br/>delta]\n",
            ))),
            Ok(())
        );

        // 6. Prose with literal `\*` / `\&`
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Prose::new(r"glob a\*b and literal c\&d"))),
            Ok(())
        );

        // Negative dropped-word checks: dropping any token or summary word must still fail!
        let fold_baseline = normalized_words("alpha&beta inside fold");
        let fold_dropped = normalized_markdown_words(
            "<details>\n\n<summary>alpha</summary>\n\ninside fold\n\n</details>\n",
        );
        let fold_lost: Vec<String> = fold_baseline.difference(&fold_dropped).cloned().collect();
        assert_eq!(fold_lost, vec!["alpha&beta".to_string()]);

        let prose_term = r"glob a\*b and literal c\&d";
        let prose_baseline = normalized_words(prose_term);
        let prose_dropped = normalized_markdown_words(r"glob a\*b and literal");
        let prose_lost = markdown_missing_words([prose_term], &prose_baseline, &prose_dropped);
        assert_eq!(prose_lost, vec!["c\\&d".to_string()]);

        // Prose literal entities outside <summary> remain undecoded
        let prose_entities = normalized_markdown_words("literal &lt;tag&gt; and &amp; entity");
        assert!(prose_entities.contains("&lt;tag&gt"), "{prose_entities:?}");
        assert!(prose_entities.contains("&amp"), "{prose_entities:?}");
    }

    #[test]
    fn zero_fact_loss_passes_for_challenger_r4_reproductions_and_word_diff() {
        // 1. All 9 inline Mermaid link cases accepted by flowchart()
        let inline_mermaid_cases = [
            "flowchart LR\n  A-- yes -->B\n",
            "flowchart LR\n  A-- yes ---B\n",
            "flowchart LR\n  A-- go(now) -->B\n",
            "flowchart LR\n  A -- go(now)--> B\n",
            "flowchart LR\n  A-. maybe(x) .->B\n",
            "flowchart LR\n  A -. maybe(x).-> B\n",
            "flowchart LR\n  A== sure(y) ==>B\n",
            "flowchart LR\n  A == sure(y)==> B\n",
            "flowchart LR\n  A-- go(now) ---B\n",
        ];
        for src in inline_mermaid_cases {
            assert!(
                surco_core::diagram::flowchart(src).is_some(),
                "expected flowchart() to parse: {src}"
            );
            assert_eq!(
                check_ascii_zero_fact_loss(&Doc::new().with(Diagram::of(src))),
                Ok(()),
                "failed check_ascii_zero_fact_loss for: {src}"
            );
        }

        // Bracket/paren/quote-adjacent inline Mermaid links
        for src in [
            "flowchart LR\n  A(start)-- go(now) -->B\n",
            "flowchart LR\n  A[\"start\"]-- go(now) -->B\n",
            "flowchart LR\n  A{decide}== sure(y) ==>B\n",
        ] {
            assert!(surco_core::diagram::flowchart(src).is_some(), "{src}");
            assert_eq!(
                check_ascii_zero_fact_loss(&Doc::new().with(Diagram::of(src))),
                Ok(()),
                "{src}"
            );
        }

        // 2. All 4 inline phrasing tag adjacency cases
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Prose::new("check `user`'s role"))),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Prose::new("foo`bar`baz"))),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Prose::new(r"foo\`bar\`baz"))),
            Ok(())
        );
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(vec![Line::new().push(Tone::Strong, "foo").plain("bar")])
            ),
            Ok(())
        );

        // Additional inline phrasing tags (<i>, <em>, <strong>, <a>) keep adjacent words intact,
        // while structural <strong class="wm-name..."> keeps wordmark tokens separated from <code>.
        let phrasing = normalized_html_words(
            "<p><i>user</i>&#39;s <em>foo</em>bar <strong>baz</strong>qux <a href=\"#\">x</a>y</p>\
             <div class=\"wm-meta\"><strong class=\"wm-name sr-only\">surco</strong><code>0.1.0</code></div>",
        );
        for expected in ["user's", "foobar", "bazqux", "xy", "surco", "0.1.0"] {
            assert!(
                phrasing.contains(expected),
                "missing `{expected}` in {phrasing:?}"
            );
        }

        // 3. Word-diff <del>/<ins> and structural tags continue to separate tokens
        let diff_words =
            normalized_html_words("<pre class=\"code\"><del>old</del><ins>new</ins></pre>");
        assert!(diff_words.contains("old"), "{diff_words:?}");
        assert!(diff_words.contains("new"), "{diff_words:?}");
        assert!(!diff_words.contains("oldnew"), "{diff_words:?}");

        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(
                    Code::whole("src/ex.rs", None, "let value = new_name;")
                        .against(Some("let value = old_name;")),
                )
            ),
            Ok(())
        );

        // 4. Negative dropped-word checks
        let mermaid_baseline = normalized_words("A go(now sure(y maybe(x B");
        let mermaid_dropped = normalized_markdown_words(
            "```mermaid\nflowchart LR\n  A-- maybe(x) .->B\n  A -. go(now) .-> B\n```\n",
        );
        let mermaid_lost: Vec<String> = mermaid_baseline
            .difference(&mermaid_dropped)
            .cloned()
            .collect();
        assert_eq!(mermaid_lost, vec!["sure(y".to_string()]);

        let html_baseline = normalized_words("check user's role foobarbaz foo\\bar\\baz foobar");
        let html_dropped =
            normalized_html_words("<p>check <code>other</code>&#39;s role <b>foo</b></p>");
        let html_lost: Vec<String> = html_baseline.difference(&html_dropped).cloned().collect();
        assert_eq!(
            html_lost,
            vec![
                "foo\\bar\\baz".to_string(),
                "foobar".to_string(),
                "foobarbaz".to_string(),
                "user's".to_string(),
            ]
        );
    }

    #[test]
    fn zero_fact_loss_passes_for_unspaced_mermaid_inline_tone_spans_and_nested_wm_strong() {
        // 1. All 9 Challenger r5 unspaced bare & pipe Mermaid link cases + hyphenated IDs
        for src in [
            "flowchart LR\n  A-->B\n",
            "flowchart LR\n  A---B\n",
            "flowchart LR\n  A-.->B\n",
            "flowchart LR\n  A---->B\n",
            "flowchart LR\n  A----B\n",
            "flowchart LR\n  A-->|yes|B\n",
            "flowchart LR\n  A---|yes|B\n",
            "flowchart LR\n  A-.->|yes|B\n",
            "flowchart LR\n  A-->B-->C\n",
            "flowchart LR\n  A-1-->B-2\n",
        ] {
            assert!(
                surco_core::diagram::flowchart(src).is_some(),
                "expected flowchart() to parse: {src}"
            );
            assert_eq!(
                check_ascii_zero_fact_loss(&Doc::new().with(Diagram::of(src))),
                Ok(()),
                "failed check_ascii_zero_fact_loss for: {src}"
            );
        }
        let hyphen_words =
            normalized_markdown_words("```mermaid\nflowchart LR\n  A-1-->B-2\n```\n");
        assert!(hyphen_words.contains("A-1"), "{hyphen_words:?}");
        assert!(hyphen_words.contains("B-2"), "{hyphen_words:?}");

        // 2. All 7 inline Tone <span> variants adjacent to plain text & adjacent Tone spans
        for tone in [
            Tone::Done,
            Tone::Failed,
            Tone::Running,
            Tone::NeedsYou,
            Tone::Caution,
            Tone::Muted,
            Tone::Faint,
        ] {
            assert_eq!(
                check_ascii_zero_fact_loss(
                    &Doc::new().with(vec![Line::new().push(tone, "user").plain("'s")])
                ),
                Ok(()),
                "failed for tone {tone:?}"
            );
        }
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(vec![
                Line::new()
                    .push(Tone::Done, "foo")
                    .push(Tone::Failed, "bar")
            ])),
            Ok(())
        );

        // 3. Structural <span> contexts remain separated
        let ln_words = normalized_html_words(r#"<span class="ln faint">1</span>let"#);
        assert!(ln_words.contains("1"), "{ln_words:?}");
        assert!(ln_words.contains("let"), "{ln_words:?}");
        assert!(!ln_words.contains("1let"), "{ln_words:?}");

        let bar_words = normalized_html_words(
            r#"<td class="bar"><span class="done">1</span><span class="failed">2</span></td>"#,
        );
        assert!(bar_words.contains("1"), "{bar_words:?}");
        assert!(bar_words.contains("2"), "{bar_words:?}");
        assert!(!bar_words.contains("12"), "{bar_words:?}");

        let wm_words = normalized_html_words(
            r#"<header class="wordmark"><div class="wm-meta"><strong class="wm-name">surco</strong><code>0.1.0</code><span class="muted">tag</span></div></header>"#,
        );
        for expected in ["surco", "0.1.0", "tag"] {
            assert!(
                wm_words.contains(expected),
                "missing `{expected}` in {wm_words:?}"
            );
        }
        let wm_adj_words = normalized_html_words(
            r#"<strong class="wm-name">surco</strong><span class="muted">tag</span>"#,
        );
        assert!(wm_adj_words.contains("surco"), "{wm_adj_words:?}");
        assert!(wm_adj_words.contains("tag"), "{wm_adj_words:?}");
        assert!(!wm_adj_words.contains("surcotag"), "{wm_adj_words:?}");

        // 4. Nested <strong> inside <strong class="wm-name"> uses a stack
        let nested_wm = normalized_html_words(
            r#"<strong class="wm-name">a<strong>b</strong>c</strong><code>0.1.0</code>"#,
        );
        assert!(nested_wm.contains("abc"), "{nested_wm:?}");
        assert!(nested_wm.contains("0.1.0"), "{nested_wm:?}");

        // 5. Negative dropped-word checks
        let md_baseline = normalized_words("A-1 B-2 yes C");
        let md_dropped =
            normalized_markdown_words("```mermaid\nflowchart LR\n  A-1-->|yes|B-2\n```\n");
        let md_lost: Vec<String> = md_baseline.difference(&md_dropped).cloned().collect();
        assert_eq!(md_lost, vec!["C".to_string()]);

        let html_baseline = normalized_words("user's 1 let 2 0.1.0");
        let html_dropped = normalized_html_words(
            r#"<p><span class="done">other</span>&#39;s</p><span class="ln faint">1</span>let"#,
        );
        let html_lost: Vec<String> = html_baseline.difference(&html_dropped).cloned().collect();
        assert_eq!(
            html_lost,
            vec!["0.1.0".to_string(), "2".to_string(), "user's".to_string(),]
        );
    }

    #[test]
    fn zero_fact_loss_passes_for_mermaid_groups_semicolons_classes_and_typed_row_prompts() {
        use surco_core::components::{
            Card, CardBody, ChoiceRow, Choices, Form, FormRow, FormValue, RoundRow, TypedAnswer,
            TypedRow,
        };

        // 1. All 6 Challenger r6 Mermaid &, ;, and ::: cases
        for src in [
            "flowchart LR\n  A&B-->C&D\n",
            "flowchart LR\n  A&B --> C&D\n",
            "flowchart LR\n  A&B-->|go|C\n",
            "flowchart LR\n  A-->B;B-->C\n",
            "flowchart LR\n  A-->|yes|B;C-->|no|D\n",
            "flowchart LR\n  A:::c1 --> B:::c2\n",
        ] {
            assert!(
                surco_core::diagram::flowchart(src).is_some(),
                "expected flowchart() to parse: {src}"
            );
            assert_eq!(
                check_ascii_zero_fact_loss(&Doc::new().with(Diagram::of(src))),
                Ok(()),
                "failed check_ascii_zero_fact_loss for: {src}"
            );
        }

        // Entity semicolon inside #name; stays intact while statement `;` splits
        for entity_src in [
            "flowchart LR\n  A[a#quot;b]-->B;B-->C\n",
            "flowchart LR\n  A[x#59;y]-->B;B-->C\n",
        ] {
            assert!(surco_core::diagram::flowchart(entity_src).is_some());
            assert_eq!(
                check_ascii_zero_fact_loss(&Doc::new().with(Diagram::of(entity_src))),
                Ok(()),
                "failed for: {entity_src}"
            );
        }
        assert!(ends_an_entity("A#quot"));
        assert!(!ends_an_entity("A#quot;B"));
        assert_eq!(unwrap_mermaid_node_delimiters("A#quot;B;C"), "A#quot;B C");

        // Negative dropped-word checks for A, B, C, D
        let mermaid_baseline = normalized_words("A B C D");
        let mermaid_dropped =
            normalized_markdown_words("```mermaid\nflowchart LR\n  A:::c1 --> B:::c2\n```\n");
        let mermaid_lost: Vec<String> = mermaid_baseline
            .difference(&mermaid_dropped)
            .cloned()
            .collect();
        assert_eq!(mermaid_lost, vec!["C".to_string(), "D".to_string()]);

        let group_dropped =
            normalized_markdown_words("```mermaid\nflowchart LR\n  C&D-->|go|D\n```\n");
        let group_lost: Vec<String> = mermaid_baseline
            .difference(&group_dropped)
            .cloned()
            .collect();
        assert_eq!(group_lost, vec!["A".to_string(), "B".to_string()]);

        // 2. TypedAnswer, Form, and Card with non-space-terminated TypedRow::prompt
        let typed_answer = TypedAnswer::new(Line::new().plain("User"), TypedRow::new("login"))
            .placeholder("alice");
        let typed_doc = Doc::new().with(typed_answer);
        assert_eq!(check_ascii_zero_fact_loss(&typed_doc), Ok(()));
        assert!(
            normalized_markdown_words(&Markdown::new().draw(&typed_doc)).contains("alice"),
            "markdown missing alice"
        );
        assert!(
            normalized_html_words(&visible(&Html::new().body(&typed_doc))).contains("alice"),
            "html missing alice"
        );

        let form_doc = Doc::new().with(Form::new().row(FormRow::new(FormValue::Typed {
            typed: TypedRow::new("login"),
            placeholder: Some("localhost".into()),
        })));
        assert_eq!(check_ascii_zero_fact_loss(&form_doc), Ok(()));
        assert!(
            normalized_markdown_words(&Markdown::new().draw(&form_doc)).contains("localhost"),
            "form markdown missing localhost"
        );
        assert!(
            normalized_html_words(&visible(&Html::new().body(&form_doc))).contains("localhost"),
            "form html missing localhost"
        );

        let card_doc = Doc::new().with(Card::new(
            "Confirm",
            CardBody::Saying {
                choices: Choices::new([ChoiceRow::new("ok")]),
                asks: "reason".into(),
                typed: TypedRow::new("why:").before("needed"),
                refused: None,
            },
        ));
        assert_eq!(check_ascii_zero_fact_loss(&card_doc), Ok(()));

        let round_doc = Doc::new().with(Card::new(
            "Round",
            CardBody::Round(vec![RoundRow::typing(
                "User",
                TypedRow::new("login").before("bob"),
            )]),
        ));
        assert_eq!(check_ascii_zero_fact_loss(&round_doc), Ok(()));

        // Negative dropped-word checks for TypedAnswer/Form
        let typed_baseline = normalized_words("User alice localhost");
        let typed_md_dropped = normalized_markdown_words("User\n\nlogin _other_\n");
        let typed_md_lost: Vec<String> = typed_baseline
            .difference(&typed_md_dropped)
            .cloned()
            .collect();
        assert_eq!(
            typed_md_lost,
            vec!["alice".to_string(), "localhost".to_string()]
        );

        let typed_html_dropped = normalized_html_words(
            r#"<p>User</p><p><span class="muted">login</span> <span class="faint">other</span></p>"#,
        );
        let typed_html_lost: Vec<String> = typed_baseline
            .difference(&typed_html_dropped)
            .cloned()
            .collect();
        assert_eq!(
            typed_html_lost,
            vec!["alice".to_string(), "localhost".to_string()]
        );
    }
}
