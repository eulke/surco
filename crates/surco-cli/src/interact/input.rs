//! Single-line typed input prompt over [`TypedAnswer`].

use std::fmt;

use surco_core::components::{Noted, TypedAnswer, TypedRow};
use surco_core::{
    Answerable, Block, Edit, Line, Look, Mark, Press, Stroke, Tone, Typed, TypedLine,
};

use super::host::PromptHost;
use super::session::hold;
use super::{Answered, NoAnswer, emit_lines, emit_noted};

const FOLDED_NOTICE: &str = "line breaks were folded into spaces";

type Validator = Box<dyn Fn(&str) -> Result<(), String>>;

/// Interactive single-line text input prompt with optional default,
/// placeholder, hint, and validation.
pub struct TypedInput {
    asked: Line,
    line: TypedLine,
    placeholder: Option<String>,
    hint: Option<String>,
    default_kept: Option<String>,
    validator: Option<Validator>,
    refused: Option<String>,
    prompt_prefix: String,
    emit_noted: bool,
}

impl fmt::Debug for TypedInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TypedInput")
            .field("asked", &self.asked)
            .field("line", &self.line)
            .field("placeholder", &self.placeholder)
            .field("hint", &self.hint)
            .field("default_kept", &self.default_kept)
            .field("has_validator", &self.validator.is_some())
            .field("refused", &self.refused)
            .field("prompt_prefix", &self.prompt_prefix)
            .field("emit_noted", &self.emit_noted)
            .finish()
    }
}

impl TypedInput {
    /// Creates a typed input prompt asking `asked`.
    #[must_use]
    pub fn new(asked: Line) -> Self {
        Self {
            asked,
            line: TypedLine::default(),
            placeholder: None,
            hint: None,
            default_kept: None,
            validator: None,
            refused: None,
            prompt_prefix: "> ".to_string(),
            emit_noted: true,
        }
    }

    /// Creates a typed input prompt with plain text question `asked`.
    #[must_use]
    pub fn asking(asked: impl Into<String>) -> Self {
        Self::new(Line::new().push(Tone::Strong, asked))
    }

    /// Pre-populates the input buffer with `initial` and moves the cursor to
    /// the end.
    #[must_use]
    pub fn initial(mut self, initial: &str) -> Self {
        self.line = TypedLine::holding(initial);
        self
    }

    /// Sets faint placeholder text shown when the field is empty.
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Sets muted helper text displayed below the input field.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Sets a fallback value returned when the user submits an empty line.
    #[must_use]
    pub fn default_kept(mut self, default: impl Into<String>) -> Self {
        self.default_kept = Some(default.into());
        self
    }

    /// Attaches a validation function run on `Enter`. Returning `Err(msg)`
    /// keeps the user in the field and displays `msg`.
    #[must_use]
    pub fn validator(mut self, validator: impl Fn(&str) -> Result<(), String> + 'static) -> Self {
        self.validator = Some(Box::new(validator));
        self
    }

    /// Sets the prefix before the typed text (defaults to `"> "`).
    #[must_use]
    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prompt_prefix = prefix.into();
        self
    }

    /// Controls whether [`prompt_input`] emits a scrollback summary on answer.
    #[must_use]
    pub const fn emit_noted(mut self, emit: bool) -> Self {
        self.emit_noted = emit;
        self
    }
}

impl Answerable for TypedInput {
    type Answer = Typed;

    fn press(&mut self, stroke: Stroke) -> Press<Self::Answer> {
        if stroke.types() || matches!(stroke, Stroke::Backspace | Stroke::Delete) {
            self.refused = None;
        }
        match self.line.apply(stroke) {
            Edit::Editing => Press::Stay,
            Edit::Declined => Press::Decline,
            Edit::Interrupted => Press::Interrupt,
            Edit::Answered(mut typed) => {
                if typed.value.is_empty()
                    && let Some(default) = &self.default_kept
                {
                    typed = Typed {
                        value: default.clone(),
                        line: default.clone(),
                        folded: false,
                    };
                }
                if let Some(validator) = &self.validator
                    && let Err(msg) = validator(&typed.value)
                {
                    self.refused = Some(msg);
                    return Press::Stay;
                }
                Press::Answer(typed)
            }
        }
    }

    fn typing(&self) -> bool {
        true
    }

    fn block(&self, look: &Look) -> Block {
        let mut answer = TypedAnswer::new(
            self.asked.clone(),
            TypedRow::from_line(&self.prompt_prefix, &self.line),
        );
        if let Some(placeholder) = &self.placeholder {
            answer = answer.placeholder(placeholder.as_str());
        }
        if let Some(refused) = &self.refused {
            answer = answer.hint(format!("{} {refused}", look.glyphs.mark(Mark::Failed)));
        } else if let Some(hint) = &self.hint {
            answer = answer.hint(hint.as_str());
        }
        Block::TypedAnswer(answer)
    }
}

/// Runs `input` synchronously on `host`, optionally emitting a scrollback
/// summary line on completion.
pub fn prompt_input<H: PromptHost + ?Sized>(
    host: &mut H,
    mut input: TypedInput,
) -> Answered<Typed> {
    let emit = input.emit_noted;
    let asked = input.asked.clone();
    let answer = hold(host, &mut input)?;
    if emit {
        let (columns, _) = host.size()?;
        let look = host.look(columns);
        let mut lines = Vec::new();
        if !asked.text().is_empty() {
            lines.push(asked);
        }
        let summary = if answer.value.is_empty() {
            Line::new().push(Tone::Muted, "> (empty)")
        } else {
            Line::new().plain("> ").push(Tone::Strong, &answer.value)
        };
        lines.push(summary);
        emit_lines(host, &lines, &look)?;
        if answer.folded {
            emit_noted(host, &Noted::new(Mark::Caution, FOLDED_NOTICE), &look)?;
        }
    }
    Ok(answer)
}

/// Convenience line prompt matching single-value CLI flows: returns `None` only
/// when interrupted, and falls back to `kept` when empty or declined.
pub fn ask_line<H: PromptHost + ?Sized>(
    host: &mut H,
    asked: Line,
    kept: Option<&str>,
) -> Option<String> {
    let mut input = TypedInput::new(asked.clone()).emit_noted(false);
    if let Some(default) = kept {
        input = input.default_kept(default);
    }
    let (columns, _) = host.size().unwrap_or((80, 24));
    let look = host.look(columns);
    let outcome = hold(host, &mut input);
    let (value, folded) = match outcome {
        Ok(typed) => (typed.value, typed.folded),
        Err(NoAnswer::Interrupted) => return None,
        Err(NoAnswer::Declined | NoAnswer::Unreadable(_) | NoAnswer::Failed(_)) => {
            (kept.unwrap_or_default().to_string(), false)
        }
    };
    let mut lines = Vec::new();
    if !asked.text().is_empty() {
        lines.push(asked);
    }
    if !value.is_empty() {
        lines.push(Line::new().plain("> ").push(Tone::Strong, &value));
    }
    let _ = emit_lines(host, &lines, &look);
    if folded {
        let _ = emit_noted(host, &Noted::new(Mark::Caution, FOLDED_NOTICE), &look);
    }
    Some(value)
}
