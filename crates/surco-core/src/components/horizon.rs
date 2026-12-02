//! Decorative perspective horizon filling remaining vertical space in a
//! pane without carrying semantic text.
//!
//! Unicode-capable terminal surfaces may render a subtle perspective field in
//! braille dots, while ASCII-only, Markdown, and HTML surfaces omit it without
//! losing any information.

use crate::line::Tone;

/// Decorative perspective field filling remaining pane rows beneath content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Horizon {
    /// Semantic tone used to paint the horizon (typically [`Tone::Faint`] or
    /// [`Tone::Done`]).
    pub tone: Tone,
}

impl Default for Horizon {
    fn default() -> Self {
        Self { tone: Tone::Faint }
    }
}

impl Horizon {
    /// Creates a horizon painted in `tone`.
    #[must_use]
    pub const fn new(tone: Tone) -> Self {
        Self { tone }
    }

    /// Creates a subtle [`Tone::Faint`] horizon.
    #[must_use]
    pub const fn faint() -> Self {
        Self::new(Tone::Faint)
    }

    /// Creates a [`Tone::Done`] horizon (for completed views).
    #[must_use]
    pub const fn done() -> Self {
        Self::new(Tone::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn horizon_default_constructors_and_in_ascii_work() {
        assert_eq!(Horizon::default(), Horizon::faint());
        assert_eq!(Horizon::faint().tone, Tone::Faint);
        assert_eq!(Horizon::done().tone, Tone::Done);
        assert_eq!(
            Horizon::new(Tone::Muted).in_ascii(),
            Horizon::new(Tone::Muted)
        );
    }
}
