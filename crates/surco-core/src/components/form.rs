//! Multi-row configuration form with typed, listed, and word-choice fields.

use super::{Choices, StatusMark, TypedRow, WordChoice};
use crate::doc::Prompt;
use crate::line::Line;

/// A multi-row interactive form with optional focused row and summary footer.
///
/// Unlike [`Card`](super::Card) rounds, which step through sequential questions,
/// `Form` displays all configurable rows together while focusing one row at a
/// time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Form {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<Line>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<FormRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foot: Option<FormFoot>,
}

impl Form {
    /// Creates an empty form.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the form-level prompt line shown above the first row.
    #[must_use]
    pub fn asked(mut self, asked: Line) -> Self {
        self.asked = Some(asked);
        self
    }

    /// Sets the form-level hint shown below the first row.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Appends a [`FormRow`] to this form.
    #[must_use]
    pub fn row(mut self, row: FormRow) -> Self {
        self.rows.push(row);
        self
    }

    /// Sets the focused row index.
    #[must_use]
    pub fn focus(mut self, focus: usize) -> Self {
        self.focus = Some(focus);
        self
    }

    /// Sets the summary footer displayed beneath the rows.
    #[must_use]
    pub fn foot(mut self, foot: FormFoot) -> Self {
        self.foot = Some(foot);
        self
    }
}

impl Prompt for Form {
    fn kind(&self) -> &'static str {
        "form"
    }
}

/// One step rendered in a [`FormFoot`] progress summary.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FormStep {
    pub name: String,
    pub status: StatusMark,
}

impl FormStep {
    /// Creates a step with `name` and `status`.
    #[must_use]
    pub fn new(name: impl Into<String>, status: StatusMark) -> Self {
        Self {
            name: name.into(),
            status,
        }
    }
}

/// Preview footer summarizing the steps a [`Form`] will execute.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FormFoot {
    pub heading: Line,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strokes: Vec<FormStep>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<Line>,
}

impl FormFoot {
    /// Creates a form footer with `heading`.
    #[must_use]
    pub fn new(heading: Line) -> Self {
        Self {
            heading,
            strokes: Vec::new(),
            said: Vec::new(),
        }
    }

    /// Appends a [`FormStep`] stroke to the footer.
    #[must_use]
    pub fn stroke(mut self, step: FormStep) -> Self {
        self.strokes.push(step);
        self
    }

    /// Appends a descriptive line below the footer strokes.
    #[must_use]
    pub fn said(mut self, line: Line) -> Self {
        self.said.push(line);
        self
    }
}

/// One field row inside a [`Form`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FormRow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<Line>,
    pub value: FormValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<String>,
}

impl FormRow {
    /// Creates a form row holding `value`.
    #[must_use]
    pub fn new(value: FormValue) -> Self {
        Self {
            label: None,
            value,
            description: None,
            refusal: None,
        }
    }

    /// Sets the label shown above this row.
    #[must_use]
    pub fn label(mut self, label: Line) -> Self {
        self.label = Some(label);
        self
    }

    /// Sets the description shown beneath this row's value.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Sets a validation refusal shown beneath this row.
    #[must_use]
    pub fn refusal(mut self, refusal: impl Into<String>) -> Self {
        self.refusal = Some(refusal.into());
        self
    }
}

/// Input control held by a [`FormRow`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FormValue {
    /// Single-line text box with optional placeholder text.
    Typed {
        typed: TypedRow,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placeholder: Option<String>,
    },
    /// Vertical choice list.
    Listed(Choices),
    /// Horizontal inline word selector.
    Words(WordChoice),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::ChoiceRow;
    use crate::glyphs::{InAscii, Mark};

    #[test]
    fn form_builders_prompt_contract_and_ascii_fold_work() {
        let foot = FormFoot::new(Line::new().plain("plan — steps"))
            .stroke(FormStep::new("check", StatusMark::new(Mark::Done, "done")))
            .stroke(FormStep::new(
                "apply",
                StatusMark::new(Mark::Absent, "pending"),
            ))
            .said(Line::new().plain("writes 1 file"));

        let form = Form::new()
            .asked(Line::new().plain("Target — path"))
            .hint("Press enter when ready")
            .row(
                FormRow::new(FormValue::Typed {
                    typed: TypedRow::new("> ").before("src/lib.rs"),
                    placeholder: Some("src/main.rs".into()),
                })
                .description("root module")
                .refusal("must exist — diseño"),
            )
            .row(
                FormRow::new(FormValue::Listed(Choices::new([ChoiceRow::new("safe")])))
                    .label(Line::new().plain("mode")),
            )
            .row(
                FormRow::new(FormValue::Words(WordChoice::new([
                    "text".into(),
                    "json".into(),
                ])))
                .label(Line::new().plain("format")),
            )
            .focus(0)
            .foot(foot);

        assert_eq!(form.kind(), "form");
        assert!(form.is_interactive());
        assert_eq!(form.rows.len(), 3);
        assert_eq!(form.focus, Some(0));

        let ascii = form.in_ascii();
        assert_eq!(
            ascii.rows[0].refusal.as_deref(),
            Some("must exist -- diseno")
        );
        assert_eq!(
            ascii.foot.as_ref().map(|f| f.heading.text()),
            Some("plan -- steps".to_string())
        );
    }
}
