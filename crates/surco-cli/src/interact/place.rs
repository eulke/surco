//! Incremental inline redraw engine tracking line widths, cursor row, and
//! terminal column rewraps.

use std::io;

use surco_core::width::cell_width;
use surco_core::{Line, Look, Theme};

use super::host::PromptHost;
use super::paint_line;
use crate::Placed;
use crate::paint::{CLEAR_DOWN, SYNC_BEGIN, SYNC_END, right, up};

/// Tracks the currently painted inline terminal region so subsequent updates
/// climb back to the top, erase cleanly, and redraw atomically.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    widths: Vec<usize>,
    below_top: usize,
    cursor_pos: Option<(usize, usize)>,
    size: (usize, usize),
}

impl Place {
    /// Returns the last observed `(columns, rows)` terminal size.
    #[must_use]
    pub const fn size(&self) -> (usize, usize) {
        self.size
    }

    /// Returns `true` when lines are currently painted on the terminal.
    #[must_use]
    pub fn is_drawn(&self) -> bool {
        !self.widths.is_empty()
    }

    /// Redraws `placed` inline on `host` using `look` inside a synchronized
    /// terminal update (`SYNC_BEGIN` .. `SYNC_END`).
    pub fn draw<H: PromptHost + ?Sized>(
        &mut self,
        host: &mut H,
        placed: &Placed,
        look: &Look,
    ) -> io::Result<()> {
        let (columns, rows) = host.size()?;
        let climb = self.climb(columns);
        let widths: Vec<usize> = placed
            .lines
            .iter()
            .map(|line| cell_width(&line.text()))
            .collect();
        let skip = dropped(&widths, columns, rows.saturating_sub(1));
        let kept = &widths[skip..];
        let kept_lines = &placed.lines[skip..];
        let cursor = placed
            .cursor
            .and_then(|(row, cell)| row.checked_sub(skip).map(|r| (r, cell)))
            .filter(|&(row, _)| row < kept.len());

        let mut buf = String::new();
        buf.push_str(SYNC_BEGIN);
        buf.push('\r');
        buf.push_str(&up(climb));
        buf.push_str(CLEAR_DOWN);
        buf.push_str(&lines_out(kept_lines, look, host.theme()));

        let end = rows_of(kept, columns).saturating_sub(1);
        if let Some((row, cell)) = cursor {
            let cols = columns.max(1);
            let line_rows = physical(kept.get(row).copied().unwrap_or(0), cols);
            let sub_row = (cell / cols).min(line_rows.saturating_sub(1));
            let start = (rows_above(kept, columns, row) + sub_row).min(end);
            let sub_col = cell.saturating_sub(sub_row * cols);
            buf.push_str(&up(end - start));
            buf.push('\r');
            buf.push_str(&right(sub_col));
            self.below_top = start;
            self.cursor_pos = Some((row, cell));
        } else {
            self.below_top = end;
            self.cursor_pos = None;
        }
        buf.push_str(host.cursor_escape(cursor.is_some()));
        buf.push_str(SYNC_END);

        host.write_bytes(buf.as_bytes())?;
        host.flush()?;

        self.widths = kept.to_vec();
        self.size = (columns, rows);
        Ok(())
    }

    /// Clears any previously drawn inline region from `host`.
    pub fn erase<H: PromptHost + ?Sized>(&mut self, host: &mut H) -> io::Result<()> {
        if self.widths.is_empty() {
            return Ok(());
        }
        let (columns, _) = host.size()?;
        let buf = format!("\r{}{}", up(self.climb(columns)), CLEAR_DOWN);
        host.write_bytes(buf.as_bytes())?;
        host.flush()?;
        self.widths.clear();
        self.below_top = 0;
        self.cursor_pos = None;
        Ok(())
    }

    /// Physical rows to climb above the current cursor row to reach the start
    /// of the drawn region, accounting for terminal rewraps when columns change.
    #[must_use]
    pub fn climb(&self, columns: usize) -> usize {
        if self.widths.is_empty() {
            return 0;
        }
        if columns == self.size.0 {
            self.below_top
        } else if let Some((row, cell)) = self.cursor_pos {
            cursor_physical_row(&self.widths, columns, row, cell)
        } else {
            rows_of(&self.widths, columns).saturating_sub(1)
        }
    }
}

fn cursor_physical_row(widths: &[usize], columns: usize, row: usize, cell: usize) -> usize {
    let end = rows_of(widths, columns).saturating_sub(1);
    let cols = columns.max(1);
    let line_rows = physical(widths.get(row).copied().unwrap_or(0), cols);
    let sub_row = (cell / cols).min(line_rows.saturating_sub(1));
    (rows_above(widths, columns, row) + sub_row).min(end)
}

/// Number of physical terminal rows occupied by a single logical line of
/// `width` cells in a terminal `columns` wide.
#[must_use]
pub fn physical(width: usize, columns: usize) -> usize {
    width.max(1).div_ceil(columns.max(1))
}

/// Physical rows strictly above logical `row` in `widths`.
#[must_use]
pub fn rows_above(widths: &[usize], columns: usize, row: usize) -> usize {
    widths
        .iter()
        .take(row)
        .map(|&width| physical(width, columns))
        .sum()
}

/// Total physical rows occupied by all lines in `widths`.
#[must_use]
pub fn rows_of(widths: &[usize], columns: usize) -> usize {
    widths.iter().map(|&width| physical(width, columns)).sum()
}

/// Number of leading lines to drop so the tail fits within `most` physical rows,
/// preserving bottom-anchored input fields and legends.
#[must_use]
pub fn dropped(widths: &[usize], columns: usize, most: usize) -> usize {
    let mut used = 0;
    let kept = widths
        .iter()
        .rev()
        .take_while(|&&width| {
            let taken = physical(width, columns);
            if used + taken > most {
                return false;
            }
            used += taken;
            true
        })
        .count();
    widths.len() - kept
}

fn lines_out(lines: &[Line], look: &Look, theme: Option<&Theme>) -> String {
    let mut out = String::new();
    for (idx, line) in lines.iter().enumerate() {
        if idx > 0 {
            out.push_str("\r\n");
        }
        out.push_str(&paint_line(line, look, theme));
    }
    out
}
