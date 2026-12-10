//! Single-line prompted answer input piece ([`TypedAnswer`]) and shared boxed
//! text-input renderer.

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{Boxes, Element};
use crate::cells::Cells;
use crate::components::card::TypedRow;
use crate::diagram::Shape;
use crate::glyphs::{EdgeKind, Glyphs};
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::{LaysRegion, Paned, Piece, Within, find_caret};
use crate::prompt::Selection;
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
}

impl TypedAnswer {
    #[must_use]
    pub fn new(asked: Line, typed: TypedRow) -> Self {
        Self {
            asked,
            typed,
            placeholder: None,
            hint: None,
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
        let typed_lines = draw_typed_box(&self.typed, cells, to, self.placeholder.as_deref());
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
        let head = self.typed.before.len().min(value.len());
        let mut children = vec![Element::Field {
            part: to.part("field"),
            label: self.asked.text(),
            value,
            selection: Selection::collapsed(head),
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
        Some(self)
    }
}

impl LaysRegion for TypedAnswer {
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

#[allow(dead_code)]
fn _keep_glyphs(_: Glyphs) {}
