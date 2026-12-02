//! Navigation rail inside a [`Desk`].

use surco_core::components::{RailGroup, RailRow};
use surco_core::width::cell_width;
use surco_core::{Fill, Glyphs, Line, Look, Mark, Tone};

const LEAD: usize = 2;
const MARKED: usize = 2;
const COUNT: usize = 2;
const KEY: usize = 3;

pub(super) fn rail_rows(
    groups: &[RailGroup],
    look: &Look,
    cells: usize,
    height: usize,
) -> Vec<Line> {
    let glyphs = look.glyphs;
    let drawn: Vec<Vec<Line>> = groups
        .iter()
        .map(|group| group_lines(group, glyphs, cells))
        .collect();
    let mut lines = window(kept_lines(groups, &drawn, height), height);
    lines.resize(height, Line::new());
    lines.iter().map(|line| fit(line, cells, glyphs)).collect()
}

pub(super) fn rail_length(groups: &[RailGroup], look: &Look, cells: usize) -> usize {
    groups
        .iter()
        .map(|group| group_lines(group, look.glyphs, cells).len() + 1)
        .sum()
}

fn kept_lines(groups: &[RailGroup], drawn: &[Vec<Line>], height: usize) -> Vec<Line> {
    let stops: usize = groups
        .iter()
        .zip(drawn)
        .filter(|(group, _)| has_stop(group))
        .map(|(_, rows)| rows.len() + 1)
        .sum();
    let mut left = height.saturating_sub(stops);
    let mut open = true;
    let mut lines: Vec<Line> = Vec::new();
    for (group, rows) in groups.iter().zip(drawn) {
        let cost = rows.len() + 1;
        let keep = has_stop(group) || {
            open = open && cost <= left;
            if open {
                left -= cost;
            }
            open
        };
        if !keep || rows.is_empty() {
            continue;
        }
        if !lines.is_empty() {
            lines.push(Line::new());
        }
        lines.extend(rows.iter().cloned());
    }
    lines
}

fn window(lines: Vec<Line>, height: usize) -> Vec<Line> {
    if lines.len() <= height {
        return lines;
    }
    let pointed = lines
        .iter()
        .position(|line| line.fill() == Some(Fill::Selection))
        .unwrap_or(0);
    let start = pointed.saturating_sub(height / 2).min(lines.len() - height);
    lines.into_iter().skip(start).take(height).collect()
}

fn has_stop(group: &RailGroup) -> bool {
    group
        .rows
        .iter()
        .any(|row| matches!(row, RailRow::Stop { .. }))
}

fn group_lines(group: &RailGroup, glyphs: Glyphs, cells: usize) -> Vec<Line> {
    let lead = group
        .rows
        .iter()
        .filter_map(|row| match row {
            RailRow::Stop { lead, .. } => Some(cell_width(lead) + 1),
            _ => None,
        })
        .fold(LEAD, usize::max);
    let title = group.title.iter().map(|title| {
        Line::new()
            .push(Tone::Strong, title.as_str())
            .cut(cells, glyphs)
    });
    title
        .chain(
            group
                .rows
                .iter()
                .flat_map(|row| row_lines(row, lead, glyphs, cells)),
        )
        .collect()
}

fn row_lines(row: &RailRow, lead_cells: usize, glyphs: Glyphs, cells: usize) -> Vec<Line> {
    match row {
        RailRow::Stop {
            lead,
            name,
            pointed,
        } => {
            let lead = format!("{lead:<lead_cells$}");
            vec![stop_line(&lead, name, *pointed, glyphs, cells)]
        }
        RailRow::Tally { what, count, key } => {
            vec![tally_line(what, *count, *key, glyphs, cells)]
        }
        RailRow::Weighs(words) => weighs_lines(words, glyphs, cells),
    }
}

fn stop_line(lead: &str, name: &str, pointed: bool, glyphs: Glyphs, cells: usize) -> Line {
    let name_tone = match pointed {
        true => Tone::Strong,
        false => Tone::Plain,
    };
    let row = Line::pointed(pointed, glyphs)
        .push(name_tone, name)
        .under(lead);
    fit(&row, cells, glyphs)
}

fn tally_line(what: &str, count: usize, key: Option<char>, glyphs: Glyphs, cells: usize) -> Line {
    let count = format!("{count:>width$}", width = COUNT);
    let key = match key {
        Some(key) => format!("  {key}"),
        None => " ".repeat(KEY),
    };
    let beside = cell_width(&count) + KEY;
    let what = fit(
        &Line::new().plain(what),
        cells.saturating_sub(beside),
        glyphs,
    );
    what.push(Tone::Strong, count).push(Tone::Muted, key)
}

fn weighs_lines(words: &str, glyphs: Glyphs, cells: usize) -> Vec<Line> {
    let mark = Line::new()
        .push(Tone::Caution, glyphs.mark(Mark::Caution).to_string())
        .plain(" ");
    let parts = Line::new()
        .push(Tone::Plain, words)
        .wrap(cells.saturating_sub(MARKED));
    hang(parts, mark)
}

fn hang(parts: Vec<Line>, first: Line) -> Vec<Line> {
    let margin = " ".repeat(MARKED);
    parts
        .into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => first.clone().then(part),
            _ => part.under(&margin),
        })
        .collect()
}

fn fit(line: &Line, cells: usize, glyphs: Glyphs) -> Line {
    let cut = line.cut(cells, glyphs);
    let spare = cells.saturating_sub(cell_width(&cut.text()));
    cut.plain(" ".repeat(spare))
}
