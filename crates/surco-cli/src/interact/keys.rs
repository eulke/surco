//! Translation from [`crossterm::event`] events and pasted text into
//! [`surco_core::Stroke`]s.

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use surco_core::Stroke;

use super::host::HostEvent;

/// Converts a [`crossterm::event::Event`] into a [`HostEvent`], filtering out
/// key releases, mouse events, and focus notifications.
#[must_use]
pub fn to_stroke(event: &Event) -> Option<HostEvent> {
    match event {
        Event::Key(key) => key_to_stroke(*key).map(HostEvent::Stroke),
        Event::Paste(text) => Some(HostEvent::Paste(text.clone())),
        Event::Resize(columns, rows) => Some(HostEvent::Resize {
            columns: usize::from(*columns),
            rows: usize::from(*rows),
        }),
        Event::FocusGained | Event::FocusLost | Event::Mouse(_) => None,
    }
}

/// Maps a single [`KeyEvent`] to a [`Stroke`].
///
/// `KeyEventKind::Release` is filtered out (`None`) so Windows and Kitty
/// terminals do not double-trigger keystrokes. Printable characters arriving
/// with `CONTROL | ALT` (Windows `AltGr`) are preserved as [`Stroke::Insert`].
#[must_use]
pub fn key_to_stroke(key: KeyEvent) -> Option<Stroke> {
    if key.kind == KeyEventKind::Release {
        return None;
    }

    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let control_only = control && !alt;
    let alt_only = alt && !control;

    let stroke = match key.code {
        KeyCode::Char('c' | 'C') if control_only => Stroke::Interrupt,
        KeyCode::Char(ch) if !control_only && !alt_only && !ch.is_control() => Stroke::Insert(ch),
        KeyCode::Enter => Stroke::Enter,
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
        KeyCode::Esc => Stroke::Decline,
        _ => Stroke::Ignored,
    };

    Some(stroke)
}

/// Converts bracketed-paste text into [`Stroke`]s when `typing` is `true`.
///
/// Line breaks (`\r\n`, `\n`, `\r`) become [`Stroke::PastedBreak`] so multi-line
/// pastes fold cleanly into a single-line field instead of submitting early;
/// tabs become single spaces; control characters are dropped. When `typing` is
/// `false`, returns an empty vector so pasted text never triggers list or card
/// shortcuts.
#[must_use]
pub fn pasted_strokes(text: &str, typing: bool) -> Vec<Stroke> {
    if !typing {
        return Vec::new();
    }
    let mut strokes = Vec::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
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
