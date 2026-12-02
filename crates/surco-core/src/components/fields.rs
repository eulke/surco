//! Labelled facts, one to a row, the label in a column of its own.

use crate::glyphs::Mark;

/// How a reader reads what a field says, which guides how each surface formats it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Reads {
    /// Words, which set inline code apart in backticks.
    Words,
    /// Text read as written: a path, a name.
    Literal,
    /// A command a reader copies.
    Command,
}

/// One fact: its label, an optional leading mark, its value, and how it is read.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Field {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
    pub value: String,
    pub reads: Reads,
}

/// Labelled rows; blank or whitespace-only values are omitted automatically.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Fields {
    pub rows: Vec<Field>,
}

impl Fields {
    /// An empty field list.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends `value` under `label` as [`Reads::Words`] when non-empty.
    #[must_use]
    pub fn push_if(self, label: impl Into<String>, value: impl Into<String>) -> Self {
        self.push(label, None, value.into(), Reads::Words)
    }

    /// Appends `text` under `label` as [`Reads::Literal`] when non-empty.
    #[must_use]
    pub fn push_literal(self, label: impl Into<String>, text: impl Into<String>) -> Self {
        self.push(label, None, text.into(), Reads::Literal)
    }

    /// Appends `command` under `label` as [`Reads::Command`] when non-empty.
    #[must_use]
    pub fn push_command(self, label: impl Into<String>, command: impl Into<String>) -> Self {
        self.push(label, None, command.into(), Reads::Command)
    }

    /// Appends `value` under `label` leading with `mark` as [`Reads::Words`]
    /// when non-empty.
    #[must_use]
    pub fn push_marked(
        self,
        label: impl Into<String>,
        mark: Mark,
        value: impl Into<String>,
    ) -> Self {
        self.push(label, Some(mark), value.into(), Reads::Words)
    }

    fn push(
        mut self,
        label: impl Into<String>,
        mark: Option<Mark>,
        value: String,
        reads: Reads,
    ) -> Self {
        if !value.trim().is_empty() {
            self.rows.push(Field {
                label: label.into(),
                mark,
                value,
                reads,
            });
        }
        self
    }

    /// Each row in insertion order.
    #[must_use]
    pub fn rows(&self) -> &[Field] {
        &self.rows
    }

    /// Whether no rows have been added.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn fields_skips_blank_values_and_preserves_read_modes() {
        let fields = Fields::new()
            .push_if("empty", "   \n\t ")
            .push_if("tokens", "20.2k")
            .push_literal("path", "src/diseño.rs")
            .push_command("run", "cargo test")
            .push_marked("status", Mark::Done, "ok");

        assert!(!fields.is_empty());
        assert_eq!(fields.rows().len(), 4);
        assert_eq!(fields.rows()[0].reads, Reads::Words);
        assert_eq!(fields.rows()[1].reads, Reads::Literal);
        assert_eq!(fields.rows()[2].reads, Reads::Command);
        assert_eq!(fields.rows()[3].mark, Some(Mark::Done));

        let ascii = fields.in_ascii();
        assert_eq!(ascii.rows()[1].value, "src/diseno.rs");
        assert!(Fields::new().is_empty());
    }
}
