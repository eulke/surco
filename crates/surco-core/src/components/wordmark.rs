//! Two-row product wordmark with optional version and tagline.
//!
//! Surfaces that render block graphics (such as Unicode terminals and web
//! headers) display [`Wordmark::rows`], while ASCII-only streams fall back to
//! [`Wordmark::ascii`] on the first row with an empty second row via
//! [`Wordmark::lines_for`]. Document-only surfaces that omit decorative banners
//! may ignore [`Block::Wordmark`](crate::doc::Block::Wordmark) or render its
//! text metadata.

use crate::glyphs::Glyphs;

/// Parameterized two-row block-letter wordmark with an ASCII fallback,
/// optional version string, and optional tagline.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Wordmark {
    /// Two half-block or Unicode art rows shown on Unicode-capable surfaces.
    pub rows: [String; 2],
    /// Plain ASCII name shown on row 1 when [`Glyphs::Ascii`] is active.
    pub ascii: String,
    /// Optional version label rendered alongside the first row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Optional tagline rendered alongside the second row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tagline: Option<String>,
    /// Whether the wordmark is centered across its enclosing region rather
    /// than aligned to the left margin.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub centered: bool,
}

impl Wordmark {
    /// Creates a left-aligned wordmark from two Unicode `rows` and an `ascii`
    /// fallback name.
    #[must_use]
    pub fn new(rows: [impl Into<String>; 2], ascii: impl Into<String>) -> Self {
        let [top, bottom] = rows;
        Self {
            rows: [top.into(), bottom.into()],
            ascii: ascii.into(),
            version: None,
            tagline: None,
            centered: false,
        }
    }

    /// Creates a horizontally centered wordmark from two Unicode `rows` and an
    /// `ascii` fallback name.
    #[must_use]
    pub fn centered(rows: [impl Into<String>; 2], ascii: impl Into<String>) -> Self {
        Self::new(rows, ascii).with_centered(true)
    }

    /// Attaches a version label to display beside the wordmark.
    #[must_use]
    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }

    /// Attaches a tagline to display beside the wordmark.
    #[must_use]
    pub fn tagline(mut self, tagline: impl Into<String>) -> Self {
        self.tagline = Some(tagline.into());
        self
    }

    /// Sets whether the wordmark is horizontally centered in its region.
    #[must_use]
    pub fn with_centered(mut self, centered: bool) -> Self {
        self.centered = centered;
        self
    }

    /// Returns the two rendered wordmark rows for `glyphs`.
    #[must_use]
    pub fn lines_for(&self, glyphs: Glyphs) -> [&str; 2] {
        glyphs.wordmark([self.rows[0].as_str(), self.rows[1].as_str()], &self.ascii)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn wordmark_constructors_builders_and_glyphs_delegation_work() {
        let wm = Wordmark::new(["█▄▀ █▄ █ █▀▄ █▀█", "█ █ █ ▀█ █▄▀ █▄█"], "kndo")
            .version("0.1.0")
            .tagline("deterministic code graph & dead-code analyzer");

        assert!(!wm.centered);
        assert_eq!(wm.version.as_deref(), Some("0.1.0"));
        assert_eq!(
            wm.tagline.as_deref(),
            Some("deterministic code graph & dead-code analyzer")
        );
        assert_eq!(
            wm.lines_for(Glyphs::Unicode),
            ["█▄▀ █▄ █ █▀▄ █▀█", "█ █ █ ▀█ █▄▀ █▄█"]
        );
        assert_eq!(wm.lines_for(Glyphs::Ascii), ["kndo", ""]);

        let centered = Wordmark::centered(["▀▄", "▄▀"], "acme").with_centered(true);
        assert!(centered.centered);
        assert!(!centered.with_centered(false).centered);
    }

    #[test]
    fn wordmark_in_ascii_folds_all_fields_to_pure_ascii() {
        let wm = Wordmark::new(["█▄▀ — top", "█ █ ñ"], "kndo")
            .version("0.1.0 — beta")
            .tagline("diseño — rápido");
        let ascii = wm.in_ascii();

        assert!(ascii.rows.iter().all(|row| row.is_ascii()));
        assert!(ascii.ascii.is_ascii());
        assert_eq!(ascii.ascii, "kndo");
        assert_eq!(ascii.version.as_deref(), Some("0.1.0 -- beta"));
        assert_eq!(ascii.tagline.as_deref(), Some("diseno -- rapido"));
    }
}
