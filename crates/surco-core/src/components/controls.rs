//! Structured interactive form control pieces: [`TextArea`], [`Select`], and [`Toggle`].

use surco_tokens::{Fill, Space, Tone};

use crate::boxes::{Boxes, Element, SelectOption};
use crate::cells::Cells;
use crate::diagram::Shape;
use crate::glyphs::{EdgeKind, Glyphs};
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::{LaysRegion, Paned, Piece, Within, find_caret};
use crate::prompt::{Selection, TextAreaState};
use crate::width::INDENT;

/// Multi-line text input piece with visible caret and selection highlighting.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct TextArea {
    pub label: String,
    pub value: String,
    pub selection: Selection,
    pub hint: String,
    pub rows: usize,
    pub focused: bool,
}

impl TextArea {
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: String::new(),
            selection: Selection::collapsed(0),
            hint: String::new(),
            rows: 4,
            focused: true,
        }
    }

    #[must_use]
    pub fn from_state(label: impl Into<String>, state: &TextAreaState) -> Self {
        Self {
            label: label.into(),
            value: state.value().to_string(),
            selection: state.selection(),
            hint: String::new(),
            rows: 4,
            focused: true,
        }
    }

    #[must_use]
    pub fn value(mut self, value: impl Into<String>) -> Self {
        let v = value.into();
        let end = v.len();
        self.value = v;
        self.selection = Selection::collapsed(end);
        self
    }

    #[must_use]
    pub fn selection(mut self, selection: Selection) -> Self {
        self.selection = selection;
        self
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    #[must_use]
    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }

    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }
}

impl Piece for TextArea {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let width = to.width.cells();
        if width < 4 {
            return Vec::new();
        }
        let glyphs = to.glyphs;
        let [tl, tr, bl, br] = glyphs.corners(Shape::Round);
        let h = glyphs.joint(false, false, true, true, EdgeKind::Open);
        let v = glyphs.joint(true, true, false, false, EdgeKind::Open);
        let inside = width.saturating_sub(4);

        let mut out = Vec::new();
        if !self.label.trim().is_empty() {
            out.push(to.cut(&Line::new().push(Tone::Strong, to.text(&self.label).into_owned())));
        }
        out.push(Line::new().push(
            Tone::Muted,
            format!("{tl}{}{tr}", h.to_string().repeat(width.saturating_sub(2))),
        ));

        let (sel_start, sel_end) = self.selection.range();
        let state = TextAreaState::holding(self.value.as_str());
        let (caret_row, caret_col_bytes) = state.line_col(self.selection.head);

        let text_lines: Vec<&str> = self.value.split('\n').collect();
        let shown_rows = self.rows.max(text_lines.len()).min(self.rows.max(1));
        let start_row = caret_row.saturating_sub(shown_rows.saturating_sub(1));

        let mut byte_cursor = 0usize;
        for (idx, line_str) in text_lines.iter().enumerate() {
            let line_start = byte_cursor;
            let line_end = line_start + line_str.len();
            byte_cursor = line_end + 1;
            if idx < start_row || idx >= start_row + shown_rows {
                continue;
            }
            let rendered = if self.value.is_empty() && idx == 0 && !self.hint.is_empty() {
                Line::new().push(Tone::Muted, to.truncate(&self.hint, inside))
            } else if !self.selection.is_empty() && sel_end > line_start && sel_start < line_end {
                let s0 = sel_start.saturating_sub(line_start).min(line_str.len());
                let s1 = sel_end.saturating_sub(line_start).min(line_str.len());
                let mut l = Line::new();
                if s0 > 0 {
                    l = l.push(Tone::Plain, to.text(&line_str[..s0]).into_owned());
                }
                if s1 > s0 {
                    l = l.push_filled(
                        Tone::Strong,
                        Fill::Selection,
                        to.text(&line_str[s0..s1]).into_owned(),
                    );
                }
                if s1 < line_str.len() {
                    l = l.push(Tone::Plain, to.text(&line_str[s1..]).into_owned());
                }
                to.cut_to(&l, inside)
            } else {
                to.cut_to(
                    &Line::new().push(Tone::Plain, to.text(line_str).into_owned()),
                    inside,
                )
            };
            let pad = inside.saturating_sub(to.measure(&rendered.text()));
            let mut row_line = Line::new()
                .push(Tone::Muted, format!("{v} "))
                .then(rendered)
                .plain(" ".repeat(pad))
                .push(Tone::Muted, format!(" {v}"));
            if self.focused && idx == caret_row {
                let prefix_w = to.measure(&line_str[..caret_col_bytes.min(line_str.len())]);
                let caret_cell = (2 + prefix_w).min(width.saturating_sub(2));
                row_line = row_line.with_caret(caret_cell);
            }
            out.push(row_line);
        }

        let drawn_body = text_lines.len().saturating_sub(start_row).min(shown_rows);
        for _ in drawn_body..shown_rows {
            out.push(
                Line::new()
                    .push(Tone::Muted, format!("{v} "))
                    .plain(" ".repeat(inside))
                    .push(Tone::Muted, format!(" {v}")),
            );
        }

        out.push(Line::new().push(
            Tone::Muted,
            format!("{bl}{}{br}", h.to_string().repeat(width.saturating_sub(2))),
        ));
        if !self.hint.is_empty() && !self.value.is_empty() {
            out.push(to.cut(&Line::new().push(Tone::Muted, to.text(&self.hint).into_owned())));
        }
        out
    }

    fn markup(&self, _to: &Markup) -> String {
        let mut out = if self.label.trim().is_empty() {
            String::new()
        } else {
            format!("**{}**\n\n", markup::plain_text(&self.label))
        };
        let body = markup::normalize_newlines(&self.value);
        let fence = markup::fence(&body);
        out.push_str(&format!("{fence}\n{body}\n{fence}"));
        out
    }

    fn boxes(&self, to: &Boxes) -> Element {
        Element::Field {
            part: to.part("textarea"),
            label: self.label.clone(),
            value: self.value.clone(),
            selection: self.selection,
            hint: self.hint.clone(),
            multiline: true,
        }
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        Some(self)
    }
}

impl LaysRegion for TextArea {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned {
        let lines = self.cells(to);
        let kept: Vec<Line> = lines.into_iter().take(within.rows).collect();
        let caret = find_caret(&kept);
        Paned {
            lines: kept,
            caret,
            laid: Default::default(),
        }
    }
}

/// Structured closed-list selector control (`Select`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Select {
    pub label: String,
    pub selected: String,
    pub options: Vec<(String, String)>,
    pub focused: bool,
}

impl Select {
    #[must_use]
    pub fn new(
        label: impl Into<String>,
        options: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        let opts: Vec<(String, String)> = options
            .into_iter()
            .map(|(v, l)| (v.into(), l.into()))
            .collect();
        let selected = opts.first().map(|(v, _)| v.clone()).unwrap_or_default();
        Self {
            label: label.into(),
            selected,
            options: opts,
            focused: false,
        }
    }

    #[must_use]
    pub fn selected(mut self, value: impl Into<String>) -> Self {
        self.selected = value.into();
        self
    }

    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    #[must_use]
    pub fn selected_label(&self) -> &str {
        self.options
            .iter()
            .find(|(v, _)| v == &self.selected)
            .map_or(self.selected.as_str(), |(_, l)| l.as_str())
    }
}

impl Piece for Select {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let mut line = Line::new()
            .plain(INDENT)
            .push(Tone::Muted, format!("{}  ", to.text(&self.label)));
        let ptr_tone = if self.focused {
            Tone::NeedsYou
        } else {
            Tone::Muted
        };
        let sep = to.glyphs.spaced_sep();
        for (idx, (val, lbl)) in self.options.iter().enumerate() {
            if idx > 0 {
                line = line.push(Tone::Faint, sep.as_str());
            }
            if val == &self.selected {
                line = line
                    .push(ptr_tone, format!("{} ", to.glyphs.pointer()))
                    .push(Tone::Strong, to.text(lbl).into_owned());
            } else {
                line = line.push(Tone::Muted, to.text(lbl).into_owned());
            }
        }
        vec![to.cut(&line)]
    }

    fn markup(&self, to: &Markup) -> String {
        let sep = to.glyphs().spaced_sep();
        let opts = self
            .options
            .iter()
            .map(|(v, l)| {
                if v == &self.selected {
                    format!("{} **{}**", to.glyphs().pointer(), markup::plain_text(l))
                } else {
                    markup::plain_text(l)
                }
            })
            .collect::<Vec<_>>()
            .join(&sep);
        format!("**{}**: {opts}", markup::plain_text(&self.label))
    }

    fn boxes(&self, to: &Boxes) -> Element {
        Element::Select {
            part: to.part("select"),
            label: self.label.clone(),
            selected: self.selected.clone(),
            options: self
                .options
                .iter()
                .map(|(value, label)| SelectOption {
                    value: value.clone(),
                    label: label.clone(),
                })
                .collect(),
        }
    }
}

/// Structured boolean switch control (`Toggle`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Toggle {
    pub label: String,
    pub hint: Option<String>,
    pub checked: bool,
    pub focused: bool,
}

impl Toggle {
    #[must_use]
    pub fn new(label: impl Into<String>, checked: bool) -> Self {
        Self {
            label: label.into(),
            hint: None,
            checked,
            focused: false,
        }
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }
}

impl Piece for Toggle {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let box_str = match (self.checked, to.glyphs) {
            (true, Glyphs::Unicode) => "[✓]",
            (true, Glyphs::Ascii) => "[x]",
            (false, _) => "[ ]",
        };
        let box_tone = if self.checked {
            Tone::Done
        } else {
            Tone::Muted
        };
        let lead = if self.focused {
            Line::new().push(Tone::NeedsYou, format!("{} ", to.glyphs.pointer()))
        } else {
            Line::new().plain(INDENT)
        };
        let mut line = lead.push(box_tone, box_str).plain(" ").push(
            if self.focused {
                Tone::Strong
            } else {
                Tone::Plain
            },
            to.text(&self.label).into_owned(),
        );
        if let Some(hint) = &self.hint {
            line = line
                .push(Tone::Faint, to.glyphs.spaced_sep())
                .push(Tone::Muted, to.text(hint).into_owned());
        }
        vec![to.cut(&line)]
    }

    fn markup(&self, _to: &Markup) -> String {
        let mark = if self.checked { "x" } else { " " };
        let base = format!("- [{mark}] {}", markup::plain_text(&self.label));
        match &self.hint {
            Some(hint) => format!("{base} — _{}_", markup::plain_text(hint)),
            None => base,
        }
    }

    fn boxes(&self, to: &Boxes) -> Element {
        Element::Toggle {
            part: to.part("toggle"),
            label: self.label.clone(),
            hint: self.hint.clone(),
            checked: self.checked,
        }
    }
}

#[allow(dead_code)]
fn _keep_imports() -> Space {
    Space::Sm
}
