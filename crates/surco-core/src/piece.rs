//! Open [`Piece`] trait and bounded-region layout contract ([`LaysRegion`]).
//!
//! Every stock piece and every product-defined piece implements [`Piece`],
//! supplying its own drawing for the three closed media: cells, markup, and
//! boxes. Hosts draw any [`crate::Doc`] without knowing the concrete piece types.

use core::fmt;

use crate::boxes::{Boxes, Element};
use crate::cells::Cells;
use crate::components::scroll::{Laid, Sight};
use crate::doc::Doc;
use crate::line::{Hidden, Line};
use crate::markup::Markup;

/// Vertical rhythm between adjacent pieces in a document.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Stands {
    /// One blank row from the piece before.
    #[default]
    Apart,
    /// Stands directly under the piece before (e.g. a segment bar or gist under a headline).
    Under,
    /// Stands apart from the piece before, while the piece after hangs directly under it (e.g. a heading).
    Heads,
}

/// Something a document shows. Carries its own drawing for each of the three media.
pub trait Piece: fmt::Debug + Send + Sync + 'static {
    /// Rows of terminal cells, none wider than `to` allows.
    fn cells(&self, to: &Cells) -> Vec<Line>;

    /// GitHub-Flavored Markdown.
    fn markup(&self, to: &Markup) -> String;

    /// A unitless tree of boxes resolved by graphical hosts.
    fn boxes(&self, to: &Boxes) -> Element;

    /// Vertical rhythm among neighbouring pieces in a [`Doc`].
    fn stands(&self) -> Stands {
        Stands::Apart
    }

    /// Whether lines drawn at an exact pane width should keep overflowing instead
    /// of wrapping (for copyable commands like `SameAtAShell`).
    fn cuts_without_wrapping(&self) -> bool {
        false
    }

    /// Implemented by pieces that lay out the bounded terminal region they stand in
    /// (such as interactive prompts, scrolling lists, feeds, or horizons).
    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        None
    }
}

/// Input to [`LaysRegion::lay`] describing the bounded terminal region around a piece.
pub struct Within<'a> {
    pub rows: usize,
    /// When true, omits blank rhythm rows inside the region.
    pub close: bool,
    /// Pieces of the region's document standing above this piece.
    pub above: &'a Doc,
    /// Pieces of the region's document standing under this piece.
    pub under: &'a Doc,
    /// Shorter fallback documents for the region, longest first.
    pub shorter: &'a [Doc],
    pub sight: Sight,
}

/// Output of laying out a bounded terminal region.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paned {
    pub lines: Vec<Line>,
    /// `(row, col)` of the hardware terminal cursor inside this region, if typing.
    pub caret: Option<(usize, usize)>,
    pub laid: Laid,
}

/// Contract implemented by pieces that manage their own bounded-height region
/// layout in cells (e.g. keeping a list pointer in sight, anchoring a card at
/// the foot, keeping a feed at its end, or filling remaining rows with a horizon).
pub trait LaysRegion {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned;
}

/// Shared region helper: extracts the first `(row, col)` caret from a slice of lines.
#[must_use]
pub fn find_caret(lines: &[Line]) -> Option<(usize, usize)> {
    lines
        .iter()
        .enumerate()
        .find_map(|(row, line)| line.caret().map(|col| (row, col)))
}

/// Shared region helper: windows `rows` to fit within `budget` rows while keeping
/// `pointer` (when present) in sight, prepending/appending `… N above` / `… N under`
/// hidden-count lines when rows are elided.
#[must_use]
pub fn window_rows(
    to: &Cells,
    rows: &[Line],
    budget: usize,
    sight: Sight,
    pointer: Option<usize>,
) -> Paned {
    let total = rows.len();
    if budget == 0 || total == 0 {
        return Paned {
            lines: Vec::new(),
            caret: None,
            laid: Laid::new(0, 0, 0),
        };
    }
    if total <= budget {
        let lines: Vec<Line> = rows.iter().map(|l| to.cut(l)).collect();
        let caret = find_caret(&lines);
        return Paned {
            lines,
            caret,
            laid: Laid::new(0, total, 0),
        };
    }

    // Reserve rows for above/under indicators iteratively until stable.
    let mut first = match sight {
        Sight::From(n) => n.min(total.saturating_sub(1)),
        Sight::AtTheEnd => total.saturating_sub(budget),
        Sight::FollowingPointer => {
            if let Some(p) = pointer {
                p.saturating_sub(budget / 2)
            } else {
                0
            }
        }
    };

    let mut shown_cap = budget;
    for _ in 0..3 {
        let has_above = first > 0;
        let max_first = total.saturating_sub(1);
        first = first.min(max_first);
        let avail_after_above = budget.saturating_sub(usize::from(has_above));
        let has_under = first + avail_after_above < total;
        shown_cap = budget.saturating_sub(usize::from(has_above) + usize::from(has_under));
        if shown_cap == 0 {
            shown_cap = 1;
        }
        if let Some(p) = pointer
            && matches!(sight, Sight::FollowingPointer)
        {
            if p < first {
                first = p;
            } else if p >= first + shown_cap {
                first = p + 1 - shown_cap;
            }
        }
        if matches!(sight, Sight::AtTheEnd) {
            first = total.saturating_sub(shown_cap);
        }
        let max_start = total.saturating_sub(shown_cap);
        first = first.min(max_start);
    }

    let end = (first + shown_cap).min(total);
    let hidden_above = first;
    let hidden_under = total.saturating_sub(end);

    let mut lines = Vec::with_capacity(budget);
    if let Some(above_line) = Line::hidden(hidden_above, Hidden::Above, to.glyphs)
        && lines.len() < budget
    {
        lines.push(to.cut(&above_line));
    }
    for row in &rows[first..end] {
        if lines.len() >= budget {
            break;
        }
        lines.push(to.cut(row));
    }
    if let Some(under_line) = Line::hidden(hidden_under, Hidden::Under, to.glyphs)
        && lines.len() < budget
    {
        lines.push(to.cut(&under_line));
    }
    let caret = find_caret(&lines);
    let shown = end.saturating_sub(first);
    let last_first = total.saturating_sub(shown);
    Paned {
        lines,
        caret,
        laid: Laid::new(first, shown, last_first),
    }
}
