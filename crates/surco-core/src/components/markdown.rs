//! Single core Markdown reader and [`Markdown`] piece.
//!
//! Reads user-authored Markdown once and draws it across cells, markup, and
//! boxes. Links go through [`Link::parse`] (refused schemes stay plain text),
//! raw HTML stays plain text, and valid fenced `mermaid` blocks render as
//! diagrams.

use std::ops::Range;

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{
    Axis, BoxCodeLine, Boxes, CodeLineRole, ColumnAlign, Element, GroupRole, TableColumn,
};
use crate::cells::Cells;
use crate::code::{Fences, Language, code_spans, heading_level, highlighted, painted};
use crate::components::code_piece::as_code;
use crate::diagram::split::{Part, parts};
use crate::glyphs::Glyphs;
use crate::line::Line;
use crate::link::Link;
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::width::{INDENT, cell_width, clusters, cut};

/// User-authored Markdown rendered across cells, markup, and boxes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Markdown(pub String);

impl Markdown {
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl Piece for Markdown {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let normalized = to.text(&self.0);
        parts(&normalized)
            .into_iter()
            .enumerate()
            .flat_map(|(at, part)| {
                let mut lines = match at {
                    0 => Vec::new(),
                    _ => vec![Line::new()],
                };
                lines.extend(match part {
                    Part::Text(text) => render_markdown_cells(&text, INDENT, to),
                    Part::Diagram(diagram) => diagram.cells(to),
                });
                lines
            })
            .collect()
    }

    fn markup(&self, _to: &Markup) -> String {
        markup::close_fences(self.0.trim())
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let mut children = Vec::new();
        for (part_idx, part) in parts(&self.0).into_iter().enumerate() {
            match part {
                Part::Diagram(diagram) => {
                    children.push(diagram.boxes(&to.within(&format!("diag-{part_idx}"))));
                }
                Part::Text(text) => {
                    children.extend(parse_markdown_boxes(
                        &text,
                        &to.within(&format!("md-{part_idx}")),
                    ));
                }
            }
        }
        if children.len() == 1 {
            children.remove(0)
        } else {
            Element::column(Space::Sm, children)
        }
    }
}

/// Renders Markdown `text` for a terminal under `indent` at `to`'s width.
#[must_use]
pub(crate) fn render_markdown_cells(text: &str, indent: &str, to: &Cells) -> Vec<Line> {
    let mut page = Page {
        indent,
        width: to.width.cells(),
        glyphs: to.glyphs,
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
        if is_rule(trimmed) {
            self.flush();
            let room = self.width.saturating_sub(cell_width(self.indent));
            self.lines.push(Line::new().plain(self.indent).push(
                Tone::Faint,
                self.glyphs.rule().to_string().repeat(room.min(40)),
            ));
            return;
        }
        if let Some(quoted) = trimmed
            .strip_prefix("> ")
            .or_else(|| trimmed.strip_prefix('>'))
        {
            self.flush();
            let q = inline_spans(quoted.trim());
            let lead = format!("{} ", self.glyphs.gutter());
            self.lines
                .extend(hanging(self.indent, &lead, &q, self.width));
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
            self.lines.extend(pieces.into_iter().map(|piece| {
                if piece.text().is_empty() {
                    as_code(Line::new())
                } else {
                    as_code(piece.under(&code))
                }
            }));
        }
    }

    fn flush(&mut self) {
        if !self.paragraph.trim().is_empty() {
            let paragraph = inline_spans(self.paragraph.trim());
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

struct FenceBuf {
    lang: String,
    closing: Option<usize>,
    next: usize,
    indent: usize,
    lines: Vec<String>,
}

fn parse_markdown_boxes(text: &str, to: &Boxes) -> Vec<Element> {
    let mut elements = Vec::new();
    let fences = Fences::of(text);
    let mut paragraph = String::new();
    let mut list_items: Vec<Line> = Vec::new();
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut fence_state: Option<FenceBuf> = None;

    let flush_para = |paragraph: &mut String, elements: &mut Vec<Element>| {
        if !paragraph.trim().is_empty() {
            elements.push(Element::Text {
                lines: vec![inline_spans(paragraph.trim())],
                role: TypeRole::Body,
                wrap: true,
            });
            paragraph.clear();
        }
    };
    let flush_list = |list_items: &mut Vec<Line>, elements: &mut Vec<Element>| {
        if !list_items.is_empty() {
            let items = std::mem::take(list_items)
                .into_iter()
                .map(|line| Element::Group {
                    role: GroupRole::Item,
                    label: String::new(),
                    child: Box::new(Element::Text {
                        lines: vec![line],
                        role: TypeRole::Body,
                        wrap: true,
                    }),
                })
                .collect();
            elements.push(Element::Group {
                role: GroupRole::List,
                label: String::new(),
                child: Box::new(Element::column(Space::Xs, items)),
            });
        }
    };
    let flush_table = |table_rows: &mut Vec<Vec<String>>, elements: &mut Vec<Element>| {
        if table_rows.len() >= 2 {
            let raw = std::mem::take(table_rows);
            let columns = raw[0]
                .iter()
                .map(|title| TableColumn {
                    title: title.clone(),
                    align: ColumnAlign::Left,
                })
                .collect();
            let body_start = if raw.get(1).is_some_and(|r| {
                r.iter()
                    .all(|c| c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
            }) {
                2
            } else {
                1
            };
            let rows = raw[body_start..]
                .iter()
                .map(|r| r.iter().map(|c| inline_spans(c)).collect())
                .collect();
            elements.push(Element::Table {
                columns,
                show_head: true,
                labelled_facts: false,
                rows,
                accessible_only: false,
            });
        } else {
            table_rows.clear();
        }
    };

    let mut code_idx = 0usize;
    let mut at = 0usize;
    for raw_line in text.split_inclusive('\n') {
        let line = raw_line.trim_end_matches(['\n', '\r']);
        if let Some(buf) = &fence_state
            && at >= buf.next
            && let Some(buf) = fence_state.take()
        {
            elements.push(fenced_code_element(&buf.lang, &buf.lines, to, code_idx));
            code_idx += 1;
        }
        if let Some(buf) = &mut fence_state {
            if buf
                .closing
                .is_some_and(|m| (at..=at + line.len()).contains(&m))
            {
                if let Some(buf) = fence_state.take() {
                    elements.push(fenced_code_element(&buf.lang, &buf.lines, to, code_idx));
                    code_idx += 1;
                }
            } else {
                let lead = line.len() - line.trim_start_matches(' ').len();
                buf.lines.push(line[lead.min(buf.indent)..].to_string());
            }
            at += raw_line.len();
            continue;
        }
        let marks = at + line.len() - line.trim_start().len();
        if let Some(fence) = fences.at(marks) {
            flush_para(&mut paragraph, &mut elements);
            flush_list(&mut list_items, &mut elements);
            flush_table(&mut table_rows, &mut elements);
            fence_state = Some(FenceBuf {
                lang: text[fence.info.clone()].trim().to_string(),
                closing: fence.closing.as_ref().map(|c| c.start),
                next: fence.next,
                indent: fence.indent,
                lines: Vec::new(),
            });
            at += raw_line.len();
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush_para(&mut paragraph, &mut elements);
            flush_list(&mut list_items, &mut elements);
            flush_table(&mut table_rows, &mut elements);
            at += raw_line.len();
            continue;
        }
        if trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.len() >= 2 {
            flush_para(&mut paragraph, &mut elements);
            flush_list(&mut list_items, &mut elements);
            let cols: Vec<String> = trimmed[1..trimmed.len() - 1]
                .split('|')
                .map(|c| c.trim().to_string())
                .collect();
            table_rows.push(cols);
            at += raw_line.len();
            continue;
        }
        flush_table(&mut table_rows, &mut elements);
        if is_rule(trimmed) {
            flush_para(&mut paragraph, &mut elements);
            flush_list(&mut list_items, &mut elements);
            elements.push(Element::Rule {
                axis: Axis::Horizontal,
                label: None,
            });
        } else if let Some(quoted) = trimmed
            .strip_prefix("> ")
            .or_else(|| trimmed.strip_prefix('>'))
        {
            flush_para(&mut paragraph, &mut elements);
            flush_list(&mut list_items, &mut elements);
            elements.push(Element::Group {
                role: GroupRole::Note,
                label: String::new(),
                child: Box::new(Element::Text {
                    lines: vec![inline_spans(quoted.trim())],
                    role: TypeRole::Body,
                    wrap: true,
                }),
            });
        } else if let Some(level) = heading_level(trimmed) {
            flush_para(&mut paragraph, &mut elements);
            flush_list(&mut list_items, &mut elements);
            let text_part = trimmed[level..].trim();
            elements.push(Element::Group {
                role: GroupRole::Heading(level as u8),
                label: text_part.to_string(),
                child: Box::new(Element::Text {
                    lines: vec![heading_spans(trimmed, trimmed.len() - text_part.len())],
                    role: match level {
                        1 => TypeRole::Title1,
                        2 => TypeRole::Title2,
                        _ => TypeRole::Title3,
                    },
                    wrap: true,
                }),
            });
        } else if let Some((mark, _)) = list_item(trimmed) {
            flush_para(&mut paragraph, &mut elements);
            list_items.push(marked_spans(trimmed, mark.len()));
        } else {
            flush_list(&mut list_items, &mut elements);
            paragraph.push_str(trimmed);
            paragraph.push(' ');
        }
        at += raw_line.len();
    }
    if let Some(buf) = fence_state.take() {
        elements.push(fenced_code_element(&buf.lang, &buf.lines, to, code_idx));
    }
    flush_para(&mut paragraph, &mut elements);
    flush_list(&mut list_items, &mut elements);
    flush_table(&mut table_rows, &mut elements);
    elements
}

fn fenced_code_element(lang: &str, lines: &[String], to: &Boxes, idx: usize) -> Element {
    let text = lines.join("\n");
    let colored = highlighted(&text, Language::named(lang));
    let mut start = 0;
    let code_lines = lines
        .iter()
        .map(|l| {
            let range = start..start + l.len();
            start = range.end + 1;
            BoxCodeLine {
                line: painted(&text, range, &colored),
                number: None,
                base: None,
                head: None,
                role: CodeLineRole::Context,
                marked: false,
                part: None,
                under: None,
            }
        })
        .collect();
    Element::Code {
        part: to.part(&format!("code-{idx}")),
        title: None,
        caption: None,
        language: (!lang.is_empty()).then(|| lang.to_string()),
        copy_text: Some(text),
        lines: code_lines,
        fold_after: None,
    }
}

fn is_rule(trimmed: &str) -> bool {
    let stripped: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    stripped.len() >= 3
        && (stripped.chars().all(|c| c == '-')
            || stripped.chars().all(|c| c == '*')
            || stripped.chars().all(|c| c == '_'))
}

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

/// Parses inline Markdown spans (code spans, `**strong**`, links & images via `Link::parse`).
pub(crate) fn inline_spans(text: &str) -> Line {
    let code = code_spans(text);
    let marks = paired_marks(text, &code);
    let mut cuts: Vec<(Range<usize>, Cut)> = code
        .into_iter()
        .map(|span| (span, Cut::Code))
        .chain(marks.into_iter().map(|mark| (mark..mark + 2, Cut::Mark)))
        .collect();
    cuts.sort_by_key(|(range, _)| range.start);
    let mut line = Line::new();
    let mut strong = false;
    let mut at = 0;
    for (range, cut) in cuts {
        line = push_words_with_links(line, &text[at..range.start], strong);
        match cut {
            Cut::Code => line = line.push(Tone::Command, &text[range.clone()]),
            Cut::Mark => strong = !strong,
        }
        at = range.end;
    }
    push_words_with_links(line, &text[at..], strong)
}

enum Cut {
    Code,
    Mark,
}

fn paired_marks(text: &str, code: &[Range<usize>]) -> Vec<usize> {
    let mut marks = Vec::new();
    let mut at = 0;
    let gaps = code
        .iter()
        .map(|span| (span.start, span.end))
        .chain([(text.len(), text.len())]);
    for (start, end) in gaps {
        let found = text[at..start].match_indices("**");
        marks.extend(found.map(|(offset, _)| at + offset));
        at = end;
    }
    if marks.len() % 2 == 1 {
        marks.pop();
    }
    marks
}

fn push_words_with_links(mut line: Line, text: &str, strong: bool) -> Line {
    let tone = if strong { Tone::Strong } else { Tone::Plain };
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let is_image = open > 0 && rest.as_bytes()[open - 1] == b'!';
        let prefix_end = if is_image { open - 1 } else { open };
        let after_open = &rest[open + 1..];
        if let Some(close_bracket) = after_open.find("](") {
            let label = &after_open[..close_bracket];
            let after_paren = &after_open[close_bracket + 2..];
            if let Some(close_paren) = after_paren.find(')') {
                let target = &after_paren[..close_paren];
                if prefix_end > 0 {
                    line = line.push(tone, &rest[..prefix_end]);
                }
                let shown = if label.is_empty() { target } else { label };
                if let Some(link) = Link::parse(target) {
                    line = line.push_linked(tone, shown, link);
                } else {
                    // Refused schemes (e.g. javascript:) keep their text alone, never a link.
                    line = line.push(tone, shown);
                }
                rest = &after_paren[close_paren + 1..];
                continue;
            }
        }
        line = line.push(tone, &rest[..open + 1]);
        rest = &rest[open + 1..];
    }
    if !rest.is_empty() {
        line = line.push(tone, rest);
    }
    line
}

pub(crate) fn marked_spans(line: &str, at: usize) -> Line {
    let read = inline_spans(line);
    read.slice(at..read.text().len())
}

fn heading_spans(line: &str, at: usize) -> Line {
    marked_spans(line, at)
        .spans()
        .iter()
        .fold(Line::new(), |words, span| {
            let tone = match span.tone {
                Tone::Command => Tone::Command,
                _ => Tone::Strong,
            };
            words.push(tone, span.text.as_str())
        })
}

pub(crate) fn list_item(line: &str) -> Option<(&str, &str)> {
    for mark in ["- ", "* ", "+ "] {
        if let Some(item) = line.strip_prefix(mark) {
            return Some((mark, item));
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && line[digits..].starts_with(". ") {
        return Some(line.split_at(digits + 2));
    }
    let level = heading_level(line)?;
    Some(("", line[level..].trim_start()))
}

/// Splits `line` of code into continuation pieces fitting within `width`.
#[must_use]
pub(crate) fn continued(line: &Line, width: usize, glyphs: Glyphs) -> Vec<Line> {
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
    let max_cluster = clusters(&text)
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
            at + text[at..].len() - text[at..].trim_start().len(),
        ),
        None => {
            let head = cut(text, room)
                .into_iter()
                .next()
                .map_or(text.len(), |piece| piece.len());
            (head, head)
        }
    }
}
