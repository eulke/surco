//! Terminal control sequences outside color: cursor visibility and motion,
//! erasing, alternate screen, alternate scroll, bracketed paste, synchronized
//! updates, window titles, OSC 8 hyperlinks, OSC 52 clipboard, and bell.

use crate::paint::harmless;

/// Hides the cursor while drawing when no field holds the caret.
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

/// Moves the cursor to the first cell of the first row.
pub const HOME: &str = "\x1b[H";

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

/// Opens an OSC 8 hyperlink to `url`.
#[must_use]
pub fn osc8_open(url: &str) -> String {
    format!("\x1b]8;;{url}\x1b\\")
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
        assert_eq!(osc52_copy("hello"), "\x1b]52;c;aGVsbG8=\x1b\\");
        assert_eq!(osc52_copy("a"), "\x1b]52;c;YQ==\x1b\\");
        assert_eq!(osc52_copy("ab"), "\x1b]52;c;YWI=\x1b\\");
    }

    #[test]
    fn title_saved_strips_control_characters() {
        assert_eq!(
            title_saved("run\x1b[31m\nnext\tok"),
            "\x1b[22;2t\x1b]2;run [31m next ok\x1b\\"
        );
    }
}
