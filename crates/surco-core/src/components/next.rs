//! Suggested follow-up shell commands (`Next`) and shell equivalents
//! (`SameAtAShell`).

/// Follow-up shell commands paired with short glosses describing what each
/// command does.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Next {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<(String, String)>,
}

impl Next {
    /// Creates an empty next-steps block.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a next-steps block holding a single `(command, gloss)` step.
    #[must_use]
    pub fn one(command: impl Into<String>, gloss: impl Into<String>) -> Self {
        Self::new().step(command, gloss)
    }

    /// Appends a `(command, gloss)` step and returns `self`.
    #[must_use]
    pub fn step(mut self, command: impl Into<String>, gloss: impl Into<String>) -> Self {
        self.push(command, gloss);
        self
    }

    /// Mutably appends a `(command, gloss)` step.
    pub fn push(&mut self, command: impl Into<String>, gloss: impl Into<String>) -> &mut Self {
        self.steps.push((command.into(), gloss.into()));
        self
    }

    /// Returns `true` when no follow-up steps are present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

/// Shell commands equivalent to an action performed interactively, shown
/// without headings or glosses.
///
/// Unlike [`Next`], which suggests what to do next with explanatory glosses,
/// `SameAtAShell` lists raw equivalent commands beneath prose describing the
/// action.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SameAtAShell(pub Vec<String>);

impl SameAtAShell {
    /// Creates a `SameAtAShell` block from `commands`.
    #[must_use]
    pub fn new(commands: impl IntoIterator<Item = String>) -> Self {
        Self(commands.into_iter().collect())
    }

    /// Appends one command string.
    #[must_use]
    pub fn command(mut self, command: impl Into<String>) -> Self {
        self.0.push(command.into());
        self
    }

    /// Returns `true` when no commands are present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn next_and_same_at_a_shell_builders_and_ascii_fold_work() {
        let empty = Next::new();
        assert!(empty.is_empty());

        let mut next = Next::one("kndo fix --dry-run", "preview safe edits — fast")
            .step("kndo check --dig", "inspect IDs");
        next.push("kndo health", "view resolution");
        assert!(!next.is_empty());
        assert_eq!(next.steps.len(), 3);
        assert_eq!(next.in_ascii().steps[0].1, "preview safe edits -- fast");

        let shell = SameAtAShell::new(["cargo fmt".into()]).command("cargo test — rápido");
        assert!(!shell.is_empty());
        assert!(SameAtAShell::default().is_empty());
        assert_eq!(shell.in_ascii().0[1], "cargo test -- rapido");
    }
}
