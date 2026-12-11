//! Single-line prompted answer input piece ([`TypedAnswer`]) and shared boxed
//! text-input renderer.

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{Boxes, Element};
use crate::cells::Cells;
use crate::components::card::TypedRow;
use crate::diagram::Shape;
use crate::glyphs::EdgeKind;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::{LaysRegion, Paned, Piece, Within, find_caret, window_rows};
use crate::width::clusters;

const INSIDE: usize = 1;
const SIDE: usize = 1 + INSIDE;
const CURSOR_CELL: usize = 1;

/// A question asked of a user paired with a single-line typed input row.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypedAnswer {
    pub asked: Line,
    pub typed: TypedRow,
    pub placeholder: Option<String>,
    pub hint: Option<String>,
    pub focused: bool,
    pub part: Option<String>,
}

impl TypedAnswer {
    #[must_use]
    pub fn new(asked: Line, typed: TypedRow) -> Self {
        Self {
            asked,
            typed,
            placeholder: None,
            hint: None,
            focused: true,
            part: None,
        }
    }

    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Sets whether this field holds the terminal caret (defaults to `true`).
    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Sets an explicit local [`crate::PartId`] segment for this control
    /// (defaults to `"field"` when unset).
    #[must_use]
    pub fn part(mut self, id: impl Into<String>) -> Self {
        self.part = Some(id.into());
        self
    }
}

/// Shared single-line boxed input renderer returning lines with [`Line::with_caret`]
/// embedded on the middle row.
pub(crate) fn draw_typed_box(
    typed: &TypedRow,
    cells: usize,
    to: &Cells,
    placeholder: Option<&str>,
) -> Vec<Line> {
    let glyphs = to.glyphs;
    if cells < 2 {
        return Vec::new();
    }
    let [top_left, top_right, bottom_left, bottom_right] = glyphs.corners(Shape::Round);
    let level = glyphs
        .joint(false, false, true, true, EdgeKind::Open)
        .to_string()
        .repeat(cells - 2);
    let upright = glyphs
        .joint(true, true, false, false, EdgeKind::Open)
        .to_string();
    let top = Line::new().push(Tone::Muted, format!("{top_left}{level}{top_right}"));
    let bottom = Line::new().push(Tone::Muted, format!("{bottom_left}{level}{bottom_right}"));
    if cells < 2 * SIDE + 1 {
        let middle = Line::new()
            .push(Tone::Muted, upright.as_str())
            .plain(" ".repeat(cells - 2))
            .push(Tone::Muted, upright);
        return vec![top, middle, bottom];
    }
    let inside = cells - 2 * SIDE;
    let before_raw = to.text(&typed.before);
    let after_raw = to.text(&typed.after);
    let (before, after) = fitted_pair(
        &before_raw,
        &after_raw,
        inside.saturating_sub(CURSOR_CELL),
        to,
    );
    let cursor = SIDE + to.measure(&before);
    let words = match (placeholder, typed.is_empty()) {
        (Some(placeholder), true) => to.cut_to(
            &Line::new().push(Tone::Muted, to.text(placeholder).into_owned()),
            inside,
        ),
        _ => Line::new().push(Tone::Strong, format!("{before}{after}")),
    };
    let pad = inside.saturating_sub(to.measure(&words.text()));
    let middle = Line::new()
        .push(Tone::Muted, upright.as_str())
        .plain(" ".repeat(INSIDE))
        .then(words)
        .plain(" ".repeat(pad + INSIDE))
        .push(Tone::Muted, upright)
        .with_caret(cursor);
    vec![top, middle, bottom]
}

pub(crate) fn draw_typed_box_titled(
    typed: &TypedRow,
    title: &str,
    cells: usize,
    to: &Cells,
) -> Vec<Line> {
    let mut lines = draw_typed_box(typed, cells, to, None);
    let glyphs = to.glyphs;
    let [top_left, top_right, ..] = glyphs.corners(Shape::Round);
    let level = glyphs.joint(false, false, true, true, EdgeKind::Open);
    let titled = format!("{top_left} {} ", to.text(title));
    let left = cells.saturating_sub(to.measure(&titled) + to.measure(&top_right.to_string()));
    if left > 0
        && let Some(first) = lines.first_mut()
    {
        let edge = format!("{titled}{}{top_right}", level.to_string().repeat(left));
        *first = Line::new().push(Tone::Muted, edge);
    }
    lines
}

fn fitted_pair(before: &str, after: &str, room: usize, to: &Cells) -> (String, String) {
    if room == 0 {
        return (String::new(), String::new());
    }
    let b_clusters = clusters(before);
    let (behind, taken) = fitting(b_clusters.into_iter().rev(), room, to);
    let a_clusters = clusters(after);
    let (ahead, _) = fitting(a_clusters.into_iter(), room.saturating_sub(taken), to);
    (behind.into_iter().rev().collect(), ahead.concat())
}

fn fitting<'a>(
    items: impl Iterator<Item = &'a str>,
    room: usize,
    to: &Cells,
) -> (Vec<&'a str>, usize) {
    let mut taken = 0;
    let mut kept = Vec::new();
    for cluster in items {
        let w = to.measure(cluster);
        if taken + w > room {
            break;
        }
        taken += w;
        kept.push(cluster);
    }
    (kept, taken)
}

impl Piece for TypedAnswer {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let cells = to.width.cells();
        let mut typed_lines = draw_typed_box(&self.typed, cells, to, self.placeholder.as_deref());
        if !self.focused {
            for line in &mut typed_lines {
                *line = line.clone().without_caret();
            }
        }
        let mut lines = match cells {
            0 => vec![Line::new()],
            _ => to.rows_within(&self.asked),
        };
        lines.extend(typed_lines);
        if cells > 0 {
            lines.extend(
                self.hint
                    .iter()
                    .flat_map(|hint| to.wrap_text(hint, cells))
                    .map(|part| to.cut(&Line::new().push(Tone::Muted, part))),
            );
        }
        lines
    }

    fn markup(&self, _to: &Markup) -> String {
        let mut parts = vec![markup::line(&self.asked)];
        let val = self.typed.text();
        if !val.is_empty() {
            parts.push(markup::code_span(&val));
        } else if let Some(placeholder) = &self.placeholder {
            parts.push(format!("_{}_", markup::plain_text(placeholder)));
        }
        if let Some(hint) = &self.hint {
            parts.push(format!("_{}_", markup::plain_text(hint)));
        }
        parts
            .into_iter()
            .filter(|p| !p.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let value = self.typed.text();
        let selection = self.typed.selection();
        let seg = self
            .part
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("field");
        let mut children = vec![Element::Field {
            part: to.part(seg),
            label: self.asked.text(),
            value,
            selection,
            hint: self.placeholder.clone().unwrap_or_default(),
            multiline: false,
        }];
        if let Some(hint) = &self.hint {
            children.push(Element::Text {
                role: TypeRole::Caption,
                lines: vec![Line::new().push(Tone::Muted, hint.as_str())],
                wrap: true,
            });
        }
        if children.len() == 1 {
            children.remove(0)
        } else {
            Element::column(Space::Xs, children)
        }
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        self.focused.then_some(self)
    }
}

impl LaysRegion for TypedAnswer {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned {
        let mut combined = Vec::new();
        if !within.above.is_empty() {
            combined.extend(within.above.cells_with_rhythm(to, within.close));
            if !within.close && !combined.is_empty() {
                combined.push(Line::new());
            }
        }
        let self_lines = self.cells(to);
        let caret_row = find_caret(&self_lines).map(|(r, _)| combined.len() + r);
        combined.extend(self_lines);
        if !within.under.is_empty() {
            let under = within.under.cells_with_rhythm(to, within.close);
            if !under.is_empty() {
                if !within.close && !combined.is_empty() {
                    combined.push(Line::new());
                }
                combined.extend(under);
            }
        }
        if within.above.is_empty() && within.under.is_empty() {
            let kept: Vec<Line> = combined.into_iter().take(within.rows).collect();
            let caret = find_caret(&kept);
            return Paned {
                lines: kept,
                caret,
                laid: Default::default(),
            };
        }
        window_rows(to, &combined, within.rows, within.sight, caret_row)
    }
}
