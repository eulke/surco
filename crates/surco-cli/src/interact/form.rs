//! Multi-field configuration form prompt over [`surco_core::components::Form`].

use std::fmt;

use surco_core::components::{
    ChoiceRow, Choices, Form, FormFoot, FormRow, FormValue, Noted, TypedRow, WordChoice,
};
use surco_core::{Answerable, Block, Edit, Line, Look, Mark, Press, Stroke, Typed, TypedLine};

use super::choice::ChoiceItem;
use super::host::PromptHost;
use super::session::hold;
use super::{Answered, emit_noted};

type FieldValidator = Box<dyn Fn(&str) -> Result<(), String>>;

/// One configurable field in a [`FormPrompt`].
pub enum FormField {
    /// Single-line text input field.
    Typed {
        /// Stable field identifier returned in [`FormAnswers`].
        id: String,
        /// Display label above the field.
        label: Option<Line>,
        /// Live editing buffer.
        line: TypedLine,
        /// Faint example shown when empty.
        placeholder: Option<String>,
        /// Optional helper text beneath the field.
        description: Option<String>,
        /// Optional validator run on `Enter`.
        validator: Option<FieldValidator>,
        /// Current validation refusal message.
        refusal: Option<String>,
    },
    /// Vertical list selector field.
    Listed {
        /// Stable field identifier returned in [`FormAnswers`].
        id: String,
        /// Display label above the list.
        label: Option<Line>,
        /// Selectable items.
        items: Vec<ChoiceItem<String>>,
        /// Highlighted index.
        at: usize,
        /// Optional helper text beneath the list.
        description: Option<String>,
        /// Current validation refusal message.
        refusal: Option<String>,
    },
    /// Horizontal inline word selector field.
    Words {
        /// Stable field identifier returned in [`FormAnswers`].
        id: String,
        /// Display label above the selector.
        label: Option<Line>,
        /// Available words.
        words: Vec<String>,
        /// Selected index.
        chosen: usize,
        /// Optional helper text beneath the selector.
        description: Option<String>,
        /// Current validation refusal message.
        refusal: Option<String>,
    },
}

impl fmt::Debug for FormField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Typed {
                id,
                label,
                line,
                placeholder,
                description,
                validator,
                refusal,
            } => f
                .debug_struct("FormField::Typed")
                .field("id", id)
                .field("label", label)
                .field("line", line)
                .field("placeholder", placeholder)
                .field("description", description)
                .field("has_validator", &validator.is_some())
                .field("refusal", refusal)
                .finish(),
            Self::Listed {
                id,
                label,
                items,
                at,
                description,
                refusal,
            } => f
                .debug_struct("FormField::Listed")
                .field("id", id)
                .field("label", label)
                .field("items", items)
                .field("at", at)
                .field("description", description)
                .field("refusal", refusal)
                .finish(),
            Self::Words {
                id,
                label,
                words,
                chosen,
                description,
                refusal,
            } => f
                .debug_struct("FormField::Words")
                .field("id", id)
                .field("label", label)
                .field("words", words)
                .field("chosen", chosen)
                .field("description", description)
                .field("refusal", refusal)
                .finish(),
        }
    }
}

impl FormField {
    /// Creates a typed text field with `id` and optional `label`.
    #[must_use]
    pub fn typed(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self::Typed {
            id: id.into(),
            label: Some(Line::new().plain(label)),
            line: TypedLine::default(),
            placeholder: None,
            description: None,
            validator: None,
            refusal: None,
        }
    }

    /// Creates a listed choice field with `id`, `label`, and `items`.
    #[must_use]
    pub fn listed(
        id: impl Into<String>,
        label: impl Into<String>,
        items: impl IntoIterator<Item = ChoiceItem<String>>,
    ) -> Self {
        Self::Listed {
            id: id.into(),
            label: Some(Line::new().plain(label)),
            items: items.into_iter().collect(),
            at: 0,
            description: None,
            refusal: None,
        }
    }

    /// Creates a horizontal word-choice field with `id`, `label`, and `words`.
    #[must_use]
    pub fn words(
        id: impl Into<String>,
        label: impl Into<String>,
        words: impl IntoIterator<Item = String>,
    ) -> Self {
        Self::Words {
            id: id.into(),
            label: Some(Line::new().plain(label)),
            words: words.into_iter().collect(),
            chosen: 0,
            description: None,
            refusal: None,
        }
    }

    /// Sets initial text on a [`FormField::Typed`] field.
    #[must_use]
    pub fn initial(mut self, text: &str) -> Self {
        if let Self::Typed { line, .. } = &mut self {
            *line = TypedLine::holding(text);
        }
        self
    }

    /// Sets placeholder text on a [`FormField::Typed`] field.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        if let Self::Typed { placeholder, .. } = &mut self {
            *placeholder = Some(text.into());
        }
        self
    }

    /// Sets a helper description on any field variant.
    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        match &mut self {
            Self::Typed { description, .. }
            | Self::Listed { description, .. }
            | Self::Words { description, .. } => *description = Some(text),
        }
        self
    }

    /// Sets a validation callback on a [`FormField::Typed`] field.
    #[must_use]
    pub fn validator(mut self, f: impl Fn(&str) -> Result<(), String> + 'static) -> Self {
        if let Self::Typed { validator, .. } = &mut self {
            *validator = Some(Box::new(f));
        }
        self
    }

    fn is_typed(&self) -> bool {
        matches!(self, Self::Typed { .. })
    }

    fn validate(&mut self) -> bool {
        match self {
            Self::Typed {
                line,
                validator,
                refusal,
                ..
            } => {
                let typed = line.answer();
                if let Some(check) = validator
                    && let Err(msg) = check(&typed.value)
                {
                    *refusal = Some(msg);
                    return false;
                }
                *refusal = None;
                true
            }
            Self::Listed { items, refusal, .. } => {
                if items.is_empty() {
                    *refusal = Some("no options available".to_string());
                    return false;
                }
                *refusal = None;
                true
            }
            Self::Words { words, refusal, .. } => {
                if words.is_empty() {
                    *refusal = Some("no options available".to_string());
                    return false;
                }
                *refusal = None;
                true
            }
        }
    }

    fn answer(&self) -> (String, FormFieldAnswer) {
        match self {
            Self::Typed { id, line, .. } => (id.clone(), FormFieldAnswer::Typed(line.answer())),
            Self::Listed { id, items, at, .. } => {
                let value = items
                    .get((*at).min(items.len().saturating_sub(1)))
                    .map(|item| item.value.clone())
                    .unwrap_or_default();
                (id.clone(), FormFieldAnswer::Listed(value))
            }
            Self::Words {
                id, words, chosen, ..
            } => {
                let value = words
                    .get((*chosen).min(words.len().saturating_sub(1)))
                    .cloned()
                    .unwrap_or_default();
                (id.clone(), FormFieldAnswer::Words(value))
            }
        }
    }

    fn to_form_row(&self, focused: bool) -> FormRow {
        let (label, value, description, refusal) = match self {
            Self::Typed {
                label,
                line,
                placeholder,
                description,
                refusal,
                ..
            } => (
                label.clone(),
                FormValue::Typed {
                    typed: TypedRow::from_line("> ", line),
                    placeholder: placeholder.clone(),
                },
                description.clone(),
                refusal.clone(),
            ),
            Self::Listed {
                label,
                items,
                at,
                description,
                refusal,
                ..
            } => {
                let rows = items.iter().map(|item| {
                    let mut row = ChoiceRow::new(item.name.as_str());
                    if let Some(said) = &item.label {
                        row = row.said(said.as_str());
                    }
                    if let Some(cost) = &item.cost {
                        row = row.cost(cost.as_str());
                    }
                    if let Some(key) = &item.key {
                        row = row.key(key.as_str());
                    }
                    row
                });
                let clamped = (*at).min(items.len().saturating_sub(1));
                (
                    label.clone(),
                    FormValue::Listed(Choices::new(rows).at(clamped)),
                    description.clone(),
                    refusal.clone(),
                )
            }
            Self::Words {
                label,
                words,
                chosen,
                description,
                refusal,
                ..
            } => (
                label.clone(),
                FormValue::Words(
                    WordChoice::new(words.iter().cloned())
                        .chosen(*chosen)
                        .focused(focused),
                ),
                description.clone(),
                refusal.clone(),
            ),
        };
        let mut row = FormRow::new(value);
        if let Some(label) = label {
            row = row.label(label);
        }
        if let Some(desc) = description {
            row = row.description(desc);
        }
        if let Some(refusal) = refusal {
            row = row.refusal(refusal);
        }
        row
    }
}

/// Answer produced for a single [`FormField`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormFieldAnswer {
    /// Answer from a [`FormField::Typed`] field.
    Typed(Typed),
    /// Value from a [`FormField::Listed`] field.
    Listed(String),
    /// Selected word from a [`FormField::Words`] field.
    Words(String),
}

/// Collected answers from a submitted [`FormPrompt`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormAnswers {
    /// Ordered `(id, answer)` pairs matching the form's fields.
    pub fields: Vec<(String, FormFieldAnswer)>,
}

impl FormAnswers {
    /// Looks up the answer for field `id`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&FormFieldAnswer> {
        self.fields.iter().find_map(|(k, v)| (k == id).then_some(v))
    }

    /// Returns the string value for field `id` regardless of field kind.
    #[must_use]
    pub fn value_of(&self, id: &str) -> Option<&str> {
        match self.get(id)? {
            FormFieldAnswer::Typed(t) => Some(t.value.as_str()),
            FormFieldAnswer::Listed(s) | FormFieldAnswer::Words(s) => Some(s.as_str()),
        }
    }
}

/// Interactive multi-field configuration form supporting `Tab`/`Shift-Tab` field
/// switching, per-field editing, and `Enter` submission with validation.
#[derive(Debug)]
pub struct FormPrompt {
    asked: Option<Line>,
    hint: Option<String>,
    fields: Vec<FormField>,
    focus: usize,
    foot: Option<FormFoot>,
    emit_noted: bool,
}

impl FormPrompt {
    /// Creates a form containing `fields`.
    #[must_use]
    pub fn new(fields: impl IntoIterator<Item = FormField>) -> Self {
        Self {
            asked: None,
            hint: None,
            fields: fields.into_iter().collect(),
            focus: 0,
            foot: None,
            emit_noted: true,
        }
    }

    /// Sets the form-level prompt line shown above the first field.
    #[must_use]
    pub fn asked(mut self, asked: Line) -> Self {
        self.asked = Some(asked);
        self
    }

    /// Sets the form-level hint displayed beneath the first field.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Attaches a preview [`FormFoot`] summary.
    #[must_use]
    pub fn foot(mut self, foot: FormFoot) -> Self {
        self.foot = Some(foot);
        self
    }

    /// Controls whether [`prompt_form`] emits a [`Noted`] scrollback line.
    #[must_use]
    pub const fn emit_noted(mut self, emit: bool) -> Self {
        self.emit_noted = emit;
        self
    }

    /// Returns the focused field index.
    #[must_use]
    pub const fn focus(&self) -> usize {
        self.focus
    }
}

impl Answerable for FormPrompt {
    type Answer = FormAnswers;

    fn press(&mut self, stroke: Stroke) -> Press<Self::Answer> {
        let len = self.fields.len();
        match stroke {
            Stroke::Decline => return Press::Decline,
            Stroke::Interrupt => return Press::Interrupt,
            Stroke::Tab => {
                if len > 1 {
                    self.focus = (self.focus + 1) % len;
                    return Press::Moved;
                }
                return Press::Stay;
            }
            Stroke::BackTab => {
                if len > 1 {
                    self.focus = if self.focus == 0 {
                        len - 1
                    } else {
                        self.focus - 1
                    };
                    return Press::Moved;
                }
                return Press::Stay;
            }
            Stroke::Enter => {
                let mut first_invalid = None;
                for (idx, field) in self.fields.iter_mut().enumerate() {
                    if !field.validate() && first_invalid.is_none() {
                        first_invalid = Some(idx);
                    }
                }
                if let Some(idx) = first_invalid {
                    self.focus = idx;
                    return Press::Stay;
                }
                let answers = FormAnswers {
                    fields: self.fields.iter().map(FormField::answer).collect(),
                };
                return Press::Answer(answers);
            }
            _ => {}
        }

        let Some(field) = self.fields.get_mut(self.focus) else {
            return Press::Stay;
        };
        match field {
            FormField::Typed { line, refusal, .. } => {
                if stroke.types() || matches!(stroke, Stroke::Backspace | Stroke::Delete) {
                    *refusal = None;
                }
                match line.apply(stroke) {
                    Edit::Editing => Press::Stay,
                    Edit::Declined => Press::Decline,
                    Edit::Interrupted => Press::Interrupt,
                    Edit::Answered(_) => Press::Stay,
                }
            }
            FormField::Listed {
                items, at, refusal, ..
            } => {
                let count = items.len();
                if count > 0 {
                    match stroke {
                        Stroke::Up => {
                            *at = if *at == 0 { count - 1 } else { *at - 1 };
                            *refusal = None;
                        }
                        Stroke::Down => {
                            *at = (*at + 1) % count;
                            *refusal = None;
                        }
                        _ => {}
                    }
                }
                Press::Stay
            }
            FormField::Words {
                words,
                chosen,
                refusal,
                ..
            } => {
                let count = words.len();
                if count > 0 {
                    match stroke {
                        Stroke::Left => {
                            *chosen = if *chosen == 0 { count - 1 } else { *chosen - 1 };
                            *refusal = None;
                        }
                        Stroke::Right => {
                            *chosen = (*chosen + 1) % count;
                            *refusal = None;
                        }
                        _ => {}
                    }
                }
                Press::Stay
            }
        }
    }

    fn typing(&self) -> bool {
        self.fields.get(self.focus).is_some_and(FormField::is_typed)
    }

    fn block(&self, _look: &Look) -> Block {
        let mut form = Form::new();
        if let Some(asked) = &self.asked {
            form = form.asked(asked.clone());
        }
        if let Some(hint) = &self.hint {
            form = form.hint(hint.as_str());
        }
        for (idx, field) in self.fields.iter().enumerate() {
            form = form.row(field.to_form_row(idx == self.focus));
        }
        if !self.fields.is_empty() {
            form = form.focus(self.focus.min(self.fields.len() - 1));
        }
        if let Some(foot) = &self.foot {
            form = form.foot(foot.clone());
        }
        Block::Form(form)
    }
}

/// Runs `prompt` synchronously on `host`, emitting a [`Noted`] scrollback line
/// on submission when enabled.
pub fn prompt_form<H: PromptHost + ?Sized>(
    host: &mut H,
    mut prompt: FormPrompt,
) -> Answered<FormAnswers> {
    let emit = prompt.emit_noted;
    let answers = hold(host, &mut prompt)?;
    if emit {
        let (columns, _) = host.size()?;
        let look = host.look(columns);
        let summary = format!("confirmed {} field(s)", answers.fields.len());
        emit_noted(host, &Noted::new(Mark::Done, summary), &look)?;
    }
    Ok(answers)
}
