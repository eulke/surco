//! Unified terminal device, capability detection, ANSI/OSC painter, control
//! sequences, and VT/SGR-mouse/Kitty input parser for Surco.
//!
//! `surco-tty` is the single crate in the workspace that owns raw mode,
//! terminal escape sequences, ANSI SGR/OSC 8 painting, synchronized updates
//! (`BSU`/`ESU`), and terminal event reading across Unix and Windows.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable, clippy::expect_used, clippy::panic))]

pub mod caps;
pub mod control;
pub mod device;
pub mod input;
pub mod paint;
pub mod parse;

pub use caps::{EnvNames, HyperlinkPolicy, TerminalCaps};
pub use control::{
    ALT_SCREEN_OFF, ALT_SCREEN_ON, ALT_SCROLL_OFF, ALT_SCROLL_ON, BELL, CLEAR_DOWN, CLEAR_LINE,
    CursorShape, FOCUS_EVENTS_OFF, FOCUS_EVENTS_ON, HIDE_CURSOR, HOME, KITTY_KEYBOARD_OFF,
    KITTY_KEYBOARD_ON, OSC8_CLOSE, PASTE_OFF, PASTE_ON, SGR_MOUSE_OFF, SGR_MOUSE_ON, SHOW_CURSOR,
    SYNC_BEGIN, SYNC_END, TITLE_RESTORED, cursor_shape, move_to, osc8_open, osc52_copy, right,
    title_saved, up,
};
pub use device::{
    InlineRegion, RawOptions, RawTerminal, Reader, StopHandle, WindowTitle, is_interactive,
    terminal_size,
};
pub use input::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseKind, TtyEvent};
pub use paint::{
    LinkSpan, SGR_RESET, extract_row_link_spans, harmless, render_ansi, render_ansi_lines,
    render_synchronized_frame, sgr_sequence, strip_sgr, terminal_link_url,
};
pub use parse::{Parsed, Parser};
