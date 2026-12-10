//! Facts on labelled rows, each value after its label: labels sit in one
//! column two cells past the widest of the rows that fit at `cells`.

use crate::boxes::{Boxes, ColumnAlign, Element, TableColumn};
use crate::cells::Cells;
use crate::glyphs::Glyphs;
use crate::line::{Line, Tone};
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::width::{cell_width, truncate};

/// Cells between the widest label column and aligned values.
const VALUE_GAP: usize = 2;

/// One labelled row: its label as composed spans, and an optional value;
/// a row with `None` stands in the labels' column and counts toward its width.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LabelledRow {
    pub label: Line,
    pub value: Option<String>,
}

impl LabelledRow {
    #[must_use]
    pub fn new(label: Line, value: Option<impl Into<String>>) -> Self {
        Self {
            label,
            value: value.map(Into::into),
        }
    }
}

/// Facts on labelled rows whose values align in a dynamically fitted column.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Labelled {
    pub rows: Vec<LabelledRow>,
}

impl Labelled {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn row(mut self, label: Line, value: Option<impl Into<String>>) -> Self {
        self.rows.push(LabelledRow::new(label, value));
        self
    }

    /// Lays out rows at `cells` width using `glyphs` for truncation checks.
    #[must_use]
    pub fn laid(&self, cells: usize, glyphs: Glyphs) -> Vec<Line> {
        let fits = |row: &LabelledRow, column: usize| {
            row.value.as_ref().is_none_or(|value| {
                let room = cells.saturating_sub(column);
                if cell_width(value) <= room {
                    return true;
                }
                if room <= cell_width(glyphs.ellipsis()) {
                    return false;
                }
                let cut = truncate(value, room, glyphs);
                let kept = cut.trim_end().trim_end_matches(glyphs.ellipsis());
                !kept.trim().is_empty()
            })
        };
        let mut standing: Vec<&LabelledRow> = self
            .rows
            .iter()
            .filter(|row| fits(row, label_width(row) + VALUE_GAP))
            .collect();
        loop {
            let column = column_of(&standing);
            let before = standing.len();
            standing.retain(|row| fits(row, column));
            if standing.len() == before {
                return standing.into_iter().map(|row| said(row, column)).collect();
            }
        }
    }
}

impl Piece for Labelled {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let normalized = Labelled {
            rows: self
                .rows
                .iter()
                .map(|r| LabelledRow {
                    label: to.normalize(r.label.clone()),
                    value: r.value.as_ref().map(|v| to.text(v).into_owned()),
                })
                .collect(),
        };
        normalized
            .laid(to.width.cells(), to.glyphs)
            .into_iter()
            .map(|line| to.cut(&line))
            .collect()
    }

    fn markup(&self, to: &Markup) -> String {
        markup::rows(&self.laid(usize::MAX, to.glyphs()))
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let rows = self
            .rows
            .iter()
            .map(|row| {
                vec![
                    row.label.clone(),
                    row.value
                        .as_deref()
                        .map_or_else(Line::new, |v| Line::new().plain(v)),
                ]
            })
            .collect();
        Element::Table {
            columns: vec![
                TableColumn {
                    title: String::new(),
                    align: ColumnAlign::Left,
                },
                TableColumn {
                    title: String::new(),
                    align: ColumnAlign::Right,
                },
            ],
            show_head: false,
            labelled_facts: true,
            rows,
            accessible_only: false,
        }
    }
}

fn label_width(row: &LabelledRow) -> usize {
    cell_width(&row.label.text())
}

fn column_of(rows: &[&LabelledRow]) -> usize {
    rows.iter().map(|row| label_width(row)).max().unwrap_or(0) + VALUE_GAP
}

fn said(row: &LabelledRow, column: usize) -> Line {
    match &row.value {
        Some(value) => {
            let pad = " ".repeat(column.saturating_sub(label_width(row)));
            row.label
                .clone()
                .plain(pad)
                .push(Tone::Plain, value.as_str())
        }
        None => row.label.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labelled_cap() -> Labelled {
        Labelled::new()
            .row(Line::new().plain("  limits.max_tokens"), Some("100"))
            .row(
                Line::new().plain("  total input+output tokens derived from the event log"),
                Some("200"),
            )
    }

    #[test]
    fn laid_drops_rows_that_cannot_fit_at_narrow_widths_and_keeps_all_unbounded() {
        let cap = labelled_cap();
        let wide: Vec<String> = cap
            .laid(84, Glyphs::Unicode)
            .iter()
            .map(Line::text)
            .collect();
        assert_eq!(
            wide,
            [
                "  limits.max_tokens                                     100",
                "  total input+output tokens derived from the event log  200",
            ]
        );

        let narrow: Vec<String> = cap
            .laid(58, Glyphs::Unicode)
            .iter()
            .map(Line::text)
            .collect();
        assert_eq!(narrow, ["  limits.max_tokens  100"]);
    }
}
