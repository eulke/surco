//! Per-file change summary with optional overflow totals and trailing notes.

use surco_tokens::{Space, Tone, TypeRole};

use crate::bars::{bar_cells, fine_bar};
use crate::boxes::{Boxes, ColumnAlign, Element, TableColumn};
use crate::cells::Cells;
use crate::components::table::{Cell, Column, Holds, Row, Table};
use crate::figures::{files_moving, signed_lines};
use crate::glyphs::Glyphs;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::text::counted;
use crate::width::INDENT;
use crate::words;

/// Column titles for a tabular diffstat rendering.
pub const COLUMNS: [&str; 3] = words::DIFFSTAT_COLUMNS;

const GAP: usize = 2;

/// One file in a diffstat summary.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileRow {
    pub path: String,
    pub added: u64,
    pub removed: u64,
    pub note: Option<String>,
}

impl FileRow {
    #[must_use]
    pub fn new(path: impl Into<String>, added: u64, removed: u64) -> Self {
        Self {
            path: path.into(),
            added,
            removed,
            note: None,
        }
    }

    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// Summary of additional changed files omitted from the explicit rows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MoreFiles {
    pub files: u32,
    pub added: u64,
    pub removed: u64,
}

impl MoreFiles {
    #[must_use]
    pub fn new(files: u32, added: u64, removed: u64) -> Self {
        Self {
            files,
            added,
            removed,
        }
    }

    #[must_use]
    pub fn said(&self, glyphs: Glyphs) -> String {
        let files = counted(self.files as usize, words::MORE_FILE);
        files_moving(files, self.added, self.removed, glyphs)
    }
}

/// File-by-file change summary and optional overflow count.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Diffstat {
    pub files: Vec<FileRow>,
    pub more: Option<MoreFiles>,
}

impl Diffstat {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn file(mut self, row: FileRow) -> Self {
        self.files.push(row);
        self
    }

    #[must_use]
    pub fn more(mut self, more: MoreFiles) -> Self {
        self.more = Some(more);
        self
    }

    #[must_use]
    pub fn scale(&self) -> u64 {
        self.files
            .iter()
            .map(|file| file.added.saturating_add(file.removed))
            .max()
            .unwrap_or(0)
    }
}

impl Piece for Diffstat {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let figures: Vec<[String; 2]> = self
            .files
            .iter()
            .map(|file| signed_lines(file.added, file.removed, to.glyphs))
            .collect();
        let widest = |at: usize| {
            figures
                .iter()
                .map(|said| to.measure(&said[at]))
                .max()
                .unwrap_or(0)
        };
        let (added_w, removed_w) = (widest(0), widest(1));
        let longest = self
            .files
            .iter()
            .map(|file| to.measure(&file.path))
            .max()
            .unwrap_or(0);
        let width = to.width.cells();
        let both = added_w + removed_w + 1;
        let path_w = longest.min(width.saturating_sub(to.measure(INDENT) + GAP + both));
        let bars_w = bar_cells(width, to.measure(INDENT) + path_w + GAP + both + GAP);
        let scale = self.scale();
        let room = width.saturating_sub(to.measure(INDENT));

        self.files
            .iter()
            .map(|file| {
                let [added, removed] = signed_lines(file.added, file.removed, to.glyphs);
                let bar = |count: u64| {
                    fine_bar(
                        count as f64,
                        scale as f64,
                        bars_w.saturating_sub(1),
                        to.glyphs,
                    )
                    .drawn()
                };
                let mut row = trimmed(
                    Line::new()
                        .plain(INDENT)
                        .plain(to.middle_cut(&file.path, path_w))
                        .plain(" ".repeat(GAP))
                        .push(Tone::Done, format!("{added:>width$}", width = added_w))
                        .plain(" ")
                        .push(
                            Tone::Failed,
                            format!("{removed:<width$}", width = removed_w),
                        )
                        .plain(" ".repeat(GAP))
                        .push(Tone::Done, bar(file.added))
                        .push(Tone::Failed, bar(file.removed)),
                );
                if let Some(note) = file.note.as_deref().filter(|n| !n.trim().is_empty()) {
                    row = row
                        .plain(" ".repeat(GAP))
                        .push(Tone::Muted, to.text(note).into_owned());
                    if to.measure(&row.text()) > width {
                        row = to.cut(&row);
                    }
                }
                row
            })
            .chain(self.more.iter().flat_map(|more| {
                Line::new()
                    .push(Tone::Muted, more.said(to.glyphs))
                    .wrap(room)
                    .into_iter()
                    .map(|line| line.under(INDENT))
            }))
            .collect()
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        if self.files.is_empty() {
            return self
                .more
                .as_ref()
                .map(|more| markup::plain_text(&more.said(glyphs)))
                .unwrap_or_default();
        }
        let [path, added, removed] = COLUMNS;
        let has_notes = self
            .files
            .iter()
            .any(|file| file.note.as_deref().is_some_and(|n| !n.trim().is_empty()));
        let mut columns = vec![
            Column::new(path, Holds::Id),
            Column::new(added, Holds::Figure),
            Column::new(removed, Holds::Figure),
        ];
        if has_notes {
            columns.push(Column::new(words::NOTE_PREFIX, Holds::Words));
        }
        let rows = self
            .files
            .iter()
            .map(|file| {
                let [added, removed] = signed_lines(file.added, file.removed, glyphs);
                let mut cells = vec![
                    Cell::plain(&file.path),
                    Cell::plain(added),
                    Cell::plain(removed),
                ];
                if has_notes {
                    cells.push(Cell::plain(file.note.as_deref().unwrap_or("")));
                }
                Row { mark: None, cells }
            })
            .collect();
        let files = Table { columns, rows }.markup(to);
        match &self.more {
            Some(more) => format!("{files}\n\n{}", markup::plain_text(&more.said(glyphs))),
            None => files,
        }
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let [path, added, removed] = COLUMNS;
        let table = Element::Table {
            columns: vec![
                TableColumn {
                    title: path.to_string(),
                    align: ColumnAlign::Left,
                },
                TableColumn {
                    title: added.to_string(),
                    align: ColumnAlign::Right,
                },
                TableColumn {
                    title: removed.to_string(),
                    align: ColumnAlign::Right,
                },
            ],
            show_head: true,
            labelled_facts: false,
            accessible_only: false,
            rows: self
                .files
                .iter()
                .map(|f| {
                    let [a, r] = signed_lines(f.added, f.removed, Glyphs::Unicode);
                    vec![
                        Line::new().push(Tone::Command, f.path.as_str()),
                        Line::new().push(Tone::Done, a),
                        Line::new().push(Tone::Failed, r),
                    ]
                })
                .collect(),
        };
        if let Some(more) = &self.more {
            Element::column(
                Space::Xs,
                vec![
                    table,
                    Element::Text {
                        lines: vec![Line::new().push(Tone::Muted, more.said(Glyphs::Unicode))],
                        role: TypeRole::Caption,
                        wrap: true,
                    },
                ],
            )
        } else {
            table
        }
    }
}

fn trimmed(line: Line) -> Line {
    let text = line.text();
    line.slice(0..text.trim_end().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diffstat_scale_and_render() {
        let stat = Diffstat::new()
            .file(FileRow::new("src/auth.rs", 12, 4).with_note("removed LegacyClaims"))
            .file(FileRow::new("src/diseño.rs", 3, 2))
            .more(MoreFiles::new(5, 123, 16));
        assert_eq!(stat.scale(), 16);
        assert_eq!(stat.cells(&Cells::unicode(80)).len(), 3);
        assert!(stat.markup(&Markup::forge()).contains("src/auth.rs"));
    }
}
