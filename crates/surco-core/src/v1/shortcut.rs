//! Cross-platform keyboard shortcuts with logical [`Modifiers::PRIMARY`].
//!
//! Applications declare portable bindings such as `Shortcut::primary('k')`
//! instead of hardcoding platform glyphs (`Cmd` vs `Ctrl`). Hosts map
//! [`Modifiers::PRIMARY`] to `Cmd` on macOS and `Ctrl` on Linux/Windows.

use core::fmt;

/// Bitset of logical keyboard modifiers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Self = Self(0);
    /// Platform primary command modifier (`Cmd` on macOS, `Ctrl` on Linux/Windows).
    pub const PRIMARY: Self = Self(1 << 0);
    pub const SHIFT: Self = Self(1 << 1);
    pub const ALT: Self = Self(1 << 2);
    /// Explicit Control key regardless of platform.
    pub const CONTROL: Self = Self(1 << 3);
    /// Explicit Meta / Super / Command key regardless of platform.
    pub const META: Self = Self(1 << 4);

    /// Combines two modifier sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns `true` when all bits in `other` are present in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Returns `true` when no modifiers are set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns the raw bit mask.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

/// Platform-independent logical key identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    Char(char),
    Enter,
    Escape,
    Tab,
    Space,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    /// Function key (`1..=12` for `F1..=F12`).
    F(u8),
}

/// Display convention used by a host when formatting a [`Shortcut`] label.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum KeyLabelStyle {
    /// Standard cross-platform text labels (`Ctrl+K`, `Shift+Tab`, `Esc`).
    #[default]
    Standard,
    /// Apple-style compact command labels (`⌘K`, `⇧⇥`, `Esc`).
    Apple,
}

/// A portable keyboard shortcut pairing [`Modifiers`] with a [`KeyCode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub modifiers: Modifiers,
    pub key: KeyCode,
}

impl Shortcut {
    /// Creates a shortcut with explicit modifiers and key.
    #[must_use]
    pub const fn new(modifiers: Modifiers, key: KeyCode) -> Self {
        Self { modifiers, key }
    }

    /// Creates an unmodified key shortcut.
    #[must_use]
    pub const fn key(key: KeyCode) -> Self {
        Self {
            modifiers: Modifiers::NONE,
            key,
        }
    }

    /// Creates an unmodified character shortcut.
    #[must_use]
    pub const fn char(ch: char) -> Self {
        Self::key(KeyCode::Char(ch))
    }

    /// Creates a cross-platform `Primary + <char>` shortcut (`Cmd` on macOS, `Ctrl` elsewhere).
    #[must_use]
    pub const fn primary(ch: char) -> Self {
        Self {
            modifiers: Modifiers::PRIMARY,
            key: KeyCode::Char(ch),
        }
    }

    /// Creates a cross-platform `Primary + Shift + <char>` shortcut.
    #[must_use]
    pub const fn primary_shift(ch: char) -> Self {
        Self {
            modifiers: Modifiers::PRIMARY.union(Modifiers::SHIFT),
            key: KeyCode::Char(ch),
        }
    }

    /// Creates an explicit `Ctrl + <char>` shortcut on all platforms.
    #[must_use]
    pub const fn ctrl(ch: char) -> Self {
        Self {
            modifiers: Modifiers::CONTROL,
            key: KeyCode::Char(ch),
        }
    }

    /// Creates an `Alt + <key>` shortcut.
    #[must_use]
    pub const fn alt(key: KeyCode) -> Self {
        Self {
            modifiers: Modifiers::ALT,
            key,
        }
    }

    /// Creates a `Shift + <key>` shortcut.
    #[must_use]
    pub const fn shift(key: KeyCode) -> Self {
        Self {
            modifiers: Modifiers::SHIFT,
            key,
        }
    }

    /// Creates a function-key shortcut (`1..=12`, clamped to `1..=12`).
    #[must_use]
    pub const fn function(n: u8) -> Self {
        let clamped = if n < 1 {
            1
        } else if n > 12 {
            12
        } else {
            n
        };
        Self::key(KeyCode::F(clamped))
    }

    /// Formats a human-readable key label for the requested platform convention.
    #[must_use]
    pub fn format_label(self, style: KeyLabelStyle) -> String {
        let mut parts: Vec<String> = Vec::new();
        match style {
            KeyLabelStyle::Standard => {
                if self.modifiers.contains(Modifiers::PRIMARY)
                    || self.modifiers.contains(Modifiers::CONTROL)
                {
                    parts.push(String::from("Ctrl"));
                }
                if self.modifiers.contains(Modifiers::META) {
                    parts.push(String::from("Meta"));
                }
                if self.modifiers.contains(Modifiers::ALT) {
                    parts.push(String::from("Alt"));
                }
                if self.modifiers.contains(Modifiers::SHIFT) {
                    parts.push(String::from("Shift"));
                }
                parts.push(key_label_standard(self.key));
                parts.join("+")
            }
            KeyLabelStyle::Apple => {
                let mut out = String::new();
                if self.modifiers.contains(Modifiers::CONTROL) {
                    out.push('⌃');
                }
                if self.modifiers.contains(Modifiers::ALT) {
                    out.push('⌥');
                }
                if self.modifiers.contains(Modifiers::SHIFT) {
                    out.push('⇧');
                }
                if self.modifiers.contains(Modifiers::PRIMARY)
                    || self.modifiers.contains(Modifiers::META)
                {
                    out.push('⌘');
                }
                out.push_str(&key_label_apple(self.key));
                out
            }
        }
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_label(KeyLabelStyle::Standard))
    }
}

fn key_label_standard(key: KeyCode) -> String {
    match key {
        KeyCode::Char(c) => c.to_ascii_uppercase().to_string(),
        KeyCode::Enter => String::from("Enter"),
        KeyCode::Escape => String::from("Esc"),
        KeyCode::Tab => String::from("Tab"),
        KeyCode::Space => String::from("Space"),
        KeyCode::Backspace => String::from("Backspace"),
        KeyCode::Delete => String::from("Del"),
        KeyCode::Home => String::from("Home"),
        KeyCode::End => String::from("End"),
        KeyCode::PageUp => String::from("PgUp"),
        KeyCode::PageDown => String::from("PgDn"),
        KeyCode::Up => String::from("Up"),
        KeyCode::Down => String::from("Down"),
        KeyCode::Left => String::from("Left"),
        KeyCode::Right => String::from("Right"),
        KeyCode::F(n) => format!("F{n}"),
    }
}

fn key_label_apple(key: KeyCode) -> String {
    match key {
        KeyCode::Char(c) => c.to_ascii_uppercase().to_string(),
        KeyCode::Enter => String::from("↩"),
        KeyCode::Escape => String::from("Esc"),
        KeyCode::Tab => String::from("⇥"),
        KeyCode::Space => String::from("Space"),
        KeyCode::Backspace => String::from("⌫"),
        KeyCode::Delete => String::from("⌦"),
        KeyCode::Home => String::from("↖"),
        KeyCode::End => String::from("↘"),
        KeyCode::PageUp => String::from("⇞"),
        KeyCode::PageDown => String::from("⇟"),
        KeyCode::Up => String::from("↑"),
        KeyCode::Down => String::from("↓"),
        KeyCode::Left => String::from("←"),
        KeyCode::Right => String::from("→"),
        KeyCode::F(n) => format!("F{n}"),
    }
}
