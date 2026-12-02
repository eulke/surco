//! Single-line prompted answer input block.

use super::TypedRow;
use crate::doc::Prompt;
use crate::line::Line;

/// A question asked of a user paired with a single-line typed input row.
///
/// Unlike [`Card`](super::Card), which pairs typed input with selectable options,
/// `TypedAnswer` asks directly for one typed line with optional placeholder and
/// hint text.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TypedAnswer {
    pub asked: Line,
    pub typed: TypedRow,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl TypedAnswer {
    /// Creates a typed answer prompt for `asked` and `typed`.
    #[must_use]
    pub fn new(asked: Line, typed: TypedRow) -> Self {
        Self {
            asked,
            typed,
            placeholder: None,
            hint: None,
        }
    }

    /// Sets faint example text shown while nothing is typed.
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Sets muted helper text displayed below the input row.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl Prompt for TypedAnswer {
    fn kind(&self) -> &'static str {
        "typed-answer"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn typed_answer_builders_prompt_contract_and_ascii_fold() {
        let answer = TypedAnswer::new(
            Line::new().plain("Target path — enter"),
            TypedRow::new("> "),
        )
        .placeholder("src/lib.rs")
        .hint("Press enter to confirm — rápido");

        assert_eq!(answer.kind(), "typed-answer");
        assert!(answer.is_interactive());
        assert!(answer.typed.is_empty());

        let ascii = answer.in_ascii();
        assert_eq!(ascii.asked.text(), "Target path -- enter");
        assert_eq!(
            ascii.hint.as_deref(),
            Some("Press enter to confirm -- rapido")
        );
    }
}
