//! Single-line prompt alone in a pane.

use super::{Paned, Terminal};
use surco_core::Line;
use surco_core::doc::Block;

impl Terminal {
    pub(super) fn line_asked_alone(&self, line: &Block, rows: usize) -> Paned {
        let held = self.held_in(line, self.look.width.cells(), rows);
        let opens = usize::from(held.lines.len() < rows);
        let mut lines = vec![Line::new(); opens];
        lines.extend(held.lines);
        lines.truncate(rows);
        let cursor = held.cursor.map(|(row, cell)| (row + opens, cell));
        let cells = self.look.width.cells();
        Paned {
            cursor: cursor.filter(|&(row, cell)| row < lines.len() && cell < cells),
            lines,
            laid: held.laid.unwrap_or_default(),
        }
    }
}

pub(super) fn asked_on_a_page(blocks: &[Block]) -> bool {
    matches!(
        blocks.last(),
        Some(Block::TypedAnswer(_) | Block::ChoiceList(_))
    ) && blocks[..blocks.len() - 1]
        .iter()
        .all(|block| !block.is_prompt())
}
