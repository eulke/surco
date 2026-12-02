//! Semantic foreground tones, syntax roles, background fills, and page surface tokens.

use crate::color::Rgb;

/// Semantic role of a span of text, independent of the target surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Tone {
    /// Default body text inheriting the surface ink.
    Plain,
    /// High-emphasis primary subject text.
    Strong,
    /// Runnable command or snippet to copy, rendered bold like [`Tone::Strong`]
    /// while inheriting the surface ink.
    Command,
    /// Secondary metadata a reader skims past: labels, durations, or paths.
    Muted,
    /// Structural stroke or background rule that recedes behind every semantic tone.
    Faint,
    /// Completed task or passing check.
    Done,
    /// Failed task or error state.
    Failed,
    /// Active task in flight or awaiting completion.
    Running,
    /// Prompt or action waiting on human input.
    NeedsYou,
    /// Warning or caveat worth attention without blocking.
    Caution,
    /// Inserted text in a diff or change summary.
    Added,
    /// Deleted text in a diff or change summary.
    Removed,
    /// Syntax-highlighted code token.
    Code(Syntax),
}

impl Tone {
    /// All nine non-code semantic foreground tones that carry a tuned RGB color
    /// and must satisfy primary ground/fill/pill contrast floors.
    pub const COLORED: [Self; 9] = [
        Self::Strong,
        Self::Muted,
        Self::Done,
        Self::Failed,
        Self::Running,
        Self::NeedsYou,
        Self::Caution,
        Self::Added,
        Self::Removed,
    ];
}

/// Semantic role of a token inside source code or structured text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Syntax {
    /// Language keyword, flag, key, or secondary heading.
    Keyword,
    /// Type name, table header, or top-level heading.
    Type,
    /// Function declaration or call name.
    Function,
    /// String or character literal.
    Text,
    /// Numeric literal.
    Number,
    /// Code comment, tuned to recede softly.
    Comment,
    /// Attribute or decorator.
    Attribute,
    /// Macro invocation or definition.
    Macro,
}

impl Syntax {
    /// All eight [`Syntax`] variants in canonical order.
    pub const ALL: [Self; 8] = [
        Self::Keyword,
        Self::Type,
        Self::Function,
        Self::Text,
        Self::Number,
        Self::Comment,
        Self::Attribute,
        Self::Macro,
    ];
}

/// Background fill applied behind a span or an entire line on 24-bit layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Fill {
    /// Tinted surface behind an interactive card or pending choice.
    Tint,
    /// Highlighted active row inside a tinted selection list.
    Selection,
    /// Background of a code block or inline code region.
    Code,
    /// Background behind added diff tokens.
    Added,
    /// Background behind removed diff tokens.
    Removed,
    /// Badge/pill fill using the span's own [`Tone`] color as background
    /// and the theme's `pill_ink` as bold foreground.
    Pill,
}

/// Surface-level palette tokens for a page or terminal viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Page {
    /// Primary viewport background against which all contrast floors are verified.
    pub ground: Rgb,
    /// Elevated panel or button background.
    pub panel: Rgb,
    /// Default body foreground ink.
    pub ink: Rgb,
    /// Hairline divider or border rule.
    pub rule: Rgb,
    /// Subtle wash behind inline code spans or secondary chips.
    pub wash: Rgb,
}

impl Page {
    /// Returns the five named surface tokens in canonical order.
    #[must_use]
    pub const fn entries(self) -> [(&'static str, Rgb); 5] {
        [
            ("ground", self.ground),
            ("panel", self.panel),
            ("ink", self.ink),
            ("rule", self.rule),
            ("wash", self.wash),
        ]
    }
}
