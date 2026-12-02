//! Abridged fallback selection for page panes.

use super::{Spacing, Terminal, closed_up};
use surco_core::Line;
use surco_core::doc::Block;

impl Terminal {
    pub(super) fn fitted(
        &self,
        blocks: &[Block],
        abridged: &[Vec<Block>],
        rows: usize,
        spacing: Spacing,
    ) -> Vec<Line> {
        let drawn = |blocks: &[Block]| match spacing {
            Spacing::Close => closed_up(self.values_on_their_row().in_rhythm(blocks), spacing),
            Spacing::Aired => self.in_rhythm(blocks),
        };
        let whole = drawn(blocks);
        if whole.len() <= rows {
            return whole;
        }
        let shorter = abridged
            .iter()
            .map(|blocks| drawn(blocks))
            .find(|lines| lines.len() <= rows);
        shorter.unwrap_or(whole)
    }
}
