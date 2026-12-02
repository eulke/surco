//! Synchronous inline interactive prompts and live terminal regions.
//!
//! Built on [`crossterm`], [`surco_core::prompt`], and [`crate::surface::Terminal`],
//! this module drives inline prompts without taking over the alternate screen
//! (except when explicitly entering [`DecidingPrompt`]'s workspace desk), and
//! guarantees terminal restoration on normal return, `Ctrl-C`, `Drop`, and panic.

use std::fmt;

use surco_core::components::Noted;
use surco_core::{Line, Look, Theme};

use crate::paint::PaintExt;

pub mod card;
pub mod choice;
pub mod desk;
pub mod form;
pub mod host;
pub mod input;
pub mod keys;
pub mod live;
pub mod place;
pub mod round;
pub mod session;
pub mod survey;

pub use card::{
    CardAction, CardOutcome, CardPrompt, DiffAction, DiffDecision, DiffFix, DiffReviewer,
    prompt_card, prompt_diff_review,
};
pub use choice::{
    ChoiceItem, ChoiceListPrompt, MultiSelectPrompt, prompt_choice, prompt_multi_select,
};
pub use desk::{
    DESK_COLUMNS, DESK_ROWS, DecidingPrompt, DeskExit, DeskPrompt, DeskStop, ScrollState,
    prompt_deciding, prompt_desk,
};
pub use form::{FormAnswers, FormField, FormFieldAnswer, FormPrompt, prompt_form};
pub use host::{CrosstermHost, HostEvent, MockHost, PromptHost, TerminalGuard, restore_terminal};
pub use input::{TypedInput, ask_line, prompt_input};
pub use keys::{key_to_stroke, pasted_strokes, to_stroke};
pub use live::LiveRegion;
pub use place::Place;
pub use round::{RoundKind, RoundPrompt, RoundStep, SettledRound, prompt_round};
pub use session::hold;
pub use survey::{SurveyAnswers, SurveyItem, SurveyPrompt, prompt_survey};

/// Why an interactive prompt ended without returning a value.
#[derive(Debug)]
pub enum NoAnswer {
    /// The user dismissed the prompt (for example by pressing `Esc`).
    Declined,
    /// The session was interrupted (for example via `Ctrl-C` or a stop signal).
    Interrupted,
    /// Terminal input or output failed with an I/O error.
    Unreadable(std::io::Error),
    /// The prompt configuration or host state failed with a descriptive message.
    Failed(String),
}

impl NoAnswer {
    /// Returns `true` when the prompt was dismissed with [`NoAnswer::Declined`].
    #[must_use]
    pub const fn is_declined(&self) -> bool {
        matches!(self, Self::Declined)
    }

    /// Returns `true` when the prompt was cancelled via [`NoAnswer::Interrupted`].
    #[must_use]
    pub const fn is_interrupted(&self) -> bool {
        matches!(self, Self::Interrupted)
    }
}

impl fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Declined => f.write_str("prompt declined"),
            Self::Interrupted => f.write_str("prompt interrupted"),
            Self::Unreadable(err) => write!(f, "terminal unreadable: {err}"),
            Self::Failed(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for NoAnswer {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unreadable(err) => Some(err),
            Self::Declined | Self::Interrupted | Self::Failed(_) => None,
        }
    }
}

impl From<std::io::Error> for NoAnswer {
    fn from(err: std::io::Error) -> Self {
        if err.kind() == std::io::ErrorKind::Interrupted {
            Self::Interrupted
        } else {
            Self::Unreadable(err)
        }
    }
}

/// Outcome of running an interactive prompt to completion or cancellation.
pub type Answered<T> = Result<T, NoAnswer>;

/// Legend label describing what pressing `Esc` does on a prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum EscapeAction {
    /// Caller-supplied static legend text (for example `"leave it for later"`).
    Custom(&'static str),
    /// Keeps the detected default value (`"keep the detected default"`).
    KeepsDefault,
    /// Keeps the prior value unchanged (`"keep it as it was"`).
    KeepsAsIs,
    /// Picks the first available option (`"take the first"`).
    TakesFirst,
    /// Returns to the previous view (`"go back"`).
    GoesBack,
    /// Cancels the current prompt (`"cancel"`).
    #[default]
    Cancel,
}

impl EscapeAction {
    /// Returns the human-readable legend phrase for this escape behavior.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Custom(label) => label,
            Self::KeepsDefault => "keep the detected default",
            Self::KeepsAsIs => "keep it as it was",
            Self::TakesFirst => "take the first",
            Self::GoesBack => "go back",
            Self::Cancel => "cancel",
        }
    }
}

/// Paints `line` using `look` and an optional explicit `theme`.
pub(crate) fn paint_line(line: &Line, look: &Look, theme: Option<&Theme>) -> String {
    match theme {
        Some(theme) => look.paint.line_with_theme(theme, line),
        None => look.paint.line(line),
    }
}

/// Emits a [`Noted`] outcome line to `host`'s scrollback using `look`.
pub fn emit_noted<H: PromptHost + ?Sized>(
    host: &mut H,
    noted: &Noted,
    look: &Look,
) -> std::io::Result<()> {
    let line = noted.said(look.glyphs).cut(look.width.cells(), look.glyphs);
    let rendered = paint_line(&line, look, host.theme());
    host.emit_line(&rendered)
}

/// Emits each [`Line`] in `lines` to `host`'s scrollback using `look`.
pub fn emit_lines<H: PromptHost + ?Sized>(
    host: &mut H,
    lines: &[Line],
    look: &Look,
) -> std::io::Result<()> {
    let theme = host.theme().cloned();
    for line in lines {
        let rendered = paint_line(line, look, theme.as_ref());
        host.emit_line(&rendered)?;
    }
    Ok(())
}
