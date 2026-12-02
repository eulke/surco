//! A page of cells a diagram is drawn on: text where a box says
//! something, and lines that remember which ways they run through each
//! cell, so where two meet the cell draws the joint they make.

use unicode_width::UnicodeWidthChar;

use crate::diagram::Stroke;
use crate::glyphs::Glyphs;
use crate::width::{cell_width, clusters};

/// The ways a line runs through a cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Ways {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
}

/// What a cell holds.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Cell {
    Empty,
    /// A single-character cluster written as it is: a label's, a corner's, an arrowhead.
    Fixed(char),
    /// A multi-codepoint grapheme cluster (combining mark, ZWJ emoji, variation selector).
    Cluster(String),
    /// Trailing display cell(s) occupied by a preceding wide character or cluster.
    Continuation,
    /// Lines through the cell, drawn as the joint they make, in the
    /// stroke of the link that drew them.
    Lines(Ways, Stroke),
}

/// A page of `width` by `height` cells.
pub(crate) struct Grid {
    width: usize,
    cells: Vec<Vec<Cell>>,
}

impl Grid {
    pub(crate) fn new(width: usize, height: usize) -> Self {
        Grid {
            width,
            cells: vec![vec![Cell::Empty; width]; height],
        }
    }

    /// How many cells wide and how many tall the page is.
    pub(crate) fn size(&self) -> (usize, usize) {
        (self.width, self.cells.len())
    }

    /// `inner` set into the page with its top-left cell at `x`, `y`: each cell it
    /// holds something in, as it holds it.
    pub(crate) fn inlaid(&mut self, (x, y): (usize, usize), inner: &Grid) {
        for (row, cells) in inner.cells.iter().enumerate() {
            for (column, cell) in cells.iter().enumerate() {
                if *cell == Cell::Empty {
                    continue;
                }
                let target = self
                    .cells
                    .get_mut(y + row)
                    .and_then(|r| r.get_mut(x + column));
                if let Some(target) = target {
                    *target = cell.clone();
                }
            }
        }
    }

    /// Whether every one of `cells` holds nothing.
    pub(crate) fn clear(&self, mut cells: impl Iterator<Item = (usize, usize)>) -> bool {
        cells.all(|(x, y)| self.free(x, y))
    }

    /// Whether the cell at `x`, `y` holds nothing.
    pub(crate) fn free(&self, x: usize, y: usize) -> bool {
        self.cells
            .get(y)
            .and_then(|row| row.get(x))
            .is_some_and(|cell| *cell == Cell::Empty)
    }

    /// Clears any wide character/cluster and its continuation cells overlapping `(x, y)`.
    fn clear_overlap(&mut self, x: usize, y: usize) {
        let Some(row) = self.cells.get_mut(y) else {
            return;
        };
        if x >= row.len() {
            return;
        }
        if matches!(row[x], Cell::Continuation) {
            let mut start = x;
            while start > 0 && matches!(row[start], Cell::Continuation) {
                row[start] = Cell::Empty;
                start -= 1;
            }
            if matches!(
                row[start],
                Cell::Fixed(_) | Cell::Cluster(_) | Cell::Continuation
            ) {
                row[start] = Cell::Empty;
            }
        }
        let mut next = x + 1;
        while next < row.len() && matches!(row[next], Cell::Continuation) {
            row[next] = Cell::Empty;
            next += 1;
        }
    }

    /// `ch` at `x`, `y`, whatever the cell held.
    pub(crate) fn put(&mut self, x: usize, y: usize, ch: char) {
        let w = ch.width().unwrap_or(0);
        if w <= 1 {
            self.clear_overlap(x, y);
            if let Some(cell) = self.cells.get_mut(y).and_then(|row| row.get_mut(x)) {
                *cell = Cell::Fixed(ch);
            }
            return;
        }
        if x + w > self.width || y >= self.cells.len() {
            return;
        }
        for offset in 0..w {
            self.clear_overlap(x + offset, y);
        }
        if let Some(row) = self.cells.get_mut(y) {
            row[x] = Cell::Fixed(ch);
            for offset in 1..w {
                row[x + offset] = Cell::Continuation;
            }
        }
    }

    /// `text` from `x` on row `y`, aligned by terminal display cell width.
    pub(crate) fn write(&mut self, x: usize, y: usize, text: &str) {
        if y >= self.cells.len() {
            return;
        }
        let mut col = 0;
        for cluster in clusters(text) {
            let w = cell_width(cluster);
            if w == 0 {
                continue;
            }
            if x + col + w > self.width {
                break;
            }
            for offset in 0..w {
                self.clear_overlap(x + col + offset, y);
            }
            let cell = {
                let mut chars = cluster.chars();
                match (chars.next(), chars.next()) {
                    (Some(ch), None) => Cell::Fixed(ch),
                    _ => Cell::Cluster(cluster.to_string()),
                }
            };
            if let Some(row) = self.cells.get_mut(y) {
                row[x + col] = cell;
                for offset in 1..w {
                    row[x + col + offset] = Cell::Continuation;
                }
            }
            col += w;
        }
    }

    /// Whether `text` fits from `x` on row `y` over cells that hold
    /// nothing.
    pub(crate) fn room(&self, x: usize, y: usize, text: &str) -> bool {
        let cells = cell_width(text);
        x + cells <= self.width && (0..cells).all(|at| self.free(x + at, y))
    }

    /// Whether `text` fits from `x` on row `y` over cells that hold
    /// nothing or only lines — a label written along its own link.
    pub(crate) fn lines_only(&self, x: usize, y: usize, text: &str) -> bool {
        let cells = cell_width(text);
        x + cells <= self.width
            && (0..cells).all(|at| {
                self.cells
                    .get(y)
                    .and_then(|row| row.get(x + at))
                    .is_some_and(|cell| matches!(cell, Cell::Empty | Cell::Lines(_, _)))
            })
    }

    /// A line through the cell at `x`, `y` running the ways `ways` says,
    /// joined to whatever lines already run through it. A cell holding
    /// text keeps it.
    fn through(&mut self, x: usize, y: usize, ways: Ways, stroke: Stroke) {
        let Some(cell) = self.cells.get_mut(y).and_then(|row| row.get_mut(x)) else {
            return;
        };
        *cell = match *cell {
            Cell::Empty => Cell::Lines(ways, stroke),
            // Two links through one cell draw it plain: neither one's
            // stroke says what the joint is.
            Cell::Lines(was, drawn) => Cell::Lines(
                Ways {
                    up: was.up || ways.up,
                    down: was.down || ways.down,
                    left: was.left || ways.left,
                    right: was.right || ways.right,
                },
                if drawn == stroke {
                    stroke
                } else {
                    Stroke::Arrow
                },
            ),
            Cell::Fixed(_) | Cell::Cluster(_) | Cell::Continuation => return,
        };
    }

    /// A line down column `x` from row `top` to row `bottom`, both ends
    /// included: each end runs only toward the other.
    pub(crate) fn vertical(&mut self, x: usize, top: usize, bottom: usize, stroke: Stroke) {
        let (top, bottom) = (top.min(bottom), top.max(bottom));
        for y in top..=bottom {
            self.through(
                x,
                y,
                Ways {
                    up: y > top,
                    down: y < bottom,
                    ..Ways::default()
                },
                stroke,
            );
        }
    }

    /// A line along row `y` from column `left` to column `right`, both
    /// ends included.
    pub(crate) fn horizontal(&mut self, y: usize, left: usize, right: usize, stroke: Stroke) {
        let (left, right) = (left.min(right), left.max(right));
        for x in left..=right {
            self.through(
                x,
                y,
                Ways {
                    left: x > left,
                    right: x < right,
                    ..Ways::default()
                },
                stroke,
            );
        }
    }

    /// Each row as text, its trailing space gone.
    pub(crate) fn rows(&self, glyphs: Glyphs) -> Vec<String> {
        self.cells
            .iter()
            .map(|row| {
                let mut out = String::new();
                for cell in row {
                    match cell {
                        Cell::Empty => out.push(' '),
                        Cell::Fixed(ch) => out.push(*ch),
                        Cell::Cluster(s) => out.push_str(s),
                        Cell::Continuation => {}
                        Cell::Lines(ways, stroke) => {
                            out.push(
                                glyphs.joint(ways.up, ways.down, ways.left, ways.right, *stroke),
                            );
                        }
                    }
                }
                out.trim_end().to_string()
            })
            .collect()
    }
}
