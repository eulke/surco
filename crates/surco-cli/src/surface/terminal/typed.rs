//! Single-line boxed text input and cursor placement.

use super::Placed;
use surco_core::components::TypedRow;
use surco_core::diagram::{Shape, Stroke};
use surco_core::width::{cell_width, clusters};
use surco_core::{Glyphs, Line, Tone};

const INSIDE: usize = 1;
const SIDE: usize = 1 + INSIDE;
const CURSOR_CELL: usize = 1;

pub(super) fn drawn(
    typed: &TypedRow,
    cells: usize,
    glyphs: Glyphs,
    placeholder: Option<&str>,
) -> Placed {
    if cells < 2 {
        return Placed {
            lines: Vec::new(),
            cursor: None,
            laid: None,
        };
    }
    let [top_left, top_right, bottom_left, bottom_right] = glyphs.corners(Shape::Round);
    let level = glyphs
        .joint(false, false, true, true, Stroke::Open)
        .to_string()
        .repeat(cells - 2);
    let upright = glyphs
        .joint(true, true, false, false, Stroke::Open)
        .to_string();
    let top = Line::new().push(Tone::Muted, format!("{top_left}{level}{top_right}"));
    let bottom = Line::new().push(Tone::Muted, format!("{bottom_left}{level}{bottom_right}"));
    if cells < 2 * SIDE + 1 {
        let middle = Line::new()
            .push(Tone::Muted, upright.as_str())
            .plain(" ".repeat(cells - 2))
            .push(Tone::Muted, upright);
        return Placed {
            lines: vec![top, middle, bottom],
            cursor: None,
            laid: None,
        };
    }
    let inside = cells - 2 * SIDE;
    let (before, after) = fitted(typed, inside.saturating_sub(CURSOR_CELL));
    let cursor = SIDE + cell_width(&before);
    let words = match (placeholder, typed.is_empty()) {
        (Some(placeholder), true) => Line::new()
            .push(Tone::Faint, placeholder)
            .cut(inside, glyphs),
        _ => Line::new().push(Tone::Strong, format!("{before}{after}")),
    };
    let pad = inside.saturating_sub(cell_width(&words.text()));
    let middle = Line::new()
        .push(Tone::Muted, upright.as_str())
        .plain(" ".repeat(INSIDE))
        .then(words)
        .plain(" ".repeat(pad + INSIDE))
        .push(Tone::Muted, upright);
    Placed {
        lines: vec![top, middle, bottom],
        cursor: Some((1, cursor)),
        laid: None,
    }
}

pub(super) fn drawn_titled(typed: &TypedRow, title: &str, cells: usize, glyphs: Glyphs) -> Placed {
    let mut placed = drawn(typed, cells, glyphs, None);
    let [top_left, top_right, ..] = glyphs.corners(Shape::Round);
    let level = glyphs.joint(false, false, true, true, Stroke::Open);
    let titled = format!("{top_left} {title} ");
    let left = cells.saturating_sub(cell_width(&titled) + cell_width(&top_right.to_string()));
    if left > 0
        && let Some(first) = placed.lines.first_mut()
    {
        let edge = format!("{titled}{}{top_right}", level.to_string().repeat(left));
        *first = Line::new().push(Tone::Muted, edge);
    }
    placed
}

fn fitted(typed: &TypedRow, room: usize) -> (String, String) {
    if room == 0 {
        return (String::new(), String::new());
    }
    let before = clusters(&typed.before);
    let (behind, taken) = fitting(before.into_iter().rev(), room);
    let after = clusters(&typed.after);
    let (ahead, _) = fitting(after.into_iter(), room.saturating_sub(taken));
    (behind.into_iter().rev().collect(), ahead.concat())
}

fn fitting<'a>(items: impl Iterator<Item = &'a str>, room: usize) -> (Vec<&'a str>, usize) {
    let mut taken = 0;
    let mut kept = Vec::new();
    for cluster in items {
        let width = cell_width(cluster);
        if taken + width > room {
            break;
        }
        taken += width;
        kept.push(cluster);
    }
    (kept, taken)
}
