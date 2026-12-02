//! A single-sentence summary under a page's headline.

use super::is_false;

/// The gist of a page, in the sentence under its headline: what it asks of its
/// reader, what holds what it is about, or what was just done.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Gist {
    pub said: String,
    /// Whether it stands on a single row (cut at the edge with no closing
    /// period) rather than wrapping whole as prose.
    #[serde(default, skip_serializing_if = "is_false")]
    pub on_one_row: bool,
}

impl Gist {
    /// Creates a page gist, appending a period unless `said` already ends in
    /// sentence punctuation (`.`, `?`, or `!`).
    #[must_use]
    pub fn new(said: impl Into<String>) -> Self {
        let mut said: String = said.into();
        let ended = said.trim_end().ends_with(['.', '?', '!']);
        if !ended {
            said.truncate(said.trim_end().len());
            said.push('.');
        }
        Self {
            said,
            on_one_row: false,
        }
    }

    /// Marks this gist as single-row and strips a trailing period.
    #[must_use]
    pub fn on_one_row(self) -> Self {
        let said = self.said.strip_suffix('.').unwrap_or(&self.said);
        Self {
            said: said.to_string(),
            on_one_row: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn gist_normalizes_sentence_endings_and_single_row_mode() {
        assert_eq!(Gist::new("All checks passed").said, "All checks passed.");
        assert_eq!(Gist::new("Ready?  ").said, "Ready?  ");
        assert_eq!(Gist::new("Watch out!").said, "Watch out!");
        assert_eq!(Gist::new("Done.").said, "Done.");

        let single = Gist::new("Building release").on_one_row();
        assert_eq!(single.said, "Building release");
        assert!(single.on_one_row);

        let ascii = Gist::new("diseño — listo").in_ascii();
        assert_eq!(ascii.said, "diseno -- listo.");
    }
}
