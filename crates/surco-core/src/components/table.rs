//! Rows under named columns: each row with an optional mark, each column sized
//! by what it holds.

use std::ops::Range;

use crate::glyphs::Mark;
use crate::line::Tone;

/// What a column holds, which governs width allocation, alignment, and cutting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Holds {
    /// Status word beside the row's mark.
    State,
    /// Identifier a reader types next; cut in the middle when narrow.
    Id,
    /// Short words read whole, sized to the widest value.
    Words,
    /// Numeric figure right-aligned and never cut.
    Figure,
    /// Remaining width after all fixed columns; truncated at the end.
    Rest,
    /// Remaining width wrapped onto continuation lines rather than cut.
    Prose,
}

/// One column: its header title, layout role, and optional minimum width.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Column {
    pub title: String,
    pub holds: Holds,
    /// Optional minimum width in display cells (e.g. widest state word).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_width: Option<usize>,
}

impl Column {
    /// Creates a column with `title` and layout role `holds`.
    #[must_use]
    pub fn new(title: impl Into<String>, holds: Holds) -> Self {
        Self {
            title: title.into(),
            holds,
            min_width: None,
        }
    }

    /// Sets a minimum width in display cells for this column.
    #[must_use]
    pub fn with_min_width(mut self, cells: usize) -> Self {
        self.min_width = Some(cells);
        self
    }
}

/// What one cell says, its semantic tone, and an optional highlighted ID byte range.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Cell {
    pub text: String,
    pub tone: Tone,
    /// Byte range within `text` identifying the key ID when `text` contains
    /// surrounding annotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Range<usize>>,
}

impl Cell {
    /// A plain-toned cell.
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Self {
        Self::toned(Tone::Plain, text)
    }

    /// A cell in `tone`.
    #[must_use]
    pub fn toned(tone: Tone, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone,
            id: None,
        }
    }

    /// An ID-column cell embedding `id` between `before` and `after`, recording
    /// its exact byte span.
    #[must_use]
    pub fn around(before: impl Into<String>, id: &str, after: impl Into<String>) -> Self {
        let before = before.into();
        let after = after.into();
        let start = before.len();
        Self {
            text: format!("{before}{id}{after}"),
            tone: Tone::Plain,
            id: Some(start..start + id.len()),
        }
    }
}

/// One table row: an optional leading mark and one cell per column.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Row {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
    pub cells: Vec<Cell>,
}

impl Row {
    /// An unmarked row.
    #[must_use]
    pub fn new(cells: Vec<Cell>) -> Self {
        Self { mark: None, cells }
    }

    /// A row leading with `mark`.
    #[must_use]
    pub fn marked(mark: Mark, cells: Vec<Cell>) -> Self {
        Self {
            mark: Some(mark),
            cells,
        }
    }
}

/// Rows of cells under named columns.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Table {
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
}

impl Table {
    /// An empty table with `columns`.
    #[must_use]
    pub fn new(columns: Vec<Column>) -> Self {
        Self {
            columns,
            rows: Vec::new(),
        }
    }

    /// Appends one `row`.
    #[must_use]
    pub fn row(mut self, row: Row) -> Self {
        self.rows.push(row);
        self
    }

    /// Appends multiple `rows`.
    #[must_use]
    pub fn rows(mut self, rows: impl IntoIterator<Item = Row>) -> Self {
        self.rows.extend(rows);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn table_builders_and_cell_id_ascii_shifting_work() {
        let table = Table::new(vec![
            Column::new("state", Holds::State).with_min_width(9),
            Column::new("id", Holds::Id),
        ])
        .row(Row::marked(
            Mark::Done,
            vec![
                Cell::toned(Tone::Done, "done"),
                Cell::around("ñ… ", "a1B2", " — ok"),
            ],
        ));

        assert_eq!(table.columns[0].min_width, Some(9));
        let ascii = table.in_ascii();
        let cell = &ascii.rows[0].cells[1];
        assert_eq!(cell.text, "n... a1B2 -- ok");
        let Some(ref range) = cell.id else {
            assert!(cell.id.is_some());
            return;
        };
        assert_eq!(&cell.text[range.clone()], "a1B2");
    }

    #[test]
    fn cell_with_invalid_id_range_clears_id_on_in_ascii() {
        let cell = Cell {
            text: "ñ".into(),
            tone: Tone::Plain,
            id: Some(0..99),
        };
        let ascii = cell.in_ascii();
        assert_eq!(ascii.text, "n");
        assert_eq!(ascii.id, None);
    }
}
