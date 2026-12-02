//! Inline horizontal word selector with one chosen option.

/// A single-row list of words with one selected option and focus indicator.
///
/// Unlike [`ChoiceList`](super::ChoiceList), which displays vertical rows,
/// `WordChoice` presents compact horizontal choices toggled with `←→`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WordChoice {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    pub chosen: usize,
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub focused: bool,
}

impl WordChoice {
    /// Creates an unfocused word selector from `words`, defaulting to index `0`.
    #[must_use]
    pub fn new(words: impl IntoIterator<Item = String>) -> Self {
        Self {
            words: words.into_iter().collect(),
            chosen: 0,
            focused: false,
        }
    }

    /// Sets the chosen word index.
    #[must_use]
    pub fn chosen(mut self, at: usize) -> Self {
        self.chosen = at;
        self
    }

    /// Sets whether this word selector currently holds keyboard focus.
    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Index of the selected word, clamped to the valid range of [`Self::words`].
    #[must_use]
    pub fn chosen_word(&self) -> usize {
        self.chosen.min(self.words.len().saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn word_choice_clamps_index_and_folds_to_ascii() {
        let empty = WordChoice::default().chosen(4);
        assert_eq!(empty.chosen_word(), 0);

        let choice = WordChoice::new(["text".into(), "json".into(), "rápido".into()])
            .chosen(99)
            .focused(true);
        assert_eq!(choice.chosen_word(), 2);
        assert!(choice.focused);

        let ascii = choice.in_ascii();
        assert_eq!(ascii.words, ["text", "json", "rapido"]);
    }
}
