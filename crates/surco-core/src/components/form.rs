//! Multi-row configuration form with typed, listed, and word-choice fields.

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{BoxSight, Boxes, Element};
use crate::cells::Cells;
use crate::components::card::{Choices, TypedRow, marked_lines};
use crate::components::choice_list::listed;
use crate::components::controls::{Select, Toggle};
use crate::components::segment_bar::SegmentBar;
use crate::components::status::StatusMark;
use crate::components::typed_answer::draw_typed_box;
use crate::components::word_choice::WordChoice;
use crate::glyphs::Mark;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::{LaysRegion, Paned, Piece, Within, find_caret};
use crate::width::INDENT;

const WIDE_FROM: usize = 98;

/// A multi-row interactive form with optional focused row and summary footer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Form {
    pub asked: Option<Line>,
    pub hint: Option<String>,
    pub rows: Vec<FormRow>,
    pub focus: Option<usize>,
    pub foot: Option<FormFoot>,
}

impl Form {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn asked(mut self, asked: Line) -> Self {
        self.asked = Some(asked);
        self
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    #[must_use]
    pub fn row(mut self, row: FormRow) -> Self {
        self.rows.push(row);
        self
    }

    #[must_use]
    pub fn focus(mut self, focus: usize) -> Self {
        self.focus = Some(focus);
        self
    }

    #[must_use]
    pub fn foot(mut self, foot: FormFoot) -> Self {
        self.foot = Some(foot);
        self
    }
}

/// One step rendered in a [`FormFoot`] progress summary.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FormStep {
    pub name: String,
    pub status: StatusMark,
}

impl FormStep {
    #[must_use]
    pub fn new(name: impl Into<String>, status: StatusMark) -> Self {
        Self {
            name: name.into(),
            status,
        }
    }
}

/// Preview footer summarizing the steps a [`Form`] will execute.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct FormFoot {
    pub heading: Line,
    pub strokes: Vec<FormStep>,
    pub said: Vec<Line>,
}

impl FormFoot {
    #[must_use]
    pub fn new(heading: Line) -> Self {
        Self {
            heading,
            strokes: Vec::new(),
            said: Vec::new(),
        }
    }

    #[must_use]
    pub fn stroke(mut self, step: FormStep) -> Self {
        self.strokes.push(step);
        self
    }

    #[must_use]
    pub fn said(mut self, line: Line) -> Self {
        self.said.push(line);
        self
    }
}

/// One field row inside a [`Form`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FormRow {
    pub label: Option<Line>,
    pub value: FormValue,
    pub description: Option<String>,
    pub refusal: Option<String>,
}

impl FormRow {
    #[must_use]
    pub fn new(value: FormValue) -> Self {
        Self {
            label: None,
            value,
            description: None,
            refusal: None,
        }
    }

    #[must_use]
    pub fn label(mut self, label: Line) -> Self {
        self.label = Some(label);
        self
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    #[must_use]
    pub fn refusal(mut self, refusal: impl Into<String>) -> Self {
        self.refusal = Some(refusal.into());
        self
    }
}

/// Input control held by a [`FormRow`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FormValue {
    Typed {
        typed: TypedRow,
        placeholder: Option<String>,
    },
    Listed(Choices),
    Words(WordChoice),
    Select(Select),
    Toggle(Toggle),
}

impl Piece for Form {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        draw_form(self, to, usize::MAX)
    }

    fn markup(&self, to: &Markup) -> String {
        let mut parts = Vec::new();
        if let Some(asked) = &self.asked {
            parts.push(markup::line(asked));
        }
        if let Some(hint) = &self.hint
            && !hint.is_empty()
        {
            parts.push(format!("_{}_", markup::plain_text(hint)));
        }
        for row in &self.rows {
            let label = row.label.as_ref().map(markup::line).unwrap_or_default();
            let entry = match &row.value {
                FormValue::Typed { typed, placeholder } => {
                    let t = typed.text();
                    let val = if !t.is_empty() {
                        markup::code_span(&t)
                    } else {
                        placeholder
                            .as_deref()
                            .map(|p| format!("_{}_", markup::plain_text(p)))
                            .unwrap_or_default()
                    };
                    if label.is_empty() {
                        format!("- {val}")
                    } else {
                        format!("- **{label}**: {val}")
                    }
                }
                FormValue::Listed(choices) => {
                    let val = choices
                        .selected()
                        .map(|c| format!("**{}**", markup::plain_text(&c.name)))
                        .unwrap_or_default();
                    if label.is_empty() {
                        format!("- {val}")
                    } else {
                        format!("- **{label}**: {val}")
                    }
                }
                FormValue::Words(wc) => {
                    let val = wc.markup(to);
                    if label.is_empty() {
                        format!("- {val}")
                    } else {
                        format!("- **{label}**: {val}")
                    }
                }
                FormValue::Select(select) => {
                    let mut s = select.clone();
                    if s.label.trim().is_empty() && !label.is_empty() {
                        s.label = row.label.as_ref().map(|l| l.text()).unwrap_or_default();
                        s.markup(to)
                    } else if label.is_empty() {
                        s.markup(to)
                    } else {
                        format!("**{label}**\n\n{}", s.markup(to))
                    }
                }
                FormValue::Toggle(toggle) => {
                    let mut t = toggle.clone();
                    if t.label.trim().is_empty() && !label.is_empty() {
                        t.label = row.label.as_ref().map(|l| l.text()).unwrap_or_default();
                        t.markup(to)
                    } else if label.is_empty() {
                        t.markup(to)
                    } else {
                        format!("**{label}**\n\n{}", t.markup(to))
                    }
                }
            };
            parts.push(entry);
            if let Some(desc) = &row.description
                && !desc.trim().is_empty()
            {
                parts.push(format!("_{}_", markup::plain_text(desc)));
            }
            if let Some(refusal) = &row.refusal
                && !refusal.trim().is_empty()
            {
                parts.push(format!(
                    "{} {}",
                    to.glyphs().mark(Mark::Failed),
                    markup::plain_text(refusal)
                ));
            }
        }
        if let Some(foot) = &self.foot {
            let head = markup::line(&foot.heading);
            if !head.is_empty() {
                parts.push(head);
            }
            for step in &foot.strokes {
                parts.push(format!(
                    "- {} {} ({})",
                    to.glyphs().mark(step.status.mark),
                    markup::plain_text(&step.name),
                    markup::plain_text(&step.status.label)
                ));
            }
            for line in &foot.said {
                let text = markup::line(line);
                if !text.is_empty() {
                    parts.push(text);
                }
            }
        }
        parts.join("\n\n")
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let mut children = Vec::new();
        if let Some(asked) = &self.asked {
            children.push(Element::Text {
                role: TypeRole::Title3,
                lines: vec![asked.clone()],
                wrap: true,
            });
        }
        if let Some(hint) = &self.hint
            && !hint.is_empty()
        {
            children.push(Element::Text {
                role: TypeRole::Caption,
                lines: vec![Line::new().push(Tone::Muted, hint.as_str())],
                wrap: true,
            });
        }
        for (idx, row) in self.rows.iter().enumerate() {
            let label_str = row.label.as_ref().map(|l| l.text()).unwrap_or_default();
            let control = match &row.value {
                FormValue::Typed { typed, placeholder } => {
                    let val = typed.text();
                    Element::Field {
                        part: to.part(&format!("r{idx}")),
                        label: label_str,
                        value: val,
                        selection: typed.selection(),
                        hint: placeholder.clone().unwrap_or_default(),
                        multiline: false,
                    }
                }
                FormValue::Listed(choices) => {
                    let items = choices
                        .rows
                        .iter()
                        .enumerate()
                        .map(|(j, r)| Element::Pick {
                            part: to.part(&format!("r{idx}/c{j}")),
                            label: r.name.clone(),
                            selected: j == choices.at,
                            content: Box::new(Element::text(TypeRole::Body, &r.name)),
                        })
                        .collect();
                    Element::List {
                        part: to.part(&format!("r{idx}")),
                        label: label_str,
                        sight: BoxSight::Pointer(choices.at),
                        items,
                    }
                }
                FormValue::Words(wc) => {
                    let inner = wc.boxes(&to.within(&format!("r{idx}")));
                    if label_str.is_empty() {
                        inner
                    } else {
                        Element::column(
                            Space::Xs,
                            vec![Element::text(TypeRole::Label, label_str), inner],
                        )
                    }
                }
                FormValue::Select(select) => {
                    let mut s = select.clone();
                    let row_heading = if s.label.trim().is_empty() && !label_str.is_empty() {
                        s.label = label_str;
                        None
                    } else if !label_str.is_empty() {
                        Some(label_str)
                    } else {
                        None
                    };
                    let inner = s.boxes(&to.within(&format!("r{idx}")));
                    match row_heading {
                        Some(h) => Element::column(
                            Space::Xs,
                            vec![Element::text(TypeRole::Label, h), inner],
                        ),
                        None => inner,
                    }
                }
                FormValue::Toggle(toggle) => {
                    let mut t = toggle.clone();
                    let row_heading = if t.label.trim().is_empty() && !label_str.is_empty() {
                        t.label = label_str;
                        None
                    } else if !label_str.is_empty() {
                        Some(label_str)
                    } else {
                        None
                    };
                    let inner = t.boxes(&to.within(&format!("r{idx}")));
                    match row_heading {
                        Some(h) => Element::column(
                            Space::Xs,
                            vec![Element::text(TypeRole::Label, h), inner],
                        ),
                        None => inner,
                    }
                }
            };
            children.push(control);
            if let Some(desc) = &row.description
                && !desc.trim().is_empty()
            {
                children.push(Element::Text {
                    role: TypeRole::Caption,
                    lines: vec![Line::new().push(Tone::Muted, desc.as_str())],
                    wrap: true,
                });
            }
            if let Some(refusal) = &row.refusal {
                children.push(Element::Text {
                    role: TypeRole::Caption,
                    lines: vec![Line::new().push(Tone::Failed, refusal.as_str())],
                    wrap: true,
                });
            }
        }
        if let Some(foot) = &self.foot {
            if !foot.heading.text().is_empty() {
                children.push(Element::Text {
                    role: TypeRole::Label,
                    lines: vec![foot.heading.clone()],
                    wrap: true,
                });
            }
            for step in &foot.strokes {
                children.push(Element::Status {
                    mark: step.status.mark,
                    label: format!("{} ({})", step.name, step.status.label),
                });
            }
            if !foot.said.is_empty() {
                children.push(Element::Text {
                    role: TypeRole::Caption,
                    lines: foot.said.clone(),
                    wrap: true,
                });
            }
        }
        Element::column(Space::Sm, children)
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        Some(self)
    }
}

impl LaysRegion for Form {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned {
        let lines = draw_form(self, to, within.rows);
        let caret = find_caret(&lines);
        Paned {
            lines,
            caret,
            laid: Default::default(),
        }
    }
}

fn draw_form(form: &Form, to: &Cells, max_rows: usize) -> Vec<Line> {
    let cells = to.width.cells();
    if cells == 0 || max_rows == 0 {
        return Vec::new();
    }
    let wide = cells >= WIDE_FROM;
    let mut lines = Vec::new();
    if let Some(asked) = &form.asked {
        lines.push(to.cut(asked));
    }
    for (idx, row) in form.rows.iter().enumerate() {
        if idx > 0 {
            lines.push(Line::new());
        }
        let suppress_row_label = match &row.value {
            FormValue::Select(s) => s.label.trim().is_empty(),
            FormValue::Toggle(t) => t.label.trim().is_empty(),
            _ => false,
        };
        if !suppress_row_label && let Some(label) = &row.label {
            lines.push(to.cut(label));
        }
        let focused = form.focus == Some(idx);
        match &row.value {
            FormValue::Typed { typed, placeholder } => {
                let mut boxed = draw_typed_box(typed, cells, to, placeholder.as_deref());
                if !focused {
                    for l in &mut boxed {
                        *l = l.clone().without_caret();
                    }
                }
                lines.extend(boxed);
            }
            FormValue::Listed(choices) => {
                lines.extend(listed(Some(choices), to, (cells, wide), usize::MAX));
            }
            FormValue::Words(wc) => {
                let mut w = wc.clone();
                w.focused = focused;
                if let Some(l) = w.line(to) {
                    lines.push(l);
                }
            }
            FormValue::Select(select) => {
                let mut s = select.clone();
                if s.label.trim().is_empty()
                    && let Some(lbl) = &row.label
                {
                    s.label = lbl.text();
                }
                s.focused = focused;
                lines.extend(s.cells(to));
            }
            FormValue::Toggle(toggle) => {
                let mut t = toggle.clone();
                if t.label.trim().is_empty()
                    && let Some(lbl) = &row.label
                {
                    t.label = lbl.text();
                }
                t.focused = focused;
                lines.extend(t.cells(to));
            }
        }
        if let Some(desc) = &row.description {
            for part in to.wrap_text(desc, cells) {
                lines.push(to.cut(&Line::new().push(Tone::Muted, part)));
            }
        }
        if let Some(refusal) = &row.refusal {
            lines.extend(marked_lines(
                Mark::Failed,
                Line::new().plain(to.text(refusal).into_owned()),
                cells,
                to,
            ));
        }
        if idx == 0
            && let Some(hint) = &form.hint
        {
            for part in to.wrap_text(hint, cells) {
                lines.push(to.cut(&Line::new().push(Tone::Muted, part)));
            }
        }
    }
    if let Some(foot) = &form.foot {
        lines.push(Line::new());
        lines.push(to.cut(&foot.heading));
        if !foot.strokes.is_empty() {
            let bar = SegmentBar::new(foot.strokes.iter().map(|s| s.status.clone()));
            lines.push(
                Line::new()
                    .plain(INDENT)
                    .then(bar.line_in(cells.saturating_sub(to.measure(INDENT)), to)),
            );
        }
        for s in &foot.said {
            lines.push(to.cut(s));
        }
    }
    lines.truncate(max_rows);
    lines
}
