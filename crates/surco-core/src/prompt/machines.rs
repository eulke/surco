//! Stock pure prompt state machines implementing [`Asks`].

use crate::boxes::PartId;
use crate::components::card::{Card, CardBody, ChoiceRow, Choices, TypedRow};
use crate::components::choice_list::ChoiceList;
use crate::components::controls::{Select, TextArea, Toggle};
use crate::components::legend::Legend;
use crate::components::typed_answer::TypedAnswer;
use crate::components::word_choice::WordChoice;
use crate::doc::Doc;
use crate::line::Line;
use crate::words;

use super::asks::{Asked, Asks};
use super::field::{Edit, TextAreaState, TextField, Typed};
use super::press::Press;
use super::stroke::{Key, Mods, Stroke};

/// Interactive state machine for a horizontal [`WordChoice`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordChoicePrompt {
    pub choice: WordChoice,
}

impl WordChoicePrompt {
    #[must_use]
    pub fn new(words: impl IntoIterator<Item = String>) -> Self {
        Self {
            choice: WordChoice::new(words).focused(true),
        }
    }
}

impl Asks for WordChoicePrompt {
    type Answer = usize;

    fn take(&mut self, input: Asked) -> Press<Self::Answer> {
        let len = self.choice.words.len();
        match input {
            Asked::Key(Stroke::Left) if len > 0 => {
                self.choice.chosen = (self.choice.chosen_word() + len - 1) % len;
                Press::Stay
            }
            Asked::Key(Stroke::Right) if len > 0 => {
                self.choice.chosen = (self.choice.chosen_word() + 1) % len;
                Press::Stay
            }
            Asked::Key(Stroke::Enter) => Press::Answer(self.choice.chosen_word()),
            Asked::Key(Stroke::Decline) => Press::Decline,
            Asked::Key(Stroke::Interrupt) => Press::Interrupt,
            Asked::Pick(id) => {
                if let Some(idx) = id
                    .as_str()
                    .rsplit('/')
                    .next()
                    .and_then(|s| s.strip_prefix('w'))
                    .and_then(|n| n.parse::<usize>().ok())
                    && idx < len
                {
                    self.choice.chosen = idx;
                    return Press::Answer(idx);
                }
                Press::Stay
            }
            _ => Press::Stay,
        }
    }

    fn doc(&self) -> Doc {
        Doc::new().with(self.choice.clone())
    }

    fn focus(&self) -> Option<PartId> {
        if self.choice.words.is_empty() {
            return None;
        }
        let base = match self.choice.part.as_deref().filter(|s| !s.is_empty()) {
            Some(seg) => format!("p0/{seg}"),
            None => "p0".to_string(),
        };
        Some(PartId::new(format!(
            "{base}/w{}",
            self.choice.chosen_word()
        )))
    }
}

/// Interactive state machine for a single-line [`TypedAnswer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedAnswerPrompt {
    pub asked: Line,
    pub field: TextField,
    pub placeholder: Option<String>,
    pub hint: Option<String>,
}

impl TypedAnswerPrompt {
    #[must_use]
    pub fn new(asked: Line) -> Self {
        Self {
            asked,
            field: TextField::default(),
            placeholder: None,
            hint: None,
        }
    }

    #[must_use]
    pub fn holding(mut self, text: &str) -> Self {
        self.field = TextField::holding(text);
        self
    }

    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl Asks for TypedAnswerPrompt {
    type Answer = Typed;

    fn take(&mut self, input: Asked) -> Press<Self::Answer> {
        match input {
            Asked::Key(stroke) => match self.field.press(stroke) {
                Edit::Editing => Press::Stay,
                Edit::Answered(t) => Press::Answer(t),
                Edit::Declined => Press::Decline,
                Edit::Interrupted => Press::Interrupt,
            },
            Asked::Paste(text) => {
                self.field.paste(&text);
                Press::Stay
            }
            Asked::Edit {
                value, selection, ..
            } => {
                self.field.set(value, selection);
                Press::Stay
            }
            _ => Press::Stay,
        }
    }

    fn doc(&self) -> Doc {
        let mut piece =
            TypedAnswer::new(self.asked.clone(), TypedRow::from_field("> ", &self.field));
        if let Some(p) = &self.placeholder {
            piece = piece.placeholder(p.clone());
        }
        if let Some(h) = &self.hint {
            piece = piece.hint(h.clone());
        }
        Doc::new().with(piece)
    }

    fn focus(&self) -> Option<PartId> {
        Some(PartId::new("p0/field"))
    }
}

/// Interactive state machine for a multi-line [`TextArea`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextAreaPrompt {
    pub label: String,
    pub state: TextAreaState,
    pub hint: String,
    pub rows: usize,
}

impl TextAreaPrompt {
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            state: TextAreaState::default(),
            hint: String::new(),
            rows: 4,
        }
    }

    #[must_use]
    pub fn holding(mut self, text: impl Into<String>) -> Self {
        self.state = TextAreaState::holding(text);
        self
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
}

impl Asks for TextAreaPrompt {
    type Answer = String;

    fn take(&mut self, input: Asked) -> Press<Self::Answer> {
        match input {
            Asked::Key(Stroke::Chord(Mods { control: true, .. }, Key::Enter))
            | Asked::Key(Stroke::Chord(Mods { command: true, .. }, Key::Enter)) => {
                Press::Answer(self.state.value().to_string())
            }
            Asked::Key(Stroke::Decline) => Press::Decline,
            Asked::Key(Stroke::Interrupt) => Press::Interrupt,
            Asked::Key(stroke) => {
                self.state.press(stroke);
                Press::Stay
            }
            Asked::Paste(text) => {
                self.state.paste(&text);
                Press::Stay
            }
            Asked::Edit {
                value, selection, ..
            } => {
                self.state.set(value, selection);
                Press::Stay
            }
            _ => Press::Stay,
        }
    }

    fn doc(&self) -> Doc {
        Doc::new().with(
            TextArea::from_state(self.label.clone(), &self.state)
                .hint(self.hint.clone())
                .rows(self.rows),
        )
    }

    fn focus(&self) -> Option<PartId> {
        Some(PartId::new("p0/textarea"))
    }
}

/// Interactive state machine for a closed-list [`Select`] control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectPrompt {
    pub select: Select,
}

impl SelectPrompt {
    #[must_use]
    pub fn new(select: Select) -> Self {
        Self {
            select: select.focused(true),
        }
    }
}

impl Asks for SelectPrompt {
    type Answer = String;

    fn take(&mut self, input: Asked) -> Press<Self::Answer> {
        let len = self.select.options.len();
        let cur = self
            .select
            .options
            .iter()
            .position(|(v, _)| v == &self.select.selected);
        match input {
            Asked::Key(Stroke::Left | Stroke::Up) if len > 0 => {
                let next = match cur {
                    Some(i) => (i + len - 1) % len,
                    None => len - 1,
                };
                self.select.selected = self.select.options[next].0.clone();
                Press::Stay
            }
            Asked::Key(Stroke::Right | Stroke::Down) if len > 0 => {
                let next = match cur {
                    Some(i) => (i + 1) % len,
                    None => 0,
                };
                self.select.selected = self.select.options[next].0.clone();
                Press::Stay
            }
            Asked::Key(Stroke::Enter) => {
                if cur.is_none() && !self.select.options.is_empty() {
                    Press::Stay
                } else {
                    Press::Answer(self.select.selected.clone())
                }
            }
            Asked::Key(Stroke::Decline) => Press::Decline,
            Asked::Key(Stroke::Interrupt) => Press::Interrupt,
            Asked::Select { value, .. } => {
                if self.select.options.iter().any(|(v, _)| v == &value) {
                    self.select.selected = value.clone();
                    return Press::Answer(value);
                }
                Press::Stay
            }
            _ => Press::Stay,
        }
    }

    fn doc(&self) -> Doc {
        Doc::new().with(self.select.clone())
    }

    fn focus(&self) -> Option<PartId> {
        let seg = self
            .select
            .part
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("select");
        Some(PartId::new(format!("p0/{seg}")))
    }
}

/// Interactive state machine for a boolean [`Toggle`] switch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TogglePrompt {
    pub toggle: Toggle,
}

impl TogglePrompt {
    #[must_use]
    pub fn new(toggle: Toggle) -> Self {
        Self {
            toggle: toggle.focused(true),
        }
    }
}

impl Asks for TogglePrompt {
    type Answer = bool;

    fn take(&mut self, input: Asked) -> Press<Self::Answer> {
        match input {
            Asked::Key(Stroke::Char(' ')) => {
                self.toggle.checked = !self.toggle.checked;
                Press::Stay
            }
            Asked::Key(Stroke::Enter) => Press::Answer(self.toggle.checked),
            Asked::Key(Stroke::Decline) => Press::Decline,
            Asked::Key(Stroke::Interrupt) => Press::Interrupt,
            Asked::Toggle { checked, .. } => {
                self.toggle.checked = checked;
                Press::Answer(checked)
            }
            _ => Press::Stay,
        }
    }

    fn doc(&self) -> Doc {
        Doc::new().with(self.toggle.clone())
    }

    fn focus(&self) -> Option<PartId> {
        let seg = self
            .toggle
            .part
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("toggle");
        Some(PartId::new(format!("p0/{seg}")))
    }
}

/// Filterable single-choice list prompt machine implementing [`Asks`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceListPrompt {
    options: Vec<ChoiceRow>,
    filter: TextField,
    at: usize,
}

impl ChoiceListPrompt {
    #[must_use]
    pub fn new(options: Vec<ChoiceRow>) -> Self {
        Self {
            options,
            filter: TextField::default(),
            at: 0,
        }
    }

    fn filtered_indices(&self) -> Vec<usize> {
        let q = self.filter.value().trim().to_ascii_lowercase();
        if q.is_empty() {
            return (0..self.options.len()).collect();
        }
        self.options
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                row.name.to_ascii_lowercase().contains(&q)
                    || row
                        .said
                        .as_deref()
                        .is_some_and(|s| s.to_ascii_lowercase().contains(&q))
            })
            .map(|(idx, _)| idx)
            .collect()
    }
}

impl Asks for ChoiceListPrompt {
    type Answer = usize;

    fn take(&mut self, input: Asked) -> Press<Self::Answer> {
        let visible = self.filtered_indices();
        match input {
            Asked::Key(Stroke::Up | Stroke::BackTab) if !visible.is_empty() => {
                self.at = (self.at + visible.len() - 1) % visible.len();
                Press::Stay
            }
            Asked::Key(Stroke::Down | Stroke::Tab) if !visible.is_empty() => {
                self.at = (self.at + 1) % visible.len();
                Press::Stay
            }
            Asked::Key(Stroke::Enter) => {
                if let Some(&orig) = visible.get(self.at.min(visible.len().saturating_sub(1))) {
                    Press::Answer(orig)
                } else {
                    Press::Stay
                }
            }
            Asked::Key(Stroke::Decline) => Press::Decline,
            Asked::Key(Stroke::Interrupt) => Press::Interrupt,
            Asked::Key(stroke) => {
                let _ = self.filter.press(stroke);
                self.at = 0;
                Press::Stay
            }
            Asked::Paste(text) => {
                self.filter.paste(&text);
                self.at = 0;
                Press::Stay
            }
            Asked::Edit {
                value, selection, ..
            } => {
                self.filter.set(value, selection);
                self.at = 0;
                Press::Stay
            }
            Asked::Pick(id) => {
                if let Some(vis_idx) = id
                    .as_str()
                    .rsplit('/')
                    .next()
                    .and_then(|s| s.strip_prefix('c'))
                    .and_then(|n| n.parse::<usize>().ok())
                    && let Some(&orig) = visible.get(vis_idx)
                {
                    self.at = vis_idx;
                    return Press::Answer(orig);
                }
                Press::Stay
            }
            _ => Press::Stay,
        }
    }

    fn doc(&self) -> Doc {
        let visible = self.filtered_indices();
        let mut list = if visible.is_empty() {
            ChoiceList::empty()
        } else {
            let rows: Vec<ChoiceRow> = visible.iter().map(|&i| self.options[i].clone()).collect();
            let at = self.at.min(rows.len().saturating_sub(1));
            ChoiceList::new(Choices::new(rows).at(at))
        };
        if !self.filter.value().is_empty() {
            list = list.filter(self.filter.value());
        }
        list = list.legend(
            Legend::new()
                .arrows(words::CHOOSE)
                .key(Stroke::Enter, words::CONFIRM)
                .key(Stroke::Decline, words::CANCEL),
        );
        Doc::new().with(list)
    }

    fn focus(&self) -> Option<PartId> {
        Some(PartId::new("p0/filter"))
    }
}

/// Interactive decision card prompt machine implementing [`Asks`].
#[derive(Debug, Clone, PartialEq)]
pub struct CardPrompt {
    pub card: Card,
    say_field: Option<TextField>,
    say_asks: String,
}

impl CardPrompt {
    #[must_use]
    pub fn new(card: Card) -> Self {
        Self {
            card,
            say_field: None,
            say_asks: String::new(),
        }
    }

    /// Opens the inline typed follow-up field on this card.
    pub fn open_note(&mut self, asks: impl Into<String>) {
        self.say_asks = asks.into();
        self.say_field = Some(TextField::default());
        self.sync_body();
    }

    fn sync_body(&mut self) {
        if let Some(field) = &self.say_field {
            let choices = match &self.card.body {
                CardBody::Choosing { choices, .. } | CardBody::Saying { choices, .. } => {
                    choices.clone()
                }
                CardBody::Round(_) => Choices::default(),
            };
            self.card.body = CardBody::Saying {
                choices,
                asks: self.say_asks.clone(),
                typed: TypedRow::from_field("> ", field),
                refused: None,
            };
        }
    }
}

/// Answer returned by [`CardPrompt`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardAnswer {
    pub choice: usize,
    pub note: Option<String>,
}

impl Asks for CardPrompt {
    type Answer = CardAnswer;

    fn take(&mut self, input: Asked) -> Press<Self::Answer> {
        if let Some(field) = &mut self.say_field {
            match input {
                Asked::Key(stroke) => match field.press(stroke) {
                    Edit::Editing => {
                        self.sync_body();
                        return Press::Stay;
                    }
                    Edit::Answered(typed) => {
                        let choice = match &self.card.body {
                            CardBody::Choosing { choices, .. }
                            | CardBody::Saying { choices, .. } => choices.at,
                            CardBody::Round(_) => 0,
                        };
                        return Press::Answer(CardAnswer {
                            choice,
                            note: Some(typed.value),
                        });
                    }
                    Edit::Declined => {
                        let choices = match &self.card.body {
                            CardBody::Saying { choices, .. } => choices.clone(),
                            _ => Choices::default(),
                        };
                        self.say_field = None;
                        self.card.body = CardBody::Choosing {
                            choices,
                            then: None,
                        };
                        return Press::Stay;
                    }
                    Edit::Interrupted => return Press::Interrupt,
                },
                Asked::Paste(text) => {
                    field.paste(&text);
                    self.sync_body();
                    return Press::Stay;
                }
                Asked::Edit {
                    value, selection, ..
                } => {
                    field.set(value, selection);
                    self.sync_body();
                    return Press::Stay;
                }
                _ => return Press::Stay,
            }
        }

        let choices_len = match &self.card.body {
            CardBody::Choosing { choices, .. } => choices.rows.len(),
            _ => 0,
        };
        match input {
            Asked::Key(Stroke::Up | Stroke::BackTab) if choices_len > 0 => {
                if let CardBody::Choosing { choices, .. } = &mut self.card.body {
                    choices.at = (choices.at + choices_len - 1) % choices_len;
                }
                Press::Stay
            }
            Asked::Key(Stroke::Down | Stroke::Tab) if choices_len > 0 => {
                if let CardBody::Choosing { choices, .. } = &mut self.card.body {
                    choices.at = (choices.at + 1) % choices_len;
                }
                Press::Stay
            }
            Asked::Key(Stroke::Enter) if choices_len > 0 => {
                let choice = match &self.card.body {
                    CardBody::Choosing { choices, .. } => choices.at,
                    _ => 0,
                };
                Press::Answer(CardAnswer { choice, note: None })
            }
            Asked::Key(Stroke::Decline) => Press::Decline,
            Asked::Key(Stroke::Interrupt) => Press::Interrupt,
            Asked::Pick(id) => {
                if let Some(idx) = id
                    .as_str()
                    .rsplit('/')
                    .next()
                    .and_then(|s| s.strip_prefix("opt-"))
                    .and_then(|n| n.parse::<usize>().ok())
                    && idx < choices_len
                {
                    if let CardBody::Choosing { choices, .. } = &mut self.card.body {
                        choices.at = idx;
                    }
                    return Press::Answer(CardAnswer {
                        choice: idx,
                        note: None,
                    });
                }
                Press::Stay
            }
            _ => Press::Stay,
        }
    }

    fn doc(&self) -> Doc {
        Doc::new().with(self.card.clone())
    }

    fn focus(&self) -> Option<PartId> {
        if self.say_field.is_some() {
            Some(PartId::new("p0/say"))
        } else {
            Some(PartId::new("p0/choices"))
        }
    }
}
