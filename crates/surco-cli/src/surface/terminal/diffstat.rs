//! A change, file by file, on a terminal: the path, what it adds and takes out,
//! bars against the file that moves most, and optional trailing notes.

use surco_core::bars::{bar_cells, fine_bar};
use surco_core::components::{Diffstat, FileRow};
use surco_core::figures::signed_lines;
use surco_core::width::{INDENT, cell_width, middle_cut};
use surco_core::{Line, Look, Tone};

const GAP: usize = 2;

pub(super) fn lines(stat: &Diffstat, look: &Look) -> Vec<Line> {
    let columns = Columns::of(stat, look);
    let room = look.width.cells().saturating_sub(cell_width(INDENT));
    stat.files
        .iter()
        .map(|file| columns.row(file, stat.scale(), look))
        .chain(stat.more.iter().flat_map(|more| {
            Line::new()
                .push(Tone::Muted, more.said(look.glyphs))
                .wrap(room)
                .into_iter()
                .map(|line| line.under(INDENT))
        }))
        .collect()
}

struct Columns {
    path: usize,
    added: usize,
    removed: usize,
    bars: usize,
}

impl Columns {
    fn of(stat: &Diffstat, look: &Look) -> Self {
        let figures: Vec<[String; 2]> = stat
            .files
            .iter()
            .map(|file| signed_lines(file.added, file.removed, look.glyphs))
            .collect();
        let widest = |at: usize| {
            figures
                .iter()
                .map(|said| cell_width(&said[at]))
                .max()
                .unwrap_or(0)
        };
        let (added, removed) = (widest(0), widest(1));
        let longest = stat
            .files
            .iter()
            .map(|file| cell_width(&file.path))
            .max()
            .unwrap_or(0);
        let width = look.width.cells();
        let both = added + removed + 1;
        let path = longest.min(width.saturating_sub(cell_width(INDENT) + GAP + both));
        let bars = bar_cells(width, cell_width(INDENT) + path + GAP + both + GAP);
        Columns {
            path,
            added,
            removed,
            bars,
        }
    }

    fn row(&self, file: &FileRow, scale: u64, look: &Look) -> Line {
        let glyphs = look.glyphs;
        let [added, removed] = signed_lines(file.added, file.removed, glyphs);
        let bar = |count: u64| {
            fine_bar(
                count as f64,
                scale as f64,
                self.bars.saturating_sub(1),
                glyphs,
            )
            .drawn()
        };
        let mut row = trimmed(
            Line::new()
                .plain(INDENT)
                .plain(middle_cut(&file.path, self.path, glyphs))
                .plain(" ".repeat(GAP))
                .push(Tone::Done, format!("{added:>width$}", width = self.added))
                .plain(" ")
                .push(
                    Tone::Failed,
                    format!("{removed:<width$}", width = self.removed),
                )
                .plain(" ".repeat(GAP))
                .push(Tone::Done, bar(file.added))
                .push(Tone::Failed, bar(file.removed)),
        );
        if let Some(note) = file.note.as_deref().filter(|n| !n.trim().is_empty()) {
            let cells = look.width.cells();
            row = row.plain(" ".repeat(GAP)).push(Tone::Muted, note);
            if cell_width(&row.text()) > cells {
                row = row.cut(cells, glyphs);
            }
        }
        row
    }
}

fn trimmed(line: Line) -> Line {
    let text = line.text();
    line.slice(0..text.trim_end().len())
}
