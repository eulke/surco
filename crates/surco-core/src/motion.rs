//! Whether a live view moves, and what it shows when it does.

use core::fmt;
use core::str::FromStr;

use crate::glyphs::Glyphs;

/// The environment variable that controls whether a live view moves: `on` or `off`.
pub const OVERRIDE_VAR: &str = "SURCO_MOTION";

/// Whether a live view moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Motion {
    /// A running mark turns as its events arrive.
    #[default]
    Moves,
    /// Every mark stands still; every word stays.
    Still,
}

impl Motion {
    /// All canonical choices accepted by [`FromStr`].
    pub const ALL: [(&'static str, Self); 2] = [("on", Self::Moves), ("off", Self::Still)];
}

impl fmt::Display for Motion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Moves => f.write_str("on"),
            Self::Still => f.write_str("off"),
        }
    }
}

/// Error returned when parsing a [`Motion`] value fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseMotionError(pub String);

impl fmt::Display for ParseMotionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown motion value `{}` (expected `on` or `off`)",
            self.0
        )
    }
}

impl std::error::Error for ParseMotionError {}

impl FromStr for Motion {
    type Err = ParseMotionError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let trimmed = value.trim();
        if trimmed.eq_ignore_ascii_case("off") {
            Ok(Self::Still)
        } else if trimmed.eq_ignore_ascii_case("on") {
            Ok(Self::Moves)
        } else {
            Err(ParseMotionError(value.to_string()))
        }
    }
}

/// The frame `events` events bring a spin to.
#[must_use]
pub fn frame(glyphs: Glyphs, events: u64) -> &'static str {
    let frames = glyphs.spin();
    let at = usize::try_from(events).unwrap_or(usize::MAX) % frames.len().max(1);
    frames.get(at).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_on_and_off() {
        assert_eq!(OVERRIDE_VAR, "SURCO_MOTION");
        assert_eq!(Motion::default(), Motion::Moves);
        assert_eq!("on".parse::<Motion>(), Ok(Motion::Moves));
        assert_eq!(" ON ".parse::<Motion>(), Ok(Motion::Moves));
        assert_eq!("off".parse::<Motion>(), Ok(Motion::Still));
        assert_eq!(" Off ".parse::<Motion>(), Ok(Motion::Still));
        assert!("maybe".parse::<Motion>().is_err());
    }

    #[test]
    fn a_spin_goes_a_frame_per_event_and_comes_back_around() {
        assert_eq!(frame(Glyphs::Unicode, 0), "⠋");
        assert_eq!(frame(Glyphs::Unicode, 3), "⠸");
        assert_eq!(frame(Glyphs::Unicode, 10), "⠋");
        assert_eq!(frame(Glyphs::Ascii, 1), "/");
        assert_eq!(frame(Glyphs::Ascii, 3), "\\");
        assert_eq!(frame(Glyphs::Ascii, 4), "|");
        assert!(!frame(Glyphs::Unicode, u64::MAX).is_empty());
        assert!(!frame(Glyphs::Ascii, u64::MAX).is_empty());
    }
}
