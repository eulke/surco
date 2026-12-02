//! Key bindings displayed by interactive components and help overlays.
//!
//! A [`Legend`] carries [`Binding`] pairs in reading order without specifying
//! terminal width or layout: each surface formats the keys using [`Glyphs`] or
//! platform button labels.

use crate::glyphs::Glyphs;

/// Ordered list of key bindings acting on the surrounding component or screen.
///
/// Unlike [`Next`](super::Next), which lists shell commands a user can type
/// next, a legend lists keys active inside the current interactive view.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Legend(pub Vec<Binding>);

/// One key press and the action it performs, e.g. `enter` / `confirm`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Binding {
    pub keys: Keys,
    pub does: String,
}

impl Binding {
    /// Creates a binding pairing `keys` with what it `does`.
    #[must_use]
    pub fn new(keys: Keys, does: impl Into<String>) -> Self {
        Self {
            keys,
            does: does.into(),
        }
    }
}

/// Key input shown in a [`Legend`] or [`Binding`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Keys {
    /// Vertical list navigation keys (`↑↓` / `up/down`).
    UpDown,
    /// Horizontal word-choice navigation keys (`←→` / `left/right`).
    LeftRight,
    /// Explicit key names as typed (`enter`, `esc`, `q`).
    Typed(String),
    /// Free-form text input indicator (`type`).
    Typing,
}

impl Legend {
    /// Creates an empty legend.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends vertical arrow navigation (`↑↓`) doing `does`.
    #[must_use]
    pub fn arrows(mut self, does: impl Into<String>) -> Self {
        self.0.push(Binding::new(Keys::UpDown, does));
        self
    }

    /// Appends horizontal arrow navigation (`←→`) doing `does`.
    #[must_use]
    pub fn left_right(mut self, does: impl Into<String>) -> Self {
        self.0.push(Binding::new(Keys::LeftRight, does));
        self
    }

    /// Appends a typed key or key chord doing `does`.
    #[must_use]
    pub fn key(mut self, keys: impl Into<String>, does: impl Into<String>) -> Self {
        self.0.push(Binding::new(Keys::Typed(keys.into()), does));
        self
    }

    /// Appends a free-form typing binding doing `does` (e.g. `type to filter`).
    #[must_use]
    pub fn typing(mut self, does: impl Into<String>) -> Self {
        self.0.push(Binding::new(Keys::Typing, does));
        self
    }

    /// Returns `true` when the legend holds no bindings.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Keys {
    /// Human-readable key label rendered in `glyphs`.
    #[must_use]
    pub fn spelled(&self, glyphs: Glyphs) -> &str {
        match self {
            Keys::UpDown => glyphs.up_down(),
            Keys::LeftRight => glyphs.left_right(),
            Keys::Typed(keys) => keys,
            Keys::Typing => "type",
        }
    }

    /// Glyph-independent identifier for programmatic UI bindings.
    #[must_use]
    pub fn named(&self) -> &str {
        match self {
            Keys::UpDown => "up-down",
            Keys::LeftRight => "left-right",
            Keys::Typed(keys) => keys,
            Keys::Typing => "typing",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn legend_builders_and_key_spellings_match_contract() {
        let empty = Legend::new();
        assert!(empty.is_empty());

        let legend = Legend::new()
            .arrows("choose")
            .left_right("mode")
            .key("enter", "confirm")
            .typing("to filter — rápido");
        assert!(!legend.is_empty());
        assert_eq!(legend.0.len(), 4);

        assert_eq!(legend.0[0].keys.spelled(Glyphs::Unicode), "↑↓");
        assert_eq!(legend.0[0].keys.spelled(Glyphs::Ascii), "up/down");
        assert_eq!(legend.0[0].keys.named(), "up-down");

        assert_eq!(legend.0[1].keys.spelled(Glyphs::Unicode), "←→");
        assert_eq!(legend.0[1].keys.spelled(Glyphs::Ascii), "left/right");
        assert_eq!(legend.0[1].keys.named(), "left-right");

        assert_eq!(legend.0[2].keys.spelled(Glyphs::Unicode), "enter");
        assert_eq!(legend.0[2].keys.named(), "enter");

        assert_eq!(legend.0[3].keys.spelled(Glyphs::Ascii), "type");
        assert_eq!(legend.0[3].keys.named(), "typing");

        let ascii = legend.in_ascii();
        assert_eq!(ascii.0[3].does, "to filter -- rapido");
    }
}
