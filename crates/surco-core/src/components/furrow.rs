//! Small scale of the graph grammar ([`Furrow`]): a horizontal row of discrete
//! steps, each ploughed, ahead, or skipped, carrying a semantic [`Mark`] and
//! merge priority rank.

use surco_tokens::Tone;

use crate::boxes::{BarSegment, Boxes, Element};
use crate::cells::Cells;
use crate::glyphs::{Mark, Plow};
use crate::line::Line;
use crate::markup::Markup;
use crate::piece::{Piece, Stands};
use crate::words;

/// Maximum cells allocated per step when spacing allows gaps between strokes.
pub const CELLS_A_STEP: usize = 2;

/// One step along a [`Furrow`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FurrowStep {
    pub plow: Plow,
    pub mark: Mark,
    /// Merge priority when more steps exist than terminal cells (higher wins).
    pub rank: u8,
}

impl FurrowStep {
    /// A reached/ploughed step carrying `mark` with its default urgency rank.
    #[must_use]
    pub const fn plowed(mark: Mark) -> Self {
        Self {
            plow: Plow::Plowed,
            mark,
            rank: default_rank(mark),
        }
    }

    /// A step not yet reached (`Plow::Ahead`).
    #[must_use]
    pub const fn ahead() -> Self {
        Self {
            plow: Plow::Ahead,
            mark: Mark::Absent,
            rank: 0,
        }
    }

    /// A step left out (`Plow::Skipped`).
    #[must_use]
    pub const fn skipped() -> Self {
        Self {
            plow: Plow::Skipped,
            mark: Mark::Skipped,
            rank: 1,
        }
    }

    /// Overrides the merge priority rank used when multiple steps share one cell.
    #[must_use]
    pub const fn with_rank(mut self, rank: u8) -> Self {
        self.rank = rank;
        self
    }

    /// Tone used to paint this step in cells and graphical hosts.
    #[must_use]
    pub const fn tone(self) -> Tone {
        match self.plow {
            Plow::Plowed => self.mark.tone(),
            Plow::Ahead | Plow::Skipped => Tone::Faint,
        }
    }
}

const fn default_rank(mark: Mark) -> u8 {
    match mark {
        Mark::NeedsYou => 8,
        Mark::Failed => 7,
        Mark::Caution => 6,
        Mark::Reroute => 5,
        Mark::Running => 4,
        Mark::Stopped => 3,
        Mark::Done => 2,
        Mark::Skipped => 1,
        Mark::Absent => 0,
    }
}

/// A horizontal row of steps hanging under a headline or inside a summary row.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Furrow(pub Vec<FurrowStep>);

impl Furrow {
    #[must_use]
    pub fn new(steps: impl IntoIterator<Item = FurrowStep>) -> Self {
        Self(steps.into_iter().collect())
    }

    /// Cells a furrow of `count` steps takes inside `room` (at most 2 cells/step).
    #[must_use]
    pub fn cells_for(count: usize, room: usize) -> usize {
        room.min(count.saturating_mul(CELLS_A_STEP))
    }

    /// Whether `count` strokes in `cells` cells stand apart with single-cell gaps.
    #[must_use]
    pub fn spaced(count: usize, cells: usize) -> bool {
        cells >= count.saturating_mul(CELLS_A_STEP)
    }

    /// Draws these steps across `cells` display cells, optionally with 1-cell gaps.
    #[must_use]
    pub fn strokes(&self, cells: usize, apart: bool, to: &Cells) -> Line {
        if cells == 0 {
            return Line::new();
        }
        if self.0.is_empty() {
            let stroke = to.glyphs.furrow(Plow::Ahead);
            return Line::new().push(Tone::Faint, stroke.to_string().repeat(cells));
        }
        let count = self.0.len();
        let gaps = if apart { count.saturating_sub(1) } else { 0 };
        let body = cells.saturating_sub(gaps);
        let mut line = Line::new();
        if count > body {
            for cell in 0..body {
                let covered = self.0.get(cell * count / body..(cell + 1) * count / body);
                if let Some(most) = covered
                    .unwrap_or_default()
                    .iter()
                    .copied()
                    .max_by_key(|step| step.rank)
                {
                    line = line.push(most.tone(), to.glyphs.furrow(most.plow).to_string());
                }
            }
            return line;
        }
        for (at, step) in self.0.iter().enumerate() {
            let share = |upto: usize| (body * upto + count / 2) / count;
            let takes = share(at + 1) - share(at);
            if takes > 0 {
                line = line.push(
                    step.tone(),
                    to.glyphs.furrow(step.plow).to_string().repeat(takes),
                );
            }
            if gaps > 0 && at + 1 < count {
                line = line.plain(" ");
            }
        }
        line
    }
}

impl Piece for Furrow {
    fn stands(&self) -> Stands {
        Stands::Under
    }

    fn cells(&self, to: &Cells) -> Vec<Line> {
        let width = to.width.cells();
        if self.0.is_empty() {
            let stroke = to.glyphs.furrow(Plow::Ahead);
            return vec![Line::new().push(Tone::Faint, stroke.to_string().repeat(width))];
        }
        let apart = Self::spaced(self.0.len(), width);
        vec![self.strokes(width, apart, to)]
    }

    fn markup(&self, to: &Markup) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        let glyphs = to.glyphs();
        let done = self
            .0
            .iter()
            .filter(|s| s.plow == Plow::Plowed && s.mark == Mark::Done)
            .count();
        let total = self.0.len();
        let marks: String = self.0.iter().map(|s| glyphs.mark(s.mark)).collect();
        format!("{marks} ({done}/{total} {})", words::DONE)
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Bar {
            label: String::new(),
            segments: self
                .0
                .iter()
                .map(|step| BarSegment {
                    label: match step.plow {
                        Plow::Ahead => words::AHEAD.to_string(),
                        Plow::Skipped => words::SKIP.to_string(),
                        Plow::Plowed => format!("{:?}", step.mark).to_ascii_lowercase(),
                    },
                    count: 1,
                    tone: step.tone(),
                    part: None,
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn furrow_merges_by_highest_rank_when_narrow() {
        let furrow = Furrow::new([
            FurrowStep::plowed(Mark::Done),
            FurrowStep::plowed(Mark::NeedsYou),
            FurrowStep::plowed(Mark::Done),
            FurrowStep::plowed(Mark::Done),
            FurrowStep::plowed(Mark::Failed),
            FurrowStep::plowed(Mark::Done),
            FurrowStep::ahead(),
            FurrowStep::ahead(),
        ]);
        let line = furrow.strokes(4, false, &Cells::plain());
        let tones: Vec<Tone> = line.spans().iter().map(|s| s.tone).collect();
        assert_eq!(
            tones,
            [Tone::NeedsYou, Tone::Done, Tone::Failed, Tone::Faint]
        );
    }
}
