//! Rows under named columns: each row with an optional mark, each column sized
//! by what it holds.

use std::ops::Range;

use crate::bars::fine_bar;
use crate::boxes::{Boxes, ColumnAlign, Element, TableColumn};
use crate::cells::Cells;
use crate::glyphs::Mark;
use crate::line::{Line, Tone};
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::width::INDENT;

const SHARE_BAR_CELLS: usize = 8;

/// What a column holds, which governs width allocation, alignment, and cutting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Holds {
    /// Status word beside the row's mark.
    State,
    /// Identifier a reader types next; cut in the middle when narrow.
    Id,
    /// Short words read whole, sized to the widest value (and its title when shown).
    Words,
    /// Numeric figure right-aligned and never cut.
    Figure,
    /// Proportional share (`0.0..=1.0`), drawn as a bar and percentage in every medium.
    Share,
    /// Remaining width after all fixed columns; truncated at the end.
    Rest,
    /// Remaining width wrapped onto continuation lines rather than cut.
    Prose,
}

/// One column: its header title, layout role, and optional minimum width.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Column {
    pub title: String,
    pub holds: Holds,
    pub min_width: Option<usize>,
}

impl Column {
    #[must_use]
    pub fn new(title: impl Into<String>, holds: Holds) -> Self {
        Self {
            title: title.into(),
            holds,
            min_width: None,
        }
    }

    #[must_use]
    pub fn with_min_width(mut self, cells: usize) -> Self {
        self.min_width = Some(cells);
        self
    }
}

/// What one cell says, its semantic tone, and an optional highlighted ID byte range.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cell {
    pub text: String,
    pub tone: Tone,
    /// Byte range within `text` identifying the key ID when `text` contains
    /// surrounding annotation.
    pub id: Option<Range<usize>>,
    /// Optional proportional share (`0..=10000` basis points for `Eq`+`Hash`) used by [`Holds::Share`].
    pub share_bps: Option<u16>,
}

impl Cell {
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Self {
        Self::toned(Tone::Plain, text)
    }

    #[must_use]
    pub fn toned(tone: Tone, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone,
            id: None,
            share_bps: None,
        }
    }

    /// Creates a [`Holds::Share`] cell for a ratio in `0.0..=1.0`.
    #[must_use]
    pub fn share(ratio: f64, tone: Tone) -> Self {
        let clamped = ratio.clamp(0.0, 1.0);
        let pct = (clamped * 100.0).round() as u32;
        let bps = (clamped * 10_000.0).round() as u16;
        Self {
            text: format!("{pct}%"),
            tone,
            id: None,
            share_bps: Some(bps),
        }
    }

    /// An ID-column cell embedding `id` between `before` and `after`.
    #[must_use]
    pub fn around(before: impl Into<String>, id: &str, after: impl Into<String>) -> Self {
        let before = before.into();
        let after = after.into();
        let start = before.len();
        Self {
            text: format!("{before}{id}{after}"),
            tone: Tone::Plain,
            id: Some(start..start + id.len()),
            share_bps: None,
        }
    }

    /// Ratio in `0.0..=1.0` parsed from `share_bps` or trailing `%` in `text`.
    #[must_use]
    pub fn share_ratio(&self) -> f64 {
        if let Some(bps) = self.share_bps {
            return f64::from(bps) / 10_000.0;
        }
        let trimmed = self.text.trim().trim_end_matches('%');
        trimmed
            .parse::<f64>()
            .map_or(0.0, |v| (v / 100.0).clamp(0.0, 1.0))
    }
}

/// One table row: an optional leading mark and one cell per column.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Row {
    pub mark: Option<Mark>,
    pub cells: Vec<Cell>,
}

impl Row {
    #[must_use]
    pub fn new(cells: Vec<Cell>) -> Self {
        Self { mark: None, cells }
    }

    #[must_use]
    pub fn marked(mark: Mark, cells: Vec<Cell>) -> Self {
        Self {
            mark: Some(mark),
            cells,
        }
    }
}

/// Rows of cells under named columns.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Table {
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
}

impl Table {
    #[must_use]
    pub fn new(columns: Vec<Column>) -> Self {
        Self {
            columns,
            rows: Vec::new(),
        }
    }

    #[must_use]
    pub fn row(mut self, row: Row) -> Self {
        self.rows.push(row);
        self
    }

    #[must_use]
    pub fn rows(mut self, rows: impl IntoIterator<Item = Row>) -> Self {
        self.rows.extend(rows);
        self
    }

    fn shows_header(&self) -> bool {
        self.columns
            .iter()
            .any(|column| matches!(column.holds, Holds::Figure | Holds::Share))
    }
}

impl Piece for Table {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let widths = compute_widths(self, to);
        let mut out: Vec<Line> = draw_header(self, &widths, to).into_iter().collect();
        out.extend(
            self.rows
                .iter()
                .flat_map(|row| draw_row(self, row, &widths, to)),
        );
        out
    }

    fn markup(&self, to: &Markup) -> String {
        if self.columns.is_empty() {
            return String::new();
        }
        let glyphs = to.glyphs();
        let mut out = String::from("|");
        for column in &self.columns {
            match column.title.as_str() {
                "" => out.push_str(" |"),
                title => out.push_str(&format!(" {} |", markup::cell(title))),
            }
        }
        out.push_str(&format!("\n|{}", "---|".repeat(self.columns.len())));
        for row in &self.rows {
            out.push_str("\n|");
            for (at, column) in self.columns.iter().enumerate() {
                let mut said = match row.cells.get(at) {
                    Some(cell_val) => match column.holds {
                        Holds::Id => id_cell_markup(cell_val),
                        Holds::Share => {
                            let pct = (cell_val.share_ratio() * 100.0).round() as u32;
                            format!("{pct}%")
                        }
                        Holds::State
                        | Holds::Words
                        | Holds::Figure
                        | Holds::Rest
                        | Holds::Prose => markup::cell(&cell_val.text),
                    },
                    None => String::new(),
                };
                if let (0, Some(mark)) = (at, row.mark) {
                    said = if said.is_empty() {
                        glyphs.mark(mark).to_string()
                    } else {
                        format!("{} {said}", glyphs.mark(mark))
                    };
                }
                out.push_str(&format!(" {said} |"));
            }
        }
        out
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let columns = self
            .columns
            .iter()
            .map(|col| TableColumn {
                title: col.title.clone(),
                align: match col.holds {
                    Holds::Figure | Holds::Share => ColumnAlign::Right,
                    _ => ColumnAlign::Left,
                },
            })
            .collect();
        let rows = self
            .rows
            .iter()
            .map(|row| {
                self.columns
                    .iter()
                    .enumerate()
                    .map(|(at, col)| {
                        let mut line = Line::new();
                        if at == 0
                            && let Some(mark) = row.mark
                        {
                            line = line
                                .push(
                                    mark.tone(),
                                    crate::glyphs::Glyphs::Unicode.mark(mark).to_string(),
                                )
                                .plain(" ");
                        }
                        if let Some(cell) = row.cells.get(at) {
                            if col.holds == Holds::Share {
                                let bar = fine_bar(
                                    cell.share_ratio(),
                                    1.0,
                                    SHARE_BAR_CELLS,
                                    crate::glyphs::Glyphs::Unicode,
                                )
                                .drawn();
                                let pct = (cell.share_ratio() * 100.0).round() as u32;
                                line = line
                                    .push(cell.tone, bar)
                                    .plain(" ")
                                    .push(Tone::Muted, format!("{pct}%"));
                            } else {
                                line = push_cell_spans(line, cell, &cell.text);
                            }
                        }
                        line
                    })
                    .collect()
            })
            .collect();
        Element::Table {
            columns,
            show_head: self.columns.iter().any(|c| !c.title.is_empty()),
            labelled_facts: false,
            rows,
            accessible_only: false,
        }
    }
}

fn id_cell_markup(said: &Cell) -> String {
    let Some(id) = &said.id else {
        return markup::cell_code_span(&said.text);
    };
    let Some(mid) = said.text.get(id.clone()) else {
        return markup::cell_code_span(&said.text);
    };
    let before = said.text.get(..id.start).unwrap_or_default();
    let after = said.text.get(id.end..).unwrap_or_default();
    [
        markup::cell(before),
        markup::cell_code_span(mid),
        markup::cell(after),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

fn share_cell_text(cell: &Cell, to: &Cells) -> String {
    let ratio = cell.share_ratio();
    let filled = fine_bar(ratio, 1.0, SHARE_BAR_CELLS, to.glyphs).drawn();
    let filled_w = to.measure(&filled);
    let track = to
        .glyphs
        .track()
        .to_string()
        .repeat(SHARE_BAR_CELLS.saturating_sub(filled_w));
    let pct = (ratio * 100.0).round() as u32;
    format!("{filled}{track} {pct:>3}%")
}

fn compute_widths(table: &Table, to: &Cells) -> Vec<usize> {
    let width = to.width.cells();
    let shows_header = table.shows_header();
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
                Holds::State => to.id_column(held(at)).max(min_w),
                Holds::Id => to.id_column(held(at)).max(min_w).min(width / 3),
                Holds::Words => {
                    let base = to.id_column(held(at)).max(min_w);
                    if shows_header {
                        base.max(to.measure(&column.title))
                    } else {
                        base
                    }
                }
                Holds::Figure => to
                    .id_column(held(at))
                    .max(to.measure(&column.title))
                    .max(min_w),
                Holds::Share => (SHARE_BAR_CELLS + 5)
                    .max(to.measure(&column.title))
                    .max(min_w),
                Holds::Rest | Holds::Prose => 0,
            }
        })
        .collect();
    let gaps: usize = (1..table.columns.len()).map(|at| gap(table, at)).sum();
    let fixed = to.measure(INDENT) + mark_width(table) + gaps + widths.iter().sum::<usize>();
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
    if table.rows.iter().any(|row| row.mark.is_some()) {
        2
    } else {
        0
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

fn draw_row(table: &Table, row: &Row, widths: &[usize], to: &Cells) -> Vec<Line> {
    let has_prose = table
        .columns
        .iter()
        .any(|column| column.holds == Holds::Prose);
    let all_zero = widths.iter().all(|w| *w == 0);
    let max_cells = to.width.cells();
    let mut line = Line::new().plain(INDENT);
    if mark_width(table) > 0 {
        line = match row.mark {
            Some(mark) => line.push(mark.tone(), to.glyphs.mark(mark).to_string()),
            None => line.plain(" "),
        }
        .plain(" ");
    }
    let Some(last) = row
        .cells
        .iter()
        .zip(widths)
        .enumerate()
        .rposition(|(at, (cell, width))| {
            *width > 0
                && (table
                    .columns
                    .get(at)
                    .is_some_and(|c| c.holds == Holds::Share)
                    || !cell.text.trim().is_empty())
        })
    else {
        return vec![to.cut(&line)];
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
        let start = to.measure(&line.text());
        if column.holds == Holds::Share {
            let rendered = share_cell_text(cell, to);
            let fitted = if at == last {
                rendered.trim_end().to_string()
            } else {
                let pad = widths[at].saturating_sub(to.measure(&rendered));
                format!("{rendered}{}", " ".repeat(pad))
            };
            line = line.push(cell.tone, fitted);
        } else {
            let (fitted, goes_on) = fitted_cell(cell, column.holds, (widths[at], start), to);
            under.extend(goes_on);
            let fitted = if at == last {
                fitted.trim_end().to_string()
            } else {
                fitted
            };
            line = push_cell_spans(line, cell, &fitted);
        }
    }
    if (!has_prose || all_zero) && to.measure(&line.text()) > max_cells {
        line = to.cut(&line);
    }
    std::iter::once(line).chain(under).collect()
}

fn push_cell_spans(line: Line, cell: &Cell, fitted: &str) -> Line {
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

fn fitted_cell(
    cell: &Cell,
    holds: Holds,
    (width, start): (usize, usize),
    to: &Cells,
) -> (String, Vec<Line>) {
    match holds {
        Holds::Id => (to.middle_cut(&cell.text, width), Vec::new()),
        Holds::Figure => {
            let text = to.text(&cell.text);
            let shown = if to.measure(&text) > width {
                to.truncate(&text, width)
            } else {
                format!(
                    "{}{}",
                    " ".repeat(width.saturating_sub(to.measure(&text))),
                    text
                )
            };
            (shown, Vec::new())
        }
        Holds::State | Holds::Words | Holds::Rest | Holds::Share => {
            (to.truncate(&cell.text, width), Vec::new())
        }
        Holds::Prose => {
            let mut parts = to.wrap_unbroken(&cell.text, width).into_iter();
            let first = parts.next().unwrap_or_default();
            let margin = " ".repeat(start);
            let goes_on = parts
                .map(|part| Line::new().plain(margin.as_str()).push(cell.tone, part))
                .collect();
            (first, goes_on)
        }
    }
}

fn draw_header(table: &Table, widths: &[usize], to: &Cells) -> Option<Line> {
    if !table.shows_header() {
        return None;
    }
    let mut header = " ".repeat(to.measure(INDENT) + mark_width(table));
    for (at, (column, width)) in table.columns.iter().zip(widths).enumerate() {
        if at > 0 {
            header.push_str(&" ".repeat(gap(table, at)));
        }
        let title_raw = to.text(&column.title);
        let title = if to.measure(&title_raw) > *width {
            to.truncate(&title_raw, *width)
        } else {
            title_raw.into_owned()
        };
        let room = width.saturating_sub(to.measure(&title));
        header.push_str(&match column.holds {
            Holds::Figure | Holds::Share => format!("{}{}", " ".repeat(room), title),
            _ => format!("{title}{}", " ".repeat(room)),
        });
    }
    Some(to.cut(&Line::new().push(Tone::Muted, header.trim_end())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_share_column_and_words_title_width() {
        let table = Table::new(vec![
            Column::new("package", Holds::Words),
            Column::new("coverage", Holds::Share),
        ])
        .row(Row::new(vec![
            Cell::plain("core"),
            Cell::share(0.75, Tone::Done),
        ]));
        let lines = table.cells(&Cells::unicode(80));
        assert_eq!(lines.len(), 2);
        assert!(lines[0].text().contains("package"));
        assert!(lines[1].text().contains("75%"));
        assert!(table.markup(&Markup::forge()).contains("75%"));
    }
}
