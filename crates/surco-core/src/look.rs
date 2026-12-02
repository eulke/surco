//! What a surface needs to know about the stream it is drawn on: the
//! characters it may draw, the paint policy it gets, how many cells a line
//! may take on it, and whether what moves on it turns.
//!
//! The width is measured, not assumed: a terminal says how wide it is,
//! and a reader who wants another width says so with `COLUMNS`, which
//! wins over what was measured. Either is held between a floor and a
//! ceiling. Below the floor a column of names and the words beside it
//! stop fitting on one row, and a surface laid out any narrower would be
//! cut into words nobody can read; the terminal wraps a line laid out at
//! the floor instead. Above the ceiling a line is too long for the eye to come
//! back to the start of the next one. Off a terminal, with no width
//! asked for, a line is laid out at [`LINE_WIDTH`]: the width it still
//! has to survive once it is pasted into a review, an issue, a log.
//!
//! Two widths pass the floor. A row redrawn in place never passes the
//! terminal's edge: past it the row wraps onto the row below, and the next
//! redraw clears one row too few. A pane is drawn at exactly its cells: its
//! own edge bounds it, so a block drawn there takes those cells and no more.

pub use surco_tokens::{Ground, Layer};

use crate::glyphs::Glyphs;
use crate::motion::Motion;
use crate::width::LINE_WIDTH;

/// Pure data representation of how a stream's lines should be painted,
/// free of ANSI escape sequences or terminal IO.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Paint {
    /// Unpainted plain text: no color sequences or hyperlinks.
    #[default]
    Plain,
    /// Styled output targeting `layer`, optionally carrying terminal hyperlinks.
    Color { layer: Layer, links: bool },
}

impl Paint {
    /// Standard 16-color ANSI palette without hyperlinks.
    pub const ANSI16: Self = Self::Color {
        layer: Layer::Ansi16,
        links: false,
    };

    /// Standard 16-color ANSI palette with OSC 8 hyperlinks enabled.
    pub const LINKED: Self = Self::Color {
        layer: Layer::Ansi16,
        links: true,
    };
}

/// How one stream's lines are drawn: the characters they are drawn
/// with, the paint policy they get, the cells they may take, and whether
/// what moves on them turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Look {
    pub glyphs: Glyphs,
    pub paint: Paint,
    pub width: Width,
    /// Whether a running mark's spin and a progress track turn with the
    /// events that arrive: still for a reader who asked a view to stand
    /// still, and for a page that is read rather than watched.
    pub motion: Motion,
}

impl Default for Look {
    fn default() -> Self {
        Self::plain()
    }
}

impl Look {
    /// The look of a line with nothing but its words: ASCII, unpainted,
    /// at the width a line has off a terminal, standing still — what a
    /// test compares a surface against, and what a reader with no terminal
    /// gets.
    #[must_use]
    pub fn plain() -> Self {
        Look {
            glyphs: Glyphs::Ascii,
            paint: Paint::Plain,
            width: Width::of(None, None),
            motion: Motion::Still,
        }
    }
}

/// The cells one line on one stream may take, and what becomes of a line
/// that passes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Width {
    cells: usize,
    edge: Edge,
    /// The cells past `cells` before the edge, which a word that cannot be parted may take
    /// whole: in a box, the cell before the far upright.
    lent: usize,
    /// The cells of the pane these cells stand in as a column of, where they do: what a line
    /// said across the column may take ([`Width::across`]).
    pane: Option<usize>,
}

impl Default for Width {
    fn default() -> Self {
        Self::of(None, None)
    }
}

/// What becomes of a line that passes its width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
enum Edge {
    /// A stream's terminal wraps it, and a copy takes a word it wraps whole.
    Wraps,
    /// A pane's edge cuts it, so a surface goes on in the row under it.
    Cuts,
}

impl Width {
    /// Narrower than this, a name column and what sits beside it no
    /// longer share a row.
    pub const FLOOR: usize = 60;

    /// Wider than this, a line is too long to read in one sweep.
    pub const CEILING: usize = 120;

    /// The width a line gets from what the terminal `measured` and the
    /// `columns` a reader asked for: the asked-for width over the
    /// measured one, held between the floor and the ceiling, and
    /// [`LINE_WIDTH`] when neither says anything.
    #[must_use]
    pub fn of(measured: Option<usize>, columns: Option<usize>) -> Self {
        let cells = match columns.or(measured) {
            Some(cells) => cells.clamp(Self::FLOOR, Self::CEILING),
            None => LINE_WIDTH,
        };
        Width {
            cells,
            edge: Edge::Wraps,
            lent: 0,
            pane: None,
        }
    }

    /// This width, never past a terminal `edge` cells wide: for a row
    /// redrawn in place, which tears if it wraps.
    #[must_use]
    pub fn within(self, edge: usize) -> Self {
        Width {
            cells: self.cells.min(edge),
            ..self
        }
    }

    /// The width a row redrawn in place on a terminal `edge` cells wide
    /// gets, `columns` being the width its reader asked for, if any.
    #[must_use]
    pub fn row(edge: usize, columns: Option<usize>) -> Self {
        Self::of(Some(edge), columns).within(edge)
    }

    /// Exactly `cells`, with no floor and no ceiling: for a pane, whose own
    /// edge bounds it, and for what lays out its own columns across a
    /// terminal and holds each to a line's measure itself.
    #[must_use]
    pub fn exact(cells: usize) -> Self {
        Width {
            cells,
            edge: Edge::Cuts,
            lent: 0,
            pane: None,
        }
    }

    /// This width with `cells` more before its edge, which a word that cannot be parted, as a
    /// command's, takes whole where it passes the width words wrap at: a box lends the cell
    /// before its far upright. Not more width: words still wrap at [`Width::cells`].
    #[must_use]
    pub fn lending(self, cells: usize) -> Self {
        Width {
            lent: cells,
            ..self
        }
    }

    /// These cells as the column of a pane `pane` cells wide that a region's words are set
    /// in: a line said across the column, as the sentence a screen opens over its rows, may
    /// take up to the pane's cells ([`Width::across`]). Not more width: words still wrap at
    /// [`Width::cells`].
    #[must_use]
    pub fn in_a_pane(self, pane: usize) -> Self {
        Width {
            pane: Some(pane),
            ..self
        }
    }

    /// The cells a line said across the column these cells are may take: the pane's, where
    /// they are a column of a wider one ([`Width::in_a_pane`]); these cells otherwise.
    #[must_use]
    pub fn across(self) -> usize {
        self.pane.unwrap_or(self.cells).max(self.cells)
    }

    #[must_use]
    pub fn cells(self) -> usize {
        self.cells
    }

    /// The cells a row may take before the edge: [`Width::cells`] and those
    /// [`Width::lending`] lent past them.
    #[must_use]
    pub fn reach(self) -> usize {
        self.cells.saturating_add(self.lent)
    }

    /// Whether the edge of these cells cuts what passes it, as a pane's
    /// does: a line drawn there goes on in the row under it rather than
    /// pass it.
    #[must_use]
    pub fn cuts(self) -> bool {
        self.edge == Edge::Cuts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_narrower_than_the_floor_is_drawn_at_the_floor() {
        assert_eq!(Width::of(Some(40), None).cells(), Width::FLOOR);
    }

    #[test]
    fn a_terminal_wider_than_the_ceiling_is_drawn_at_the_ceiling() {
        assert_eq!(Width::of(Some(300), None).cells(), Width::CEILING);
        assert_eq!(Width::of(Some(100), None).cells(), 100);
    }

    #[test]
    fn columns_overrides_the_measured_width_within_bounds() {
        assert_eq!(Width::of(Some(80), Some(100)).cells(), 100);
        assert_eq!(Width::of(Some(80), Some(20)).cells(), Width::FLOOR);
        assert_eq!(Width::of(None, Some(500)).cells(), Width::CEILING);
    }

    #[test]
    fn off_a_terminal_a_line_is_eighty_cells() {
        assert_eq!(Width::of(None, None).cells(), 80);
    }

    #[test]
    fn a_row_redrawn_in_place_never_passes_the_terminals_edge() {
        assert_eq!(Width::row(40, None).cells(), 40);
        assert_eq!(Width::row(100, None).cells(), 100);
        assert_eq!(Width::row(200, None).cells(), Width::CEILING);
    }

    #[test]
    fn width_exact_lending_in_a_pane_across_and_cuts_behave_as_documented() {
        let stream = Width::of(Some(80), None);
        assert!(!stream.cuts());
        assert_eq!(stream.reach(), 80);
        assert_eq!(stream.across(), 80);

        let pane = Width::exact(36).lending(1).in_a_pane(90);
        assert!(pane.cuts());
        assert_eq!(pane.cells(), 36);
        assert_eq!(pane.reach(), 37);
        assert_eq!(pane.across(), 90);
        assert_eq!(Width::exact(50).in_a_pane(30).across(), 50);
    }

    #[test]
    fn look_plain_and_paint_presets_are_pure_data() {
        let plain = Look::plain();
        assert_eq!(plain, Look::default());
        assert_eq!(plain.glyphs, Glyphs::Ascii);
        assert_eq!(plain.paint, Paint::Plain);
        assert_eq!(plain.width.cells(), LINE_WIDTH);
        assert_eq!(plain.motion, Motion::Still);

        assert_eq!(
            Paint::ANSI16,
            Paint::Color {
                layer: Layer::Ansi16,
                links: false
            }
        );
        assert_eq!(
            Paint::LINKED,
            Paint::Color {
                layer: Layer::Ansi16,
                links: true
            }
        );
    }

    #[test]
    fn width_reach_saturates_on_overflow() {
        assert_eq!(Width::exact(usize::MAX).lending(1).reach(), usize::MAX);
        assert_eq!(Width::exact(usize::MAX - 2).lending(5).reach(), usize::MAX);
    }
}
