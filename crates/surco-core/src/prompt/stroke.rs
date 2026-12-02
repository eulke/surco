/// What one keystroke asks of a prompt or typed line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Stroke {
    /// A character at the cursor.
    Insert(char),
    /// The answer is finished.
    Enter,
    /// A line break inside pasted text: the paste continues and the
    /// answer stays one line.
    PastedBreak,
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    /// The page above, for a reader that moves by pages.
    PageUp,
    /// The page below, the way `PageUp` is the one above.
    PageDown,
    /// Escape: this prompt is declined.
    Decline,
    /// Ctrl-C: the prompt session is to be interrupted.
    Interrupt,
    Up,
    Down,
    /// The next row of a list, the way `Down` is.
    Tab,
    /// The row before, the way `Up` is.
    BackTab,
    /// Nothing the prompt acts on.
    Ignored,
}

impl Stroke {
    /// Whether the stroke adds text to the line being typed: a character, or a line
    /// break inside pasted text.
    #[must_use]
    pub const fn types(self) -> bool {
        matches!(self, Stroke::Insert(_) | Stroke::PastedBreak)
    }
}
