//! Facts on labelled rows, each value after its label: labels sit in one
//! column two cells past the widest of the rows that fit at `cells`.

use crate::glyphs::Glyphs;
use crate::line::{Line, Tone};
use crate::width::{cell_width, truncate};

/// Cells between the widest label column and aligned values.
const VALUE_GAP: usize = 2;

/// One labelled row: its label as composed spans, and an optional value;
/// a row with `None` stands in the labels' column and counts toward its width.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct LabelledRow {
    pub label: Line,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

impl LabelledRow {
    /// Creates a row with `label` and optional `value`.
    #[must_use]
    pub fn new(label: Line, value: Option<impl Into<String>>) -> Self {
        Self {
            label,
            value: value.map(Into::into),
        }
    }
}

/// Facts on labelled rows whose values align in a dynamically fitted column.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Labelled {
    pub rows: Vec<LabelledRow>,
}

impl Labelled {
    /// An empty labelled block.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a row with `label` and optional `value`.
    #[must_use]
    pub fn row(mut self, label: Line, value: Option<impl Into<String>>) -> Self {
        self.rows.push(LabelledRow::new(label, value));
        self
    }

    /// Lays out rows at `cells` width using `glyphs` for truncation checks:
    /// drops rows whose value cannot stand past their label at `cells`, then
    /// aligns all surviving values two cells past the widest surviving label.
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
    use crate::glyphs::InAscii;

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

        let unbounded: Vec<String> = cap
            .laid(usize::MAX, Glyphs::Unicode)
            .iter()
            .map(Line::text)
            .collect();
        assert_eq!(unbounded, wide);
    }

    #[test]
    fn laid_handles_value_less_rows_and_ascii_folding() {
        let block = Labelled::new()
            .row(Line::new().plain("  diseño"), Some("42"))
            .row(
                Line::new().plain("  a statement without a value"),
                None::<&str>,
            );
        let lines: Vec<String> = block
            .laid(80, Glyphs::Ascii)
            .iter()
            .map(Line::text)
            .collect();
        assert_eq!(
            lines,
            [
                "  diseño                       42",
                "  a statement without a value",
            ]
        );
        let ascii = block.in_ascii();
        assert_eq!(ascii.rows[0].label.text(), "  diseno");
    }
}
