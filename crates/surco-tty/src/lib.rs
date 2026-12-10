//! Unified terminal device, ANSI/OSC painter, control sequences, and VT/kitty
//! input parser for Surco.
//!
//! `surco-tty` is the single crate in the workspace that owns raw mode,
//! terminal escape sequences, ANSI SGR/OSC 8 painting, and terminal event
//! reading across Unix and Windows.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod control;
pub mod device;
pub mod paint;
pub mod parse;

pub use control::{
    ALT_SCREEN_OFF, ALT_SCREEN_ON, ALT_SCROLL_OFF, ALT_SCROLL_ON, BELL, CLEAR_DOWN, CLEAR_LINE,
    HIDE_CURSOR, HOME, OSC8_CLOSE, PASTE_OFF, PASTE_ON, SHOW_CURSOR, SYNC_BEGIN, SYNC_END,
    TITLE_RESTORED, move_to, osc8_open, osc52_copy, right, title_saved, up,
};
pub use device::{
    Event, FullScreen, InlineRegion, Reader, StopHandle, WindowTitle, is_interactive, terminal_size,
};
pub use paint::{
    Paint, SGR_RESET, harmless, line, line_with_theme, sgr_sequence, strip_sgr, terminal_link_url,
    word, word_with_theme,
};
pub use parse::{Parsed, Parser, pasted_strokes};
