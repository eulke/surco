//! Multi-section interactive survey prompt over
//! [`surco_core::components::Survey`].

use surco_core::components::{
    Noted, Survey, SurveyList, SurveyRow, SurveyValue, TypedInPlace, TypedRow, WordChoice,
};
use surco_core::{Answerable, Block, Edit, Line, Look, Mark, Press, Stroke, Tone, TypedLine};

use super::host::PromptHost;
use super::session::hold;
use super::{Answered, EscapeAction, emit_noted};

/// Kind of value held by a [`SurveyItem`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SurveyItemKind {
    /// Static detected string value (read-only).
    Found(String),
    /// Editable text value opened inline with [`TypedInPlace`] on `Enter`.
    Editable {
        /// Current text value.
        value: String,
        /// Inline editor label.
        editor_label: String,
        /// Optional muted hint below the inline editor.
        hint: Option<String>,
    },
    /// Inline horizontal word selector toggled with `←`/`→`.
    Words(WordChoice),
    /// Static caller-composed styled [`Line`].
    Composed(Line),
}

/// One row in a [`SurveyPrompt`] section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurveyItem {
    /// Section heading this row belongs to.
    pub section: String,
    /// Stable item identifier returned in [`SurveyAnswers`].
    pub id: String,
    /// Leading status [`Mark`].
    pub mark: Mark,
    /// Row label.
    pub label: String,
    /// Row value or interactive control.
    pub kind: SurveyItemKind,
}

impl SurveyItem {
    /// Creates a read-only detected value row.
    #[must_use]
    pub fn found(
        section: impl Into<String>,
        id: impl Into<String>,
        mark: Mark,
        label: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        Self {
            section: section.into(),
            id: id.into(),
            mark,
            label: label.into(),
            kind: SurveyItemKind::Found(value.into()),
        }
    }

    /// Creates a row whose value can be edited inline via [`TypedInPlace`].
    #[must_use]
    pub fn editable(
        section: impl Into<String>,
        id: impl Into<String>,
        mark: Mark,
        label: impl Into<String>,
        value: impl Into<String>,
        editor_label: impl Into<String>,
    ) -> Self {
        Self {
            section: section.into(),
            id: id.into(),
            mark,
            label: label.into(),
            kind: SurveyItemKind::Editable {
                value: value.into(),
                editor_label: editor_label.into(),
                hint: None,
            },
        }
    }

    /// Attaches helper text to an editable survey row.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        if let SurveyItemKind::Editable { hint: slot, .. } = &mut self.kind {
            *slot = Some(hint.into());
        }
        self
    }

    /// Creates an inline horizontal [`WordChoice`] row.
    #[must_use]
    pub fn words(
        section: impl Into<String>,
        id: impl Into<String>,
        mark: Mark,
        label: impl Into<String>,
        words: WordChoice,
    ) -> Self {
        Self {
            section: section.into(),
            id: id.into(),
            mark,
            label: label.into(),
            kind: SurveyItemKind::Words(words),
        }
    }

    /// Creates a static composed [`Line`] row.
    #[must_use]
    pub fn composed(
        section: impl Into<String>,
        id: impl Into<String>,
        mark: Mark,
        label: impl Into<String>,
        line: Line,
    ) -> Self {
        Self {
            section: section.into(),
            id: id.into(),
            mark,
            label: label.into(),
            kind: SurveyItemKind::Composed(line),
        }
    }
}

/// Confirmed values produced by a [`SurveyPrompt`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SurveyAnswers {
    /// Ordered `(id, value)` pairs for every item in the survey.
    pub items: Vec<(String, String)>,
}

impl SurveyAnswers {
    /// Returns the final string value for item `id`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&str> {
        self.items
            .iter()
            .find_map(|(k, v)| (k == id).then_some(v.as_str()))
    }
}

/// Interactive multi-section survey supporting row navigation, inline
/// [`WordChoice`] toggling (`←`/`→`), and inline [`TypedInPlace`] editing.
#[derive(Debug, Clone)]
pub struct SurveyPrompt {
    said: Option<Line>,
    items: Vec<SurveyItem>,
    foot_label: String,
    pointer: usize,
    editing: Option<TypedLine>,
    escape: EscapeAction,
    emit_noted: bool,
}

impl SurveyPrompt {
    /// Creates a survey over `items`.
    #[must_use]
    pub fn new(items: impl IntoIterator<Item = SurveyItem>) -> Self {
        let items: Vec<SurveyItem> = items.into_iter().collect();
        let pointer = items.len();
        Self {
            said: None,
            items,
            foot_label: "confirm".to_string(),
            pointer,
            editing: None,
            escape: EscapeAction::Cancel,
            emit_noted: true,
        }
    }

    /// Sets the intro line displayed above the survey sections.
    #[must_use]
    pub fn said(mut self, said: Line) -> Self {
        self.said = Some(said);
        self
    }

    /// Sets the confirm footer action label (defaults to `"confirm"`).
    #[must_use]
    pub fn foot_label(mut self, label: impl Into<String>) -> Self {
        self.foot_label = label.into();
        self
    }

    /// Moves initial focus to row `index` (or `items.len()` for the confirm
    /// footer).
    #[must_use]
    pub fn pointing_at(mut self, index: usize) -> Self {
        self.pointer = index.min(self.items.len());
        self
    }

    /// Sets the escape key legend meaning.
    #[must_use]
    pub const fn escape(mut self, escape: EscapeAction) -> Self {
        self.escape = escape;
        self
    }

    /// Controls whether [`prompt_survey`] emits a [`Noted`] scrollback line.
    #[must_use]
    pub const fn emit_noted(mut self, emit: bool) -> Self {
        self.emit_noted = emit;
        self
    }

    fn collect_answers(&self) -> SurveyAnswers {
        let items = self
            .items
            .iter()
            .map(|item| {
                let val = match &item.kind {
                    SurveyItemKind::Found(v) => v.clone(),
                    SurveyItemKind::Editable { value, .. } => value.clone(),
                    SurveyItemKind::Words(w) => {
                        w.words.get(w.chosen_word()).cloned().unwrap_or_default()
                    }
                    SurveyItemKind::Composed(line) => line.text(),
                };
                (item.id.clone(), val)
            })
            .collect();
        SurveyAnswers { items }
    }
}

impl Answerable for SurveyPrompt {
    type Answer = SurveyAnswers;

    fn press(&mut self, stroke: Stroke) -> Press<Self::Answer> {
        if let Some(line) = &mut self.editing {
            return match line.apply(stroke) {
                Edit::Editing => Press::Stay,
                Edit::Declined => {
                    self.editing = None;
                    Press::Stay
                }
                Edit::Interrupted => Press::Interrupt,
                Edit::Answered(typed) => {
                    if let Some(item) = self.items.get_mut(self.pointer)
                        && let SurveyItemKind::Editable { value, .. } = &mut item.kind
                    {
                        *value = typed.value;
                    }
                    self.editing = None;
                    Press::Stay
                }
            };
        }

        let stop_count = self.items.len() + 1;
        match stroke {
            Stroke::Up | Stroke::BackTab | Stroke::Insert('k' | 'K') => {
                self.pointer = if self.pointer == 0 {
                    stop_count - 1
                } else {
                    self.pointer - 1
                };
                Press::Stay
            }
            Stroke::Down | Stroke::Tab | Stroke::Insert('j' | 'J') => {
                self.pointer = (self.pointer + 1) % stop_count;
                Press::Stay
            }
            Stroke::Left => {
                if let Some(item) = self.items.get_mut(self.pointer)
                    && let SurveyItemKind::Words(choice) = &mut item.kind
                    && !choice.words.is_empty()
                {
                    let len = choice.words.len();
                    choice.chosen = if choice.chosen == 0 {
                        len - 1
                    } else {
                        choice.chosen - 1
                    };
                }
                Press::Stay
            }
            Stroke::Right => {
                if let Some(item) = self.items.get_mut(self.pointer)
                    && let SurveyItemKind::Words(choice) = &mut item.kind
                    && !choice.words.is_empty()
                {
                    choice.chosen = (choice.chosen + 1) % choice.words.len();
                }
                Press::Stay
            }
            Stroke::Enter => {
                if self.pointer == self.items.len() {
                    return Press::Answer(self.collect_answers());
                }
                if let Some(item) = self.items.get(self.pointer)
                    && let SurveyItemKind::Editable { value, .. } = &item.kind
                {
                    self.editing = Some(TypedLine::holding(value));
                    return Press::Stay;
                }
                Press::Answer(self.collect_answers())
            }
            Stroke::Decline => Press::Decline,
            Stroke::Interrupt => Press::Interrupt,
            _ => Press::Stay,
        }
    }

    fn typing(&self) -> bool {
        self.editing.is_some()
    }

    fn block(&self, look: &Look) -> Block {
        let on_foot = self.pointer == self.items.len();
        let foot = Line::pointed(on_foot, look.glyphs)
            .push(
                if on_foot { Tone::Strong } else { Tone::Plain },
                self.foot_label.as_str(),
            )
            .push(
                Tone::Muted,
                format!("{}esc {}", look.glyphs.spaced_sep(), self.escape.label()),
            );

        let mut survey = Survey::new(foot);
        if let Some(said) = &self.said {
            survey = survey.said(said.clone());
        }

        let mut sections: Vec<SurveyList> = Vec::new();
        for (idx, item) in self.items.iter().enumerate() {
            let pointed = idx == self.pointer;
            let value = match &item.kind {
                SurveyItemKind::Found(v) => SurveyValue::Found(v.clone()),
                SurveyItemKind::Editable { value, .. } => SurveyValue::Found(value.clone()),
                SurveyItemKind::Words(choice) => {
                    SurveyValue::Chosen(choice.clone().focused(pointed))
                }
                SurveyItemKind::Composed(line) => SurveyValue::Composed(line.clone()),
            };
            let mut row = SurveyRow::new(item.mark, item.label.as_str(), value).pointed(pointed);
            if pointed
                && let (
                    Some(typed_line),
                    SurveyItemKind::Editable {
                        editor_label, hint, ..
                    },
                ) = (&self.editing, &item.kind)
            {
                let mut in_place = TypedInPlace::new(
                    editor_label.as_str(),
                    TypedRow::from_line("", typed_line),
                    32,
                )
                .focused(true);
                if let Some(hint_text) = hint {
                    in_place = in_place.hint(hint_text.as_str());
                }
                row = row.typed(in_place);
            }

            if let Some(existing) = sections.iter_mut().find(|s| s.heading == item.section) {
                existing.rows.push(row);
            } else {
                sections.push(SurveyList::new(item.section.as_str()).row(row));
            }
        }

        for list in sections {
            survey = survey.list(list);
        }

        Block::Survey(survey)
    }
}

/// Runs `prompt` synchronously on `host`, emitting a [`Noted`] scrollback line
/// on confirmation when enabled.
pub fn prompt_survey<H: PromptHost + ?Sized>(
    host: &mut H,
    mut prompt: SurveyPrompt,
) -> Answered<SurveyAnswers> {
    let emit = prompt.emit_noted;
    let answers = hold(host, &mut prompt)?;
    if emit {
        let (columns, _) = host.size()?;
        let look = host.look(columns);
        emit_noted(
            host,
            &Noted::new(
                Mark::Done,
                format!("confirmed {} item(s)", answers.items.len()),
            ),
            &look,
        )?;
    }
    Ok(answers)
}
