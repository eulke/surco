//! Strict HTML text, attribute, and inline-script escaping utilities.

use core::fmt::Write;

/// Returns an HTML-escaped string safe for text content and double-quoted attributes.
#[must_use]
pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    write_escaped_html(&mut out, text);
    out
}

/// Appends HTML-escaped character data (`&`, `<`, `>`, `"`, `'`) into `out`.
pub(crate) fn write_escaped_html(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
}

/// Appends double-quoted HTML-attribute-safe text (stripping control bytes and
/// escaping `&`, `<`, `>`, `"`) while preserving literal single quotes (`'`)
/// for CSP source tokens (`'self'`, `'none'`, `'sha256-...'`).
pub(crate) fn write_escaped_dq_attr(out: &mut String, text: &str) {
    for ch in text.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
}

/// Appends HTML-attribute-safe text (stripping ASCII control bytes and escaping
/// HTML special characters) into `out`.
pub(crate) fn write_escaped_attr(out: &mut String, text: &str) {
    for ch in text.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
}

/// Normalizes CRLF/CR line endings to LF (matching WHATWG HTML5 §13.2.3.5),
/// replaces NUL bytes with U+FFFD (WHATWG HTML5 §13.2.5.6), and neutralizes
/// HTML5 `<script>` / `</script` / `<!--` parser-state breakouts deterministically
/// BEFORE SHA-256 CSP hashing so hash and emitted bytes match 1:1.
pub(crate) fn sanitize_inline_script(script: &str) -> String {
    let normalized = script
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\0', "\u{FFFD}");
    let bytes = normalized.as_bytes();
    let mut out = String::with_capacity(normalized.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<'
            && i + 8 <= bytes.len()
            && bytes[i + 1..i + 8].eq_ignore_ascii_case(b"/script")
        {
            out.push_str("<\\/");
            out.push_str(&normalized[i + 2..i + 8]);
            i += 8;
        } else if bytes[i] == b'<'
            && i + 7 <= bytes.len()
            && bytes[i + 1..i + 7].eq_ignore_ascii_case(b"script")
        {
            out.push_str("<\\");
            out.push_str(&normalized[i + 1..i + 7]);
            i += 7;
        } else if bytes[i] == b'<' && i + 4 <= bytes.len() && &bytes[i + 1..i + 4] == b"!--" {
            out.push_str("<\\!--");
            i += 4;
        } else if let Some(ch) = normalized[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Formats a finite `f64` coordinate for SVG attributes with at most 2 decimals,
/// stripping trailing zeros and sanitizing non-finite / `-0.0` values to `0`.
pub(crate) fn write_svg_num(out: &mut String, value: f64) {
    if !value.is_finite() {
        out.push('0');
        return;
    }
    let scaled = (value * 100.0).round();
    if !scaled.is_finite() || scaled == 0.0 {
        out.push('0');
        return;
    }
    let iv = scaled as i64;
    if iv < 0 {
        out.push('-');
    }
    let abs = iv.unsigned_abs();
    let whole = abs / 100;
    let frac = abs % 100;
    let _ = write!(out, "{whole}");
    if frac == 0 {
        return;
    }
    if frac.is_multiple_of(10) {
        let _ = write!(out, ".{}", frac / 10);
    } else {
        let _ = write!(out, ".{frac:02}");
    }
}
