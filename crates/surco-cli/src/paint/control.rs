//! Terminal control sequences outside color: cursor visibility, erasing,
//! alternate screen, bracketed paste, synchronized updates, window titles, and
//! bell.

use super::harmless;

/// Hides the cursor while a prompt draws and no field is open.
pub const HIDE_CURSOR: &str = "\x1b[?25l";

/// Shows the cursor again.
pub const SHOW_CURSOR: &str = "\x1b[?25h";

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

/// Opens a synchronized terminal update (`DECRQM / BSU 2026`).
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
