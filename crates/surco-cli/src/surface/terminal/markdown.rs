//! Markdown as a terminal shows it, cut to the width it is read at.

pub(in crate::surface) mod prose;

use std::ops::Range;

use prose::{heading_spans, list_item, marked_spans, spans};
use surco_core::code::{Fences, Language, highlighted, painted};
use surco_core::width::{INDENT, cell_width, cut};
use surco_core::{Glyphs, Line, Look};

fn hanging(indent: &str, lead: &str, text: &Line, width: usize) -> Vec<Line> {
    let under = " ".repeat(cell_width(lead));
    let room = width.saturating_sub(cell_width(indent) + cell_width(lead));
    text.wrap(room)
        .into_iter()
        .enumerate()
        .map(|(at, line)| match at {
            0 => line.under(&format!("{indent}{lead}")),
            _ => line.under(&format!("{indent}{under}")),
        })
        .collect()
}

/// Renders Markdown `text` for a terminal under `indent` at `look`'s width.
#[must_use]
pub fn markdown(text: &str, indent: &str, look: &Look) -> Vec<Line> {
    let mut page = Page {
        indent,
        width: look.width.cells(),
        glyphs: look.glyphs,
        lines: Vec::new(),
        paragraph: String::new(),
        fences: Fences::of(text),
        fence: None,
    };
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        page.read(text, at, line.trim_end_matches(['\n', '\r']));
        at += line.len();
    }
    page.done()
}

struct Fenced {
    language: Option<Language>,
    closing: Option<usize>,
    next: usize,
    indent: usize,
    lines: Vec<String>,
}

struct Page<'a> {
    indent: &'a str,
    width: usize,
    glyphs: Glyphs,
    lines: Vec<Line>,
    paragraph: String,
    fences: Fences,
    fence: Option<Fenced>,
}

impl Page<'_> {
    fn read(&mut self, text: &str, at: usize, line: &str) {
        if self.fence.as_ref().is_some_and(|fenced| at >= fenced.next) {
            self.close();
        }
        let trimmed = line.trim();
        if self.fence.is_some() {
            return self.code(at, line);
        }
        let marks = at + line.len() - line.trim_start().len();
        let opened = self.fences.at(marks).map(|fence| Fenced {
            language: Language::named(&text[fence.info.clone()]),
            closing: fence.closing.as_ref().map(|closing| closing.start),
            next: fence.next,
            indent: fence.indent,
            lines: Vec::new(),
        });
        if let Some(fenced) = opened {
            self.flush();
            self.fence = Some(fenced);
            return;
        }
        if trimmed.is_empty() {
            self.flush();
            if self
                .lines
                .last()
                .is_some_and(|last| !last.text().is_empty())
            {
                self.lines.push(Line::new());
            }
            return;
        }
        match list_item(trimmed) {
            Some(("", heading)) => {
                self.flush();
                let words = heading_spans(trimmed, trimmed.len() - heading.len());
                self.lines
                    .extend(hanging(self.indent, "", &words, self.width));
            }
            Some((mark, _)) => {
                self.flush();
                let item = marked_spans(trimmed, mark.len());
                self.lines
                    .extend(hanging(self.indent, mark, &item, self.width));
            }
            None => {
                self.paragraph.push_str(trimmed);
                self.paragraph.push(' ');
            }
        }
    }

    fn code(&mut self, at: usize, line: &str) {
        let closes = self
            .fence
            .as_ref()
            .and_then(|fenced| fenced.closing)
            .is_some_and(|marks| (at..=at + line.len()).contains(&marks));
        if closes {
            self.close();
            return;
        }
        if let Some(fenced) = self.fence.as_mut() {
            let lead = line.len() - line.trim_start_matches(' ').len();
            fenced
                .lines
                .push(line[lead.min(fenced.indent)..].to_string());
        }
    }

    fn close(&mut self) {
        let Some(fence) = self.fence.take() else {
            return;
        };
        let code = format!("{}{INDENT}", self.indent);
        let room = self.width.saturating_sub(cell_width(&code));
        let text = fence.lines.join("\n");
        let colored = highlighted(&text, fence.language);
        let mut start = 0;
        for line in &fence.lines {
            let range = start..start + line.len();
            start = range.end + 1;
            let painted = painted(&text, range, &colored);
            let pieces = continued(&painted, room, self.glyphs);
            self.lines.extend(
                pieces
                    .into_iter()
                    .map(|piece| match piece.text().is_empty() {
                        true => super::document::as_code(Line::new()),
                        false => super::document::as_code(piece.under(&code)),
                    }),
            );
        }
    }

    fn flush(&mut self) {
        if !self.paragraph.trim().is_empty() {
            let paragraph = spans(self.paragraph.trim());
            self.lines
                .extend(hanging(self.indent, "", &paragraph, self.width));
        }
        self.paragraph.clear();
    }

    fn done(mut self) -> Vec<Line> {
        self.close();
        self.flush();
        while self.lines.last().is_some_and(|line| line.text().is_empty()) {
            self.lines.pop();
        }
        self.lines
    }
}

/// Splits `line` of code into continuation pieces fitting within `width`.
#[must_use]
pub fn continued(line: &Line, width: usize, glyphs: Glyphs) -> Vec<Line> {
    let text = line.text();
    if width == 0 {
        return if text.is_empty() {
            Vec::new()
        } else {
            vec![Line::new()]
        };
    }
    let lead = &text[..text.len() - text.trim_start().len()];
    let marker = format!("  {} ", glyphs.continued());
    let marker_w = cell_width(&marker);
    let max_cluster = surco_core::width::clusters(&text)
        .into_iter()
        .map(cell_width)
        .max()
        .unwrap_or(1)
        .max(1);
    let under = if width < marker_w + max_cluster {
        String::new()
    } else {
        let max_lead = (width / 2).min(width - marker_w - max_cluster);
        if cell_width(lead) <= max_lead {
            format!("{lead}{marker}")
        } else {
            format!("{}{marker}", " ".repeat(max_lead))
        }
    };
    breaks(&text, width, cell_width(&under))
        .into_iter()
        .enumerate()
        .map(|(at, piece)| match at {
            0 => line.slice(piece),
            _ => line.slice(piece).under(&under),
        })
        .collect()
}

fn breaks(text: &str, width: usize, under: usize) -> Vec<Range<usize>> {
    let whole = 0..text.len();
    if cell_width(text) <= width {
        return vec![whole];
    }
    let end = text.trim_end().len();
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut prefix = 0;
    loop {
        let room = width.saturating_sub(prefix).max(1);
        let rest = &text[start..end];
        if cell_width(rest) <= room {
            pieces.push(start..end);
            return pieces;
        }
        let (head, next) = split_within(rest, room);
        pieces.push(start..start + head);
        start += next;
        prefix = under;
    }
}

fn split_within(text: &str, room: usize) -> (usize, usize) {
    let body_starts = text.len() - text.trim_start().len();
    let fits = text
        .char_indices()
        .filter(|(at, ch)| *at > body_starts && *ch == ' ')
        .map(|(at, _)| at)
        .take_while(|at| cell_width(text[..*at].trim_end()) <= room)
        .last();
    match fits {
        Some(at) => (
            text[..at].trim_end().len(),
            text.len() - text[at..].trim_start().len(),
        ),
        None => {
            let head = cut(text, room).into_iter().next().unwrap_or_default();
            let at = head.len().min(text.len());
            (at, at)
        }
    }
}
