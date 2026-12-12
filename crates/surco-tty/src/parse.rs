//! Pure VT/SS3/CSI/Kitty/bracketed-paste byte-stream parser.
//!
//! Translates raw terminal input bytes into [`Parsed`] events (`Stroke`,
//! `Paste`, or `Suspend`). Runs identically on every OS and is tested byte by
//! byte without requiring a TTY.

use std::collections::VecDeque;

use surco_core::{Key, Mods, Stroke};

const MAX_CSI_BYTES: usize = 256;
const MAX_OSC_BYTES: usize = 4096;
const MAX_PASTE_BYTES: usize = 1024 * 1024;

/// A single decoded input event from a terminal byte stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// A logical keystroke (key releases are dropped by the parser).
    Stroke(Stroke),
    /// A bracketed-paste payload (`ESC [ 200 ~ ... ESC [ 201 ~`).
    Paste(String),
    /// Terminal suspend chord (`Ctrl-Z`).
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
    /// that warrants a single short grace wait before resolving as `Decline` or
    /// `Alt` chord.
    #[must_use]
    pub fn needs_esc_grace(&self) -> bool {
        self.paste.is_none()
            && self.buf.first() == Some(&b'\x1b')
            && !self.buf.starts_with(PASTE_START)
            && !(self.buf.len() > 1 && is_incomplete_utf8(&self.buf[1..]))
    }
}

/// Converts bracketed-paste text into [`Stroke`]s when `typing` is `true`.
///
/// Line breaks (`\r\n`, `\r`, `\n`) fold into spaces unless `multiline` is
/// `true` (in which case they become `Stroke::Enter`), tabs become spaces, and
/// other control characters are dropped. When `typing` is `false`, returns an
/// empty vector so pasted text never triggers navigation shortcuts.
#[must_use]
pub fn pasted_strokes(text: &str, typing: bool, multiline: bool) -> Vec<Stroke> {
    if !typing {
        return Vec::new();
    }
    let mut strokes = Vec::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                let _ = chars.next_if_eq(&'\n');
                if multiline {
                    strokes.push(Stroke::Enter);
                } else {
                    strokes.push(Stroke::Char(' '));
                }
            }
            '\n' => {
                if multiline {
                    strokes.push(Stroke::Enter);
                } else {
                    strokes.push(Stroke::Char(' '));
                }
            }
            '\t' => strokes.push(Stroke::Char(' ')),
            other if !other.is_control() => strokes.push(Stroke::Char(other)),
            _ => {}
        }
    }
    strokes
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
        b'\r' => ParseStep::Event(1, Parsed::Stroke(Stroke::Enter)),
        b'\t' => ParseStep::Event(1, Parsed::Stroke(Stroke::Tab)),
        b'\x7f' => ParseStep::Event(1, Parsed::Stroke(Stroke::Backspace)),
        b'\x03' => ParseStep::Event(1, Parsed::Stroke(Stroke::Interrupt)),
        b'\x1a' => ParseStep::Event(1, Parsed::Suspend),
        b'\0' => ParseStep::Event(1, Parsed::Stroke(Stroke::Chord(Mods::CTRL, Key::Char(' ')))),
        c @ b'\x01'..=b'\x19' => {
            let letter = char::from(c - 0x01 + b'a');
            ParseStep::Event(
                1,
                Parsed::Stroke(Stroke::Chord(Mods::CTRL, Key::Char(letter))),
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
        return ParseStep::Event(1, Parsed::Stroke(Stroke::Char(char::from(first))));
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
            Some(ch) => ParseStep::Event(expected_len, Parsed::Stroke(Stroke::Char(ch))),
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
            ParseStep::Event(1, Parsed::Stroke(Stroke::Decline))
        };
    }
    match buf[1] {
        b'[' => parse_csi(buf, wait_utf8, wait_esc),
        b'O' => {
            if buf.len() == 2 {
                return if wait_esc {
                    ParseStep::NeedMore
                } else {
                    ParseStep::Event(
                        2,
                        Parsed::Stroke(Stroke::Chord(
                            Mods {
                                alt: true,
                                shift: true,
                                ..Mods::default()
                            },
                            Key::Char('O'),
                        )),
                    )
                };
            }
            let stroke = match buf[2] {
                b'A' => Some(Stroke::Up),
                b'B' => Some(Stroke::Down),
                b'C' => Some(Stroke::Right),
                b'D' => Some(Stroke::Left),
                b'H' => Some(Stroke::Home),
                b'F' => Some(Stroke::End),
                _ => None,
            };
            match stroke {
                Some(s) => ParseStep::Event(3, Parsed::Stroke(s)),
                None => ParseStep::Skip(3),
            }
        }
        b'\x1b' => ParseStep::Event(1, Parsed::Stroke(Stroke::Decline)),
        b']' | b'P' | b'^' | b'_' => {
            if buf.len() == 2 && !wait_esc {
                return ParseStep::Event(
                    2,
                    Parsed::Stroke(Stroke::Chord(Mods::ALT, Key::Char(char::from(buf[1])))),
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
                ParseStep::Skip(2)
            }
        }
        _ => match parse_one(&buf[1..], wait_utf8, wait_esc) {
            ParseStep::Event(n, Parsed::Stroke(inner)) => {
                let with_alt = add_alt(inner);
                match with_alt {
                    Some(stroke) => ParseStep::Event(1 + n, Parsed::Stroke(stroke)),
                    None => ParseStep::Skip(1 + n),
                }
            }
            ParseStep::Event(n, other) => ParseStep::Event(1 + n, other),
            ParseStep::Skip(n) => ParseStep::Skip(1 + n),
            ParseStep::NeedMore => ParseStep::NeedMore,
        },
    }
}

fn add_alt(stroke: Stroke) -> Option<Stroke> {
    match stroke {
        Stroke::Char(ch) => Some(Stroke::Chord(Mods::ALT, Key::Char(ch))),
        Stroke::Enter => Some(Stroke::Chord(Mods::ALT, Key::Enter)),
        Stroke::Tab => Some(Stroke::Chord(Mods::ALT, Key::Tab)),
        Stroke::Backspace => Some(Stroke::Chord(Mods::ALT, Key::Backspace)),
        Stroke::Delete => Some(Stroke::Chord(Mods::ALT, Key::Delete)),
        Stroke::Left => Some(Stroke::Chord(Mods::ALT, Key::Left)),
        Stroke::Right => Some(Stroke::Chord(Mods::ALT, Key::Right)),
        Stroke::Up => Some(Stroke::Chord(Mods::ALT, Key::Up)),
        Stroke::Down => Some(Stroke::Chord(Mods::ALT, Key::Down)),
        Stroke::Home => Some(Stroke::Chord(Mods::ALT, Key::Home)),
        Stroke::End => Some(Stroke::Chord(Mods::ALT, Key::End)),
        Stroke::PageUp => Some(Stroke::Chord(Mods::ALT, Key::PageUp)),
        Stroke::PageDown => Some(Stroke::Chord(Mods::ALT, Key::PageDown)),
        Stroke::Chord(mut mods, key) => {
            mods.alt = true;
            Some(Stroke::Chord(mods, key))
        }
        Stroke::BackTab | Stroke::Decline | Stroke::Interrupt => None,
    }
}

fn parse_csi(buf: &[u8], _wait_utf8: bool, wait_esc: bool) -> ParseStep {
    if buf.len() == 2 {
        return if wait_esc {
            ParseStep::NeedMore
        } else {
            ParseStep::Event(2, Parsed::Stroke(Stroke::Chord(Mods::ALT, Key::Char('['))))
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
            b'A' => ParseStep::Event(consumed, Parsed::Stroke(Stroke::Up)),
            b'B' => ParseStep::Event(consumed, Parsed::Stroke(Stroke::Down)),
            b'C' => ParseStep::Event(consumed, Parsed::Stroke(Stroke::Right)),
            b'D' => ParseStep::Event(consumed, Parsed::Stroke(Stroke::Left)),
            b'H' => ParseStep::Event(consumed, Parsed::Stroke(Stroke::Home)),
            b'F' => ParseStep::Event(consumed, Parsed::Stroke(Stroke::End)),
            b'Z' => ParseStep::Event(consumed, Parsed::Stroke(Stroke::BackTab)),
            _ => ParseStep::Skip(consumed),
        };
    }

    let Ok(params) = std::str::from_utf8(&buf[2..end]) else {
        return ParseStep::Skip(consumed);
    };
    if params.starts_with(['?', '>', '<', '=']) {
        return ParseStep::Skip(consumed);
    }

    match final_byte {
        b'~' => parse_csi_tilde(params, consumed),
        b'u' => parse_csi_u(params, consumed),
        b'A' | b'B' | b'C' | b'D' | b'F' | b'H' => parse_csi_modified(params, final_byte, consumed),
        _ => ParseStep::Skip(consumed),
    }
}

fn parse_modifiers(mask: u8) -> Mods {
    let bits = mask.saturating_sub(1);
    Mods {
        shift: bits & 1 != 0,
        alt: bits & 2 != 0,
        control: bits & 4 != 0,
        command: bits & 8 != 0,
    }
}

fn parse_mod_and_release(part: Option<&str>) -> (Mods, bool) {
    let Some(raw) = part else {
        return (Mods::default(), false);
    };
    let mut sub = raw.split(':');
    let Some(mask) = sub.next().and_then(|s| s.parse::<u8>().ok()) else {
        return (Mods::default(), false);
    };
    let is_release = sub
        .next()
        .and_then(|s| s.parse::<u8>().ok())
        .is_some_and(|k| k == 3);
    (parse_modifiers(mask), is_release)
}

fn map_key_with_mods(key: Key, mods: Mods) -> Option<Parsed> {
    let control_only = mods.control && !mods.alt;
    if let Key::Char('c' | 'C') = key
        && control_only
        && !mods.command
    {
        return Some(Parsed::Stroke(Stroke::Interrupt));
    }
    if let Key::Char('z' | 'Z') = key
        && control_only
        && !mods.command
        && !mods.shift
    {
        return Some(Parsed::Suspend);
    }
    if !mods.any() {
        let plain = match key {
            Key::Char(ch) => Stroke::Char(ch),
            Key::Enter => Stroke::Enter,
            Key::Tab => Stroke::Tab,
            Key::Backspace => Stroke::Backspace,
            Key::Delete => Stroke::Delete,
            Key::Left => Stroke::Left,
            Key::Right => Stroke::Right,
            Key::Up => Stroke::Up,
            Key::Down => Stroke::Down,
            Key::Home => Stroke::Home,
            Key::End => Stroke::End,
            Key::PageUp => Stroke::PageUp,
            Key::PageDown => Stroke::PageDown,
        };
        return Some(Parsed::Stroke(plain));
    }
    if key == Key::Tab && mods == Mods::SHIFT {
        return Some(Parsed::Stroke(Stroke::BackTab));
    }
    // Windows AltGr (Control + Alt) with printable character -> Char.
    if let Key::Char(ch) = key
        && ((mods.control && mods.alt && !mods.command)
            || (mods.shift && !mods.control && !mods.alt && !mods.command))
        && !ch.is_control()
    {
        return Some(Parsed::Stroke(Stroke::Char(ch)));
    }
    Some(Parsed::Stroke(Stroke::Chord(mods, key)))
}

fn parse_csi_tilde(params: &str, consumed: usize) -> ParseStep {
    let mut split = params.split(';');
    let Some(first) = split.next().and_then(|s| s.parse::<u8>().ok()) else {
        return ParseStep::Skip(consumed);
    };
    let (mods, is_release) = parse_mod_and_release(split.next());
    if is_release {
        return ParseStep::Skip(consumed);
    }
    let key = match first {
        1 | 7 => Key::Home,
        3 => Key::Delete,
        4 | 8 => Key::End,
        5 => Key::PageUp,
        6 => Key::PageDown,
        _ => return ParseStep::Skip(consumed),
    };
    match map_key_with_mods(key, mods) {
        Some(ev) => ParseStep::Event(consumed, ev),
        None => ParseStep::Skip(consumed),
    }
}

fn parse_csi_modified(params: &str, final_byte: u8, consumed: usize) -> ParseStep {
    let mut split = params.split(';');
    let _first = split.next();
    let (mods, is_release) = parse_mod_and_release(split.next());
    if is_release {
        return ParseStep::Skip(consumed);
    }
    let key = match final_byte {
        b'A' => Key::Up,
        b'B' => Key::Down,
        b'C' => Key::Right,
        b'D' => Key::Left,
        b'F' => Key::End,
        b'H' => Key::Home,
        _ => return ParseStep::Skip(consumed),
    };
    match map_key_with_mods(key, mods) {
        Some(ev) => ParseStep::Event(consumed, ev),
        None => ParseStep::Skip(consumed),
    }
}

fn parse_csi_u(params: &str, consumed: usize) -> ParseStep {
    let mut split = params.split(';');
    let mut codepoints = split.next().unwrap_or_default().split(':');
    let Some(codepoint) = codepoints.next().and_then(|s| s.parse::<u32>().ok()) else {
        return ParseStep::Skip(consumed);
    };
    let (mut mods, is_release) = parse_mod_and_release(split.next());
    if is_release {
        return ParseStep::Skip(consumed);
    }
    let Some(ch) = char::from_u32(codepoint) else {
        return ParseStep::Skip(consumed);
    };
    if ch == '\x1b' {
        return ParseStep::Event(consumed, Parsed::Stroke(Stroke::Decline));
    }
    let mut key = match ch {
        '\r' => Key::Enter,
        '\t' => Key::Tab,
        '\x7f' => Key::Backspace,
        other => Key::Char(other),
    };
    if mods.shift
        && let Some(shifted) = codepoints
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .and_then(char::from_u32)
    {
        key = Key::Char(shifted);
        mods.shift = false;
    }
    match map_key_with_mods(key, mods) {
        Some(ev) => ParseStep::Event(consumed, ev),
        None => ParseStep::Skip(consumed),
    }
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
    fn decodes_plain_utf8_arrows_kitty_and_bracketed_paste() {
        assert_eq!(
            decode(b"a\xc3\xa9\r\t\x7f\x03\x1a"),
            vec![
                Parsed::Stroke(Stroke::Char('a')),
                Parsed::Stroke(Stroke::Char('é')),
                Parsed::Stroke(Stroke::Enter),
                Parsed::Stroke(Stroke::Tab),
                Parsed::Stroke(Stroke::Backspace),
                Parsed::Stroke(Stroke::Interrupt),
                Parsed::Suspend,
            ]
        );
        assert_eq!(
            decode(b"\x1b[A\x1b[B\x1b[C\x1b[D\x1b[Z\x1b[5~\x1b[6~\x1b[3~"),
            vec![
                Parsed::Stroke(Stroke::Up),
                Parsed::Stroke(Stroke::Down),
                Parsed::Stroke(Stroke::Right),
                Parsed::Stroke(Stroke::Left),
                Parsed::Stroke(Stroke::BackTab),
                Parsed::Stroke(Stroke::PageUp),
                Parsed::Stroke(Stroke::PageDown),
                Parsed::Stroke(Stroke::Delete),
            ]
        );
        // Kitty CSI-u: Shift+Enter, key release ignored, Ctrl-C
        assert_eq!(
            decode(b"\x1b[13;2u\x1b[97;1:3u\x1b[99;5u"),
            vec![
                Parsed::Stroke(Stroke::Chord(Mods::SHIFT, Key::Enter)),
                Parsed::Stroke(Stroke::Interrupt),
            ]
        );
        // Bracketed paste
        assert_eq!(
            decode(b"\x1b[200~hello\nworld\x1b[201~"),
            vec![Parsed::Paste("hello\nworld".to_string())]
        );
    }

    #[test]
    fn lone_escape_waits_when_wait_esc_is_true_then_resolves_to_decline() {
        let mut p = Parser::new();
        p.push_bytes(b"\x1b");
        p.parse(true, true);
        assert!(!p.has_queued());
        assert!(p.needs_esc_grace());
        p.parse(true, false);
        assert_eq!(p.pop(), Some(Parsed::Stroke(Stroke::Decline)));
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
        assert_eq!(p.pop(), Some(Parsed::Stroke(Stroke::Char('🚀'))));
    }

    #[test]
    fn shift_arrows_and_ctrl_chords_decode_cleanly() {
        assert_eq!(
            decode(b"\x1b[1;2D\x1b[1;5C\x01"),
            vec![
                Parsed::Stroke(Stroke::Chord(Mods::SHIFT, Key::Left)),
                Parsed::Stroke(Stroke::Chord(Mods::CTRL, Key::Right)),
                Parsed::Stroke(Stroke::Chord(Mods::CTRL, Key::Char('a'))),
            ]
        );
    }

    #[test]
    fn oversize_bracketed_paste_discards_tail_until_end_marker_without_live_strokes() {
        let mut p = Parser::new();
        p.push_bytes(b"\x1b[200~");
        // Stream 1.5 MiB in chunks containing 'q' and Ctrl-C in the oversize tail.
        let chunk = vec![b'a'; 64 * 1024];
        for _ in 0..16 {
            p.push_bytes(&chunk);
            p.parse(true, true);
            assert!(
                !p.has_queued(),
                "paste must not emit before end marker while waiting"
            );
        }
        // Tail past MAX_PASTE_BYTES contains dangerous commands (`q`, `\x03`) and a split `\x1b[201~`.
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
        assert_eq!(p.pop(), Some(Parsed::Stroke(Stroke::Char('x'))));
        assert_eq!(p.pop(), None);
    }

    #[test]
    fn oversize_paste_trims_partial_utf8_and_handles_split_start_and_eof() {
        // Split `\x1b[200~` start marker across chunks + 4-byte UTF-8 boundary split at MAX_PASTE_BYTES.
        let mut p = Parser::new();
        p.push_bytes(b"\x1b[20");
        p.parse(true, true);
        assert!(!p.has_queued());

        p.push_bytes(b"0~");
        let prefix = vec![b'z'; MAX_PASTE_BYTES - 2];
        p.push_bytes(&prefix);
        // 4-byte UTF-8 char '🦀' starts 2 bytes before the 1 MiB cap; its trailing 2 bytes overflow.
        p.push_bytes("🦀trailing-q\x03\x1b[201~k".as_bytes());
        p.parse(true, true);

        let Some(Parsed::Paste(text)) = p.pop() else {
            panic!("expected capped Paste event after split start marker");
        };
        // Incomplete 2-byte prefix of '🦀' must be trimmed cleanly without U+FFFD replacement.
        assert_eq!(text.len(), MAX_PASTE_BYTES - 2);
        assert!(!text.contains('\u{FFFD}'));
        assert_eq!(p.pop(), Some(Parsed::Stroke(Stroke::Char('k'))));
        assert_eq!(p.pop(), None);

        // EOF during an unterminated bracketed paste flushes cleanly without panic.
        p.push_bytes(b"\x1b[200~partial-before-eof");
        p.parse(true, true);
        assert!(!p.has_queued());
        p.parse(false, false);
        assert_eq!(
            p.pop(),
            Some(Parsed::Paste(String::from("partial-before-eof")))
        );
        assert_eq!(p.pop(), None);
    }
}
