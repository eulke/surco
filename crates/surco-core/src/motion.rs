//! Whether a live view moves, and what it shows when it does. Only what is
//! evidence moves: a frame of a spin stands for an event that arrived, so a spin
//! that stops says something, and no clock turns it.

use crate::glyphs::Glyphs;

/// The environment variable that controls whether a live view moves: `on` or
/// `off`, case and surrounding space ignored.
pub const OVERRIDE_VAR: &str = "SURCO_MOTION";

/// The word that keeps a view still, as a reader sets it in [`OVERRIDE_VAR`].
const OFF: &str = "off";
/// The word that enables motion in [`OVERRIDE_VAR`].
const ON: &str = "on";

/// Whether a live view moves.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum Motion {
    /// A running mark turns as its events arrive.
    #[default]
    Moves,
    /// Every mark stands still; every word stays.
    Still,
}

impl Motion {
    /// The motion a reader asked for, from the value of [`OVERRIDE_VAR`]: `off`
    /// keeps it still, and anything else, or nothing, moves.
    #[must_use]
    pub fn of(asked: Option<&str>) -> Self {
        from_env_value(asked)
    }

    /// Parses an explicit motion setting (`"on"` or `"off"`, ignoring case and surrounding space).
    #[must_use]
    pub fn parse_choice(value: &str) -> Option<Self> {
        parse_choice(value)
    }

    /// Resolves motion from an optional environment variable value: `"off"` keeps it still,
    /// and anything else or `None` moves.
    #[must_use]
    pub fn from_env_value(asked: Option<&str>) -> Self {
        from_env_value(asked)
    }
}

/// Parses an explicit motion choice (`"on"` or `"off"`, case and surrounding space ignored).
#[must_use]
pub fn parse_choice(value: &str) -> Option<Motion> {
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case(OFF) {
        Some(Motion::Still)
    } else if trimmed.eq_ignore_ascii_case(ON) {
        Some(Motion::Moves)
    } else {
        None
    }
}

/// Resolves motion from an optional [`OVERRIDE_VAR`] value: `off` keeps it still,
/// and anything else or `None` moves.
#[must_use]
pub fn from_env_value(asked: Option<&str>) -> Motion {
    match asked.map(str::trim) {
        Some(value) if value.eq_ignore_ascii_case(OFF) => Motion::Still,
        _ => Motion::Moves,
    }
}

/// Resolves motion from an optional [`OVERRIDE_VAR`] value (alias of [`from_env_value`]).
#[must_use]
pub fn of(asked: Option<&str>) -> Motion {
    from_env_value(asked)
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
    fn only_off_keeps_a_view_still() {
        assert_eq!(OVERRIDE_VAR, "SURCO_MOTION");
        assert_eq!(Motion::default(), Motion::Moves);
        assert_eq!(Motion::of(None), Motion::Moves);
        assert_eq!(Motion::of(Some("on")), Motion::Moves);
        assert_eq!(Motion::of(Some("")), Motion::Moves);
        assert_eq!(Motion::of(Some("off")), Motion::Still);
        assert_eq!(Motion::of(Some(" OFF ")), Motion::Still);
        assert_eq!(of(Some("off")), Motion::Still);
        assert_eq!(from_env_value(Some("on")), Motion::Moves);
    }

    #[test]
    fn parse_choice_recognizes_on_and_off_only() {
        assert_eq!(parse_choice("on"), Some(Motion::Moves));
        assert_eq!(parse_choice(" ON "), Some(Motion::Moves));
        assert_eq!(parse_choice("off"), Some(Motion::Still));
        assert_eq!(parse_choice(" Off "), Some(Motion::Still));
        assert_eq!(parse_choice("maybe"), None);
        assert_eq!(Motion::parse_choice("off"), Some(Motion::Still));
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
