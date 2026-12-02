//! Boxed modal overlay layout over a screen.

use super::asked::Columns;
use super::{Paned, Terminal};
use surco_core::components::{Laid, Overlay};
use surco_core::diagram::{Shape, Stroke};
use surco_core::doc::Block;
use surco_core::width::cell_width;
use surco_core::{Glyphs, Line, Tone, Width};

const INSIDE: usize = 1;
pub(super) const UPRIGHT: usize = 1;
pub(super) const AROUND_TITLE: usize = 4;
const EDGE_ROWS: usize = 2;

impl Terminal {
    /// Renders `overlay` inside a rounded box `cells` wide and at most `rows`
    /// tall, returning lines, cursor, and scroll state.
    #[must_use]
    pub fn boxed(&self, overlay: &Overlay, cells: usize, rows: usize) -> Paned {
        if cells < 2 || rows == 0 {
            return Paned {
                lines: Vec::new(),
                cursor: None,
                laid: Laid::default(),
            };
        }
        let edges = Edges::of(self.look.glyphs);
        let (inset, _) = insets(overlay);
        let inner = cells - 2 * UPRIGHT;
        let effective_inset = inset.min(inner);
        let content_max = inner - effective_inset;
        let inner_rows = rows.saturating_sub(EDGE_ROWS);
        let held = self.held_in_a_box(overlay, cells, inner_rows);
        let title = Line::new()
            .push(Tone::Strong, overlay.title.as_str())
            .cut(cells.saturating_sub(AROUND_TITLE), self.look.glyphs);
        let foot = (overlay.confirms && held.lines.len() < inner_rows).then(Line::new);
        let mut lines = vec![edges.top(title, cells)];
        lines.extend(
            held.lines
                .into_iter()
                .chain(foot)
                .map(|line| edges.inside(line, effective_inset, content_max, self.look.glyphs)),
        );
        lines.push(edges.bottom(cells));
        lines.truncate(rows);
        Paned {
            cursor: held
                .cursor
                .map(|(row, cell)| (row + 1, cell + UPRIGHT + effective_inset))
                .filter(|&(row, cell)| row < lines.len() && cell < cells),
            lines,
            laid: held.laid,
        }
    }

    pub(super) fn held_in_a_box(&self, overlay: &Overlay, cells: usize, rows: usize) -> Paned {
        if cells < 2 || rows == 0 {
            return Paned {
                lines: Vec::new(),
                cursor: None,
                laid: Laid::default(),
            };
        }
        let (inset, short_of_the_far) = insets(overlay);
        let room = cells.saturating_sub(2 * UPRIGHT + inset + short_of_the_far);
        let inside = self.at_width(Width::exact(room).lending(short_of_the_far));
        match overlay.doc.blocks() {
            [Block::ChoiceList(list)] => {
                let placed =
                    super::asked::choice_list_placed(list, &inside.look, rows, Columns::over(self));
                let mut lines = placed.lines;
                lines.truncate(rows);
                Paned {
                    lines,
                    cursor: placed.cursor.filter(|(row, _)| *row < rows),
                    laid: Laid::default(),
                }
            }
            _ => inside.paned(&overlay.doc, overlay.sight, rows),
        }
    }
}

pub(super) fn insets(overlay: &Overlay) -> (usize, usize) {
    let before = match overlay.doc.prompt_at() {
        Some(_) => 0,
        None => INSIDE,
    };
    let after = match overlay.confirms {
        true => INSIDE,
        false => 0,
    };
    (before, after)
}

struct Edges {
    corners: [char; 4],
    level: String,
    upright: String,
}

impl Edges {
    fn of(glyphs: Glyphs) -> Self {
        Edges {
            corners: glyphs.corners(Shape::Round),
            level: glyphs
                .joint(false, false, true, true, Stroke::Open)
                .to_string(),
            upright: glyphs
                .joint(true, true, false, false, Stroke::Open)
                .to_string(),
        }
    }

    fn top(&self, title: Line, cells: usize) -> Line {
        let [left, right, ..] = self.corners;
        if cells <= AROUND_TITLE {
            let level = self.level.repeat(cells.saturating_sub(2 * UPRIGHT));
            return Line::new().push(Tone::Muted, format!("{left}{level}{right}"));
        }
        let after = cells.saturating_sub(cell_width(&title.text()) + AROUND_TITLE);
        Line::new()
            .push(Tone::Muted, left.to_string())
            .plain(" ")
            .then(title)
            .plain(" ")
            .push(Tone::Muted, format!("{}{right}", self.level.repeat(after)))
    }

    fn inside(&self, line: Line, inset: usize, room: usize, glyphs: Glyphs) -> Line {
        let line = line.cut(room, glyphs);
        let pad = " ".repeat(room.saturating_sub(cell_width(&line.text())));
        let fill = line.fill();
        let row = Line::new()
            .push(Tone::Muted, self.upright.as_str())
            .plain(" ".repeat(inset))
            .then(line);
        let row = match fill {
            Some(fill) => row.push_filled(Tone::Plain, fill, pad),
            None => row.plain(pad),
        };
        row.push(Tone::Muted, self.upright.as_str())
    }

    fn bottom(&self, cells: usize) -> Line {
        let [.., left, right] = self.corners;
        let level = self.level.repeat(cells.saturating_sub(2 * UPRIGHT));
        Line::new().push(Tone::Muted, format!("{left}{level}{right}"))
    }
}

mod size;
pub use size::BoxSize;
