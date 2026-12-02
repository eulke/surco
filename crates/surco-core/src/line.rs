//! What a line says, apart from how it is painted.
//!
//! A line is built from spans that each carry a tone — what the text is
//! to a reader — and painted once, by the paint its stream gets. Color
//! only repeats what the words already say, so every paint writes the
//! same text. A span or a line may also carry a fill, a background that
//! only a layer drawing 24-bit color paints.

use std::ops::Range;

pub use surco_tokens::{Fill, Syntax, Tone};

use crate::glyphs::{Glyphs, InAscii, Mark};
use crate::width::{cell_width, truncate};

/// The semantic [`Tone`] a [`Mark`] is painted in.
#[must_use]
pub const fn tone_of(mark: Mark) -> Tone {
    mark.tone()
}

/// Where the rows a list hides stand from the rows in sight: over them, or under them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Hidden {
    Above,
    Under,
}

/// A run of text in one tone, and — for a path a reader opens — what it
/// links to where a terminal opens links.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Span {
    pub text: String,
    pub tone: Tone,
    pub link: Option<String>,
    /// The background behind this span; a fill of its own wins over the line's.
    pub fill: Option<Fill>,
}

impl InAscii for Span {
    fn in_ascii(&self) -> Self {
        let Span {
            text,
            tone,
            link,
            fill,
        } = self;
        Span {
            text: text.in_ascii(),
            tone: *tone,
            link: link.clone(),
            fill: *fill,
        }
    }
}

/// One line, as the spans it is built from, and the fill behind all of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Line {
    /// The spans the line is made of, in order.
    spans: Vec<Span>,
    /// The fill behind the whole line; a span's own fill wins over it.
    fill: Option<Fill>,
}

impl Line {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The line with `text` appended in `tone`.
    #[must_use]
    pub fn push(self, tone: Tone, text: impl Into<String>) -> Self {
        self.push_with_fill(tone, None, text)
    }

    /// The line with `text` appended in `tone`, on `fill`.
    #[must_use]
    pub fn push_filled(self, tone: Tone, fill: Fill, text: impl Into<String>) -> Self {
        self.push_with_fill(tone, Some(fill), text)
    }

    /// The line with `text` in `tone` and `fill`, if any. Empty text adds nothing.
    fn push_with_fill(mut self, tone: Tone, fill: Option<Fill>, text: impl Into<String>) -> Self {
        let text = text.into();
        if !text.is_empty() {
            self.spans.push(Span {
                text,
                tone,
                link: None,
                fill,
            });
        }
        self
    }

    /// The line with `shown` appended as a path, linking to the file at
    /// `target` on a terminal that opens links.
    #[must_use]
    pub fn path(mut self, shown: impl Into<String>, target: &std::path::Path) -> Self {
        let text = shown.into();
        if !text.is_empty() {
            self.spans.push(Span {
                text,
                tone: Tone::Plain,
                link: Some(file_url(target)),
                fill: None,
            });
        }
        self
    }

    /// The line with `text` appended in `tone`, linking to `target` where a
    /// surface opens links.
    #[must_use]
    pub fn link(mut self, tone: Tone, target: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        if !text.is_empty() {
            let target = target.into();
            self.spans.push(Span {
                text,
                tone,
                link: (!target.is_empty()).then_some(target),
                fill: None,
            });
        }
        self
    }

    /// The row that says how many rows a list hides on one `side` of those in sight, as a
    /// reader skims past it: the ellipsis, the count and where they stand, muted; none where
    /// it hides none. Every list that hides rows says them so, a feed, a list of choices and
    /// a round's questions alike. Not a card's count of the options it leaves out.
    #[must_use]
    pub fn hidden(count: usize, side: Hidden, glyphs: Glyphs) -> Option<Line> {
        let side = match side {
            Hidden::Above => "above",
            Hidden::Under => "under",
        };
        (count > 0)
            .then(|| Line::new().push(Tone::Muted, format!("{} {count} {side}", glyphs.ellipsis())))
    }

    /// The line with `text` appended in the terminal's own color.
    #[must_use]
    pub fn plain(self, text: impl Into<String>) -> Self {
        self.push(Tone::Plain, text)
    }

    /// The line with `fill` behind all of it, under any span with a fill of its own.
    #[must_use]
    pub fn filled(mut self, fill: Fill) -> Self {
        self.fill = Some(fill);
        self
    }

    /// The fill behind the whole line, if it has one.
    #[must_use]
    pub fn fill(&self) -> Option<Fill> {
        self.fill
    }

    /// The line with every span in `tone` that has no fill of its own on
    /// `fill`: how the words a change marks in a line of code stand out from
    /// the code around them.
    #[must_use]
    pub fn fill_tone(mut self, tone: Tone, fill: Fill) -> Self {
        for span in &mut self.spans {
            if span.tone == tone && span.fill.is_none() {
                span.fill = Some(fill);
            }
        }
        self
    }

    /// Copy of this line with every span re-toned to `tone`, keeping links and fills.
    #[must_use]
    pub(crate) fn retoned(&self, tone: Tone) -> Self {
        Self {
            spans: self
                .spans
                .iter()
                .map(|span| Span {
                    tone,
                    ..span.clone()
                })
                .collect(),
            fill: self.fill,
        }
    }

    /// The line moved right by `margin`, its spans, tones and fills kept.
    #[must_use]
    pub fn under(mut self, margin: &str) -> Self {
        if !margin.is_empty() {
            self.spans.insert(
                0,
                Span {
                    text: margin.to_string(),
                    tone: Tone::Plain,
                    link: None,
                    fill: None,
                },
            );
        }
        self
    }

    /// The line inside `cells`, cut where it passes them and marked with
    /// the ellipsis `glyphs` draws, each span keeping its tone and fill —
    /// so a row is cut on what a reader sees and painted after. The
    /// ellipsis takes the tone and fill of the span the cut falls in, or
    /// of the span it ends when it falls between two.
    #[must_use]
    pub fn cut(&self, cells: usize, glyphs: Glyphs) -> Line {
        let plain: String = self.spans.iter().map(|span| span.text.as_str()).collect();
        if cell_width(&plain) <= cells {
            return self.clone();
        }
        if cells == 0 {
            return self.empty_like();
        }
        let ellipsis = glyphs.ellipsis();
        let cut = truncate(&plain, cells, glyphs);
        let Some(kept) = cut.trim_end().strip_suffix(ellipsis) else {
            // `0 < cells < cell_width(ellipsis)` (e.g. `1..=2` in ASCII where `ellipsis` is `"..."`):
            // `truncate` already returned `ellipsis.chars().take(cells)`.
            let line = self.empty_like();
            if let Some(first) = self.spans.first() {
                return line.push_with_fill(first.tone, first.fill, cut);
            }
            return line;
        };
        let mut line = self.empty_like();
        let mut left = kept.len();
        for span in &self.spans {
            // The cut lands between characters of the whole line, so it
            // lands between characters of the span it falls in.
            let taken = span.text.len().min(left);
            left -= taken;
            if taken > 0 {
                line.spans.push(Span {
                    text: span.text[..taken].to_string(),
                    ..span.clone()
                });
            }
            if left == 0 {
                return line.push_with_fill(span.tone, span.fill, ellipsis);
            }
        }
        line
    }

    /// The part of the line in `range`, bytes of its text, each span it
    /// cuts keeping its tone, fill and link: a piece of a line broken to
    /// fit is painted as the line is.
    #[must_use]
    pub fn slice(&self, range: Range<usize>) -> Line {
        let mut sliced = self.empty_like();
        let mut start = 0;
        for span in &self.spans {
            let end = start + span.text.len();
            let cut = range.start.max(start) - start..range.end.min(end).max(start) - start;
            if let Some(text) = span.text.get(cut).filter(|text| !text.is_empty()) {
                sliced.spans.push(Span {
                    text: text.to_string(),
                    ..span.clone()
                });
            }
            start = end;
        }
        sliced
    }

    /// The line as lines inside `cells`, broken between words, each part
    /// of a word in the tone, fill and link of the span it came from. A
    /// word wider than the line is a line of its own, whole: a path or a
    /// command cut in two reads as two. What the lines start with is left
    /// to the caller, which knows the margin they stand at.
    #[must_use]
    pub fn wrap(&self, cells: usize) -> Vec<Line> {
        if cell_width(&self.text()) <= cells {
            return vec![self.clone()];
        }
        let mut lines = Vec::new();
        let mut line = self.empty_like();
        let mut used = 0;
        for (space, word) in self.words() {
            let width: usize = word.iter().map(|part| cell_width(&part.text)).sum();
            if used > 0 && used + 1 + width > cells {
                lines.push(std::mem::replace(&mut line, self.empty_like()));
                used = 0;
            }
            if used > 0 {
                line = line.push_with_fill(Tone::Plain, space, " ");
                used += 1;
            }
            line.spans.extend(word);
            used += width;
        }
        if used > 0 {
            lines.push(line);
        }
        lines
    }

    /// The line as rows inside `cells`, for a pane whose edge cuts what
    /// passes it: whole when it fits; else broken at the last space before
    /// the edge or right on it, a word that ends on the last cell keeping its
    /// row; or at the edge inside a word wider than what the row has
    /// left, each further row hung under where the line's text starts, and
    /// each part in the tone, fill and link of its span. Not [`Line::wrap`],
    /// which keeps a word whole past a stream's edge, where the terminal
    /// wraps it and a copy still takes it whole.
    #[must_use]
    pub fn rows_within(&self, cells: usize) -> Vec<Line> {
        if cells == 0 {
            return Vec::new();
        }
        let text = self.text();
        if cell_width(&text) <= cells {
            return vec![self.clone()];
        }
        // The text starts past the marks, gutters and spaces that lead it.
        let lead = text.find(char::is_alphanumeric).unwrap_or(text.len());
        // A further row hangs under it while that leaves the row half the line
        // and keeps enough room for wide clusters on continuation rows.
        let max_tail_cluster = crate::width::clusters(&text[lead..])
            .into_iter()
            .map(cell_width)
            .max()
            .unwrap_or(0);
        let hang = Some(cell_width(&text[..lead]))
            .filter(|width| {
                *width <= cells / 2 && cells.saturating_sub(*width) >= max_tail_cluster.max(2)
            })
            .unwrap_or(0);
        let mut rows: Vec<Line> = Vec::new();
        let mut start = 0;
        while start < text.len() {
            let (room, after) = match rows.is_empty() {
                true => (cells, lead),
                false => (cells - hang, start),
            };
            let (end, next) = row_end(&text, start, room, after);
            if end > start {
                let row = self.slice(start..end);
                rows.push(match rows.is_empty() {
                    true => row,
                    false => row.under(&" ".repeat(hang)),
                });
            }
            start = next;
        }
        rows
    }

    /// The line's words, in order, each as the parts of the spans it is made
    /// of, and the fill of the first whitespace before it. A word runs on
    /// across spans until whitespace ends it.
    fn words(&self) -> Vec<(Option<Fill>, Vec<Span>)> {
        let mut words: Vec<(Option<Fill>, Vec<Span>)> = Vec::new();
        let (mut in_word, mut space) = (false, None);
        for span in &self.spans {
            let mut part = String::new();
            for c in span.text.chars() {
                match (c.is_whitespace(), in_word) {
                    (true, _) => {
                        if let Some((_, word)) = words.last_mut().filter(|_| !part.is_empty()) {
                            word.push(Span {
                                text: std::mem::take(&mut part),
                                ..span.clone()
                            });
                        }
                        space = if in_word { span.fill } else { space };
                        in_word = false;
                    }
                    (false, false) => {
                        words.push((space, Vec::new()));
                        in_word = true;
                        part.push(c);
                    }
                    (false, true) => part.push(c),
                }
            }
            if let Some((_, word)) = words.last_mut().filter(|_| !part.is_empty()) {
                word.push(Span {
                    text: part,
                    ..span.clone()
                });
            }
        }
        words
    }

    /// An empty line that keeps this line's fill, to hold one of its pieces.
    fn empty_like(&self) -> Line {
        Line {
            spans: Vec::new(),
            fill: self.fill,
        }
    }

    #[must_use]
    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// The line with `other`'s spans after its own. The joined line keeps
    /// this line's fill, which paints all of it; a fill `other` has moves
    /// onto each of its spans, so they keep it.
    #[must_use]
    pub fn then(mut self, other: Line) -> Self {
        let fill = other.fill;
        self.spans.extend(other.spans.into_iter().map(|span| Span {
            fill: span.fill.or(fill),
            ..span
        }));
        self
    }

    /// What the line reads as, unpainted.
    #[must_use]
    pub fn text(&self) -> String {
        self.spans.iter().map(|span| span.text.as_str()).collect()
    }
}

/// The line with each span's text in ASCII, and its fill as it was.
impl InAscii for Line {
    fn in_ascii(&self) -> Self {
        let Line { spans, fill } = self;
        Line {
            spans: spans.in_ascii(),
            fill: *fill,
        }
    }
}

/// Where the row of `text` that starts at byte `start` ends inside `room`
/// cells, its trailing spaces left out, and where the next row starts, past
/// the spaces between them. It ends at its last space past byte `after`
/// when it has one, the space right past the edge among them, since the
/// row before it fills the room, as [`wrap_unbroken`](crate::width::wrap_unbroken)
/// fits a word that ends there; and else at the edge, one grapheme cluster at
/// least, so every row moves on without splitting a cluster.
fn row_end(text: &str, start: usize, room: usize, after: usize) -> (usize, usize) {
    let rest = &text[start..];
    let mut end = text.len();
    if cell_width(rest) > room {
        let (mut used, mut edge, mut space) = (0, start, None);
        let mut at = 0;
        let clusters = crate::width::clusters(rest);
        for cluster in &clusters {
            if *cluster == " " && start + at > after {
                space = Some(start + at);
            }
            used += cell_width(cluster);
            if used > room {
                break;
            }
            at += cluster.len();
            edge = start + at;
        }
        let first = clusters.first().map_or(0, |c| c.len());
        end = space.unwrap_or(edge.max(start + first));
    }
    let kept = start + text[start..end].trim_end().len();
    let next = text.len() - text[end..].trim_start().len();
    (kept, next)
}

/// The link to the file at `target`: a `file://` address with every byte of
/// the path but a letter, a digit, `-._~` and `/` written as `%` and its two
/// hex digits. A space or a `#` in a name would otherwise end the address
/// early, and a control character in it would end the link that carries it.
#[must_use]
pub fn file_url(target: &std::path::Path) -> String {
    let mut uri = String::from("file://");
    for &byte in target.as_os_str().as_encoded_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(char::from(byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

mod pointed;

#[cfg(test)]
mod tests;
