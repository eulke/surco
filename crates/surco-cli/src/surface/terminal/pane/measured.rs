//! Measured column centering within a wider pane.

use super::{Paned, Terminal};
use surco_core::Width;
use surco_core::components::Measure;
use surco_core::width::cell_width;

pub(super) struct Column {
    pub(super) words: Terminal,
    from: usize,
    cells: usize,
}

impl Terminal {
    pub(super) fn column(&self, measure: Option<Measure>) -> Option<Column> {
        let pane = self.look.width.cells();
        let measure = measure.filter(|measure| measure.cells < pane)?;
        let cells = measure.cells;
        let words = self.at_width(Width::exact(cells).in_a_pane(pane));
        let from = match measure.centred {
            true => (pane - cells).div_ceil(2),
            false => 0,
        };
        Some(Column { words, from, cells })
    }
}

impl Column {
    pub(super) fn placed(&self, paned: Paned) -> Paned {
        let lines = paned
            .lines
            .into_iter()
            .map(|line| {
                let over = cell_width(&line.text()).saturating_sub(self.cells);
                let margin = " ".repeat(self.from.saturating_sub(over.div_ceil(2)));
                match line.text().is_empty() {
                    true => line,
                    false => line.under(&margin),
                }
            })
            .collect();
        Paned {
            lines,
            cursor: paned.cursor.map(|(row, cell)| (row, cell + self.from)),
            laid: paned.laid,
        }
    }
}
