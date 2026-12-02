//! A change, file by file, as a forge renders it.

use surco_core::components::{COLUMNS, Cell, Column, Diffstat, Holds, Row, Table};
use surco_core::figures::signed_lines;

use super::{GLYPHS, plain_text, table};

/// A change, file by file, as a table a forge renders, and what the rest come to.
pub(super) fn diffstat(stat: &Diffstat) -> String {
    if stat.files.is_empty() {
        return stat
            .more
            .as_ref()
            .map(|more| plain_text(&more.said(GLYPHS)))
            .unwrap_or_default();
    }
    let [path, added, removed] = COLUMNS;
    let has_notes = stat
        .files
        .iter()
        .any(|file| file.note.as_deref().is_some_and(|n| !n.trim().is_empty()));
    let mut columns = vec![
        Column::new(path, Holds::Id),
        Column::new(added, Holds::Figure),
        Column::new(removed, Holds::Figure),
    ];
    if has_notes {
        columns.push(Column::new("note", Holds::Words));
    }
    let rows = stat
        .files
        .iter()
        .map(|file| {
            let [added, removed] = signed_lines(file.added, file.removed, GLYPHS);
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
    let files = table(&Table { columns, rows });
    match &stat.more {
        Some(more) => format!("{files}\n\n{}", plain_text(&more.said(GLYPHS))),
        None => files,
    }
}
