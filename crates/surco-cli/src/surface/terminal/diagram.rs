//! Flowchart diagrams rendered as Unicode/ASCII boxes or outlined chains.

use surco_core::components::Code;
use surco_core::diagram::{Diagram, Flowchart, outline, place};
use surco_core::width::{INDENT, wrap};
use surco_core::{Line, Look, Tone};

pub(super) fn lines(diagram: &Diagram, look: &Look) -> Vec<Line> {
    let Some(chart) = &diagram.chart else {
        return super::document::code_lines(
            &Code::whole(
                "diagram",
                Some(
                    "a diagram this terminal does not draw; it is drawn where Markdown is read"
                        .to_string(),
                ),
                &diagram.source,
            ),
            look,
        );
    };
    let room = look.width.cells().saturating_sub(INDENT.len());
    let across = chart.direction.across();
    let boxed = place::drawn(chart, across, room, look.glyphs)
        .or_else(|| place::drawn(chart, !across, room, look.glyphs));
    match boxed {
        Some(rows) => rows
            .into_iter()
            .map(|row| Line::new().plain(INDENT).plain(row))
            .collect(),
        None => chains(chart, look),
    }
}

fn chains(chart: &Flowchart, look: &Look) -> Vec<Line> {
    let under = format!("{INDENT}  ");
    let room = look.width.cells().saturating_sub(under.len());
    outline::outline(chart, look.glyphs)
        .iter()
        .flat_map(|chain| {
            wrap(chain, room)
                .into_iter()
                .enumerate()
                .map(|(at, part)| match at {
                    0 => Line::new().plain(INDENT).push(Tone::Strong, part),
                    _ => Line::new().plain(under.as_str()).push(Tone::Strong, part),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}
