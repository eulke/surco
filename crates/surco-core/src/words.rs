//! Centralized phrases owned by Surco itself.
//!
//! Keeping Surco's own wording in one module guarantees consistent phrasing
//! across cells, markup, and boxes.

pub const NEEDS_YOU: &str = "needs you";
pub const ABOVE: &str = "above";
pub const UNDER: &str = "under";
pub const ANSWERED: &str = "answered";
pub const AHEAD: &str = "ahead";
pub const DONE: &str = "done";
pub const REMAINING: &str = "remaining";
pub const MORE_FILE: &str = "more file";
pub const MORE_FILES: &str = "more files";
pub const LINE: &str = "line";
pub const LINES: &str = "lines";
pub const ERROR: &str = "error";
pub const WARNING: &str = "warning";
pub const INFO: &str = "info";
pub const DID_YOU_MEAN: &str = "did you mean";
pub const COPY: &str = "copy";
pub const TOTAL: &str = "total";
pub const NOT_APPLICABLE: &str = "n/a";
pub const UNDER_ONE_MS: &str = "under 1 ms";
pub const UNIT_MS: &str = "ms";
pub const DIFF_NEW: &str = "new";
pub const DIFF_UNCHANGED: &str = "unchanged";
pub const DIFF_MODIFIED: &str = "modified";
pub const DIFFSTAT_COLUMNS: [&str; 3] = ["file", "added", "removed"];
pub const UP_DOWN_ASCII: &str = "up/down";
pub const LEFT_RIGHT_ASCII: &str = "left/right";
pub const KEY_TYPE: &str = "type";
pub const KEY_TYPING: &str = "typing";
pub const KEY_SPACE: &str = "space";
pub const KEY_ENTER: &str = "enter";
pub const KEY_TAB: &str = "tab";
pub const KEY_SHIFT_TAB: &str = "shift+tab";
pub const KEY_BACKSPACE: &str = "backspace";
pub const KEY_DELETE: &str = "del";
pub const KEY_LEFT: &str = "left";
pub const KEY_RIGHT: &str = "right";
pub const KEY_UP: &str = "up";
pub const KEY_DOWN: &str = "down";
pub const KEY_HOME: &str = "home";
pub const KEY_END: &str = "end";
pub const KEY_PAGE_UP: &str = "pgup";
pub const KEY_PAGE_DOWN: &str = "pgdn";
pub const KEY_ESC: &str = "esc";
pub const KEY_CTRL_C: &str = "ctrl+c";
pub const MOD_CTRL: &str = "ctrl";
pub const MOD_ALT: &str = "alt";
pub const MOD_CMD: &str = "cmd";
pub const MOD_SHIFT: &str = "shift";
pub const ROOM_NEEDED_HEAD: &str = "too narrow";
pub const ROOM_NEEDED_DETAIL: &str = "widen the terminal to continue";
pub const FOLDED_LINES: &str = "unchanged lines folded";
pub const CUT_LINE_MARK: &str = "... (cut)";
pub const NOTE_PREFIX: &str = "note";
pub const SO: &str = "so";
pub const FIX: &str = "fix";
pub const HELP_COLON: &str = "help:";
pub const ERROR_COLON: &str = "error:";
pub const NEXT: &str = "next";
pub const OR: &str = "or";
pub const WHOLE_OUTPUT: &str = "whole output: ";
pub const AT_WORD: &str = "at";
pub const NOTHING_NEEDS_YOU: &str = "nothing needs you";
pub const CONNECTING: &str = "connecting";
pub const FAULT: &str = "fault";
pub const SHOW_MORE: &str = "show more";
pub const SHOW_LESS: &str = "show less";
pub const FILTER_HINT: &str = "type to filter";
pub const NO_MATCHES: &str = "no matches";
pub const NEXT_STEP: &str = "next";
pub const CHOOSE: &str = "choose";
pub const CONFIRM: &str = "confirm";
pub const SUBMIT: &str = "submit";
pub const BACK: &str = "back";
pub const SKIP: &str = "skip";
pub const CANCEL: &str = "cancel";
pub const TOGGLE: &str = "toggle";
pub const OPEN: &str = "open";
pub const CONNECT: &str = "connect";
pub const ADD: &str = "add";
pub const REMOVE: &str = "remove";
pub const CLEAR: &str = "clear";
pub const MOVE: &str = "move";
pub const NEXT_ITEM: &str = "next item";

/// Formats the room-needed message shown when a terminal viewport is below the
/// minimum `(cols, rows)`.
#[must_use]
pub fn room_needed(least: (usize, usize), has: (usize, usize)) -> String {
    format!(
        "Terminal too small ({}x{}); needs at least {}x{}.",
        has.0, has.1, least.0, least.1
    )
}
