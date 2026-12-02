//! Attention banner requesting human action and how to answer it.

use super::{Binding, Keys, StatusMark};
use crate::glyphs::Mark;

/// A banner indicating that an item needs human attention and how the user
/// can answer it (shell command, keybinding, external terminal, or unkeyed).
///
/// Unlike [`Concern`](super::Concern), which warns about a risk, `Attention`
/// requests an immediate human response.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Attention {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    pub asks: String,
    pub answer: Answer,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<StatusMark>,
}

/// How the user answers an [`Attention`] prompt.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Answer {
    /// Answered by typing a command at a shell.
    Command(String),
    /// Answered by pressing a key binding inside the current view.
    Key(Binding),
    /// Answered externally in another terminal or process.
    Elsewhere,
    /// Shown while typing is active, so no shortcut key captures input.
    Unkeyed,
}

impl Attention {
    /// Creates an attention notice answered by typing `command` at a shell.
    #[must_use]
    pub fn command(asks: impl Into<String>, command: impl Into<String>) -> Self {
        Self {
            subject: None,
            asks: asks.into(),
            answer: Answer::Command(command.into()),
            status: None,
        }
    }

    /// Creates an attention notice answered by pressing `keys` (`does`).
    #[must_use]
    pub fn key(asks: impl Into<String>, keys: impl Into<String>, does: impl Into<String>) -> Self {
        Self {
            subject: None,
            asks: asks.into(),
            answer: Answer::Key(Binding::new(Keys::Typed(keys.into()), does)),
            status: None,
        }
    }

    /// Creates an attention notice answered in another terminal.
    #[must_use]
    pub fn elsewhere(asks: impl Into<String>) -> Self {
        Self {
            subject: None,
            asks: asks.into(),
            answer: Answer::Elsewhere,
            status: None,
        }
    }

    /// Creates an attention notice while a text input field has focus.
    #[must_use]
    pub fn unkeyed(asks: impl Into<String>) -> Self {
        Self {
            subject: None,
            asks: asks.into(),
            answer: Answer::Unkeyed,
            status: None,
        }
    }

    /// Attaches a subject identifier when multiple items may compete for
    /// attention.
    #[must_use]
    pub fn of(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    /// Overrides the [`StatusMark`] header displayed for this attention notice.
    #[must_use]
    pub fn with_status(mut self, status: StatusMark) -> Self {
        self.status = Some(status);
        self
    }

    /// Resolves the [`StatusMark`] for this notice, defaulting to
    /// `StatusMark::new(Mark::NeedsYou, "needs you")`.
    #[must_use]
    pub fn resolved_status(&self) -> StatusMark {
        self.status
            .clone()
            .unwrap_or_else(|| StatusMark::new(Mark::NeedsYou, "needs you"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn attention_constructors_status_and_ascii_fold_work() {
        let cmd = Attention::command("fix 1 of 4", "kndo fix -i").of("src/auth.ts");
        assert_eq!(cmd.subject.as_deref(), Some("src/auth.ts"));
        assert_eq!(cmd.resolved_status().mark, Mark::NeedsYou);
        assert_eq!(cmd.resolved_status().label, "needs you");

        let keyed = Attention::key("approve change — fast", "y", "apply")
            .with_status(StatusMark::new(Mark::Caution, "review"));
        assert_eq!(keyed.resolved_status().mark, Mark::Caution);
        assert_eq!(keyed.resolved_status().label, "review");

        assert_eq!(Attention::elsewhere("wait").answer, Answer::Elsewhere);
        assert_eq!(Attention::unkeyed("typing").answer, Answer::Unkeyed);

        let ascii = keyed.in_ascii();
        assert_eq!(ascii.asks, "approve change -- fast");
    }
}
