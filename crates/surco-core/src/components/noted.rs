//! Transient outcome notice pairing a [`Mark`] with a short confirmation
//! sentence.

use crate::glyphs::{Glyphs, Mark};
use crate::line::Line;

/// A short outcome notice (`✓ Applied 4 fixes.`).
///
/// Unlike [`Note`](super::Note), which renders a muted parenthetical remark
/// inside prose, `Noted` pairs a semantic [`Mark`] with a status sentence.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Noted {
    pub mark: Mark,
    pub said: String,
}

impl Noted {
    /// Creates an outcome notice with `mark` and `said`.
    #[must_use]
    pub fn new(mark: Mark, said: impl Into<String>) -> Self {
        Self {
            mark,
            said: said.into(),
        }
    }

    /// Formats this notice as a styled [`Line`] (`<mark> <said>`) using `glyphs`.
    #[must_use]
    pub fn said(&self, glyphs: Glyphs) -> Line {
        Line::new()
            .push(self.mark.tone(), glyphs.mark(self.mark).to_string())
            .plain(format!(" {}", self.said))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn noted_formats_line_in_glyphs_and_folds_to_ascii() {
        let noted = Noted::new(Mark::Done, "Applied 4 fixes — rápido.");
        assert_eq!(
            noted.said(Glyphs::Unicode).text(),
            "✓ Applied 4 fixes — rápido."
        );
        assert_eq!(
            noted.said(Glyphs::Ascii).text(),
            "+ Applied 4 fixes — rápido."
        );
        assert_eq!(
            noted.in_ascii().said(Glyphs::Ascii).text(),
            "+ Applied 4 fixes -- rapido."
        );
    }
}
