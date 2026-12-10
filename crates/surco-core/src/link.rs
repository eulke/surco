//! Typed link targets with scheme validation at construction.
//!
//! Private fields guarantee that schemes outside `https:`, `http:`, `mailto:`,
//! local files, and in-document anchors cannot be constructed by Surco or any
//! consumer.

use std::path::{Path, PathBuf};

/// Where a span leads.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Link {
    inner: LinkInner,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum LinkInner {
    Web(String),
    Mail(String),
    File(PathBuf),
    Within(String),
}

/// Borrowed view of a [`Link`] matched exhaustively by every host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target<'a> {
    /// `https:` or `http:`.
    Web(&'a str),
    /// `mailto:`.
    Mail(&'a str),
    /// A file on this machine.
    File(&'a Path),
    /// An anchor inside the same document (without leading `#`).
    Within(&'a str),
}

impl Link {
    /// Parses a web (`https://`, `http://`), mail (`mailto:`), or in-document
    /// (`#anchor`) address. Any other scheme (such as `javascript:` or `data:`)
    /// returns `None`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            return None;
        }
        if let Some(anchor) = trimmed.strip_prefix('#') {
            if anchor.is_empty() {
                return None;
            }
            return Some(Self::within(anchor));
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("https://") || lower.starts_with("http://") {
            Some(Self {
                inner: LinkInner::Web(trimmed.to_string()),
            })
        } else if lower.starts_with("mailto:") && trimmed.len() > "mailto:".len() {
            Some(Self {
                inner: LinkInner::Mail(trimmed.to_string()),
            })
        } else {
            None
        }
    }

    /// Links to a local file path.
    #[must_use]
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self {
            inner: LinkInner::File(path.into()),
        }
    }

    /// Links to an anchor within the same document.
    #[must_use]
    pub fn within(anchor: &str) -> Self {
        let clean = anchor.trim().trim_start_matches('#');
        Self {
            inner: LinkInner::Within(clean.to_string()),
        }
    }

    /// Returns the validated target for exhaustive host dispatch.
    #[must_use]
    pub fn target(&self) -> Target<'_> {
        match &self.inner {
            LinkInner::Web(url) => Target::Web(url),
            LinkInner::Mail(addr) => Target::Mail(addr),
            LinkInner::File(path) => Target::File(path),
            LinkInner::Within(anchor) => Target::Within(anchor),
        }
    }

    /// Encodes a local file path as a `file://` URL for terminal hyperlinks.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_allows_safe_schemes_and_rejects_unsafe_ones() {
        assert_eq!(
            Link::parse("https://example.com/a")
                .map(|l| l.target() == Target::Web("https://example.com/a")),
            Some(true)
        );
        assert_eq!(
            Link::parse("http://localhost:8080")
                .map(|l| l.target() == Target::Web("http://localhost:8080")),
            Some(true)
        );
        assert_eq!(
            Link::parse("mailto:ops@example.com")
                .map(|l| l.target() == Target::Mail("mailto:ops@example.com")),
            Some(true)
        );
        assert_eq!(
            Link::parse("#section-1").map(|l| l.target() == Target::Within("section-1")),
            Some(true)
        );
        assert!(Link::parse("javascript:alert(1)").is_none());
        assert!(Link::parse("JAVASCRIPT:alert(1)").is_none());
        assert!(Link::parse("data:text/html,<script>").is_none());
        assert!(Link::parse("file:///etc/passwd").is_none());
        assert!(Link::parse("https://evil.com/\nfoo").is_none());
        assert!(Link::parse("").is_none());
    }
}
