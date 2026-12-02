//! TypedAnswer and ChoiceList prompt rendering.

use super::Terminal;
use super::card::Placed;
use super::card::options::{Said, choice_row_lines, choices_fitted, choices_lines};
use surco_core::components::{ChoiceList, ChoiceRow, Choices, Keys, Legend, TypedAnswer};
use surco_core::width::{NAME_GAP, cell_width, id_column, truncate, wrap};
use surco_core::{Glyphs, Hidden, Line, Look, Mark, Tone};

const FILTER_IN: usize = 1;
const DOES: usize = 40;
const KEY: usize = 6;

pub(super) fn typed_answer_drawn(asked: &TypedAnswer, look: &Look) -> Placed {
    let cells = look.width.cells();
    let typed = super::typed::drawn(
        &asked.typed,
        cells,
        look.glyphs,
        asked.placeholder.as_deref(),
    );
    let mut lines = match cells {
        0 => vec![Line::new()],
        _ => asked.asked.rows_within(cells),
    };
    let asked_len = lines.len();
    lines.extend(typed.lines);
    if cells > 0 {
        lines.extend(
            asked
                .hint
                .iter()
                .flat_map(|hint| wrap(hint, cells))
                .map(|part| Line::new().push(Tone::Muted, part).cut(cells, look.glyphs)),
        );
    }
    Placed {
        cursor: typed
            .cursor
            .map(|(row, cell)| (asked_len + row, cell))
            .filter(|&(row, cell)| row < lines.len() && cell < cells),
        lines,
        laid: None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Columns {
    WithKeys,
    WordsAlone,
}

impl Columns {
    pub(super) fn over(screen: &Terminal) -> Columns {
        match screen.wide() {
            true => Columns::WithKeys,
            false => Columns::WordsAlone,
        }
    }
}

pub(super) fn choice_list_drawn(list: &ChoiceList, look: &Look, rows: usize) -> Placed {
    choice_list_placed(list, look, rows, Columns::over(&Terminal::on(*look)))
}

pub(super) fn choice_list_placed(
    list: &ChoiceList,
    look: &Look,
    rows: usize,
    columns: Columns,
) -> Placed {
    let lines = choice_list_laid_out(list, look, rows, columns);
    let cells = look.width.cells();
    let lands = filter_cursor(list.filter.as_deref(), look.glyphs, cells);
    Placed {
        cursor: lines.first().filter(|_| cells > 0).map(|_| (0, lands)),
        lines,
        laid: None,
    }
}

fn choice_list_laid_out(
    list: &ChoiceList,
    look: &Look,
    rows: usize,
    columns: Columns,
) -> Vec<Line> {
    if rows == 0 {
        return Vec::new();
    }
    let cells = look.width.cells();
    let failed_mark = look.glyphs.mark(Mark::Failed).to_string();
    let (legend_bindings, refusal) = match list.legend.0.split_last() {
        Some((last, rest))
            if !last.does.is_empty()
                && matches!(&last.keys, Keys::Typed(k) if k == &failed_mark) =>
        {
            (Legend(rest.to_vec()), Some(last.does.as_str()))
        }
        _ => (list.legend.clone(), None),
    };
    let Some(msg) = refusal else {
        return choice_list_laid_out_core(list, &legend_bindings, look, rows, columns);
    };
    if rows == 1 {
        return vec![filter_row(list.filter.as_deref(), look.glyphs, cells)];
    }
    let mut lines = choice_list_laid_out_core(list, &legend_bindings, look, rows - 1, columns);
    lines.push(
        Line::new()
            .push(Tone::Failed, failed_mark)
            .plain(" ")
            .push(Tone::Failed, msg)
            .cut(cells, look.glyphs),
    );
    lines
}

fn choice_list_laid_out_core(
    list: &ChoiceList,
    legend: &Legend,
    look: &Look,
    rows: usize,
    columns: Columns,
) -> Vec<Line> {
    if rows == 0 {
        return Vec::new();
    }
    let cells = look.width.cells();
    let keys = super::legend::folded(legend, look, cells);
    let filter = filter_row(list.filter.as_deref(), look.glyphs, cells);
    let choices = list.choices.as_ref();
    let listed_rows = |budget: usize| listed(choices, look, (cells, columns), budget);
    let whole = listed_rows(usize::MAX);
    match 2 + whole.len() + keys.len() <= rows {
        true => std::iter::once(filter)
            .chain(std::iter::once(Line::new()))
            .chain(whole)
            .chain(keys)
            .collect(),
        false => {
            let window = listed_rows(rows.saturating_sub(1 + keys.len()));
            match 1 + window.len() + keys.len() <= rows {
                true => std::iter::once(filter).chain(window).chain(keys).collect(),
                false => std::iter::once(filter)
                    .chain(listed_rows(rows.saturating_sub(1)))
                    .take(rows)
                    .collect(),
            }
        }
    }
}

pub(super) fn filter_row(filter: Option<&str>, glyphs: Glyphs, room: usize) -> Line {
    let opening = filter_opening(glyphs);
    let line = match filter {
        Some(typed) => opening.push(Tone::Strong, typed),
        None => opening.push(Tone::Faint, "type to filter"),
    };
    line.cut(room, glyphs)
}

pub(super) fn filter_cursor(filter: Option<&str>, glyphs: Glyphs, room: usize) -> usize {
    let lands = cell_width(&filter_opening(glyphs).text()) + filter.map_or(0, cell_width);
    lands.min(room.saturating_sub(1))
}

fn filter_opening(glyphs: Glyphs) -> Line {
    Line::new()
        .plain(" ".repeat(FILTER_IN))
        .push(Tone::Muted, glyphs.pointer().to_string())
        .plain(" ")
}

pub(super) fn listed(
    choices: Option<&Choices>,
    look: &Look,
    (room, columns): (usize, Columns),
    budget: usize,
) -> Vec<Line> {
    let glyphs = look.glyphs;
    let names_column = Line::pointed(false, glyphs).text();
    let Some(choices) = choices else {
        return vec![
            Line::new()
                .push(Tone::Muted, "nothing matches")
                .under(&names_column)
                .cut(room, glyphs),
        ];
    };
    let name = id_column(choices.rows.iter().map(|row| row.name.as_str())) + NAME_GAP;
    let keyed = choices.keyed();
    let len = choices.rows.len();
    let (start, end) = window(len, choices.at.min(len.saturating_sub(1)), budget);
    let mut above = Line::hidden(start, Hidden::Above, glyphs);
    let mut under = Line::hidden(len - end, Hidden::Under, glyphs);
    let shown = end - start;
    if shown + usize::from(above.is_some()) + usize::from(under.is_some()) > budget {
        above = None;
    }
    if shown + usize::from(under.is_some()) > budget {
        under = None;
    }
    let rows = choices.rows[start..end]
        .iter()
        .enumerate()
        .flat_map(|(offset, row)| {
            let pointed = start + offset == choices.at;
            match keyed {
                true => vec![keyed_row(row, pointed, (room, columns), glyphs)],
                false => choice_row_lines(row, pointed, name, room, glyphs, Said::Cut),
            }
        });
    above
        .map(|count| count.under(&names_column).cut(room, glyphs))
        .into_iter()
        .chain(rows)
        .chain(under.map(|count| count.under(&names_column).cut(room, glyphs)))
        .collect()
}

fn keyed_row(
    row: &ChoiceRow,
    pointed: bool,
    (room, columns): (usize, Columns),
    glyphs: Glyphs,
) -> Line {
    let does = match pointed {
        true => Tone::Strong,
        false => Tone::Plain,
    };
    let opening = Line::pointed(pointed, glyphs);
    let line = match columns {
        Columns::WithKeys => {
            let key = match &row.key {
                Some(key) => {
                    Line::new().push(Tone::Strong, format!("{} ", truncate(key, KEY - 1, glyphs)))
                }
                None => Line::new().plain(" ".repeat(KEY)),
            };
            opening
                .push(does, format!("{} ", truncate(&row.name, DOES - 1, glyphs)))
                .then(key)
                .push(Tone::Muted, row.said.as_deref().unwrap_or_default())
        }
        Columns::WordsAlone => opening.push(does, row.name.as_str()),
    };
    line.cut(room, glyphs)
}

fn window(len: usize, at: usize, budget: usize) -> (usize, usize) {
    if len <= budget {
        return (0, len);
    }
    let beside_one_count = budget.saturating_sub(1).max(1);
    if at < beside_one_count {
        return (0, beside_one_count);
    }
    if at >= len - beside_one_count {
        return (len - beside_one_count, len);
    }
    let beside_two = budget.saturating_sub(2).max(1);
    let start = (at + 1).saturating_sub(beside_two);
    (start, start + beside_two)
}

// Keep unused helper functions clean without warnings if choices helpers are referenced.
#[allow(dead_code)]
fn _use_choice_helpers(c: &Choices, l: &Look) {
    let _ = choices_lines(c, l, 80, 10, Said::Cut);
    let _ = choices_fitted(c, l, 80, 10, Said::Cut);
}
