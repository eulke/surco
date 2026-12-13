//! Pure VT/SS3/CSI/SGR-mouse/Kitty/focus/bracketed-paste byte-stream parser.
//!
//! Translates raw terminal input bytes into [`Parsed`] events. Runs identically
//! on every OS and is tested byte by byte without requiring a TTY.

use std::collections::VecDeque;

use crate::input::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseKind};

const MAX_CSI_BYTES: usize = 256;
const MAX_OSC_BYTES: usize = 4096;
const MAX_PASTE_BYTES: usize = 1024 * 1024;

/// A single decoded input event from a terminal byte stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// A logical key press (key releases are dropped by the parser).
    Key(KeyEvent),
    /// A decoded 0-based SGR mouse event (`ESC [ < Cb ; Cx ; Cy M/m`).
    Mouse(MouseEvent),
    /// A bounded bracketed-paste payload (`ESC [ 200 ~ ... ESC [ 201 ~`).
    Paste(String),
    /// Terminal window gained focus (`ESC [ I`).
    FocusGained,
    /// Terminal window lost focus (`ESC [ O`).
    FocusLost,
    /// Terminal suspend chord (`Ctrl+Z`).
    Suspend,
}

const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";

#[derive(Debug)]
struct PasteAccumulator {
    bytes: Vec<u8>,
    overflowed: bool,
}

impl PasteAccumulator {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            overflowed: false,
        }
    }

    fn push_capped(&mut self, slice: &[u8]) {
        if self.overflowed || slice.is_empty() {
            return;
        }
        let room = MAX_PASTE_BYTES.saturating_sub(self.bytes.len());
        if slice.len() <= room {
            self.bytes.extend_from_slice(slice);
        } else {
            self.bytes.extend_from_slice(&slice[..room]);
            self.overflowed = true;
        }
    }

    fn finish(mut self) -> String {
        if self.overflowed {
            // Trim only an incomplete trailing UTF-8 sequence (at most 3 bytes)
            // so a cap cut mid-codepoint never appends a stray U+FFFD marker
            // without ever disturbing valid or invalid bytes earlier in the paste.
            let tail_start = self.bytes.len().saturating_sub(3);
            for idx in (tail_start..self.bytes.len()).rev() {
                let b = self.bytes[idx];
                if (b & 0b1100_0000) == 0b1000_0000 {
                    continue;
                }
                if is_incomplete_utf8(&self.bytes[idx..]) {
                    self.bytes.truncate(idx);
                }
                break;
            }
        }
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

/// Incremental byte-stream parser for terminal input.
#[derive(Debug, Default)]
pub struct Parser {
    buf: Vec<u8>,
    queued: VecDeque<Parsed>,
    paste: Option<PasteAccumulator>,
}

impl Parser {
    #[must_use]
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(256),
            queued: VecDeque::with_capacity(16),
            paste: None,
        }
    }

    /// Appends raw bytes read from the terminal.
    pub fn push_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Parses as many complete events as possible.
    ///
    /// - `wait_utf8`: keep an incomplete multi-byte UTF-8 sequence or open
    ///   bracketed paste buffered waiting for more bytes.
    /// - `wait_esc`: keep a lone `ESC` or incomplete escape sequence buffered
    ///   during the short escape grace window.
    pub fn parse(&mut self, wait_utf8: bool, wait_esc: bool) {
        loop {
            if self.paste.is_some() {
                if !self.step_paste(wait_utf8) {
                    break;
                }
                continue;
            }
            if self.buf.is_empty() {
                break;
            }
            if self.buf.starts_with(PASTE_START) {
                self.buf.drain(..PASTE_START.len());
                self.paste = Some(PasteAccumulator::new());
                continue;
            }
            match parse_one(&self.buf, wait_utf8, wait_esc) {
                ParseStep::Event(consumed, ev) => {
                    self.buf.drain(..consumed);
                    self.queued.push_back(ev);
                }
                ParseStep::Skip(consumed) => {
                    self.buf.drain(..consumed);
                }
                ParseStep::NeedMore => break,
            }
        }
    }

    /// Drains an active bracketed paste stream in bounded memory (`MAX_PASTE_BYTES`).
    /// Once full, all remaining paste tail bytes are discarded until `\x1b[201~`
    /// arrives so tail bytes are never interpreted as live keystrokes.
    fn step_paste(&mut self, wait_utf8: bool) -> bool {
        if let Some(pos) = self
            .buf
            .windows(PASTE_END.len())
            .position(|w| w == PASTE_END)
        {
            if let Some(mut acc) = self.paste.take() {
                acc.push_capped(&self.buf[..pos]);
                self.buf.drain(..pos + PASTE_END.len());
                self.queued.push_back(Parsed::Paste(acc.finish()));
            }
            return true;
        }
        if !wait_utf8 {
            if let Some(mut acc) = self.paste.take() {
                acc.push_capped(&self.buf);
                self.buf.clear();
                self.queued.push_back(Parsed::Paste(acc.finish()));
            }
            return false;
        }
        // Keep only the trailing `PASTE_END.len() - 1` bytes so a split end marker
        // across chunks is still recognized while discarding oversize tail bytes in O(1).
        let keep = PASTE_END.len() - 1;
        if self.buf.len() > keep {
            let safe_len = self.buf.len() - keep;
            if let Some(acc) = &mut self.paste {
                acc.push_capped(&self.buf[..safe_len]);
            }
            self.buf.drain(..safe_len);
        }
        false
    }

    /// Pops the next decoded event, if any.
    pub fn pop(&mut self) -> Option<Parsed> {
        self.queued.pop_front()
    }

    /// Returns `true` if there are queued events ready to consume.
    #[must_use]
    pub fn has_queued(&self) -> bool {
        !self.queued.is_empty()
    }

    /// Returns `true` if unparsed bytes remain in the internal buffer.
    #[must_use]
    pub fn has_buffered(&self) -> bool {
        !self.buf.is_empty() || self.paste.is_some()
    }

    /// Returns `true` when the buffer begins with an incomplete escape sequence
    /// that warrants a single short grace wait before resolving as `Esc` or an
    /// `Alt` chord.
    #[must_use]
    pub fn needs_esc_grace(&self) -> bool {
        self.paste.is_none()
            && self.buf.first() == Some(&b'\x1b')
            && !self.buf.starts_with(PASTE_START)
            && !(self.buf.len() > 1 && is_incomplete_utf8(&self.buf[1..]))
    }
}

fn is_incomplete_utf8(buf: &[u8]) -> bool {
    let Some(&first) = buf.first() else {
        return false;
    };
    let expected_len = match first {
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return false,
    };
    buf.len() < expected_len
        && buf
            .iter()
            .skip(1)
            .all(|&byte| (byte & 0b1100_0000) == 0b1000_0000)
}

#[derive(Debug, PartialEq, Eq)]
enum ParseStep {
    Event(usize, Parsed),
    Skip(usize),
    NeedMore,
}

fn parse_one(buf: &[u8], wait_utf8: bool, wait_esc: bool) -> ParseStep {
    let Some(&first) = buf.first() else {
        return ParseStep::NeedMore;
    };
    match first {
        b'\r' => ParseStep::Event(1, Parsed::Key(KeyEvent::plain(KeyCode::Enter))),
        b'\t' => ParseStep::Event(1, Parsed::Key(KeyEvent::plain(KeyCode::Tab))),
        b'\x7f' => ParseStep::Event(1, Parsed::Key(KeyEvent::plain(KeyCode::Backspace))),
        b'\x03' => ParseStep::Event(
            1,
            Parsed::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
        ),
        b'\x1a' => ParseStep::Event(1, Parsed::Suspend),
        b'\0' => ParseStep::Event(
            1,
            Parsed::Key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL)),
        ),
        c @ b'\x01'..=b'\x19' => {
            let letter = char::from(c - 0x01 + b'a');
            ParseStep::Event(
                1,
                Parsed::Key(KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL)),
            )
        }
        b'\x1c'..=b'\x1f' => ParseStep::Skip(1),
        b'\x1b' => parse_escape(buf, wait_utf8, wait_esc),
        _ => parse_utf8(buf, wait_utf8),
    }
}

fn parse_utf8(buf: &[u8], wait_utf8: bool) -> ParseStep {
    let first = buf[0];
    if first.is_ascii() {
        return ParseStep::Event(
            1,
            Parsed::Key(KeyEvent::plain(KeyCode::Char(char::from(first)))),
        );
    }
    let expected_len = match first {
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return ParseStep::Skip(1),
    };
    for &byte in buf.iter().take(expected_len).skip(1) {
        if (byte & 0b1100_0000) != 0b1000_0000 {
            return ParseStep::Skip(1);
        }
    }
    if buf.len() < expected_len {
        return if wait_utf8 {
            ParseStep::NeedMore
        } else {
            ParseStep::Skip(1)
        };
    }
    match std::str::from_utf8(&buf[..expected_len]) {
        Ok(s) => match s.chars().next() {
            Some(ch) => ParseStep::Event(
                expected_len,
                Parsed::Key(KeyEvent::plain(KeyCode::Char(ch))),
            ),
            None => ParseStep::Skip(expected_len),
        },
        Err(_) => ParseStep::Skip(1),
    }
}

fn parse_escape(buf: &[u8], wait_utf8: bool, wait_esc: bool) -> ParseStep {
    if buf.len() == 1 {
        return if wait_esc {
            ParseStep::NeedMore
        } else {
            ParseStep::Event(1, Parsed::Key(KeyEvent::plain(KeyCode::Esc)))
        };
    }
    match buf[1] {
        b'[' => parse_csi(buf, wait_esc),
        b'O' => {
            if buf.len() == 2 {
                return if wait_esc {
                    ParseStep::NeedMore
                } else {
                    ParseStep::Event(
                        2,
                        Parsed::Key(KeyEvent::new(
                            KeyCode::Char('O'),
                            KeyModifiers::ALT | KeyModifiers::SHIFT,
                        )),
                    )
                };
            }
            let code = match buf[2] {
                b'A' => Some(KeyCode::Up),
                b'B' => Some(KeyCode::Down),
                b'C' => Some(KeyCode::Right),
                b'D' => Some(KeyCode::Left),
                b'H' => Some(KeyCode::Home),
                b'F' => Some(KeyCode::End),
                b'P' => Some(KeyCode::F(1)),
                b'Q' => Some(KeyCode::F(2)),
                b'R' => Some(KeyCode::F(3)),
                b'S' => Some(KeyCode::F(4)),
                _ => None,
            };
            match code {
                Some(c) => ParseStep::Event(3, Parsed::Key(KeyEvent::plain(c))),
                None => ParseStep::Skip(3),
            }
        }
        b'\x1b' => ParseStep::Event(1, Parsed::Key(KeyEvent::plain(KeyCode::Esc))),
        b']' | b'P' | b'^' | b'_' => {
            if buf.len() == 2 && !wait_esc {
                return ParseStep::Event(
                    2,
                    Parsed::Key(KeyEvent::new(
                        KeyCode::Char(char::from(buf[1])),
                        KeyModifiers::ALT,
                    )),
                );
            }
            let bel = buf[2..]
                .iter()
                .position(|&b| b == b'\x07')
                .map(|p| 2 + p + 1);
            let st = buf[2..]
                .windows(2)
                .position(|w| w == b"\x1b\\")
                .map(|p| 2 + p + 2);
            match (bel, st) {
                (Some(a), Some(b)) => return ParseStep::Skip(a.min(b)),
                (Some(a), None) | (None, Some(a)) => return ParseStep::Skip(a),
                (None, None) => {}
            }
            if wait_esc && buf.len() < MAX_OSC_BYTES {
                ParseStep::NeedMore
            } else {
                ParseStep::Skip(buf.len().min(MAX_OSC_BYTES))
            }
        }
        b'\x1a' => ParseStep::Event(
            2,
            Parsed::Key(KeyEvent::new(
                KeyCode::Char('z'),
                KeyModifiers::CONTROL | KeyModifiers::ALT,
            )),
        ),
        _ => match parse_one(&buf[1..], wait_utf8, wait_esc) {
            ParseStep::Event(n, Parsed::Key(mut inner)) => {
                inner.modifiers |= KeyModifiers::ALT;
                ParseStep::Event(1 + n, Parsed::Key(inner))
            }
            ParseStep::Event(n, other) => ParseStep::Event(1 + n, other),
            ParseStep::Skip(n) => ParseStep::Skip(1 + n),
            ParseStep::NeedMore => ParseStep::NeedMore,
        },
    }
}

fn parse_csi(buf: &[u8], wait_esc: bool) -> ParseStep {
    if buf.len() == 2 {
        return if wait_esc {
            ParseStep::NeedMore
        } else {
            ParseStep::Event(
                2,
                Parsed::Key(KeyEvent::new(KeyCode::Char('['), KeyModifiers::ALT)),
            )
        };
    }
    if buf[2] == b'[' {
        if buf.len() == 3 {
            return if wait_esc {
                ParseStep::NeedMore
            } else {
                ParseStep::Skip(3)
            };
        }
        return ParseStep::Skip(4);
    }
    // Legacy X10 mouse report (`ESC [ M Cb Cx Cy`): skip cleanly.
    if buf[2] == b'M' {
        if buf.len() < 6 {
            return if wait_esc {
                ParseStep::NeedMore
            } else {
                ParseStep::Skip(buf.len())
            };
        }
        return ParseStep::Skip(6);
    }

    let Some(rel_end) = buf[2..].iter().position(|&b| (0x40..=0x7E).contains(&b)) else {
        return if wait_esc && buf.len() < MAX_CSI_BYTES {
            ParseStep::NeedMore
        } else {
            ParseStep::Skip(buf.len().min(MAX_CSI_BYTES))
        };
    };

    let end = 2 + rel_end;
    let consumed = end + 1;
    let final_byte = buf[end];

    if end == 2 {
        return match final_byte {
            b'A' => ParseStep::Event(consumed, Parsed::Key(KeyEvent::plain(KeyCode::Up))),
            b'B' => ParseStep::Event(consumed, Parsed::Key(KeyEvent::plain(KeyCode::Down))),
            b'C' => ParseStep::Event(consumed, Parsed::Key(KeyEvent::plain(KeyCode::Right))),
            b'D' => ParseStep::Event(consumed, Parsed::Key(KeyEvent::plain(KeyCode::Left))),
            b'H' => ParseStep::Event(consumed, Parsed::Key(KeyEvent::plain(KeyCode::Home))),
            b'F' => ParseStep::Event(consumed, Parsed::Key(KeyEvent::plain(KeyCode::End))),
            b'Z' => ParseStep::Event(consumed, Parsed::Key(KeyEvent::plain(KeyCode::BackTab))),
            b'I' => ParseStep::Event(consumed, Parsed::FocusGained),
            b'O' => ParseStep::Event(consumed, Parsed::FocusLost),
            b'P' => ParseStep::Event(consumed, Parsed::Key(KeyEvent::plain(KeyCode::F(1)))),
            b'Q' => ParseStep::Event(consumed, Parsed::Key(KeyEvent::plain(KeyCode::F(2)))),
            b'R' => ParseStep::Event(consumed, Parsed::Key(KeyEvent::plain(KeyCode::F(3)))),
            b'S' => ParseStep::Event(consumed, Parsed::Key(KeyEvent::plain(KeyCode::F(4)))),
            _ => ParseStep::Skip(consumed),
        };
    }

    let Ok(params) = std::str::from_utf8(&buf[2..end]) else {
        return ParseStep::Skip(consumed);
    };

    // SGR mouse events: `ESC [ < Cb ; Cx ; Cy M` (press/motion/wheel) or `m` (release).
    if let Some(sgr) = params.strip_prefix('<') {
        if matches!(final_byte, b'M' | b'm') {
            return parse_sgr_mouse(sgr, final_byte == b'M', consumed);
        }
        return ParseStep::Skip(consumed);
    }

    if params.starts_with(['?', '>', '=']) {
        return ParseStep::Skip(consumed);
    }

    match final_byte {
        b'~' => parse_csi_tilde(params, consumed),
        b'u' => parse_csi_u(params, consumed),
        b'A' | b'B' | b'C' | b'D' | b'F' | b'H' | b'P' | b'Q' | b'R' | b'S' => {
            parse_csi_modified(params, final_byte, consumed)
        }
        _ => ParseStep::Skip(consumed),
    }
}

fn parse_sgr_mouse(params: &str, is_press: bool, consumed: usize) -> ParseStep {
    let mut parts = params.split(';');
    let Some(cb) = parts.next().and_then(|s| s.parse::<u16>().ok()) else {
        return ParseStep::Skip(consumed);
    };
    let Some(cx) = parts.next().and_then(|s| s.parse::<u16>().ok()) else {
        return ParseStep::Skip(consumed);
    };
    let Some(cy) = parts.next().and_then(|s| s.parse::<u16>().ok()) else {
        return ParseStep::Skip(consumed);
    };
    if parts.next().is_some() || cx == 0 || cy == 0 || (cb & !0x7f) != 0 {
        return ParseStep::Skip(consumed);
    }

    let mut modifiers = KeyModifiers::NONE;
    if cb & 4 != 0 {
        modifiers |= KeyModifiers::SHIFT;
    }
    if cb & 8 != 0 {
        modifiers |= KeyModifiers::ALT;
    }
    if cb & 16 != 0 {
        modifiers |= KeyModifiers::CONTROL;
    }

    let col = cx - 1;
    let row = cy - 1;
    let wheel = cb & 64 != 0;
    let motion = cb & 32 != 0;
    let low = cb & 3;

    let (kind, button) = if wheel {
        if !is_press {
            return ParseStep::Skip(consumed);
        }
        match low {
            0 => (MouseKind::ScrollUp, None),
            1 => (MouseKind::ScrollDown, None),
            _ => return ParseStep::Skip(consumed),
        }
    } else if motion {
        if !is_press {
            return ParseStep::Skip(consumed);
        }
        match low {
            0 => (MouseKind::Drag, Some(MouseButton::Left)),
            1 => (MouseKind::Drag, Some(MouseButton::Middle)),
            2 => (MouseKind::Drag, Some(MouseButton::Right)),
            3 => (MouseKind::Move, None),
            _ => return ParseStep::Skip(consumed),
        }
    } else {
        let btn = match low {
            0 => Some(MouseButton::Left),
            1 => Some(MouseButton::Middle),
            2 => Some(MouseButton::Right),
            _ => None,
        };
        if is_press {
            if btn.is_none() {
                return ParseStep::Skip(consumed);
            }
            (MouseKind::Down, btn)
        } else {
            (MouseKind::Up, btn)
        }
    };

    ParseStep::Event(
        consumed,
        Parsed::Mouse(MouseEvent {
            kind,
            button,
            col,
            row,
            modifiers,
        }),
    )
}

fn parse_modifiers(mask: u8) -> KeyModifiers {
    let bits = mask.saturating_sub(1);
    let mut mods = KeyModifiers::NONE;
    if bits & 1 != 0 {
        mods |= KeyModifiers::SHIFT;
    }
    if bits & 2 != 0 {
        mods |= KeyModifiers::ALT;
    }
    if bits & 4 != 0 {
        mods |= KeyModifiers::CONTROL;
    }
    if bits & 8 != 0 {
        mods |= KeyModifiers::SUPER;
    }
    mods
}

fn parse_mod_and_release(part: Option<&str>) -> Option<(KeyModifiers, bool)> {
    let Some(raw) = part else {
        return Some((KeyModifiers::NONE, false));
    };
    let mut sub = raw.split(':');
    let mask = sub.next().and_then(|s| s.parse::<u8>().ok())?;
    let is_release = sub
        .next()
        .and_then(|s| s.parse::<u8>().ok())
        .is_some_and(|k| k == 3);
    Some((parse_modifiers(mask), is_release))
}

fn map_key_with_mods(code: KeyCode, mods: KeyModifiers) -> Parsed {
    let ev = KeyEvent::new(code, mods);
    if ev.is_ctrl_z() {
        return Parsed::Suspend;
    }
    if code == KeyCode::Tab && mods == KeyModifiers::SHIFT {
        return Parsed::Key(KeyEvent::plain(KeyCode::BackTab));
    }
    if let KeyCode::Char(ch) = code
        && mods == KeyModifiers::SHIFT
        && !ch.is_control()
    {
        return Parsed::Key(KeyEvent::plain(KeyCode::Char(ch)));
    }
    Parsed::Key(ev)
}

fn parse_csi_tilde(params: &str, consumed: usize) -> ParseStep {
    let mut split = params.split(';');
    let Some(first) = split.next().and_then(|s| s.parse::<u8>().ok()) else {
        return ParseStep::Skip(consumed);
    };
    let Some((mods, is_release)) = parse_mod_and_release(split.next()) else {
        return ParseStep::Skip(consumed);
    };
    if is_release {
        return ParseStep::Skip(consumed);
    }
    let code = match first {
        1 | 7 => KeyCode::Home,
        2 => KeyCode::Insert,
        3 => KeyCode::Delete,
        4 | 8 => KeyCode::End,
        5 => KeyCode::PageUp,
        6 => KeyCode::PageDown,
        11 => KeyCode::F(1),
        12 => KeyCode::F(2),
        13 => KeyCode::F(3),
        14 => KeyCode::F(4),
        15 => KeyCode::F(5),
        17 => KeyCode::F(6),
        18 => KeyCode::F(7),
        19 => KeyCode::F(8),
        20 => KeyCode::F(9),
        21 => KeyCode::F(10),
        23 => KeyCode::F(11),
        24 => KeyCode::F(12),
        _ => return ParseStep::Skip(consumed),
    };
    ParseStep::Event(consumed, map_key_with_mods(code, mods))
}

fn parse_csi_modified(params: &str, final_byte: u8, consumed: usize) -> ParseStep {
    let mut split = params.split(';');
    let first = split.next();
    let second = split.next();
    // Guard against misinterpreting a Cursor Position Report (`ESC [ row ; col R`)
    // as a modified F3 key unless the first parameter is `1` and a modifier is present.
    if matches!(final_byte, b'P' | b'Q' | b'R' | b'S') && (first != Some("1") || second.is_none()) {
        return ParseStep::Skip(consumed);
    }
    let Some((mods, is_release)) = parse_mod_and_release(second) else {
        return ParseStep::Skip(consumed);
    };
    if is_release {
        return ParseStep::Skip(consumed);
    }
    let code = match final_byte {
        b'A' => KeyCode::Up,
        b'B' => KeyCode::Down,
        b'C' => KeyCode::Right,
        b'D' => KeyCode::Left,
        b'F' => KeyCode::End,
        b'H' => KeyCode::Home,
        b'P' => KeyCode::F(1),
        b'Q' => KeyCode::F(2),
        b'R' => KeyCode::F(3),
        b'S' => KeyCode::F(4),
        _ => return ParseStep::Skip(consumed),
    };
    ParseStep::Event(consumed, map_key_with_mods(code, mods))
}

fn parse_csi_u(params: &str, consumed: usize) -> ParseStep {
    let mut split = params.split(';');
    let mut codepoints = split.next().unwrap_or_default().split(':');
    let Some(codepoint) = codepoints.next().and_then(|s| s.parse::<u32>().ok()) else {
        return ParseStep::Skip(consumed);
    };
    let Some((mut mods, is_release)) = parse_mod_and_release(split.next()) else {
        return ParseStep::Skip(consumed);
    };
    if is_release {
        return ParseStep::Skip(consumed);
    }
    let Some(ch) = char::from_u32(codepoint) else {
        return ParseStep::Skip(consumed);
    };
    let mut code = match ch {
        '\x1b' => KeyCode::Esc,
        '\r' => KeyCode::Enter,
        '\t' => KeyCode::Tab,
        '\x7f' => KeyCode::Backspace,
        other => KeyCode::Char(other),
    };
    if mods.contains(KeyModifiers::SHIFT)
        && let Some(shifted) = codepoints
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .and_then(char::from_u32)
    {
        code = KeyCode::Char(shifted);
        mods = mods.without(KeyModifiers::SHIFT);
    }
    ParseStep::Event(consumed, map_key_with_mods(code, mods))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8]) -> Vec<Parsed> {
        let mut p = Parser::new();
        p.push_bytes(bytes);
        p.parse(false, false);
        let mut out = Vec::new();
        while let Some(ev) = p.pop() {
            out.push(ev);
        }
        out
    }

    #[test]
    fn decodes_plain_utf8_arrows_function_keys_kitty_and_bracketed_paste() {
        assert_eq!(
            decode(b"a\xc3\xa9\r\t\x7f\x03\x1a"),
            vec![
                Parsed::Key(KeyEvent::plain(KeyCode::Char('a'))),
                Parsed::Key(KeyEvent::plain(KeyCode::Char('é'))),
                Parsed::Key(KeyEvent::plain(KeyCode::Enter)),
                Parsed::Key(KeyEvent::plain(KeyCode::Tab)),
                Parsed::Key(KeyEvent::plain(KeyCode::Backspace)),
                Parsed::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
                Parsed::Suspend,
            ]
        );
        assert_eq!(
            decode(b"\x1b[A\x1b[B\x1b[C\x1b[D\x1b[Z\x1b[2~\x1b[3~\x1b[5~\x1b[6~"),
            vec![
                Parsed::Key(KeyEvent::plain(KeyCode::Up)),
                Parsed::Key(KeyEvent::plain(KeyCode::Down)),
                Parsed::Key(KeyEvent::plain(KeyCode::Right)),
                Parsed::Key(KeyEvent::plain(KeyCode::Left)),
                Parsed::Key(KeyEvent::plain(KeyCode::BackTab)),
                Parsed::Key(KeyEvent::plain(KeyCode::Insert)),
                Parsed::Key(KeyEvent::plain(KeyCode::Delete)),
                Parsed::Key(KeyEvent::plain(KeyCode::PageUp)),
                Parsed::Key(KeyEvent::plain(KeyCode::PageDown)),
            ]
        );
        // Function keys F1..F12 (SS3 + CSI tilde + modified F1)
        assert_eq!(
            decode(b"\x1bOP\x1bOQ\x1bOR\x1bOS\x1b[15~\x1b[24~\x1b[1;5P"),
            vec![
                Parsed::Key(KeyEvent::plain(KeyCode::F(1))),
                Parsed::Key(KeyEvent::plain(KeyCode::F(2))),
                Parsed::Key(KeyEvent::plain(KeyCode::F(3))),
                Parsed::Key(KeyEvent::plain(KeyCode::F(4))),
                Parsed::Key(KeyEvent::plain(KeyCode::F(5))),
                Parsed::Key(KeyEvent::plain(KeyCode::F(12))),
                Parsed::Key(KeyEvent::new(KeyCode::F(1), KeyModifiers::CONTROL)),
            ]
        );
        // Kitty CSI-u: Shift+Enter, key release ignored, Ctrl+C, Shift+a:A
        assert_eq!(
            decode(b"\x1b[13;2u\x1b[97;1:3u\x1b[99;5u\x1b[97:65;2u"),
            vec![
                Parsed::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT)),
                Parsed::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
                Parsed::Key(KeyEvent::plain(KeyCode::Char('A'))),
            ]
        );
        // Bracketed paste
        assert_eq!(
            decode(b"\x1b[200~hello\nworld\x1b[201~"),
            vec![Parsed::Paste("hello\nworld".to_string())]
        );
    }

    #[test]
    fn decodes_sgr_mouse_and_focus_events() {
        assert_eq!(
            decode(
                b"\x1b[I\x1b[O\x1b[<0;12;5M\x1b[<0;12;5m\x1b[<32;15;6M\x1b[<35;20;8M\x1b[<64;3;4M\x1b[<69;3;4M"
            ),
            vec![
                Parsed::FocusGained,
                Parsed::FocusLost,
                Parsed::Mouse(MouseEvent {
                    kind: MouseKind::Down,
                    button: Some(MouseButton::Left),
                    col: 11,
                    row: 4,
                    modifiers: KeyModifiers::NONE,
                }),
                Parsed::Mouse(MouseEvent {
                    kind: MouseKind::Up,
                    button: Some(MouseButton::Left),
                    col: 11,
                    row: 4,
                    modifiers: KeyModifiers::NONE,
                }),
                Parsed::Mouse(MouseEvent {
                    kind: MouseKind::Drag,
                    button: Some(MouseButton::Left),
                    col: 14,
                    row: 5,
                    modifiers: KeyModifiers::NONE,
                }),
                Parsed::Mouse(MouseEvent {
                    kind: MouseKind::Move,
                    button: None,
                    col: 19,
                    row: 7,
                    modifiers: KeyModifiers::NONE,
                }),
                Parsed::Mouse(MouseEvent {
                    kind: MouseKind::ScrollUp,
                    button: None,
                    col: 2,
                    row: 3,
                    modifiers: KeyModifiers::NONE,
                }),
                Parsed::Mouse(MouseEvent {
                    kind: MouseKind::ScrollDown,
                    button: None,
                    col: 2,
                    row: 3,
                    modifiers: KeyModifiers::SHIFT,
                }),
            ]
        );
        // Extra mouse buttons (cb >= 128) must be skipped rather than misparsed as Left/Right.
        assert_eq!(decode(b"\x1b[<128;5;5M\x1b[<160;5;5M"), vec![]);
        // Unterminated OSC payload must be skipped completely on timeout without leaking keystrokes.
        assert_eq!(decode(b"\x1b]2;unterminated-title"), vec![]);
    }

    #[test]
    fn lone_escape_waits_when_wait_esc_is_true_then_resolves_to_esc() {
        let mut p = Parser::new();
        p.push_bytes(b"\x1b");
        p.parse(true, true);
        assert!(!p.has_queued());
        assert!(p.needs_esc_grace());
        p.parse(true, false);
        assert_eq!(p.pop(), Some(Parsed::Key(KeyEvent::plain(KeyCode::Esc))));
    }

    #[test]
    fn split_utf8_waits_for_remaining_bytes() {
        let mut p = Parser::new();
        p.push_bytes(&[0xF0, 0x9F]);
        p.parse(true, true);
        assert!(!p.has_queued());
        assert!(!p.needs_esc_grace());
        p.push_bytes(&[0x9A, 0x80]);
        p.parse(true, true);
        assert_eq!(
            p.pop(),
            Some(Parsed::Key(KeyEvent::plain(KeyCode::Char('🚀'))))
        );
    }

    #[test]
    fn shift_arrows_and_ctrl_chords_decode_cleanly() {
        assert_eq!(
            decode(b"\x1b[1;2D\x1b[1;5C\x01"),
            vec![
                Parsed::Key(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT)),
                Parsed::Key(KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL)),
                Parsed::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL)),
            ]
        );
    }

    #[test]
    fn oversize_bracketed_paste_discards_tail_until_end_marker_without_live_keys() {
        let mut p = Parser::new();
        p.push_bytes(b"\x1b[200~");
        let chunk = vec![b'a'; 64 * 1024];
        for _ in 0..16 {
            p.push_bytes(&chunk);
            p.parse(true, true);
            assert!(
                !p.has_queued(),
                "paste must not emit before end marker while waiting"
            );
        }
        p.push_bytes(b"qqq\x03ddd\x1b[20");
        p.parse(true, true);
        assert!(
            !p.has_queued(),
            "oversize paste tail must be discarded and never parsed as live keystrokes"
        );
        p.push_bytes(b"1~x");
        p.parse(true, true);

        let Some(Parsed::Paste(text)) = p.pop() else {
            panic!("expected capped Paste event once end marker arrived");
        };
        assert_eq!(text.len(), MAX_PASTE_BYTES);
        assert!(text.bytes().all(|b| b == b'a'));
        assert_eq!(
            p.pop(),
            Some(Parsed::Key(KeyEvent::plain(KeyCode::Char('x'))))
        );
        assert_eq!(p.pop(), None);
    }

    #[test]
    fn oversize_paste_trims_partial_utf8_and_handles_split_start_and_eof() {
        let mut p = Parser::new();
        p.push_bytes(b"\x1b[20");
        p.parse(true, true);
        assert!(!p.has_queued());

        p.push_bytes(b"0~");
        let prefix = vec![b'z'; MAX_PASTE_BYTES - 2];
        p.push_bytes(&prefix);
        p.push_bytes("🦀trailing-q\x03\x1b[201~k".as_bytes());
        p.parse(true, true);

        let Some(Parsed::Paste(text)) = p.pop() else {
            panic!("expected capped Paste event after split start marker");
        };
        assert_eq!(text.len(), MAX_PASTE_BYTES - 2);
        assert!(!text.contains('\u{FFFD}'));
        assert_eq!(
            p.pop(),
            Some(Parsed::Key(KeyEvent::plain(KeyCode::Char('k'))))
        );
        assert_eq!(p.pop(), None);

        p.push_bytes(b"\x1b[200~partial-before-eof");
        p.parse(true, true);
        p.parse(false, false);
        assert_eq!(
            p.pop(),
            Some(Parsed::Paste("partial-before-eof".to_string()))
        );
    }
}
