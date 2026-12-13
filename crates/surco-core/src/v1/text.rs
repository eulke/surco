//! Rich inline text runs, semantic text highlights, heading hierarchy,
//! grapheme-aligned text selection, and code diff line roles.

use surco_tokens::v2::{Syntax, Tone};

pub use crate::doc::{Depth, ParseDepthError};
pub use crate::v1::link::{Link, Target};

/// Background highlight fill for an inline [`TextRun`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextFill {
    /// Active selection highlight (`controls.selected`).
    Selected,
    /// Subtle surface wash (`surfaces.subtle`).
    Subtle,
    /// Soft tint wash for a semantic [`Tone`].
    Tone(Tone),
    /// Inline diff addition highlight (`diff.added_emphasis`).
    DiffAdded,
    /// Inline diff removal highlight (`diff.removed_emphasis`).
    DiffRemoved,
}

/// Inline word-level diff marker carried on a [`TextRun`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiffMark {
    Added,
    Removed,
}

/// Line wrapping policy for [`crate::v1::Node::Text`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum WrapMode {
    /// Wrap across multiple lines at word boundaries.
    #[default]
    Wrap,
    /// Never wrap onto additional lines.
    NoWrap,
    /// Stay on a single line and clip overflow with an ellipsis.
    Truncate,
}

/// Explicit semantic heading rank (`H1`..`H6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeadingLevel {
    H1 = 1,
    H2 = 2,
    H3 = 3,
    H4 = 4,
    H5 = 5,
    H6 = 6,
}

impl HeadingLevel {
    /// Converts a numeric rank `1..=6` (clamping values outside that range).
    #[must_use]
    pub const fn from_u8(level: u8) -> Self {
        match level {
            0 | 1 => Self::H1,
            2 => Self::H2,
            3 => Self::H3,
            4 => Self::H4,
            5 => Self::H5,
            _ => Self::H6,
        }
    }

    /// Returns the numeric rank `1..=6`.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Advances one heading level deeper, saturating at [`HeadingLevel::H6`].
    #[must_use]
    pub const fn deeper(self) -> Self {
        Self::from_u8(self.as_u8().saturating_add(1))
    }
}

/// Semantic role of one line in [`crate::v1::Node::CodeBlock`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum CodeLineRole {
    #[default]
    Context,
    Added,
    Removed,
    Folded,
}

/// Byte-offset selection inside a UTF-8 text input buffer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TextSelection {
    pub anchor: usize,
    pub head: usize,
}

impl TextSelection {
    /// Creates a collapsed caret selection at byte offset `offset`.
    #[must_use]
    pub const fn collapsed(offset: usize) -> Self {
        Self {
            anchor: offset,
            head: offset,
        }
    }

    /// Creates a range selection from `anchor` to `head`.
    #[must_use]
    pub const fn range(anchor: usize, head: usize) -> Self {
        Self { anchor, head }
    }

    /// Returns `true` when `anchor == head`.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.anchor == self.head
    }

    /// Returns `(start, end)` with `start <= end`.
    #[must_use]
    pub const fn ordered(self) -> (usize, usize) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }
}

/// One styled inline text segment inside [`RichText`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextRun {
    pub text: String,
    pub tone: Tone,
    pub bg: Option<TextFill>,
    pub syntax: Option<Syntax>,
    pub emphasis: bool,
    pub strong: bool,
    pub code: bool,
    pub strikethrough: bool,
    pub diff_mark: Option<DiffMark>,
    pub link: Option<Link>,
}

impl TextRun {
    /// Creates a plain unstyled text run.
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone: Tone::Default,
            bg: None,
            syntax: None,
            emphasis: false,
            strong: false,
            code: false,
            strikethrough: false,
            diff_mark: None,
            link: None,
        }
    }

    /// Sets the semantic [`Tone`].
    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Sets an inline background highlight fill.
    #[must_use]
    pub const fn bg(mut self, bg: TextFill) -> Self {
        self.bg = Some(bg);
        self
    }

    /// Sets a lexical [`Syntax`] highlight role.
    #[must_use]
    pub const fn syntax(mut self, syntax: Syntax) -> Self {
        self.syntax = Some(syntax);
        self
    }

    /// Marks the run as italic / emphasized.
    #[must_use]
    pub const fn emphasis(mut self) -> Self {
        self.emphasis = true;
        self
    }

    /// Marks the run as bold / strong.
    #[must_use]
    pub const fn strong(mut self) -> Self {
        self.strong = true;
        self
    }

    /// Marks the run as inline monospace code.
    #[must_use]
    pub const fn code(mut self) -> Self {
        self.code = true;
        self
    }

    /// Marks the run with a strikethrough decoration.
    #[must_use]
    pub const fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }

    /// Attaches a word-level [`DiffMark`].
    #[must_use]
    pub const fn diff_mark(mut self, mark: DiffMark) -> Self {
        self.diff_mark = Some(mark);
        self
    }

    /// Attaches a validated [`Link`].
    #[must_use]
    pub fn link(mut self, link: Link) -> Self {
        self.link = Some(link);
        self
    }
}

/// Ordered sequence of inline [`TextRun`] segments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct RichText {
    pub runs: Vec<TextRun>,
}

impl RichText {
    /// Creates empty rich text.
    #[must_use]
    pub const fn new() -> Self {
        Self { runs: Vec::new() }
    }

    /// Creates rich text containing a single plain run.
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Self {
        let s = text.into();
        if s.is_empty() {
            Self::new()
        } else {
            Self {
                runs: vec![TextRun::plain(s)],
            }
        }
    }

    /// Creates rich text containing a single tone-colored run.
    #[must_use]
    pub fn toned(tone: Tone, text: impl Into<String>) -> Self {
        let s = text.into();
        if s.is_empty() {
            Self::new()
        } else {
            Self {
                runs: vec![TextRun::plain(s).tone(tone)],
            }
        }
    }

    /// Appends one [`TextRun`] (ignoring completely empty runs).
    #[must_use]
    pub fn push_run(mut self, run: TextRun) -> Self {
        if !run.text.is_empty() {
            self.runs.push(run);
        }
        self
    }

    /// Appends a plain text segment.
    #[must_use]
    pub fn push_plain(self, text: impl Into<String>) -> Self {
        self.push_run(TextRun::plain(text))
    }

    /// Appends a tone-styled text segment.
    #[must_use]
    pub fn push_tone(self, tone: Tone, text: impl Into<String>) -> Self {
        self.push_run(TextRun::plain(text).tone(tone))
    }

    /// Appends a syntax-highlighted text segment.
    #[must_use]
    pub fn push_syntax(self, syntax: Syntax, text: impl Into<String>) -> Self {
        self.push_run(TextRun::plain(text).syntax(syntax))
    }

    /// Appends an inline code segment.
    #[must_use]
    pub fn push_code(self, text: impl Into<String>) -> Self {
        self.push_run(TextRun::plain(text).code())
    }

    /// Appends a linked text segment.
    #[must_use]
    pub fn push_link(self, text: impl Into<String>, link: Link) -> Self {
        self.push_run(TextRun::plain(text).link(link))
    }

    /// Returns `true` when there are no runs or all runs are empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.runs.iter().all(|r| r.text.is_empty())
    }

    /// Concatenates the plain text of all runs without styling metadata.
    #[must_use]
    pub fn plain_text(&self) -> String {
        let cap: usize = self.runs.iter().map(|r| r.text.len()).sum();
        let mut out = String::with_capacity(cap);
        for run in &self.runs {
            out.push_str(&run.text);
        }
        out
    }
}

impl From<&str> for RichText {
    fn from(s: &str) -> Self {
        Self::plain(s)
    }
}

impl From<String> for RichText {
    fn from(s: String) -> Self {
        Self::plain(s)
    }
}

impl From<TextRun> for RichText {
    fn from(run: TextRun) -> Self {
        Self::new().push_run(run)
    }
}
