//! Source code piece (`Code`) with syntax highlighting, word diffs, per-line
//! numbers, hunk-aligned `base`/`head` diff anchors, marked lines, clickable
//! picks, and embedded child documents under lines.

use std::ops::Range;

use surco_tokens::{Fill, Syntax, Tone};

use crate::boxes::{BoxCodeLine, Boxes, CodeLineRole, Element};
use crate::cells::Cells;
use crate::code::{Against, Language, Part, highlighted, painted};
use crate::components::markdown::continued;
use crate::doc::Doc;
use crate::glyphs::Glyphs;
use crate::line::Line;
use crate::markup::{self, Leaves, Markup};
use crate::piece::Piece;
use crate::width::INDENT;
use crate::words;

/// Per-line metadata attached to a [`Code`] line when using explicit numbering,
/// dual-side diff anchors, marks, picks, or embedded notes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CodeAnnotation {
    /// Explicit 1-based line number, or `None` for an unnumbered folded/elided row.
    pub number: Option<usize>,
    /// Optional base-side line number in a diff hunk.
    pub base: Option<u32>,
    /// Optional head-side line number in a diff hunk.
    pub head: Option<u32>,
    /// Diff role for this line (`Context`, `Added`, `Removed`).
    pub role: CodeLineRole,
    /// Marks this line with a heavier gutter bar (`┃` / `#`), readable without color.
    pub marked: bool,
    /// Optional part-id segment making this line a pickable target in graphical hosts.
    pub pick: Option<String>,
    /// Optional child document rendered directly under this line inside the code block.
    pub under: Option<Doc>,
}

/// Source code snippet with file context, optional symbol path (`within`),
/// truncation metadata, word-diff comparison (`against`), and optional per-line
/// numbers, diff anchors, marks, picks, and embedded notes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Code {
    pub at: String,
    pub within: Vec<String>,
    pub what: Option<String>,
    pub lines: Vec<String>,
    pub whole: usize,
    pub rest: Option<String>,
    pub against: Option<Against>,
    pub start_line: Option<usize>,
    /// Optional per-line annotations aligned 1:1 with `lines` when non-empty.
    pub annotations: Vec<CodeAnnotation>,
}

impl Code {
    #[must_use]
    pub fn whole(at: impl Into<String>, what: Option<String>, code: &str) -> Self {
        let lines: Vec<String> = code.trim_end().lines().map(str::to_string).collect();
        let whole = lines.len();
        Self {
            at: at.into(),
            within: Vec::new(),
            what,
            lines,
            whole,
            rest: None,
            against: None,
            start_line: None,
            annotations: Vec::new(),
        }
    }

    #[must_use]
    pub fn against(mut self, today: Option<&str>) -> Self {
        self.against = Some(match today {
            None => Against::New,
            Some(today) => crate::code::compared(&self.at, &self.lines.join("\n"), today),
        });
        self
    }

    #[must_use]
    pub fn uncompared(mut self) -> Self {
        self.against = Some(Against::Uncompared);
        self
    }

    #[must_use]
    pub fn footer(&self) -> Vec<String> {
        let against = self
            .against
            .as_ref()
            .map(|against| against.word().to_string());
        let size = (self.whole > 0).then(|| crate::text::counted(self.whole, words::LINE));
        against.into_iter().chain(size).collect()
    }

    #[must_use]
    pub fn within(mut self, within: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.within = within.into_iter().map(Into::into).collect();
        self
    }

    /// Truncates `lines` to at most `shown` lines, but never folds away a line
    /// that is marked or carries an embedded child [`Doc`].
    #[must_use]
    pub fn cut(mut self, shown: usize, rest: impl Into<String>) -> Self {
        let min_keep = self
            .annotations
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, ann)| (ann.marked || ann.under.is_some()).then_some(i + 1))
            .unwrap_or(0);
        let keep = shown.max(min_keep);
        if self.lines.len() > keep {
            self.lines.truncate(keep);
            if self.annotations.len() > keep {
                self.annotations.truncate(keep);
            }
            self.rest = Some(rest.into());
        }
        self
    }

    #[must_use]
    pub fn language(&self) -> &str {
        crate::code::fence(&self.at)
    }

    #[must_use]
    pub fn start_line(mut self, line: usize) -> Self {
        self.start_line = Some(line);
        self
    }

    #[must_use]
    pub fn first_line(&self) -> usize {
        self.start_line.unwrap_or(1)
    }

    /// Ensures `self.annotations` is initialized 1:1 with `self.lines`.
    fn ensure_annotations(&mut self) {
        if self.annotations.len() < self.lines.len() {
            let start = self.start_line;
            let cur = self.annotations.len();
            for idx in cur..self.lines.len() {
                self.annotations.push(CodeAnnotation {
                    number: start.map(|s| s + idx),
                    ..CodeAnnotation::default()
                });
            }
        }
    }

    /// Sets explicit per-line numbers (`None` leaves the gutter blank for folded rows).
    #[must_use]
    pub fn with_line_numbers(mut self, numbers: impl IntoIterator<Item = Option<usize>>) -> Self {
        self.ensure_annotations();
        for (ann, num) in self.annotations.iter_mut().zip(numbers) {
            ann.number = num;
        }
        self
    }

    /// Attaches hunk-aligned `(base, head)` line anchors and diff role to line `index`.
    #[must_use]
    pub fn with_diff_anchor(
        mut self,
        index: usize,
        base: Option<u32>,
        head: Option<u32>,
        role: CodeLineRole,
    ) -> Self {
        self.ensure_annotations();
        if let Some(ann) = self.annotations.get_mut(index) {
            ann.base = base;
            ann.head = head;
            ann.role = role;
            ann.number = head.or(base).map(|n| n as usize);
        }
        self
    }

    /// Marks the line at `index` (heavier gutter bar `┃` / `#`).
    #[must_use]
    pub fn mark_line(mut self, index: usize) -> Self {
        self.ensure_annotations();
        if let Some(ann) = self.annotations.get_mut(index) {
            ann.marked = true;
        }
        self
    }

    /// Makes the line at `index` pickable under `part_segment`.
    #[must_use]
    pub fn pick_line(mut self, index: usize, part_segment: impl Into<String>) -> Self {
        self.ensure_annotations();
        if let Some(ann) = self.annotations.get_mut(index) {
            ann.pick = Some(part_segment.into());
        }
        self
    }

    /// Embeds a child [`Doc`] directly underneath line `index`.
    #[must_use]
    pub fn note_under(mut self, index: usize, doc: Doc) -> Self {
        self.ensure_annotations();
        if let Some(ann) = self.annotations.get_mut(index) {
            ann.under = Some(doc);
        }
        self
    }

    fn has_enhanced_annotations(&self) -> bool {
        self.annotations.iter().any(|a| {
            a.marked
                || a.pick.is_some()
                || a.under.is_some()
                || a.base.is_some()
                || a.head.is_some()
                || a.role != CodeLineRole::Context
                || a.number.is_some()
        })
    }

    fn has_dual_anchors(&self) -> bool {
        self.annotations
            .iter()
            .any(|a| a.base.is_some() || a.head.is_some())
    }
}

/// Applies `Fill::Code` across `line` while keeping added/removed diff highlights.
pub(crate) fn as_code(line: Line) -> Line {
    line.filled(Fill::Code)
        .fill_tone(Tone::Added, Fill::Added)
        .fill_tone(Tone::Removed, Fill::Removed)
}

impl Piece for Code {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let under = format!("{INDENT}{INDENT}");
        let room = to.width.cells().saturating_sub(to.measure(&under));
        let mut lines = code_titled(self, to);
        if let Some(what) = &self.what {
            lines.extend(
                to.wrap_text(what, room)
                    .into_iter()
                    .map(|part| Line::new().plain(under.as_str()).plain(part)),
            );
        }
        lines.extend(
            code_quoted(self, room, to)
                .into_iter()
                .map(|line| line.under(&under)),
        );
        let footer = self.footer().join(&to.glyphs.spaced_sep());
        let rest = self.rest.as_ref().map(|rest| {
            let hidden =
                crate::text::counted(self.whole.saturating_sub(self.lines.len()), words::LINE);
            format!("{hidden} more: {}", to.text(rest))
        });
        let said = (!footer.is_empty())
            .then_some(footer)
            .into_iter()
            .chain(rest);
        lines.extend(said.flat_map(|said| {
            to.wrap_unbroken(&said, room)
                .into_iter()
                .map(|part| Line::new().plain(under.as_str()).push(Tone::Muted, part))
        }));
        lines
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let title_str = code_title_markup(self, glyphs);
        if to.code == Leaves::NoCodeLines {
            return format!("{title_str}{}", code_footer_markup(self, glyphs));
        }

        let mut out = title_str;
        let numbered_fence = self
            .annotations
            .iter()
            .any(|a| a.marked || a.pick.is_some() || a.under.is_some());

        if !self.lines.is_empty() {
            let rendered_lines = diff_lines(self, glyphs);
            let body_lines: Vec<String> = if numbered_fence {
                let max_num = self
                    .annotations
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| {
                        a.number
                            .or_else(|| a.head.map(|n| n as usize))
                            .or_else(|| a.base.map(|n| n as usize))
                            .or_else(|| self.start_line.map(|s| s + i))
                    })
                    .max()
                    .unwrap_or(1);
                let num_w = crate::width::cell_width(&max_num.to_string());
                rendered_lines
                    .iter()
                    .enumerate()
                    .map(|(idx, line)| {
                        let ann = self.annotations.get(idx);
                        let num = ann
                            .and_then(|a| {
                                a.number
                                    .or_else(|| a.head.map(|n| n as usize))
                                    .or_else(|| a.base.map(|n| n as usize))
                            })
                            .or_else(|| self.start_line.map(|s| s + idx));
                        let mark_ch = if ann.is_some_and(|a| a.marked) {
                            '*'
                        } else {
                            ' '
                        };
                        let num_str = match num {
                            Some(n) => format!("{n:>num_w$}"),
                            None => " ".repeat(num_w),
                        };
                        let text = markup::normalize_newlines(&line.text());
                        format!("{num_str}{mark_ch}| {text}")
                    })
                    .collect()
            } else {
                rendered_lines
                    .iter()
                    .map(|line| markup::normalize_newlines(&line.text()))
                    .collect()
            };
            let joined = body_lines.join("\n");
            let fence = markup::fence(&joined);
            out.push_str(&format!(
                "\n\n{fence}{}\n{joined}\n{fence}",
                self.language()
            ));
        }

        // Emit embedded notes under lines after the fence, naming their line numbers.
        for (idx, ann) in self.annotations.iter().enumerate() {
            if let Some(doc) = &ann.under {
                let note_md = doc.markup(&to.following());
                if !note_md.trim().is_empty() {
                    let line_label = ann
                        .number
                        .or_else(|| ann.head.map(|n| n as usize))
                        .or_else(|| ann.base.map(|n| n as usize))
                        .or_else(|| self.start_line.map(|s| s + idx))
                        .map_or_else(
                            || format!("{} {}", words::LINE, idx + 1),
                            |n| format!("{} {n}", words::LINE),
                        );
                    out.push_str(&format!(
                        "\n\n> **{} ({line_label}):**\n>\n{}",
                        words::NOTE_PREFIX,
                        markup::item("> ", "> ", note_md.trim())
                    ));
                }
            }
        }

        out.push_str(&code_footer_markup(self, glyphs));
        if let Some(rest) = &self.rest {
            out.push_str(&format!(
                "\n\n{} more: {}",
                crate::text::counted(self.whole.saturating_sub(self.lines.len()), words::LINE),
                markup::code_span(rest)
            ));
        }
        out
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let diffed = diff_lines(self, Glyphs::Unicode);
        let lines = diffed
            .into_iter()
            .enumerate()
            .map(|(idx, content)| {
                let ann = self.annotations.get(idx);
                let number = ann
                    .and_then(|a| a.number)
                    .or_else(|| self.start_line.map(|s| s + idx))
                    .map(|n| n as u32);
                let part = ann.and_then(|a| a.pick.as_deref()).map(|seg| to.part(seg));
                let under = ann
                    .and_then(|a| a.under.as_ref())
                    .map(|doc| Box::new(doc.boxes(&to.within(&format!("under-{idx}")))));
                BoxCodeLine {
                    line: content,
                    number,
                    base: ann.and_then(|a| a.base),
                    head: ann.and_then(|a| a.head),
                    role: ann.map_or(CodeLineRole::Context, |a| a.role),
                    marked: ann.is_some_and(|a| a.marked),
                    part,
                    under,
                }
            })
            .collect();
        let title = if self.at.is_empty() {
            None
        } else {
            Some(code_title_parts(self, Glyphs::Unicode).join(" "))
        };
        let caption_parts: Vec<String> = self.what.iter().cloned().chain(self.footer()).collect();
        let caption = (!caption_parts.is_empty()).then(|| caption_parts.join(" · "));
        Element::Code {
            part: to.part("code"),
            title,
            caption,
            language: (!self.language().is_empty()).then(|| self.language().to_string()),
            copy_text: Some(self.lines.join("\n")),
            lines,
            fold_after: (self.whole > self.lines.len()).then_some(self.lines.len()),
        }
    }
}

fn code_title_parts(code: &Code, glyphs: Glyphs) -> Vec<String> {
    std::iter::once(code.at.clone())
        .chain(
            code.within
                .iter()
                .map(|inner| format!("{} {inner}", glyphs.within())),
        )
        .collect()
}

fn code_title_markup(code: &Code, glyphs: Glyphs) -> String {
    let mut out = markup::code_span(&code_title_parts(code, glyphs).join(" "));
    if let Some(what) = &code.what {
        out.push_str(&format!(": {}", markup::plain_text(what)));
    }
    out
}

fn code_footer_markup(code: &Code, glyphs: Glyphs) -> String {
    let mut said = code.footer();
    if let Some(start) = code.start_line {
        said.push(format!("from {} {start}", words::LINE));
    }
    if said.is_empty() {
        String::new()
    } else {
        format!("\n\n_{}_", said.join(&glyphs.spaced_sep()))
    }
}

fn code_titled(code: &Code, to: &Cells) -> Vec<Line> {
    let room = to.width.cells();
    let under = format!("{INDENT}{INDENT}");
    let margin = |at: usize| match at {
        0 => INDENT,
        _ => under.as_str(),
    };
    let mut parts = code_title_parts(code, to.glyphs)
        .into_iter()
        .map(|p| to.text(&p).into_owned());
    let mut rows: Vec<String> = parts.next().into_iter().collect();
    for part in parts {
        let at = rows.len() - 1;
        let row = &mut rows[at];
        if to.measure(margin(at)) + to.measure(row) + 1 + to.measure(&part) <= room {
            row.push(' ');
            row.push_str(&part);
        } else {
            rows.push(part);
        }
    }
    rows.into_iter()
        .enumerate()
        .map(|(at, row)| Line::new().plain(margin(at)).push(Tone::Strong, row))
        .collect()
}

fn code_quoted(code: &Code, room: usize, to: &Cells) -> Vec<Line> {
    if room == 0 {
        return Vec::new();
    }
    let diffed = diff_lines(code, to.glyphs);
    if !code.has_enhanced_annotations() {
        return code_quoted_legacy(code, &diffed, room, to);
    }

    let dual = code.has_dual_anchors();
    let max_base = code
        .annotations
        .iter()
        .filter_map(|a| a.base)
        .max()
        .unwrap_or(0);
    let max_head = code
        .annotations
        .iter()
        .filter_map(|a| a.head)
        .max()
        .unwrap_or(0);
    let max_single = code
        .annotations
        .iter()
        .enumerate()
        .filter_map(|(i, a)| a.number.or_else(|| code.start_line.map(|s| s + i)))
        .max()
        .unwrap_or(0);

    let base_w = if dual && max_base > 0 {
        to.measure(&max_base.to_string())
    } else {
        0
    };
    let head_w = if dual && max_head > 0 {
        to.measure(&max_head.to_string())
    } else {
        0
    };
    let single_w = if !dual && max_single > 0 {
        to.measure(&max_single.to_string())
    } else {
        0
    };

    let mut out = Vec::new();
    for (idx, raw_line) in diffed.iter().enumerate() {
        let line = to.normalize(raw_line.clone());
        let ann = code.annotations.get(idx);
        let marked = ann.is_some_and(|a| a.marked);
        let role = ann.map_or(CodeLineRole::Context, |a| a.role);
        let gutter_char = if marked {
            to.glyphs.marked_rule()
        } else {
            to.glyphs.gutter()
        };
        let gutter_tone = if marked { Tone::Strong } else { Tone::Muted };

        let (num_prefix, cont_prefix) = if dual {
            let b = match ann.and_then(|a| a.base) {
                Some(n) => format!("{n:>base_w$}"),
                None => " ".repeat(base_w),
            };
            let h = match ann.and_then(|a| a.head) {
                Some(n) => format!("{n:>head_w$}"),
                None => " ".repeat(head_w),
            };
            let sign = match role {
                CodeLineRole::Added => "+",
                CodeLineRole::Removed => "-",
                CodeLineRole::Context | CodeLineRole::Folded => " ",
            };
            let blank = format!("{} {} ", " ".repeat(base_w), " ".repeat(head_w));
            (format!("{b} {h} {sign}"), format!("{blank} "))
        } else if single_w > 0 {
            let num = ann
                .and_then(|a| a.number)
                .or_else(|| code.start_line.map(|s| s + idx));
            let s = match num {
                Some(n) => format!("{n:>single_w$} "),
                None => format!("{} ", " ".repeat(single_w)),
            };
            (s, format!("{} ", " ".repeat(single_w)))
        } else {
            (String::new(), String::new())
        };

        let prefix_w = to.measure(&num_prefix) + 2; // "{gutter_char} "
        let body_room = room.saturating_sub(prefix_w);
        let role_fill = match role {
            CodeLineRole::Added => Some(Fill::Added),
            CodeLineRole::Removed => Some(Fill::Removed),
            CodeLineRole::Context | CodeLineRole::Folded => None,
        };

        if line.text().is_empty() {
            let mut l = Line::new()
                .push(Tone::Muted, num_prefix.as_str())
                .push(gutter_tone, gutter_char.to_string());
            l = as_code(l);
            if let Some(fill) = role_fill {
                l = l.filled(fill);
            }
            out.push(to.cut_to(&l, room));
        } else {
            for (piece_idx, piece) in continued(&line, body_room, to.glyphs)
                .into_iter()
                .enumerate()
            {
                let np = if piece_idx == 0 {
                    num_prefix.as_str()
                } else {
                    cont_prefix.as_str()
                };
                let mut l = Line::new()
                    .push(Tone::Muted, np)
                    .push(gutter_tone, format!("{gutter_char} "))
                    .then(piece);
                l = as_code(l);
                if let Some(fill) = role_fill {
                    l = l.filled(fill);
                }
                out.push(to.cut_to(&l, room));
            }
        }

        if let Some(doc) = ann.and_then(|a| a.under.as_ref()) {
            let note_prefix = format!("{cont_prefix}{} ", to.glyphs.gutter());
            let note_room = room.saturating_sub(to.measure(&note_prefix));
            let note_ctx = to.with_width(crate::cells::Width::exact(note_room));
            for note_line in doc.cells(&note_ctx) {
                let l = Line::new()
                    .push(Tone::Muted, note_prefix.as_str())
                    .then(note_line);
                out.push(to.cut_to(&l, room));
            }
        }
    }
    out
}

fn code_quoted_legacy(code: &Code, diffed: &[Line], room: usize, to: &Cells) -> Vec<Line> {
    match code.start_line {
        None => {
            let gutter = format!("{} ", to.glyphs.gutter());
            let body_room = room.saturating_sub(to.measure(&gutter));
            diffed
                .iter()
                .flat_map(|raw| {
                    let line = to.normalize(raw.clone());
                    if line.text().is_empty() {
                        vec![Line::new().push(Tone::Muted, gutter.trim_end())]
                    } else {
                        continued(&line, body_room, to.glyphs)
                            .into_iter()
                            .map(|piece| Line::new().push(Tone::Muted, gutter.as_str()).then(piece))
                            .collect()
                    }
                })
                .map(|line| to.cut_to(&as_code(line), room))
                .collect()
        }
        Some(start) => {
            let max_line = start.saturating_add(code.lines.len().saturating_sub(1));
            let num_w = to.measure(&max_line.to_string());
            let blank_num = " ".repeat(num_w);
            let gutter_char = to.glyphs.gutter();
            let prefix_w = num_w + 3;
            let body_room = room.saturating_sub(prefix_w);
            diffed
                .iter()
                .enumerate()
                .flat_map(|(idx, raw)| {
                    let line = to.normalize(raw.clone());
                    let line_no = start + idx;
                    let numbered = format!("{line_no:>num_w$} {gutter_char} ");
                    let continued_prefix = format!("{blank_num} {gutter_char} ");
                    if line.text().is_empty() {
                        vec![Line::new().push(Tone::Muted, numbered.trim_end())]
                    } else {
                        continued(&line, body_room, to.glyphs)
                            .into_iter()
                            .enumerate()
                            .map(|(piece_idx, piece)| {
                                let prefix = if piece_idx == 0 {
                                    numbered.as_str()
                                } else {
                                    continued_prefix.as_str()
                                };
                                Line::new().push(Tone::Muted, prefix).then(piece)
                            })
                            .collect()
                    }
                })
                .map(|line| to.cut_to(&as_code(line), room))
                .collect()
        }
    }
}

fn diff_lines(code: &Code, glyphs: Glyphs) -> Vec<Line> {
    let marks = match &code.against {
        Some(Against::Modified(Some(marks))) => marks.lines.as_slice(),
        _ => &[],
    };
    let text = code.lines.join("\n");
    let colored = highlighted(&text, Language::of(&code.at));
    let mut start = 0;
    code.lines
        .iter()
        .enumerate()
        .map(|(at, line)| {
            let range = start..start + line.len();
            start = range.end + 1;
            match marks.get(at) {
                Some(parts) => marked_diff(parts, glyphs, &text, range.start, &colored),
                None => painted(&text, range, &colored),
            }
        })
        .collect()
}

fn marked_diff(
    parts: &[Part],
    glyphs: Glyphs,
    text: &str,
    start: usize,
    colored: &[(Range<usize>, Syntax)],
) -> Line {
    let mut line = Line::new();
    let mut at = start;
    for part in parts {
        line = match part {
            Part::Kept(kept) => {
                let stretch = at..at + kept.len();
                at = stretch.end;
                match text.get(stretch.clone()) {
                    Some(said) if said == kept => line.then(painted(text, stretch, colored)),
                    _ => line.plain(kept.as_str()),
                }
            }
            Part::Added(added) => {
                at += added.len();
                let [open, close] = glyphs.added();
                line.push(Tone::Added, format!("{open}{added}{close}"))
            }
            Part::Removed(removed) => {
                let [open, close] = glyphs.removed();
                line.push(Tone::Removed, format!("{open}{removed}{close}"))
            }
        };
    }
    line
}
