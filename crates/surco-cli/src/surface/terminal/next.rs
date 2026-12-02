//! Follow-up shell commands paired with short glosses, and shell equivalents.

use surco_core::components::{Next, SameAtAShell};
use surco_core::width::{GAP, INDENT, cell_width, command_lines, truncate, wrap};
use surco_core::{Line, Look, Tone};

pub(in crate::surface) const NEXT: &str = "next";
pub(in crate::surface) const OR: &str = "or";

pub(super) fn next_lines(next: &Next, look: &Look) -> Vec<Line> {
    if next.steps.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![Line::new().push(Tone::Muted, NEXT)];
    lines.extend(steps(&next.steps, INDENT, look));
    lines
}

pub(super) fn same_at_a_shell_lines(same: &SameAtAShell, look: &Look) -> Vec<Line> {
    let edge = look.width.reach();
    let passes = |piece: &str| look.width.cuts() && cell_width(piece) > edge;
    same.0
        .iter()
        .flat_map(|command| command_lines(command, look.width.cells()))
        .map(|piece| match passes(&piece) {
            true => truncate(&piece, edge, look.glyphs).trim_end().to_string(),
            false => piece,
        })
        .map(|piece| Line::new().push(Tone::Muted, piece))
        .collect()
}

pub(super) fn steps(steps: &[(String, String)], margin: &str, look: &Look) -> Vec<Line> {
    let room = look.width.cells().saturating_sub(cell_width(margin));
    let column = steps
        .iter()
        .map(|(command, _)| cell_width(command))
        .max()
        .unwrap_or(0)
        .min(room);
    steps
        .iter()
        .flat_map(|(command, gloss)| step(command, gloss, margin, column, look))
        .collect()
}

fn step(command: &str, gloss: &str, margin: &str, column: usize, look: &Look) -> Vec<Line> {
    let mut pieces = command_lines(command, column);
    let last = pieces.pop().unwrap_or_default();
    let mut lines: Vec<Line> = pieces
        .into_iter()
        .map(|piece| Line::new().plain(margin).push(Tone::Strong, piece))
        .collect();
    let beside = cell_width(margin) + column + cell_width(GAP) + cell_width(gloss);
    match beside <= look.width.cells() {
        true => {
            let pad = " ".repeat(column.saturating_sub(cell_width(&last)));
            lines.push(
                Line::new()
                    .plain(margin)
                    .push(Tone::Strong, format!("{last}{pad}"))
                    .plain(GAP)
                    .push(Tone::Muted, gloss),
            );
        }
        false => {
            let under = format!("{margin}{INDENT}");
            let room = look.width.cells().saturating_sub(cell_width(&under));
            lines.push(Line::new().plain(margin).push(Tone::Strong, last));
            lines.extend(
                wrap(gloss, room)
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .map(|part| Line::new().plain(under.as_str()).push(Tone::Muted, part)),
            );
        }
    }
    lines
}
