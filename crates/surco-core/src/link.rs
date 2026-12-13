//! Typed link targets with strict scheme and path-traversal validation.
//!
//! Private fields guarantee that unsafe schemes (`javascript:`, `data:`,
//! `vbscript:`, `file://`, protocol-relative `//...`) and `..` path traversal
//! segments can never be parsed from untrusted input. Local filesystem paths
//! can only be constructed explicitly via [`Link::file`] and must degrade to
//! non-link text in HTML and Markdown renderers.

use std::path::{Path, PathBuf};

/// A validated link target attached to an inline text run.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Link {
    inner: LinkInner,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum LinkInner {
    Web(String),
    Mail(String),
    Within(String),
    Relative(String),
    File(PathBuf),
}

/// Borrowed view of a [`Link`] matched exhaustively by every renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target<'a> {
    /// External `https://` or `http://` URL.
    Web(&'a str),
    /// Email `mailto:` URL.
    Mail(&'a str),
    /// In-document fragment anchor (without leading `#`).
    Within(&'a str),
    /// Safe relative path (no scheme prefix, no `//`, no `..` traversal).
    Relative(&'a str),
    /// Local filesystem path (rendered as OSC 8 only in terminal hosts;
    /// degraded to non-link text in HTML and Markdown).
    File(&'a Path),
}

fn contains_forbidden_chars(s: &str) -> bool {
    s.chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '\\'))
}

fn has_traversal_segment(path_part: &str) -> bool {
    let normalized = path_part
        .to_ascii_lowercase()
        .replace("%2f", "/")
        .replace("%5c", "/");
    normalized
        .split('/')
        .any(|seg| matches!(seg, ".." | "%2e%2e" | ".%2e" | "%2e."))
}

fn is_safe_relative(s: &str) -> bool {
    if s.is_empty() || s.starts_with("//") {
        return false;
    }
    // Reject any colon before the first `/`, `?`, or `#` (blocks all URI schemes
    // including `javascript:`, `data:`, `vbscript:`, `file:`, `blob:`, etc.).
    let before_delim = s.split(['/', '?', '#']).next().unwrap_or("");
    if before_delim.contains(':') {
        return false;
    }
    let path_part = s.split(['?', '#']).next().unwrap_or("");
    !has_traversal_segment(path_part)
}

impl Link {
    /// Parses a web (`https://`, `http://`), mail (`mailto:`), in-document
    /// (`#anchor`), or safe relative link target.
    ///
    /// Strictly rejects `file://`, `javascript:`, `data:`, `vbscript:`,
    /// protocol-relative `//...`, `..` traversal segments, control characters,
    /// whitespace, quotes, angle brackets, and backslashes.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        if trimmed.is_empty() || contains_forbidden_chars(trimmed) {
            return None;
        }
        if let Some(anchor) = trimmed.strip_prefix('#') {
            if anchor.is_empty() {
                return None;
            }
            return Some(Self {
                inner: LinkInner::Within(anchor.to_string()),
            });
        }

        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower
            .strip_prefix("https://")
            .or_else(|| lower.strip_prefix("http://"))
        {
            let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
            if authority.is_empty() {
                return None;
            }
            return Some(Self {
                inner: LinkInner::Web(trimmed.to_string()),
            });
        }
        if lower.starts_with("mailto:") {
            let addr = &trimmed["mailto:".len()..];
            if addr.is_empty() {
                return None;
            }
            return Some(Self {
                inner: LinkInner::Mail(trimmed.to_string()),
            });
        }
        if is_safe_relative(trimmed) {
            return Some(Self {
                inner: LinkInner::Relative(trimmed.to_string()),
            });
        }
        None
    }

    /// Constructs a local filesystem link.
    ///
    /// Never produced by [`Link::parse`]; HTML and Markdown renderers degrade
    /// [`Target::File`] to non-link inline code rather than emitting `file://`.
    #[must_use]
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self {
            inner: LinkInner::File(path.into()),
        }
    }

    /// Constructs an in-document fragment anchor link (stripping leading `#`
    /// and forbidden control/HTML/whitespace characters).
    #[must_use]
    pub fn within(anchor: &str) -> Self {
        let clean: String = anchor
            .trim()
            .trim_start_matches('#')
            .chars()
            .filter(|c| {
                !c.is_control() && !c.is_whitespace() && !matches!(c, '"' | '\'' | '<' | '>' | '\\')
            })
            .collect();
        Self {
            inner: LinkInner::Within(clean),
        }
    }

    /// Returns the borrowed [`Target`] for exhaustive renderer dispatch.
    #[must_use]
    pub fn target(&self) -> Target<'_> {
        match &self.inner {
            LinkInner::Web(url) => Target::Web(url),
            LinkInner::Mail(addr) => Target::Mail(addr),
            LinkInner::Within(anchor) => Target::Within(anchor),
            LinkInner::Relative(path) => Target::Relative(path),
            LinkInner::File(path) => Target::File(path),
        }
    }

    /// Encodes a local filesystem path as a percent-escaped `file://` URL for
    /// OSC 8 terminal hyperlinks. Never call this from HTML or Markdown renderers.
    #[must_use]
    pub fn file_url(path: &Path) -> String {
        let raw = path.to_string_lossy().replace('\\', "/");
        let mut out = String::from("file://");
        if !raw.starts_with('/') {
            out.push('/');
        }
        for byte in raw.as_bytes() {
            match byte {
                b'A'..=b'Z'
                | b'a'..=b'z'
                | b'0'..=b'9'
                | b'-'
                | b'_'
                | b'.'
                | b'~'
                | b'/'
                | b':' => {
                    out.push(*byte as char);
                }
                _ => {
                    const HEX: &[u8; 16] = b"0123456789ABCDEF";
                    out.push('%');
                    out.push(HEX[(byte >> 4) as usize] as char);
                    out.push(HEX[(byte & 0x0f) as usize] as char);
                }
            }
        }
        out
    }
}
