//! Interactive decision card holding choices, typed follow-ups, embedded
//! context blocks, verification badges, and multi-step question rounds.

use super::{Legend, StatusMark};
use crate::doc::{Block, Prompt};
use crate::glyphs::Mark;
use crate::prompt::TypedLine;

/// Verification or status badge attached to a [`Card`], e.g. `✓ syntax verified`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct CardBadge {
    pub mark: Mark,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl CardBadge {
    /// Creates a badge with `mark` and `label`.
    #[must_use]
    pub fn new(mark: Mark, label: impl Into<String>) -> Self {
        Self {
            mark,
            label: label.into(),
            detail: None,
        }
    }

    /// Creates a syntax-verification badge (`Mark::Done`, `"syntax verified"`)
    /// with parenthetical or inline `detail` (e.g. `"tree-sitter 0 errors"`).
    #[must_use]
    pub fn verified(detail: impl Into<String>) -> Self {
        Self::new(Mark::Done, "syntax verified").detail(detail)
    }

    /// Attaches supplemental detail to this badge.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// An interactive card prompting the user for an immediate choice, text input,
/// or multi-question round.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Card {
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub about: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<CardBadge>,
    pub body: CardBody,
    #[serde(default, skip_serializing_if = "Legend::is_empty")]
    pub legend: Legend,
}

impl Card {
    /// Creates a card with `question` and `body`.
    #[must_use]
    pub fn new(question: impl Into<String>, body: CardBody) -> Self {
        Self {
            question: question.into(),
            edge: None,
            about: Vec::new(),
            blocks: Vec::new(),
            badge: None,
            body,
            legend: Legend::new(),
        }
    }

    /// Creates a decision card initialized with [`CardBody::Choosing`] and an
    /// empty choice list.
    #[must_use]
    pub fn decide(question: impl Into<String>) -> Self {
        Self::new(
            question,
            CardBody::Choosing {
                choices: Choices::default(),
                then: None,
            },
        )
    }

    /// Sets the far-edge label (for example `"fix 1 of 4 · safe"`).
    #[must_use]
    pub fn edge(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    /// Appends a single context line under the question.
    #[must_use]
    pub fn about_line(mut self, line: impl Into<String>) -> Self {
        self.about.push(line.into());
        self
    }

    /// Embeds a context [`Block`] (such as `Problem`, `Code`, or `Diffstat`)
    /// inside this card.
    #[must_use]
    pub fn with_block(mut self, block: impl Into<Block>) -> Self {
        self.blocks.push(block.into());
        self
    }

    /// Attaches a [`CardBadge`] to this card.
    #[must_use]
    pub fn badge(mut self, badge: CardBadge) -> Self {
        self.badge = Some(badge);
        self
    }

    /// Attaches a [`CardBadge::verified`] badge with `detail`.
    #[must_use]
    pub fn verified(self, detail: impl Into<String>) -> Self {
        self.badge(CardBadge::verified(detail))
    }

    /// Appends a choice row with `name` and description `said` when this card
    /// holds choices (`Choosing` or `Saying`).
    #[must_use]
    pub fn choice(self, name: impl Into<String>, said: impl Into<String>) -> Self {
        self.choice_row(ChoiceRow::new(name).said(said))
    }

    /// Appends a full [`ChoiceRow`] when this card holds choices (`Choosing` or
    /// `Saying`).
    #[must_use]
    pub fn choice_row(mut self, row: ChoiceRow) -> Self {
        match &mut self.body {
            CardBody::Choosing { choices, .. } | CardBody::Saying { choices, .. } => {
                choices.rows.push(row);
            }
            CardBody::Round(_) => {}
        }
        self
    }

    /// Sets follow-up text shown after the selected choice in [`CardBody::Choosing`].
    #[must_use]
    pub fn then(mut self, then: impl Into<String>) -> Self {
        if let CardBody::Choosing { then: slot, .. } = &mut self.body {
            *slot = Some(then.into());
        }
        self
    }

    /// Sets the key [`Legend`] displayed at the foot of the card.
    #[must_use]
    pub fn legend(mut self, legend: Legend) -> Self {
        self.legend = legend;
        self
    }
}

impl Prompt for Card {
    fn kind(&self) -> &'static str {
        "card"
    }
}

/// Content area of a [`Card`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CardBody {
    /// Selecting from a list of choices with an optional follow-up note.
    Choosing {
        choices: Choices,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        then: Option<String>,
    },
    /// Typing additional words for the currently highlighted choice.
    Saying {
        choices: Choices,
        asks: String,
        typed: TypedRow,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refused: Option<String>,
    },
    /// A sequential round of questions answered one at a time.
    Round(Vec<RoundRow>),
}

/// Selectable rows with a highlighted cursor index.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Choices {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<ChoiceRow>,
    pub at: usize,
}

impl Choices {
    /// Creates a choice list pointing at index `0`.
    #[must_use]
    pub fn new(rows: impl IntoIterator<Item = ChoiceRow>) -> Self {
        Self {
            rows: rows.into_iter().collect(),
            at: 0,
        }
    }

    /// Sets the highlighted choice index.
    #[must_use]
    pub fn at(mut self, at: usize) -> Self {
        self.at = at;
        self
    }

    /// Returns `true` when any row carries a shortcut key.
    #[must_use]
    pub fn keyed(&self) -> bool {
        self.rows.iter().any(|row| row.key.is_some())
    }

    /// Returns the currently highlighted row, if `at` is in bounds.
    #[must_use]
    pub fn selected(&self) -> Option<&ChoiceRow> {
        self.rows.get(self.at)
    }
}

/// One selectable option in [`Choices`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ChoiceRow {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

impl ChoiceRow {
    /// Creates a choice row named `name`.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            said: None,
            cost: None,
            key: None,
        }
    }

    /// Sets what this choice does.
    #[must_use]
    pub fn said(mut self, said: impl Into<String>) -> Self {
        self.said = Some(said.into());
        self
    }

    /// Sets the tradeoff or cost note for this choice.
    #[must_use]
    pub fn cost(mut self, cost: impl Into<String>) -> Self {
        self.cost = Some(cost.into());
        self
    }

    /// Sets the single-key shortcut associated with this choice.
    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }
}

/// Single-line text buffer split around the cursor position.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TypedRow {
    pub prompt: String,
    pub before: String,
    pub after: String,
}

impl TypedRow {
    /// Creates an empty typed row with `prompt` prefix.
    #[must_use]
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            before: String::new(),
            after: String::new(),
        }
    }

    /// Creates a typed row reflecting the current text and cursor split of `line`.
    #[must_use]
    pub fn from_line(prompt: impl Into<String>, line: &TypedLine) -> Self {
        let (before, after) = line.split();
        Self {
            prompt: prompt.into(),
            before,
            after,
        }
    }

    /// Sets text before the cursor.
    #[must_use]
    pub fn before(mut self, before: impl Into<String>) -> Self {
        self.before = before.into();
        self
    }

    /// Sets text after the cursor.
    #[must_use]
    pub fn after(mut self, after: impl Into<String>) -> Self {
        self.after = after.into();
        self
    }

    /// Returns `true` when nothing has been typed before or after the cursor.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.before.is_empty() && self.after.is_empty()
    }

    /// Returns the combined text currently entered on this row.
    #[must_use]
    pub fn text(&self) -> String {
        format!("{}{}", self.before, self.after)
    }
}

/// One question in a [`CardBody::Round`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct RoundRow {
    pub asked: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<StatusMark>,
    pub state: RoundState,
}

impl RoundRow {
    /// Creates an answered round row.
    #[must_use]
    pub fn answered(asked: impl Into<String>, answer: impl Into<String>) -> Self {
        Self {
            asked: asked.into(),
            note: None,
            status: None,
            state: RoundState::Answered(answer.into()),
        }
    }

    /// Creates a round row currently receiving typed input.
    #[must_use]
    pub fn typing(asked: impl Into<String>, typed: TypedRow) -> Self {
        Self {
            asked: asked.into(),
            note: None,
            status: None,
            state: RoundState::Typing {
                typed,
                refused: Vec::new(),
            },
        }
    }

    /// Creates a round row currently picking from `choices`.
    #[must_use]
    pub fn picking(asked: impl Into<String>, choices: Option<Choices>) -> Self {
        Self {
            asked: asked.into(),
            note: None,
            status: None,
            state: RoundState::Picking {
                choices,
                filter: None,
                refused: Vec::new(),
            },
        }
    }

    /// Creates an upcoming unanswered round row.
    #[must_use]
    pub fn ahead(asked: impl Into<String>) -> Self {
        Self {
            asked: asked.into(),
            note: None,
            status: None,
            state: RoundState::Ahead,
        }
    }

    /// Attaches a helper or optionality note to this row.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Overrides the [`StatusMark`] rendered for this row.
    #[must_use]
    pub fn with_status(mut self, status: StatusMark) -> Self {
        self.status = Some(status);
        self
    }

    /// Resolves the [`StatusMark`] for this row, deriving a default from
    /// [`Self::state`] when [`Self::status`] is `None`.
    #[must_use]
    pub fn resolved_status(&self) -> StatusMark {
        if let Some(status) = &self.status {
            return status.clone();
        }
        match &self.state {
            RoundState::Answered(_) => StatusMark::new(Mark::Done, "answered"),
            RoundState::Typing { .. } | RoundState::Picking { .. } => {
                StatusMark::new(Mark::NeedsYou, "needs you")
            }
            RoundState::Ahead => StatusMark::new(Mark::Absent, "ahead"),
        }
    }
}

/// Progress state of a single [`RoundRow`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum RoundState {
    /// Answered with final text.
    Answered(String),
    /// Currently typing into `typed`, with optional validation refusal lines.
    Typing {
        typed: TypedRow,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        refused: Vec<String>,
    },
    /// Currently picking from `choices`, optionally filtered by `filter`.
    Picking {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        choices: Option<Choices>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        refused: Vec<String>,
    },
    /// Waiting ahead in the round.
    Ahead,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Prose;
    use crate::glyphs::InAscii;

    #[test]
    fn card_fluent_builders_and_prompt_contract_work() {
        let card = Card::decide("Apply safe fix? — review")
            .edge("fix 1 of 4")
            .about_line("src/orders/calc.ts:19")
            .with_block(Prose::new("only used inside this file"))
            .verified("tree-sitter-typescript: 0 errors")
            .choice_row(
                ChoiceRow::new("apply")
                    .said("write edit")
                    .cost("safe")
                    .key("y"),
            )
            .choice("skip", "leave untouched")
            .then("moves to fix 2")
            .legend(Legend::new().arrows("choose").key("enter", "confirm"));

        assert_eq!(card.kind(), "card");
        assert!(card.is_interactive());
        assert_eq!(card.blocks.len(), 1);
        assert_eq!(
            card.badge.as_ref().map(|b| b.label.as_str()),
            Some("syntax verified")
        );

        let CardBody::Choosing { choices, then } = &card.body else {
            assert!(matches!(card.body, CardBody::Choosing { .. }));
            return;
        };
        assert!(choices.keyed());
        assert_eq!(choices.selected().map(|r| r.name.as_str()), Some("apply"));
        assert_eq!(then.as_deref(), Some("moves to fix 2"));

        let ascii = card.in_ascii();
        assert_eq!(ascii.question, "Apply safe fix? -- review");
    }

    #[test]
    fn typed_row_and_round_row_status_resolution_work() {
        let empty = TypedRow::new("> ");
        assert!(empty.is_empty());
        assert_eq!(empty.text(), "");

        let mut line = TypedLine::holding("ab");
        line.apply(crate::prompt::Stroke::Left);
        let row = TypedRow::from_line("> ", &line);
        assert!(!row.is_empty());
        assert_eq!(row.before, "a");
        assert_eq!(row.after, "b");
        assert_eq!(row.text(), "ab");

        let answered = RoundRow::answered("Name", "acme");
        assert_eq!(answered.resolved_status().mark, Mark::Done);

        let typing = RoundRow::typing("Branch", row).note("optional");
        assert_eq!(typing.resolved_status().mark, Mark::NeedsYou);

        let picking = RoundRow::picking("Target", None);
        assert_eq!(picking.resolved_status().mark, Mark::NeedsYou);

        let ahead = RoundRow::ahead("Confirm").with_status(StatusMark::new(Mark::Skipped, "skip"));
        assert_eq!(ahead.resolved_status().mark, Mark::Skipped);
        assert_eq!(RoundRow::ahead("Next").resolved_status().mark, Mark::Absent);
    }
}
