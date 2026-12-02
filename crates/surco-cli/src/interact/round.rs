//! Sequential multi-step question round inside a [`Card`]
//! ([`CardBody::Round`]).

use std::collections::BTreeMap;
use std::fmt;

use surco_core::components::{
    Card, CardBody, ChoiceRow, Choices, Legend, Noted, RoundRow, TypedRow,
};
use surco_core::{Answerable, Block, Edit, Look, Mark, Press, Stroke, TypedLine};

use super::choice::{ChoiceItem, ChoiceListPrompt};
use super::host::PromptHost;
use super::session::hold;
use super::{Answered, EscapeAction, emit_lines, emit_noted};
use crate::said_whole;

const FOLDED_NOTICE: &str = "line breaks were folded into spaces";

type StepValidator = Box<dyn Fn(&str, Option<&str>) -> Vec<String>>;

/// Input kind for one step in a [`RoundPrompt`].
#[derive(Debug, Clone)]
pub enum RoundKind {
    /// Free-form single-line text input.
    Text,
    /// Filterable list of choices yielding `Option<String>`.
    Choice(Vec<ChoiceItem<Option<String>>>),
    /// Boolean yes/no selector yielding `"yes"` or `"no"`.
    Boolean,
}

/// One question step in a [`RoundPrompt`].
#[derive(Debug, Clone)]
pub struct RoundStep {
    /// Stable question identifier stored in [`SettledRound::answers`].
    pub id: String,
    /// Question prompt shown to the user.
    pub asked: String,
    /// Optional helper or optionality note beside the question.
    pub note: Option<String>,
    /// Input control kind for this step.
    pub kind: RoundKind,
    /// Optional pre-existing or default answer.
    pub initial: Option<String>,
    /// Prior validation errors shown when resuming an invalidated round.
    pub prior_refusal: Vec<String>,
}

impl RoundStep {
    /// Creates a free-text question step.
    #[must_use]
    pub fn text(id: impl Into<String>, asked: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            asked: asked.into(),
            note: None,
            kind: RoundKind::Text,
            initial: None,
            prior_refusal: Vec::new(),
        }
    }

    /// Creates a choice-list question step.
    #[must_use]
    pub fn choice(
        id: impl Into<String>,
        asked: impl Into<String>,
        items: impl IntoIterator<Item = ChoiceItem<Option<String>>>,
    ) -> Self {
        Self {
            id: id.into(),
            asked: asked.into(),
            note: None,
            kind: RoundKind::Choice(items.into_iter().collect()),
            initial: None,
            prior_refusal: Vec::new(),
        }
    }

    /// Creates a boolean yes/no question step.
    #[must_use]
    pub fn boolean(id: impl Into<String>, asked: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            asked: asked.into(),
            note: None,
            kind: RoundKind::Boolean,
            initial: None,
            prior_refusal: Vec::new(),
        }
    }

    /// Attaches a helper note beside the question.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Sets the initial answer for this step.
    #[must_use]
    pub fn initial(mut self, initial: impl Into<String>) -> Self {
        self.initial = Some(initial.into());
        self
    }

    /// Attaches prior refusal lines displayed when this step opens.
    #[must_use]
    pub fn prior_refusal(mut self, errors: impl IntoIterator<Item = String>) -> Self {
        self.prior_refusal = errors.into_iter().collect();
        self
    }
}

/// Completed answers produced by a [`RoundPrompt`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettledRound {
    /// Final answers keyed by [`RoundStep::id`].
    pub answers: BTreeMap<String, Option<String>>,
    /// Ordered `(asked, answer_text)` pairs for scrollback summaries.
    pub said: Vec<(String, String)>,
    /// Whether any pasted multi-line answer was folded into a single line.
    pub folded: bool,
}

enum RoundAnswering {
    Typing(TypedLine),
    Picking(ChoiceListPrompt<Option<String>>),
}

/// Multi-step interactive question round inside a [`Card`], supporting
/// `Shift-Tab` back navigation (`Press::Moved`), per-step validation, and
/// live filtering for choice steps.
pub struct RoundPrompt {
    title: String,
    edge: Option<String>,
    steps: Vec<RoundStep>,
    at: usize,
    answering: RoundAnswering,
    answers: Vec<Option<String>>,
    selected_choice: Vec<Option<usize>>,
    said: Vec<Option<String>>,
    refused: Vec<String>,
    folded: bool,
    escape: EscapeAction,
    validator: Option<StepValidator>,
    emit_noted: bool,
}

impl fmt::Debug for RoundPrompt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RoundPrompt")
            .field("title", &self.title)
            .field("edge", &self.edge)
            .field("steps", &self.steps)
            .field("at", &self.at)
            .field("answers", &self.answers)
            .field("refused", &self.refused)
            .field("folded", &self.folded)
            .field("escape", &self.escape)
            .field("has_validator", &self.validator.is_some())
            .field("emit_noted", &self.emit_noted)
            .finish()
    }
}

impl RoundPrompt {
    /// Creates a sequential round titled `title` over `steps`.
    #[must_use]
    pub fn new(title: impl Into<String>, steps: impl IntoIterator<Item = RoundStep>) -> Self {
        let steps: Vec<RoundStep> = steps.into_iter().collect();
        let len = steps.len();
        let answers: Vec<Option<String>> = steps.iter().map(|s| s.initial.clone()).collect();
        let selected_choice: Vec<Option<usize>> = steps
            .iter()
            .map(|s| initial_choice_index(s, s.initial.as_deref()))
            .collect();
        let said = answers.clone();
        let refused = steps
            .first()
            .map(|s| s.prior_refusal.clone())
            .unwrap_or_default();
        let answering = steps
            .first()
            .map(|s| {
                open_step(
                    s,
                    s.initial.as_deref(),
                    selected_choice.first().copied().flatten(),
                )
            })
            .unwrap_or_else(|| RoundAnswering::Typing(TypedLine::default()));

        Self {
            title: title.into(),
            edge: None,
            steps,
            at: 0,
            answering,
            answers: if answers.len() == len {
                answers
            } else {
                vec![None; len]
            },
            selected_choice,
            said,
            refused,
            folded: false,
            escape: EscapeAction::Cancel,
            validator: None,
            emit_noted: true,
        }
    }

    /// Sets the far-edge label on the round card.
    #[must_use]
    pub fn edge(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    /// Sets the escape key legend meaning.
    #[must_use]
    pub const fn escape(mut self, escape: EscapeAction) -> Self {
        self.escape = escape;
        self
    }

    /// Attaches a per-step validator receiving `(step_id, candidate_answer)`
    /// and returning any refusal messages.
    #[must_use]
    pub fn validator(
        mut self,
        validator: impl Fn(&str, Option<&str>) -> Vec<String> + 'static,
    ) -> Self {
        self.validator = Some(Box::new(validator));
        self
    }

    /// Controls whether [`prompt_round`] emits [`said_whole`] lines to
    /// scrollback.
    #[must_use]
    pub const fn emit_noted(mut self, emit: bool) -> Self {
        self.emit_noted = emit;
        self
    }

    /// Returns the 0-based index of the active step.
    #[must_use]
    pub const fn current_step(&self) -> usize {
        self.at
    }

    fn legend(&self) -> Legend {
        let mut legend = match &self.answering {
            RoundAnswering::Typing(_) => Legend::new().key("enter", "continue"),
            RoundAnswering::Picking(_) => Legend::new()
                .arrows("choose")
                .typing("to filter")
                .key("enter", "continue"),
        };
        if self.at > 0 {
            legend = legend.key("shift+tab", "previous");
        }
        legend.key("esc", self.escape.label())
    }

    fn move_to_step(&mut self, next: usize) {
        self.at = next;
        let step = &self.steps[next];
        let existing = self.answers.get(next).and_then(|v| v.as_deref());
        let choice_idx = self.selected_choice.get(next).copied().flatten();
        self.answering = open_step(step, existing, choice_idx);
        self.refused = step.prior_refusal.clone();
    }

    fn commit_step(
        &mut self,
        value: Option<String>,
        display: Option<String>,
        choice_idx: Option<usize>,
        folded: bool,
    ) -> Press<SettledRound> {
        let step_id = self.steps[self.at].id.as_str();
        if let Some(check) = &self.validator {
            let errors = check(step_id, value.as_deref());
            if !errors.is_empty() {
                self.refused = errors;
                return Press::Stay;
            }
        }
        self.refused.clear();
        self.folded |= folded;
        self.answers[self.at] = value;
        self.selected_choice[self.at] = choice_idx;
        self.said[self.at] = display;
        if self.at + 1 >= self.steps.len() {
            return Press::Answer(self.finish());
        }
        self.move_to_step(self.at + 1);
        Press::Moved
    }

    fn finish(&self) -> SettledRound {
        let mut answers = BTreeMap::new();
        let mut said = Vec::new();
        for (idx, step) in self.steps.iter().enumerate() {
            let val = self.answers.get(idx).cloned().unwrap_or(None);
            let display = self
                .said
                .get(idx)
                .and_then(Clone::clone)
                .or_else(|| val.clone())
                .unwrap_or_else(|| "(skipped)".to_string());
            said.push((step.asked.clone(), display));
            answers.insert(step.id.clone(), val);
        }
        SettledRound {
            answers,
            said,
            folded: self.folded,
        }
    }
}

impl Answerable for RoundPrompt {
    type Answer = SettledRound;

    fn press(&mut self, stroke: Stroke) -> Press<Self::Answer> {
        if self.steps.is_empty() {
            return Press::Answer(SettledRound::default());
        }
        match stroke {
            Stroke::Decline => return Press::Decline,
            Stroke::Interrupt => return Press::Interrupt,
            Stroke::BackTab => {
                if self.at > 0 {
                    self.move_to_step(self.at - 1);
                    return Press::Moved;
                }
                return Press::Stay;
            }
            _ => {}
        }

        enum StepSubmit {
            Continue,
            Commit {
                value: Option<String>,
                display: Option<String>,
                choice_idx: Option<usize>,
                folded: bool,
            },
            Decline,
            Interrupt,
        }

        let outcome = match &mut self.answering {
            RoundAnswering::Typing(line) => {
                if stroke.types() || matches!(stroke, Stroke::Backspace | Stroke::Delete) {
                    self.refused.clear();
                }
                match line.apply(stroke) {
                    Edit::Editing => StepSubmit::Continue,
                    Edit::Declined => StepSubmit::Decline,
                    Edit::Interrupted => StepSubmit::Interrupt,
                    Edit::Answered(typed) => {
                        let value = (!typed.value.is_empty()).then_some(typed.value.clone());
                        let display = value.clone();
                        StepSubmit::Commit {
                            value,
                            display,
                            choice_idx: None,
                            folded: typed.folded,
                        }
                    }
                }
            }
            RoundAnswering::Picking(picker) => {
                if stroke.types() || matches!(stroke, Stroke::Backspace) {
                    self.refused.clear();
                }
                match picker.press(stroke) {
                    Press::Stay | Press::Moved => StepSubmit::Continue,
                    Press::Decline => StepSubmit::Decline,
                    Press::Interrupt => StepSubmit::Interrupt,
                    Press::Answer(value) => {
                        let display = picker.pointed().map(|item| item.name.clone());
                        let choice_idx = picker.pointed_index();
                        StepSubmit::Commit {
                            value,
                            display,
                            choice_idx,
                            folded: false,
                        }
                    }
                }
            }
        };

        match outcome {
            StepSubmit::Continue => Press::Stay,
            StepSubmit::Decline => Press::Decline,
            StepSubmit::Interrupt => Press::Interrupt,
            StepSubmit::Commit {
                value,
                display,
                choice_idx,
                folded,
            } => self.commit_step(value, display, choice_idx, folded),
        }
    }

    fn typing(&self) -> bool {
        matches!(self.answering, RoundAnswering::Typing(_))
    }

    fn block(&self, _look: &Look) -> Block {
        let mut rows = Vec::with_capacity(self.steps.len());
        for (idx, step) in self.steps.iter().enumerate() {
            let mut row = if idx < self.at {
                let display = self
                    .said
                    .get(idx)
                    .and_then(Clone::clone)
                    .or_else(|| self.answers.get(idx).and_then(Clone::clone))
                    .unwrap_or_default();
                RoundRow::answered(step.asked.as_str(), display)
            } else if idx == self.at {
                match &self.answering {
                    RoundAnswering::Typing(line) => {
                        let mut r =
                            RoundRow::typing(step.asked.as_str(), TypedRow::from_line("", line));
                        if let surco_core::components::RoundState::Typing { refused, .. } =
                            &mut r.state
                        {
                            *refused = self.refused.clone();
                        }
                        r
                    }
                    RoundAnswering::Picking(picker) => {
                        let matched = picker.matching();
                        let items = step_items(step);
                        let choices = if matched.is_empty() {
                            None
                        } else {
                            let choice_rows = matched.iter().filter_map(|&orig| {
                                let item = items.get(orig)?;
                                let mut cr = ChoiceRow::new(item.name.as_str());
                                if let Some(said) = &item.label {
                                    cr = cr.said(said.as_str());
                                }
                                Some(cr)
                            });
                            let pointed_idx = picker
                                .pointed_index()
                                .and_then(|orig_idx| {
                                    matched.iter().position(|&orig| orig == orig_idx)
                                })
                                .unwrap_or(0);
                            Some(Choices::new(choice_rows).at(pointed_idx))
                        };
                        let mut r = RoundRow::picking(step.asked.as_str(), choices);
                        if let surco_core::components::RoundState::Picking {
                            filter, refused, ..
                        } = &mut r.state
                        {
                            *filter = picker.filter().map(ToString::to_string);
                            *refused = self.refused.clone();
                        }
                        r
                    }
                }
            } else {
                RoundRow::ahead(step.asked.as_str())
            };
            if let Some(note) = &step.note {
                row = row.note(note.as_str());
            }
            rows.push(row);
        }

        let mut card = Card::new(self.title.as_str(), CardBody::Round(rows)).legend(self.legend());
        if let Some(edge) = &self.edge {
            card = card.edge(edge.as_str());
        }
        Block::Card(card)
    }
}

/// Runs `prompt` synchronously on `host`, emitting [`said_whole`] summary
/// lines for each answered step when enabled.
pub fn prompt_round<H: PromptHost + ?Sized>(
    host: &mut H,
    mut prompt: RoundPrompt,
) -> Answered<SettledRound> {
    if prompt.steps.is_empty() {
        return Ok(SettledRound::default());
    }
    let emit = prompt.emit_noted;
    let settled = hold(host, &mut prompt)?;
    if emit {
        let (columns, _) = host.size()?;
        let look = host.look(columns);
        for (asked, said) in &settled.said {
            let lines = said_whole(asked, said, &look);
            emit_lines(host, &lines, &look)?;
        }
        if settled.folded {
            emit_noted(host, &Noted::new(Mark::Caution, FOLDED_NOTICE), &look)?;
        }
    }
    Ok(settled)
}

fn step_items(step: &RoundStep) -> Vec<ChoiceItem<Option<String>>> {
    match &step.kind {
        RoundKind::Text => Vec::new(),
        RoundKind::Choice(items) => items.clone(),
        RoundKind::Boolean => vec![
            ChoiceItem::new("yes", Some("yes".to_string())),
            ChoiceItem::new("no", Some("no".to_string())),
        ],
    }
}

fn initial_choice_index(step: &RoundStep, existing: Option<&str>) -> Option<usize> {
    let items = step_items(step);
    existing.and_then(|val| {
        items
            .iter()
            .position(|item| item.value.as_deref() == Some(val))
    })
}

fn open_step(
    step: &RoundStep,
    existing: Option<&str>,
    choice_idx: Option<usize>,
) -> RoundAnswering {
    match &step.kind {
        RoundKind::Text => {
            let line = existing.map_or_else(TypedLine::default, TypedLine::holding);
            RoundAnswering::Typing(line)
        }
        RoundKind::Choice(_) | RoundKind::Boolean => {
            let items = step_items(step);
            let idx = choice_idx
                .filter(|&i| i < items.len())
                .or_else(|| initial_choice_index(step, existing))
                .unwrap_or(0);
            RoundAnswering::Picking(ChoiceListPrompt::new(items).pointing_at(idx))
        }
    }
}
