//! Keyboard strokes, modifier chords, and legend key descriptors.

use crate::glyphs::Glyphs;
use crate::words;

/// Modifier keys held during a [`Stroke::Chord`]. At least one flag is set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Mods {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub command: bool,
}

impl Mods {
    pub const CTRL: Self = Self {
        control: true,
        alt: false,
        shift: false,
        command: false,
    };

    pub const ALT: Self = Self {
        control: false,
        alt: true,
        shift: false,
        command: false,
    };

    pub const SHIFT: Self = Self {
        control: false,
        alt: false,
        shift: true,
        command: false,
    };

    pub const CMD: Self = Self {
        control: false,
        alt: false,
        shift: false,
        command: true,
    };

    #[must_use]
    pub const fn any(self) -> bool {
        self.control || self.alt || self.shift || self.command
    }
}

/// The base key carried by a [`Stroke::Chord`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Char(char),
    Enter,
    Tab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}

impl Key {
    #[must_use]
    pub fn label(self, glyphs: Glyphs) -> String {
        match self {
            Self::Char(' ') => words::KEY_SPACE.to_string(),
            Self::Char(ch) => ch.to_string(),
            Self::Enter => words::KEY_ENTER.to_string(),
            Self::Tab => words::KEY_TAB.to_string(),
            Self::Backspace => words::KEY_BACKSPACE.to_string(),
            Self::Delete => words::KEY_DELETE.to_string(),
            Self::Left => match glyphs {
                Glyphs::Unicode => "←".to_string(),
                Glyphs::Ascii => words::KEY_LEFT.to_string(),
            },
            Self::Right => match glyphs {
                Glyphs::Unicode => "→".to_string(),
                Glyphs::Ascii => words::KEY_RIGHT.to_string(),
            },
            Self::Up => match glyphs {
                Glyphs::Unicode => "↑".to_string(),
                Glyphs::Ascii => words::KEY_UP.to_string(),
            },
            Self::Down => match glyphs {
                Glyphs::Unicode => "↓".to_string(),
                Glyphs::Ascii => words::KEY_DOWN.to_string(),
            },
            Self::Home => words::KEY_HOME.to_string(),
            Self::End => words::KEY_END.to_string(),
            Self::PageUp => words::KEY_PAGE_UP.to_string(),
            Self::PageDown => words::KEY_PAGE_DOWN.to_string(),
        }
    }
}

/// A single logical keystroke across terminal, browser, and desktop hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stroke {
    /// A printable character typed with its final case.
    Char(char),
    Enter,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// Escape, or the host's dismiss gesture.
    Decline,
    /// Ctrl-C.
    Interrupt,
    /// A key held with one or more modifiers.
    Chord(Mods, Key),
}

impl Stroke {
    /// Whether this stroke inserts a printable character directly.
    #[must_use]
    pub const fn is_char(self) -> bool {
        matches!(self, Self::Char(_))
    }

    /// Canonical label for legends and button hints in the given glyph set.
    #[must_use]
    pub fn label(self, glyphs: Glyphs) -> String {
        match self {
            Self::Char(' ') => words::KEY_SPACE.to_string(),
            Self::Char(ch) => ch.to_string(),
            Self::Enter => words::KEY_ENTER.to_string(),
            Self::Tab => words::KEY_TAB.to_string(),
            Self::BackTab => words::KEY_SHIFT_TAB.to_string(),
            Self::Backspace => words::KEY_BACKSPACE.to_string(),
            Self::Delete => words::KEY_DELETE.to_string(),
            Self::Left => Key::Left.label(glyphs),
            Self::Right => Key::Right.label(glyphs),
            Self::Up => Key::Up.label(glyphs),
            Self::Down => Key::Down.label(glyphs),
            Self::Home => words::KEY_HOME.to_string(),
            Self::End => words::KEY_END.to_string(),
            Self::PageUp => words::KEY_PAGE_UP.to_string(),
            Self::PageDown => words::KEY_PAGE_DOWN.to_string(),
            Self::Decline => words::KEY_ESC.to_string(),
            Self::Interrupt => words::KEY_CTRL_C.to_string(),
            Self::Chord(mods, key) => {
                let mut parts: Vec<&str> = Vec::new();
                if mods.control {
                    parts.push(words::MOD_CTRL);
                }
                if mods.alt {
                    parts.push(words::MOD_ALT);
                }
                if mods.command {
                    parts.push(words::MOD_CMD);
                }
                if mods.shift {
                    parts.push(words::MOD_SHIFT);
                }
                let key_label = key.label(glyphs);
                if parts.is_empty() {
                    key_label
                } else {
                    format!("{}+{key_label}", parts.join("+"))
                }
            }
        }
    }
}

/// Key binding shown in a [`crate::components::Legend`] or [`crate::components::KeyList`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Keys {
    /// A single stroke.
    One(Stroke),
    /// Two paired strokes shown together (e.g. `↑↓` / `up/down` or `←→` / `left/right`).
    Pair(Stroke, Stroke),
    /// Free typing; names no single trigger key.
    Typing,
}

impl Keys {
    /// Display text for this binding in `glyphs`.
    #[must_use]
    pub fn label(self, glyphs: Glyphs) -> String {
        match self {
            Self::One(stroke) => stroke.label(glyphs),
            Self::Pair(Stroke::Up, Stroke::Down) => glyphs.up_down().to_string(),
            Self::Pair(Stroke::Left, Stroke::Right) => glyphs.left_right().to_string(),
            Self::Pair(a, b) => format!("{}/{}", a.label(glyphs), b.label(glyphs)),
            Self::Typing => words::KEY_TYPE.to_string(),
        }
    }

    /// Primary stroke emitted when a pointer presses this legend binding, if any.
    #[must_use]
    pub const fn primary_stroke(self) -> Option<Stroke> {
        match self {
            Self::One(stroke) | Self::Pair(stroke, _) => Some(stroke),
            Self::Typing => None,
        }
    }
}

impl From<Stroke> for Keys {
    fn from(stroke: Stroke) -> Self {
        Self::One(stroke)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_labels_match_unicode_and_ascii() {
        assert_eq!(Stroke::Enter.label(Glyphs::Unicode), "enter");
        assert_eq!(Stroke::BackTab.label(Glyphs::Unicode), "shift+tab");
        assert_eq!(Stroke::Decline.label(Glyphs::Unicode), "esc");
        assert_eq!(Stroke::Char(' ').label(Glyphs::Unicode), "space");
        assert_eq!(Stroke::Char('q').label(Glyphs::Unicode), "q");
        assert_eq!(
            Stroke::Chord(Mods::CTRL, Key::Char('s')).label(Glyphs::Unicode),
            "ctrl+s"
        );
        assert_eq!(
            Keys::Pair(Stroke::Up, Stroke::Down).label(Glyphs::Unicode),
            "↑↓"
        );
        assert_eq!(
            Keys::Pair(Stroke::Up, Stroke::Down).label(Glyphs::Ascii),
            "up/down"
        );
        assert_eq!(
            Keys::Pair(Stroke::Left, Stroke::Right).label(Glyphs::Unicode),
            "←→"
        );
        assert_eq!(
            Keys::Pair(Stroke::Left, Stroke::Right).label(Glyphs::Ascii),
            "left/right"
        );
    }
}
