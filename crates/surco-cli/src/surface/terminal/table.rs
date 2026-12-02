//! Rows under named columns, each column as wide as what it holds.

use surco_core::components::{Cell, Holds, Row, Table};
use surco_core::width::{INDENT, cell_width, id_column, middle_cut, truncate, wrap_unbroken};
use surco_core::{Line, Look, Tone};

pub(super) fn lines(table: &Table, look: &Look) -> Vec<Line> {
    let widths = widths(table, look.width.cells());
    let mut out: Vec<Line> = header(table, &widths, look).into_iter().collect();
    out.extend(
        table
            .rows
            .iter()
            .flat_map(|row| draw_row(table, row, &widths, look)),
    );
    out
}

fn widths(table: &Table, width: usize) -> Vec<usize> {
    let held = |at: usize| {
        table
            .rows
            .iter()
            .filter_map(move |row| row.cells.get(at))
            .map(|cell| cell.text.as_str())
    };
    let mut widths: Vec<usize> = table
        .columns
        .iter()
        .enumerate()
        .map(|(at, column)| {
            let min_w = column.min_width.unwrap_or(0);
            match column.holds {
                Holds::State => id_column(held(at)).max(min_w),
                Holds::Id => id_column(held(at)).max(min_w).min(width / 3),
                Holds::Words => id_column(held(at)).max(min_w),
                Holds::Figure => id_column(held(at))
                    .max(cell_width(&column.title))
                    .max(min_w),
                Holds::Rest | Holds::Prose => 0,
            }
        })
        .collect();
    let gaps: usize = (1..table.columns.len()).map(|at| gap(table, at)).sum();
    let fixed = cell_width(INDENT) + mark_width(table) + gaps + widths.iter().sum::<usize>();
    for (at, column) in table.columns.iter().enumerate() {
        if matches!(column.holds, Holds::Rest | Holds::Prose) {
            widths[at] = width.saturating_sub(fixed);
        }
    }
    let mut excess = fixed.saturating_sub(width);
    while excess > 0 {
        let widest = (0..widths.len())
            .filter(|at| table.columns[*at].holds == Holds::Words && widths[*at] > 0)
            .max_by_key(|at| widths[*at]);
        let Some(widest) = widest else {
            break;
        };
        widths[widest] -= 1;
        excess -= 1;
    }
    while excess > 0 {
        let widest = (0..widths.len())
            .filter(|at| widths[*at] > 0)
            .max_by_key(|at| widths[*at]);
        let Some(widest) = widest else {
            break;
        };
        widths[widest] -= 1;
        excess -= 1;
    }
    widths
}

fn mark_width(table: &Table) -> usize {
    match table.rows.iter().any(|row| row.mark.is_some()) {
        true => 2,
        false => 0,
    }
}

fn gap(table: &Table, at: usize) -> usize {
    match table
        .columns
        .get(at.wrapping_sub(1))
        .map(|column| column.holds)
    {
        Some(Holds::State) => 1,
        _ => 2,
    }
}

fn draw_row(table: &Table, row: &Row, widths: &[usize], look: &Look) -> Vec<Line> {
    let has_prose = table
        .columns
        .iter()
        .any(|column| column.holds == Holds::Prose);
    let all_zero = widths.iter().all(|w| *w == 0);
    let max_cells = look.width.cells();
    let mut line = Line::new().plain(INDENT);
    if mark_width(table) > 0 {
        line = match row.mark {
            Some(mark) => line.push(mark.tone(), look.glyphs.mark(mark).to_string()),
            None => line.plain(" "),
        }
        .plain(" ");
    }
    let Some(last) = row
        .cells
        .iter()
        .zip(widths)
        .rposition(|(cell, width)| *width > 0 && !cell.text.trim().is_empty())
    else {
        return vec![line.cut(max_cells, look.glyphs)];
    };
    let mut under: Vec<Line> = Vec::new();
    for (at, (cell, column)) in row
        .cells
        .iter()
        .zip(&table.columns)
        .enumerate()
        .take(last + 1)
    {
        if at > 0 {
            line = line.plain(" ".repeat(gap(table, at)));
        }
        let start = cell_width(&line.text());
        let (fitted, goes_on) = fitted(cell, column.holds, (widths[at], start), look);
        under.extend(goes_on);
        let fitted = match at == last {
            true => fitted.trim_end().to_string(),
            false => fitted,
        };
        line = push_cell(line, cell, &fitted);
    }
    if (!has_prose || all_zero) && cell_width(&line.text()) > max_cells {
        line = line.cut(max_cells, look.glyphs);
    }
    std::iter::once(line).chain(under).collect()
}

fn push_cell(line: Line, cell: &Cell, fitted: &str) -> Line {
    if cell.tone == Tone::Plain
        && let Some(range) = &cell.id
        && range.start <= range.end
        && range.end <= cell.text.len()
        && let Some(id_str) = cell.text.get(range.clone())
        && fitted.get(range.clone()) == Some(id_str)
    {
        let before = &fitted[..range.start];
        let after = &fitted[range.end..];
        return line
            .push(Tone::Plain, before)
            .push(Tone::Strong, id_str)
            .push(Tone::Plain, after);
    }
    line.push(cell.tone, fitted)
}

fn fitted(
    cell: &Cell,
    holds: Holds,
    (width, start): (usize, usize),
    look: &Look,
) -> (String, Vec<Line>) {
    match holds {
        Holds::Id => (middle_cut(&cell.text, width, look.glyphs), Vec::new()),
        Holds::Figure => {
            let shown = match cell_width(&cell.text) > width {
                true => truncate(&cell.text, width, look.glyphs),
                false => format!(
                    "{}{}",
                    " ".repeat(width.saturating_sub(cell_width(&cell.text))),
                    cell.text
                ),
            };
            (shown, Vec::new())
        }
        Holds::State | Holds::Words | Holds::Rest => {
            (truncate(&cell.text, width, look.glyphs), Vec::new())
        }
        Holds::Prose => {
            let mut parts = wrap_unbroken(&cell.text, width).into_iter();
            let first = parts.next().unwrap_or_default();
            let margin = " ".repeat(start);
            let goes_on = parts
                .map(|part| Line::new().plain(margin.as_str()).push(cell.tone, part))
                .collect();
            (first, goes_on)
        }
    }
}

fn header(table: &Table, widths: &[usize], look: &Look) -> Option<Line> {
    if !table
        .columns
        .iter()
        .any(|column| column.holds == Holds::Figure)
    {
        return None;
    }
    let glyphs = look.glyphs;
    let mut header = " ".repeat(cell_width(INDENT) + mark_width(table));
    for (at, (column, width)) in table.columns.iter().zip(widths).enumerate() {
        if at > 0 {
            header.push_str(&" ".repeat(gap(table, at)));
        }
        let title = match cell_width(&column.title) > *width {
            true => truncate(&column.title, *width, glyphs),
            false => column.title.clone(),
        };
        let room = width.saturating_sub(cell_width(&title));
        header.push_str(&match column.holds {
            Holds::Figure => format!("{}{}", " ".repeat(room), title),
            _ => format!("{title}{}", " ".repeat(room)),
        });
    }
    Some(
        Line::new()
            .push(Tone::Muted, header.trim_end())
            .cut(look.width.cells(), glyphs),
    )
}
