//! Grouped list of key bindings with an optional introductory label.

use super::Legend;

/// A vertical key-binding list rendered one binding per row under an optional
/// heading sentence (`said`).
///
/// Unlike [`Legend`], which renders inline on a single compact row, `KeyList`
/// formats keys in aligned columns (used in help views and command palettes).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct KeyList {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    pub keys: Legend,
}

impl KeyList {
    /// Creates an empty key list with no heading.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a key list wrapping `keys`.
    #[must_use]
    pub fn with_legend(keys: Legend) -> Self {
        Self { said: None, keys }
    }

    /// Sets the heading or explanatory sentence above the keys.
    #[must_use]
    pub fn said(mut self, said: impl Into<String>) -> Self {
        self.said = Some(said.into());
        self
    }

    /// Appends vertical arrow navigation (`↑↓`) doing `does`.
    #[must_use]
    pub fn arrows(mut self, does: impl Into<String>) -> Self {
        self.keys = self.keys.arrows(does);
        self
    }

    /// Appends horizontal arrow navigation (`←→`) doing `does`.
    #[must_use]
    pub fn left_right(mut self, does: impl Into<String>) -> Self {
        self.keys = self.keys.left_right(does);
        self
    }

    /// Appends a typed key or chord doing `does`.
    #[must_use]
    pub fn key(mut self, keys: impl Into<String>, does: impl Into<String>) -> Self {
        self.keys = self.keys.key(keys, does);
        self
    }

    /// Appends a free-form typing entry doing `does`.
    #[must_use]
    pub fn typing(mut self, does: impl Into<String>) -> Self {
        self.keys = self.keys.typing(does);
        self
    }

    /// Returns `true` when both `said` and `keys` are empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.said.is_none() && self.keys.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn key_list_builders_and_ascii_fold_work() {
        assert!(KeyList::new().is_empty());

        let list = KeyList::new()
            .said("diagnose — commands")
            .arrows("move")
            .left_right("switch")
            .key("enter", "open")
            .typing("filter");
        assert!(!list.is_empty());
        assert_eq!(list.keys.0.len(), 4);

        let wrapped = KeyList::with_legend(Legend::new().key("q", "quit"));
        assert!(!wrapped.is_empty());
        assert_eq!(wrapped.said, None);

        let ascii = list.in_ascii();
        assert_eq!(ascii.said.as_deref(), Some("diagnose -- commands"));
    }
}
