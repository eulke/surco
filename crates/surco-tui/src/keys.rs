//! Translation from [`crossterm::event`] key presses and bracketed pastes into
//! [`surco_core::Stroke`]s and terminal suspend checks.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use surco_core::Stroke;

/// Maps a [`KeyEvent`] to a [`Stroke`], returning `None` for key-release
/// events and terminal suspend chords (`Ctrl-Z`).
///
/// Printable characters arriving with `CONTROL | ALT` (Windows `AltGr`) are
/// preserved as [`Stroke::Insert`], while `CONTROL` alone triggers control
/// chords (`Ctrl-C` -> [`Stroke::Interrupt`]). `Tab + SHIFT` maps to
/// [`Stroke::BackTab`].
#[must_use]
pub fn stroke(key: KeyEvent) -> Option<Stroke> {
    if key.kind == KeyEventKind::Release || suspends(key) {
        return None;
    }

    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let control_only = control && !alt;
    let alt_only = alt && !control;

    Some(match key.code {
        KeyCode::Char('c' | 'C') if control_only => Stroke::Interrupt,
        KeyCode::Char(character) if !control_only && !alt_only && !character.is_control() => {
            Stroke::Insert(character)
        }
        KeyCode::Enter => Stroke::Enter,
        KeyCode::Esc => Stroke::Decline,
        KeyCode::Backspace => Stroke::Backspace,
        KeyCode::Delete => Stroke::Delete,
        KeyCode::Left => Stroke::Left,
        KeyCode::Right => Stroke::Right,
        KeyCode::Up => Stroke::Up,
        KeyCode::Down => Stroke::Down,
        KeyCode::Home => Stroke::Home,
        KeyCode::End => Stroke::End,
        KeyCode::PageUp => Stroke::PageUp,
        KeyCode::PageDown => Stroke::PageDown,
        KeyCode::Tab if shift => Stroke::BackTab,
        KeyCode::Tab => Stroke::Tab,
        KeyCode::BackTab => Stroke::BackTab,
        _ => Stroke::Ignored,
    })
}

/// Returns `true` when `key` is a `Ctrl-Z` press/repeat chord that suspends the
/// TUI process (excluding `Release` and `CONTROL | ALT` `AltGr` chords).
#[must_use]
pub fn suspends(key: KeyEvent) -> bool {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let control_only = control && !alt;
    key.kind != KeyEventKind::Release
        && control_only
        && matches!(key.code, KeyCode::Char('z' | 'Z'))
}

/// Converts bracketed-paste text into [`Stroke`]s when `typing` is `true`.
///
/// Line breaks (`\r\n`, `\r`, `\n`) fold into [`Stroke::PastedBreak`], tabs
/// become spaces, and other control characters are dropped. When `typing` is
/// `false`, returns an empty vector so pasted text never triggers navigation
/// shortcuts.
#[must_use]
pub fn pasted(text: &str, typing: bool) -> Vec<Stroke> {
    if !typing {
        return Vec::new();
    }
    let mut strokes = Vec::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\r' => {
                let _ = chars.next_if_eq(&'\n');
                strokes.push(Stroke::PastedBreak);
            }
            '\n' => strokes.push(Stroke::PastedBreak),
            '\t' => strokes.push(Stroke::Insert(' ')),
            other if !other.is_control() => strokes.push(Stroke::Insert(other)),
            _ => {}
        }
    }
    strokes
}

#[cfg(test)]
mod tests;
