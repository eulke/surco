//! Horizon-footed pane layout.

use super::{Paned, Spacing, Terminal, closed_up};
use surco_core::Line;
use surco_core::components::{Horizon, Measure, Sight};
use surco_core::doc::Block;

const LOWERED_FROM: usize = 27;
const LOWERED_BY: usize = 2;

impl Terminal {
    pub(super) fn over_a_horizon(
        &self,
        (above, horizon): (&[Block], &Horizon),
        abridged: &[Vec<Block>],
        sight: Sight,
        rows: usize,
        spacing: Spacing,
        measure: Option<Measure>,
    ) -> Paned {
        let lowers = measure.is_some_and(|measure| measure.lowered);
        let lowered = match lowers && rows >= LOWERED_FROM {
            true => LOWERED_BY,
            false => 0,
        };
        let room = rows - lowered;
        let words = match self.column(measure) {
            Some(column) => {
                let drawn = column
                    .words
                    .above_the_field(above, abridged, sight, room, spacing);
                column.placed(drawn)
            }
            None => self.above_the_field(above, abridged, sight, room, spacing),
        };
        let mut lines: Vec<Line> = std::iter::repeat_with(Line::new).take(lowered).collect();
        let parted = usize::from(!words.lines.is_empty());
        let left = room.saturating_sub(words.lines.len() + parted);
        lines.extend(words.lines);
        let field = match spacing {
            Spacing::Aired => self.horizon(horizon, left),
            Spacing::Close => Vec::new(),
        };
        if !field.is_empty() {
            lines.extend(std::iter::repeat_with(Line::new).take(parted));
            lines.extend(field);
        }
        Paned {
            lines,
            cursor: words.cursor.map(|(row, cell)| (row + lowered, cell)),
            laid: words.laid,
        }
    }

    fn above_the_field(
        &self,
        above: &[Block],
        abridged: &[Vec<Block>],
        sight: Sight,
        rows: usize,
        spacing: Spacing,
    ) -> Paned {
        if let Some(at) = above.iter().position(Block::is_prompt) {
            return self.prompted(above, at, rows, spacing);
        }
        let fitted = self.fitted(above, abridged, rows, spacing);
        let lines = match fitted.len() > rows {
            true => closed_up(fitted, Spacing::Close),
            false => fitted,
        };
        let (lines, laid) = self.scrolled_lines(&lines, sight, rows);
        Paned {
            lines,
            cursor: None,
            laid,
        }
    }
}
