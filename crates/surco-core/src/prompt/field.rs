//! Grapheme-accurate single-line ([`TextField`]) and multi-line ([`TextArea`])
//! editable text models shared by terminal, browser, and desktop hosts.

use unicode_segmentation::UnicodeSegmentation;

use crate::text::one_line;

use super::stroke::{Key, Mods, Stroke};

/// Byte-offset selection inside a UTF-8 string, guaranteed to lie on extended
/// grapheme boundaries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Selection {
    /// Start of selection (equals `head` when collapsed).
    pub anchor: usize,
    /// Caret position; may be before `anchor` for a backward selection.
    pub head: usize,
}

impl Selection {
    #[must_use]
    pub const fn collapsed(offset: usize) -> Self {
        Self {
            anchor: offset,
            head: offset,
        }
    }

    #[must_use]
    pub const fn range(self) -> (usize, usize) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}

/// A finalized single-line typed answer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Typed {
    /// Normalized single-line value (runs of whitespace collapsed to one space).
    pub value: String,
    /// Raw buffer prior to whitespace collapsing.
    pub line: String,
    /// True if multi-line pasted text was folded onto one line.
    pub folded: bool,
}

/// Outcome of applying one stroke to a [`TextField`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Edit {
    Editing,
    Answered(Typed),
    Declined,
    Interrupted,
}

/// Snaps a byte offset in `text` backward to the nearest extended grapheme boundary.
#[must_use]
pub fn snap_grapheme(text: &str, offset: usize) -> usize {
    let clamped = offset.min(text.len());
    if clamped == text.len() {
        return clamped;
    }
    let mut best = 0;
    for (idx, _) in text.grapheme_indices(true) {
        if idx <= clamped {
            best = idx;
        } else {
            break;
        }
    }
    best
}

fn prev_grapheme(text: &str, offset: usize) -> usize {
    let pos = snap_grapheme(text, offset);
    if pos == 0 {
        return 0;
    }
    let mut prev = 0;
    for (idx, _) in text.grapheme_indices(true) {
        if idx >= pos {
            break;
        }
        prev = idx;
    }
    prev
}

fn next_grapheme(text: &str, offset: usize) -> usize {
    let pos = snap_grapheme(text, offset);
    if pos >= text.len() {
        return text.len();
    }
    for (idx, g) in text.grapheme_indices(true) {
        if idx == pos {
            return idx + g.len();
        }
    }
    text.len()
}

fn is_word_grapheme(g: &str) -> bool {
    g.chars().any(|c| c.is_alphanumeric() || c == '_')
}

fn prev_word(text: &str, offset: usize) -> usize {
    let pos = snap_grapheme(text, offset);
    let clusters: Vec<(usize, &str)> = text[..pos].grapheme_indices(true).collect();
    let mut i = clusters.len();
    while i > 0 && !is_word_grapheme(clusters[i - 1].1) {
        i -= 1;
    }
    while i > 0 && is_word_grapheme(clusters[i - 1].1) {
        i -= 1;
    }
    clusters.get(i).map_or(0, |(idx, _)| *idx)
}

fn next_word(text: &str, offset: usize) -> usize {
    let pos = snap_grapheme(text, offset);
    let clusters: Vec<(usize, &str)> = text[pos..].grapheme_indices(true).collect();
    let mut i = 0;
    while i < clusters.len() && is_word_grapheme(clusters[i].1) {
        i += 1;
    }
    while i < clusters.len() && !is_word_grapheme(clusters[i].1) {
        i += 1;
    }
    clusters.get(i).map_or(text.len(), |(rel, _)| pos + *rel)
}

fn sanitize_single_line(raw: &str) -> (String, bool) {
    let folded = raw.lines().filter(|row| !row.trim().is_empty()).count() > 1;
    let cleaned = raw.replace("\r\n", "\n").replace(['\r', '\n'], " ");
    (cleaned, folded)
}

/// Single-line text editor moving on Unicode grapheme boundaries with selection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct TextField {
    value: String,
    selection: Selection,
    folded_paste: bool,
}

impl TextField {
    /// Creates a field pre-populated with `text` and caret at the end.
    #[must_use]
    pub fn holding(text: &str) -> Self {
        let (value, folded_paste) = sanitize_single_line(text);
        let end = value.len();
        Self {
            value,
            selection: Selection::collapsed(end),
            folded_paste,
        }
    }

    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    #[must_use]
    pub const fn selection(&self) -> Selection {
        self.selection
    }

    /// Replaces value and selection from a native host input control (`Input::Edit`).
    /// Strips line breaks and snaps offsets onto grapheme boundaries.
    pub fn set(&mut self, value: impl AsRef<str>, selection: Selection) {
        let raw = value.as_ref();
        let (cleaned, folded) = sanitize_single_line(raw);
        let anchor = snap_grapheme(&cleaned, selection.anchor);
        let head = snap_grapheme(&cleaned, selection.head);
        self.value = cleaned;
        self.selection = Selection { anchor, head };
        if folded {
            self.folded_paste = true;
        }
    }

    /// Pastes text as one atomic replacement, collapsing line breaks to spaces.
    pub fn paste(&mut self, text: &str) {
        let (cleaned, folded) = sanitize_single_line(text);
        if folded {
            self.folded_paste = true;
        }
        self.replace_selection(&cleaned);
    }

    /// The text before and after the caret (`selection.head`).
    #[must_use]
    pub fn split(&self) -> (&str, &str) {
        let at = snap_grapheme(&self.value, self.selection.head);
        (&self.value[..at], &self.value[at..])
    }

    /// Applies one keystroke from a terminal host.
    pub fn press(&mut self, stroke: Stroke) -> Edit {
        match stroke {
            Stroke::Char(ch) if ch != '\n' && ch != '\r' => {
                let mut buf = [0u8; 4];
                self.replace_selection(ch.encode_utf8(&mut buf));
            }
            Stroke::Backspace => {
                if !self.selection.is_empty() {
                    self.replace_selection("");
                } else if self.selection.head > 0 {
                    let prev = prev_grapheme(&self.value, self.selection.head);
                    self.value.replace_range(prev..self.selection.head, "");
                    self.selection = Selection::collapsed(prev);
                }
            }
            Stroke::Delete => {
                if !self.selection.is_empty() {
                    self.replace_selection("");
                } else if self.selection.head < self.value.len() {
                    let next = next_grapheme(&self.value, self.selection.head);
                    self.value.replace_range(self.selection.head..next, "");
                }
            }
            Stroke::Left => {
                let target = if !self.selection.is_empty() {
                    self.selection.range().0
                } else {
                    prev_grapheme(&self.value, self.selection.head)
                };
                self.selection = Selection::collapsed(target);
            }
            Stroke::Right => {
                let target = if !self.selection.is_empty() {
                    self.selection.range().1
                } else {
                    next_grapheme(&self.value, self.selection.head)
                };
                self.selection = Selection::collapsed(target);
            }
            Stroke::Home => self.selection = Selection::collapsed(0),
            Stroke::End => self.selection = Selection::collapsed(self.value.len()),
            Stroke::Chord(mods, key) => self.apply_chord(mods, key),
            Stroke::Enter => return Edit::Answered(self.answer()),
            Stroke::Decline => return Edit::Declined,
            Stroke::Interrupt => return Edit::Interrupted,
            Stroke::Char(_)
            | Stroke::Tab
            | Stroke::BackTab
            | Stroke::Up
            | Stroke::Down
            | Stroke::PageUp
            | Stroke::PageDown => {}
        }
        Edit::Editing
    }

    fn apply_chord(&mut self, mods: Mods, key: Key) {
        let word_mod = mods.control || mods.alt;
        match key {
            Key::Left => {
                let head = if word_mod {
                    prev_word(&self.value, self.selection.head)
                } else {
                    prev_grapheme(&self.value, self.selection.head)
                };
                if mods.shift {
                    self.selection.head = head;
                } else {
                    self.selection = Selection::collapsed(head);
                }
            }
            Key::Right => {
                let head = if word_mod {
                    next_word(&self.value, self.selection.head)
                } else {
                    next_grapheme(&self.value, self.selection.head)
                };
                if mods.shift {
                    self.selection.head = head;
                } else {
                    self.selection = Selection::collapsed(head);
                }
            }
            Key::Home => {
                if mods.shift {
                    self.selection.head = 0;
                } else {
                    self.selection = Selection::collapsed(0);
                }
            }
            Key::End => {
                let end = self.value.len();
                if mods.shift {
                    self.selection.head = end;
                } else {
                    self.selection = Selection::collapsed(end);
                }
            }
            Key::Backspace if word_mod => {
                if !self.selection.is_empty() {
                    self.replace_selection("");
                } else {
                    let prev = prev_word(&self.value, self.selection.head);
                    self.value.replace_range(prev..self.selection.head, "");
                    self.selection = Selection::collapsed(prev);
                }
            }
            Key::Delete if word_mod => {
                if !self.selection.is_empty() {
                    self.replace_selection("");
                } else {
                    let next = next_word(&self.value, self.selection.head);
                    self.value.replace_range(self.selection.head..next, "");
                }
            }
            Key::Char('a') if mods.control && !mods.alt && !mods.command => {
                self.selection = Selection::collapsed(0);
            }
            Key::Char('e') if mods.control && !mods.alt && !mods.command => {
                self.selection = Selection::collapsed(self.value.len());
            }
            Key::Char('u') if mods.control && !mods.alt && !mods.command => {
                let head = self.selection.head;
                self.value.replace_range(0..head, "");
                self.selection = Selection::collapsed(0);
            }
            Key::Char('k') if mods.control && !mods.alt && !mods.command => {
                let head = self.selection.head;
                self.value.truncate(head);
                self.selection = Selection::collapsed(head);
            }
            Key::Char('w') if mods.control && !mods.alt && !mods.command => {
                let prev = prev_word(&self.value, self.selection.head);
                self.value.replace_range(prev..self.selection.head, "");
                self.selection = Selection::collapsed(prev);
            }
            _ => {}
        }
    }

    fn replace_selection(&mut self, insert: &str) {
        let (start, end) = self.selection.range();
        let start = snap_grapheme(&self.value, start);
        let end = snap_grapheme(&self.value, end);
        self.value.replace_range(start..end, insert);
        let new_pos = start + insert.len();
        self.selection = Selection::collapsed(new_pos);
    }

    /// Reads the finalized answer without ending editing.
    #[must_use]
    pub fn answer(&self) -> Typed {
        Typed {
            value: one_line(&self.value),
            line: self.value.clone(),
            folded: self.folded_paste,
        }
    }
}

/// Multi-line text editor moving on Unicode grapheme boundaries with selection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct TextAreaState {
    value: String,
    selection: Selection,
}

impl TextAreaState {
    #[must_use]
    pub fn holding(text: impl Into<String>) -> Self {
        let value = text.into().replace("\r\n", "\n").replace('\r', "\n");
        let end = value.len();
        Self {
            value,
            selection: Selection::collapsed(end),
        }
    }

    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    #[must_use]
    pub const fn selection(&self) -> Selection {
        self.selection
    }

    /// Replaces value and selection from a native host multi-line control.
    pub fn set(&mut self, value: impl AsRef<str>, selection: Selection) {
        let cleaned = value.as_ref().replace("\r\n", "\n").replace('\r', "\n");
        let anchor = snap_grapheme(&cleaned, selection.anchor);
        let head = snap_grapheme(&cleaned, selection.head);
        self.value = cleaned;
        self.selection = Selection { anchor, head };
    }

    /// Pastes text preserving line breaks.
    pub fn paste(&mut self, text: &str) {
        let cleaned = text.replace("\r\n", "\n").replace('\r', "\n");
        self.replace_selection(&cleaned);
    }

    /// Returns `(line_index, column_byte_offset)` for a byte offset inside `self.value`.
    #[must_use]
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let pos = snap_grapheme(&self.value, offset);
        let before = &self.value[..pos];
        let row = before.bytes().filter(|&b| b == b'\n').count();
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        (row, pos - line_start)
    }

    /// Applies one keystroke. Returns `true` if handled.
    pub fn press(&mut self, stroke: Stroke) -> bool {
        match stroke {
            Stroke::Char(ch) if ch != '\r' => {
                let mut buf = [0u8; 4];
                self.replace_selection(ch.encode_utf8(&mut buf));
                true
            }
            Stroke::Enter => {
                self.replace_selection("\n");
                true
            }
            Stroke::Backspace => {
                if !self.selection.is_empty() {
                    self.replace_selection("");
                } else if self.selection.head > 0 {
                    let prev = prev_grapheme(&self.value, self.selection.head);
                    self.value.replace_range(prev..self.selection.head, "");
                    self.selection = Selection::collapsed(prev);
                }
                true
            }
            Stroke::Delete => {
                if !self.selection.is_empty() {
                    self.replace_selection("");
                } else if self.selection.head < self.value.len() {
                    let next = next_grapheme(&self.value, self.selection.head);
                    self.value.replace_range(self.selection.head..next, "");
                }
                true
            }
            Stroke::Left => {
                let target = if !self.selection.is_empty() {
                    self.selection.range().0
                } else {
                    prev_grapheme(&self.value, self.selection.head)
                };
                self.selection = Selection::collapsed(target);
                true
            }
            Stroke::Right => {
                let target = if !self.selection.is_empty() {
                    self.selection.range().1
                } else {
                    next_grapheme(&self.value, self.selection.head)
                };
                self.selection = Selection::collapsed(target);
                true
            }
            Stroke::Up => {
                self.move_vertical(-1, false);
                true
            }
            Stroke::Down => {
                self.move_vertical(1, false);
                true
            }
            Stroke::Home => {
                let pos = self.line_start(self.selection.head);
                self.selection = Selection::collapsed(pos);
                true
            }
            Stroke::End => {
                let pos = self.line_end(self.selection.head);
                self.selection = Selection::collapsed(pos);
                true
            }
            Stroke::Chord(mods, key) => self.apply_chord(mods, key),
            _ => false,
        }
    }

    fn apply_chord(&mut self, mods: Mods, key: Key) -> bool {
        let word_mod = mods.control || mods.alt;
        match key {
            Key::Left => {
                let head = if word_mod {
                    prev_word(&self.value, self.selection.head)
                } else {
                    prev_grapheme(&self.value, self.selection.head)
                };
                if mods.shift {
                    self.selection.head = head;
                } else {
                    self.selection = Selection::collapsed(head);
                }
                true
            }
            Key::Right => {
                let head = if word_mod {
                    next_word(&self.value, self.selection.head)
                } else {
                    next_grapheme(&self.value, self.selection.head)
                };
                if mods.shift {
                    self.selection.head = head;
                } else {
                    self.selection = Selection::collapsed(head);
                }
                true
            }
            Key::Up if mods.shift => {
                self.move_vertical(-1, true);
                true
            }
            Key::Down if mods.shift => {
                self.move_vertical(1, true);
                true
            }
            Key::Home => {
                let pos = if mods.control {
                    0
                } else {
                    self.line_start(self.selection.head)
                };
                if mods.shift {
                    self.selection.head = pos;
                } else {
                    self.selection = Selection::collapsed(pos);
                }
                true
            }
            Key::End => {
                let pos = if mods.control {
                    self.value.len()
                } else {
                    self.line_end(self.selection.head)
                };
                if mods.shift {
                    self.selection.head = pos;
                } else {
                    self.selection = Selection::collapsed(pos);
                }
                true
            }
            _ => false,
        }
    }

    fn line_start(&self, offset: usize) -> usize {
        let pos = snap_grapheme(&self.value, offset);
        self.value[..pos].rfind('\n').map_or(0, |i| i + 1)
    }

    fn line_end(&self, offset: usize) -> usize {
        let pos = snap_grapheme(&self.value, offset);
        self.value[pos..]
            .find('\n')
            .map_or(self.value.len(), |rel| pos + rel)
    }

    fn move_vertical(&mut self, delta: isize, extend: bool) {
        let (row, col_bytes) = self.line_col(self.selection.head);
        let lines: Vec<(usize, &str)> = {
            let mut out = Vec::new();
            let mut start = 0;
            for part in self.value.split('\n') {
                out.push((start, part));
                start += part.len() + 1;
            }
            out
        };
        let target_row = if delta < 0 {
            row.saturating_sub(delta.unsigned_abs())
        } else {
            (row + delta as usize).min(lines.len().saturating_sub(1))
        };
        if let Some((line_start, line_str)) = lines.get(target_row) {
            let col_graphemes = lines.get(row).map_or(0, |(_, cur)| {
                cur[..col_bytes.min(cur.len())].graphemes(true).count()
            });
            let mut offset_in_line = line_str.len();
            for (idx, (byte_idx, _)) in line_str.grapheme_indices(true).enumerate() {
                if idx == col_graphemes {
                    offset_in_line = byte_idx;
                    break;
                }
            }
            let target = line_start + offset_in_line;
            if extend {
                self.selection.head = target;
            } else {
                self.selection = Selection::collapsed(target);
            }
        }
    }

    fn replace_selection(&mut self, insert: &str) {
        let (start, end) = self.selection.range();
        let start = snap_grapheme(&self.value, start);
        let end = snap_grapheme(&self.value, end);
        self.value.replace_range(start..end, insert);
        let new_pos = start + insert.len();
        self.selection = Selection::collapsed(new_pos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_field_moves_by_grapheme_and_handles_selection() {
        let mut field = TextField::holding("a👩‍🚀b");
        assert_eq!(field.press(Stroke::Left), Edit::Editing);
        assert_eq!(field.split(), ("a👩‍🚀", "b"));
        assert_eq!(field.press(Stroke::Left), Edit::Editing);
        assert_eq!(field.split(), ("a", "👩‍🚀b"));
        // Shift+Right selects the entire ZWJ emoji in one stroke.
        assert_eq!(
            field.press(Stroke::Chord(Mods::SHIFT, Key::Right)),
            Edit::Editing
        );
        assert!(!field.selection().is_empty());
        assert_eq!(field.press(Stroke::Char('X')), Edit::Editing);
        assert_eq!(field.value(), "aXb");
    }

    #[test]
    fn set_snaps_mid_grapheme_and_strips_line_breaks() {
        let mut field = TextField::default();
        // Middle of a multi-byte emoji sequence snaps cleanly to boundary before it.
        field.set("hi\n👩‍🚀!", Selection { anchor: 5, head: 5 });
        assert_eq!(field.value(), "hi 👩‍🚀!");
        assert_eq!(field.selection(), Selection::collapsed(3));
        assert!(field.answer().folded);
    }

    #[test]
    fn text_area_edits_across_lines_with_selection() {
        let mut area = TextAreaState::holding("alpha\nbeta");
        assert!(area.press(Stroke::Up));
        assert_eq!(area.line_col(area.selection().head), (0, 4));
        assert!(area.press(Stroke::Chord(Mods::SHIFT, Key::Left)));
        assert!(area.press(Stroke::Char('X')));
        assert_eq!(area.value(), "alpXa\nbeta");
    }
}
