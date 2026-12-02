//! Filterable list of selectable choices with a key legend.

use super::{Choices, Legend};
use crate::doc::Prompt;

/// A filterable choice list with optional matching rows, active filter query,
/// and key [`Legend`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ChoiceList {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choices: Option<Choices>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    #[serde(default, skip_serializing_if = "Legend::is_empty")]
    pub legend: Legend,
}

impl ChoiceList {
    /// Creates a choice list holding `choices`.
    #[must_use]
    pub fn new(choices: Choices) -> Self {
        Self {
            choices: Some(choices),
            filter: None,
            legend: Legend::new(),
        }
    }

    /// Creates a choice list whose filter matched zero choices.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Sets the active filter query string.
    #[must_use]
    pub fn filter(mut self, filter: impl Into<String>) -> Self {
        self.filter = Some(filter.into());
        self
    }

    /// Attaches the key [`Legend`] shown under the choice list.
    #[must_use]
    pub fn legend(mut self, legend: Legend) -> Self {
        self.legend = legend;
        self
    }
}

impl Prompt for ChoiceList {
    fn kind(&self) -> &'static str {
        "choice-list"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::ChoiceRow;
    use crate::glyphs::InAscii;

    #[test]
    fn choice_list_builders_prompt_contract_and_ascii_fold() {
        let choices = Choices::new([ChoiceRow::new("alpha").said("first — option")]);
        let list = ChoiceList::new(choices)
            .filter("alph")
            .legend(Legend::new().arrows("move").typing("filter"));

        assert_eq!(list.kind(), "choice-list");
        assert!(list.is_interactive());
        assert_eq!(list.filter.as_deref(), Some("alph"));

        let empty = ChoiceList::empty().filter("zzz");
        assert!(empty.choices.is_none());

        let ascii = list.in_ascii();
        assert_eq!(
            ascii
                .choices
                .as_ref()
                .and_then(|c| c.selected())
                .and_then(|r| r.said.as_deref()),
            Some("first -- option")
        );
    }
}
