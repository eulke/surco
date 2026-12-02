//! Selectable choice rows for cards and choice lists.

use surco_core::components::{ChoiceRow, Choices};
use surco_core::text::counted;
use surco_core::width::{cell_width, id_column, middle_cut};
use surco_core::{Glyphs, Line, Look, Tone};

const POINTER: usize = 2;
const OPTION_GAP: usize = 2;
const LEAST_TEXT: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::surface::terminal) enum Said {
    Wrapped,
    Cut,
}

pub(in crate::surface::terminal) fn choices_lines(
    choices: &Choices,
    look: &Look,
    room: usize,
    most: usize,
    said: Said,
) -> Vec<Line> {
    let glyphs = look.glyphs;
    let name = id_column(choices.rows.iter().map(|row| row.name.as_str())) + OPTION_GAP;
    let len = choices.rows.len();
    let most = most.max(1);
    let (start, end) = match len <= most {
        true => (0, len),
        false => {
            let start = (choices.at + 1).saturating_sub(most).min(len - most);
            (start, start + most)
        }
    };
    let mut lines: Vec<Line> = choices.rows[start..end]
        .iter()
        .enumerate()
        .flat_map(|(offset, row)| {
            choice_row_lines(row, start + offset == choices.at, name, room, glyphs, said)
        })
        .collect();
    let left = len - (end - start);
    if left > 0 {
        let more = format!("{} {}", glyphs.ellipsis(), counted(left, "more option"));
        lines.push(Line::new().push(Tone::Muted, more).cut(room, glyphs));
    }
    lines
}

pub(in crate::surface::terminal) fn choices_fitted(
    choices: &Choices,
    look: &Look,
    room: usize,
    budget: usize,
    said: Said,
) -> Vec<Line> {
    let mut most = choices.rows.len();
    let mut lines = choices_lines(choices, look, room, most, said);
    while lines.len() > budget && most > 1 {
        most -= 1;
        lines = choices_lines(choices, look, room, most, said);
    }
    lines
}

pub(in crate::surface::terminal) fn choice_row_lines(
    row: &ChoiceRow,
    pointed: bool,
    name: usize,
    room: usize,
    glyphs: Glyphs,
    said: Said,
) -> Vec<Line> {
    let width = room.saturating_sub(POINTER);
    let name_tone = match pointed {
        true => Tone::Strong,
        false => Tone::Plain,
    };
    let opening = Line::pointed(pointed, glyphs);
    let fill = opening.fill();
    let text = choice_row_text(row);
    let beside = width.saturating_sub(name);
    let mut lines: Vec<Line> = Vec::new();
    if text.text().is_empty() || beside < LEAST_TEXT {
        let alone = Line::new().push(name_tone, row.name.as_str());
        lines.push(opening.then(alone.cut(width, glyphs)).cut(room, glyphs));
        if !text.text().is_empty() && said == Said::Wrapped {
            let margin = " ".repeat(POINTER);
            lines.extend(text.wrap(width).into_iter().map(|part| part.under(&margin)));
        }
    } else if said == Said::Cut {
        let column = middle_cut(&row.name, name, glyphs);
        lines.push(
            opening
                .push(name_tone, column)
                .then(text.cut(beside, glyphs))
                .cut(room, glyphs),
        );
    } else {
        let column = middle_cut(&row.name, name, glyphs);
        let margin = " ".repeat(POINTER + name);
        for (at, part) in text.wrap(beside).into_iter().enumerate() {
            lines.push(match at {
                0 => opening.clone().push(name_tone, column.clone()).then(part),
                _ => part.under(&margin),
            });
        }
    }
    match fill {
        Some(fill) => lines.into_iter().map(|line| line.filled(fill)).collect(),
        None => lines,
    }
}

pub(in crate::surface::terminal) fn choice_row_text(row: &ChoiceRow) -> Line {
    let mut text = Line::new().push(Tone::Plain, row.said.as_deref().unwrap_or_default());
    if row.said.is_some() && row.cost.is_some() {
        text = text.plain(": ");
    }
    text.push(Tone::Muted, row.cost.as_deref().unwrap_or_default())
}

pub(super) fn cut_to(text: &str, width: usize, glyphs: Glyphs) -> String {
    match cell_width(text) > width {
        true => middle_cut(text, width, glyphs),
        false => text.to_string(),
    }
}
