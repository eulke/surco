//! Labelled facts, one per row, a long value hanging under its first line.

use super::Values;
use surco_core::components::{Fields, Reads};
use surco_core::width::{INDENT, LABEL_WIDTH, cell_width, command_lines, wrap_unbroken};
use surco_core::{Line, Look, Tone};

pub(super) struct LabelColumn {
    cells: usize,
}

impl LabelColumn {
    pub(super) fn of<'a>(labels: impl IntoIterator<Item = &'a str>) -> LabelColumn {
        let widest = labels.into_iter().map(cell_width).max().unwrap_or(0);
        LabelColumn {
            cells: widest.max(LABEL_WIDTH),
        }
    }

    pub(super) fn opening(&self, label: &str) -> Line {
        let pad = " ".repeat(self.cells.saturating_sub(cell_width(label)));
        Line::new()
            .plain(INDENT)
            .push(Tone::Muted, format!("{label}{pad}"))
            .plain(" ")
    }

    pub(super) fn under(&self) -> String {
        " ".repeat(cell_width(INDENT) + self.cells + 1)
    }
}

pub(super) fn lines(fields: &Fields, look: &Look, values: Values) -> Vec<Line> {
    let labels = LabelColumn::of(fields.rows.iter().map(|field| field.label.as_str()));
    let column = labels.under();
    let mut lines = Vec::new();
    let mut above: Option<&str> = None;
    for field in &fields.rows {
        let mark = field
            .mark
            .map(|mark| (mark.tone(), format!("{} ", look.glyphs.mark(mark))));
        let under = format!(
            "{column}{}",
            " ".repeat(mark.as_ref().map_or(0, |(_, glyph)| cell_width(glyph)))
        );
        let room = look.width.cells().saturating_sub(cell_width(&under));
        let (tone, parts) = parts((field.reads, &field.value), room, values);
        let label = match above == Some(field.label.as_str()) {
            true => "",
            false => field.label.as_str(),
        };
        above = Some(field.label.as_str());
        for (at, part) in parts.into_iter().enumerate() {
            lines.push(match (at, &mark) {
                (0, mark) => {
                    let line = labels.opening(label);
                    match mark {
                        Some((tone, glyph)) => line.push(*tone, glyph.as_str()),
                        None => line,
                    }
                    .push(tone, part)
                }
                _ => Line::new().plain(under.as_str()).push(tone, part),
            });
        }
    }
    match values {
        Values::Wrapped => lines,
        Values::OnTheirRow => lines
            .into_iter()
            .map(|line| line.cut(look.width.cells(), look.glyphs))
            .collect(),
    }
}

fn parts((reads, value): (Reads, &str), room: usize, values: Values) -> (Tone, Vec<String>) {
    match (reads, values) {
        (Reads::Command, Values::Wrapped) => (Tone::Command, command_lines(value, room)),
        (Reads::Command, Values::OnTheirRow) => (Tone::Command, vec![value.to_string()]),
        (Reads::Words | Reads::Literal, Values::Wrapped) => {
            (Tone::Plain, wrap_unbroken(value, room))
        }
        (Reads::Words | Reads::Literal, Values::OnTheirRow) => {
            (Tone::Plain, vec![value.to_string()])
        }
    }
}
