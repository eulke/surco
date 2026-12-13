//! Self-contained terminal keyboard, mouse, and lifecycle event types.

use core::ops::{BitOr, BitOrAssign};

/// Logical key identifier decoded from VT, SS3, Kitty CSI-u, or Windows console input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    Char(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    /// Function key `F1`–`F12` (1-indexed).
    F(u8),
}

/// Bitmask of keyboard modifiers attached to a [`KeyEvent`] or [`MouseEvent`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct KeyModifiers(u8);

impl KeyModifiers {
    pub const NONE: Self = Self(0);
    pub const SHIFT: Self = Self(1 << 0);
    pub const CONTROL: Self = Self(1 << 1);
    pub const ALT: Self = Self(1 << 2);
    pub const SUPER: Self = Self(1 << 3);

    /// Returns `true` when no modifier flags are set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` when every flag in `other` is set in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Returns the union of two modifier masks.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns `self` with all flags in `other` cleared.
    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl BitOr for KeyModifiers {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        self.union(rhs)
    }
}

impl BitOrAssign for KeyModifiers {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// A decoded key press event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyEvent {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}

impl KeyEvent {
    /// Constructs a [`KeyEvent`] with explicit `code` and `modifiers`.
    #[must_use]
    pub const fn new(code: KeyCode, modifiers: KeyModifiers) -> Self {
        Self { code, modifiers }
    }

    /// Constructs a plain unmodified [`KeyEvent`].
    #[must_use]
    pub const fn plain(code: KeyCode) -> Self {
        Self {
            code,
            modifiers: KeyModifiers::NONE,
        }
    }

    /// Returns `true` for the standard `Ctrl+C` interrupt chord.
    #[must_use]
    pub const fn is_ctrl_c(self) -> bool {
        matches!(self.code, KeyCode::Char('c' | 'C'))
            && self.modifiers.contains(KeyModifiers::CONTROL)
            && !self.modifiers.contains(KeyModifiers::ALT)
            && !self.modifiers.contains(KeyModifiers::SUPER)
    }

    /// Returns `true` for the standard `Ctrl+Z` suspend chord.
    #[must_use]
    pub const fn is_ctrl_z(self) -> bool {
        matches!(self.code, KeyCode::Char('z' | 'Z'))
            && self.modifiers.contains(KeyModifiers::CONTROL)
            && !self.modifiers.contains(KeyModifiers::ALT)
            && !self.modifiers.contains(KeyModifiers::SHIFT)
            && !self.modifiers.contains(KeyModifiers::SUPER)
    }
}

/// Mouse button reported in an SGR or Windows console [`MouseEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Action kind reported in a [`MouseEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseKind {
    Down,
    Up,
    Drag,
    ScrollUp,
    ScrollDown,
    Move,
}

/// A decoded 0-based terminal mouse event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MouseEvent {
    pub kind: MouseKind,
    pub button: Option<MouseButton>,
    pub col: u16,
    pub row: u16,
    pub modifiers: KeyModifiers,
}

/// Unified terminal input and lifecycle event delivered by [`crate::Reader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TtyEvent {
    /// A decoded key press.
    Key(KeyEvent),
    /// A decoded SGR or native console mouse event.
    Mouse(MouseEvent),
    /// A bounded bracketed-paste payload (capped at 1 MiB).
    Paste(String),
    /// Terminal viewport resized to `(cols, rows)`.
    Resize(u16, u16),
    /// Terminal window gained focus (`ESC [ I`).
    FocusGained,
    /// Terminal window lost focus (`ESC [ O`).
    FocusLost,
    /// Unix job-control suspend chord (`Ctrl+Z`).
    Suspend,
    /// Terminal input reached EOF or hung up.
    Closed,
}
