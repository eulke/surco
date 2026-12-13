//! Terminal control sequences outside color: cursor visibility, shape
//! (`DECSCUSR`), motion, erasing, alternate screen, alternate scroll, Kitty
//! keyboard protocol, SGR mouse, focus reporting, bracketed paste, synchronized
//! updates (`BSU`/`ESU`), window titles, OSC 8 hyperlinks, OSC 52 clipboard,
//! and bell.

use crate::paint::harmless;

/// Hides the cursor while drawing.
pub const HIDE_CURSOR: &str = "\x1b[?25l";

/// Shows the cursor again.
pub const SHOW_CURSOR: &str = "\x1b[?25h";

/// Erases from the cursor to the end of the line.
pub const CLEAR_LINE: &str = "\x1b[K";

/// Erases from the cursor to the end of the screen.
pub const CLEAR_DOWN: &str = "\x1b[J";

/// Puts the terminal on its alternate screen.
pub const ALT_SCREEN_ON: &str = "\x1b[?1049h";

/// Returns from the alternate screen.
pub const ALT_SCREEN_OFF: &str = "\x1b[?1049l";

/// Enables alternate scroll mode, saving the previous state first.
pub const ALT_SCROLL_ON: &str = "\x1b[?1007s\x1b[?1007h";

/// Restores the saved alternate scroll mode state.
pub const ALT_SCROLL_OFF: &str = "\x1b[?1007r";

/// Pushes Kitty progressive keyboard enhancement (disambiguate escape codes).
pub const KITTY_KEYBOARD_ON: &str = "\x1b[>1u";

/// Pops Kitty progressive keyboard enhancement. Only emit if [`KITTY_KEYBOARD_ON`] was sent.
pub const KITTY_KEYBOARD_OFF: &str = "\x1b[<u";

/// Enables SGR button-event mouse tracking (`1000`, `1002`, `1006`).
pub const SGR_MOUSE_ON: &str = "\x1b[?1000h\x1b[?1002h\x1b[?1006h";

/// Disables SGR mouse tracking (`1006`, `1002`, `1000`).
pub const SGR_MOUSE_OFF: &str = "\x1b[?1006l\x1b[?1002l\x1b[?1000l";

/// Enables terminal window focus reporting (`DECSET 1004`).
pub const FOCUS_EVENTS_ON: &str = "\x1b[?1004h";

/// Disables terminal window focus reporting (`DECRST 1004`).
pub const FOCUS_EVENTS_OFF: &str = "\x1b[?1004l";

/// Moves the cursor to the first cell of the first row.
pub const HOME: &str = "\x1b[H";

/// Terminal cursor shape controlled via `DECSCUSR`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum CursorShape {
    /// Reset to the terminal emulator's configured default (`ESC [ 0 SP q`).
    #[default]
    Default,
    BlinkingBlock,
    Block,
    BlinkingUnderline,
    Underline,
    BlinkingBar,
    Bar,
}

/// Returns the `DECSCUSR` escape sequence for `shape`.
#[must_use]
pub const fn cursor_shape(shape: CursorShape) -> &'static str {
    match shape {
        CursorShape::Default => "\x1b[0 q",
        CursorShape::BlinkingBlock => "\x1b[1 q",
        CursorShape::Block => "\x1b[2 q",
        CursorShape::BlinkingUnderline => "\x1b[3 q",
        CursorShape::Underline => "\x1b[4 q",
        CursorShape::BlinkingBar => "\x1b[5 q",
        CursorShape::Bar => "\x1b[6 q",
    }
}

/// Moves the cursor to 0-based `(column, row)`.
#[must_use]
pub fn move_to(column: u16, row: u16) -> String {
    format!("\x1b[{};{}H", usize::from(row) + 1, usize::from(column) + 1)
}

/// Moves the cursor up `rows` rows. Returns an empty string for `0` because
/// `ESC [ 0 A` moves one row.
#[must_use]
pub fn up(rows: usize) -> String {
    match rows {
        0 => String::new(),
        rows => format!("\x1b[{rows}A"),
    }
}

/// Moves the cursor right `cells` cells. Returns an empty string for `0` for
/// the same reason as [`up`].
#[must_use]
pub fn right(cells: usize) -> String {
    match cells {
        0 => String::new(),
        cells => format!("\x1b[{cells}C"),
    }
}

/// Enables bracketed paste (`DECSET 2004`).
pub const PASTE_ON: &str = "\x1b[?2004h";

/// Disables bracketed paste (`DECRST 2004`).
pub const PASTE_OFF: &str = "\x1b[?2004l";

/// Opens a synchronized terminal update (`BSU 2026`).
pub const SYNC_BEGIN: &str = "\x1b[?2026h";

/// Closes a synchronized terminal update (`ESU 2026`).
pub const SYNC_END: &str = "\x1b[?2026l";

/// Rings the terminal bell (`BEL`).
pub const BELL: &str = "\x07";

/// Restores the window title saved by [`title_saved`].
pub const TITLE_RESTORED: &str = "\x1b[23;2t";

/// Saves the terminal window title and sets it to `title`, sanitizing control
/// characters, newlines, and tabs into spaces.
#[must_use]
pub fn title_saved(title: &str) -> String {
    let title = harmless(title).replace(['\n', '\t'], " ");
    format!("\x1b[22;2t\x1b]2;{title}\x1b\\")
}

/// Opens an OSC 8 hyperlink to `url`, stripping any ASCII/Unicode control
/// characters so untrusted URLs can never terminate or escape the OSC sequence.
#[must_use]
pub fn osc8_open(url: &str) -> String {
    let safe: String = url.chars().filter(|ch| !ch.is_control()).collect();
    format!("\x1b]8;;{safe}\x1b\\")
}

/// Closes the active OSC 8 hyperlink.
pub const OSC8_CLOSE: &str = "\x1b]8;;\x1b\\";

/// Encodes `text` into an OSC 52 system clipboard write sequence.
#[must_use]
pub fn osc52_copy(text: &str) -> String {
    format!("\x1b]52;c;{}\x1b\\", base64_encode(text.as_bytes()))
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_cursor_moves_are_empty_and_osc52_encodes_base64() {
        assert_eq!(up(0), "");
        assert_eq!(up(3), "\x1b[3A");
        assert_eq!(right(0), "");
        assert_eq!(right(4), "\x1b[4C");
        assert_eq!(move_to(0, 0), "\x1b[1;1H");
        assert_eq!(move_to(5, 2), "\x1b[3;6H");
        assert_eq!(cursor_shape(CursorShape::Default), "\x1b[0 q");
        assert_eq!(cursor_shape(CursorShape::Bar), "\x1b[6 q");
        assert_eq!(osc52_copy("hello"), "\x1b]52;c;aGVsbG8=\x1b\\");
        assert_eq!(osc52_copy("a"), "\x1b]52;c;YQ==\x1b\\");
        assert_eq!(osc52_copy("ab"), "\x1b]52;c;YWI=\x1b\\");
    }

    #[test]
    fn title_saved_and_osc8_open_strip_control_characters() {
        assert_eq!(
            title_saved("run\x1b[31m\nnext\tok"),
            "\x1b[22;2t\x1b]2;run [31m next ok\x1b\\"
        );
        assert_eq!(
            osc8_open("https://example.com/\x1b]8;;evil\x07path"),
            "\x1b]8;;https://example.com/]8;;evilpath\x1b\\"
        );
    }
}
