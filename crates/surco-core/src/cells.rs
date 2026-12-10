//! Context for drawing pieces in the cells medium.
//!
//! [`Cells`] holds everything a terminal drawing needs — glyph set, width
//! budget, motion policy, and letter-folding mode — without knowing anything
//! about paint layers or escape sequences.

use std::borrow::Cow;

use crate::glyphs::{Glyphs, in_ascii};
use crate::line::{Line, Tone};
use crate::motion::Motion;
use crate::width::{self, LINE_WIDTH};

/// Whether user-supplied text stays as written or folds to ASCII before
/// measuring and wrapping.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Letters {
    /// Keep Unicode text as written.
    #[default]
    AsWritten,
    /// Fold all text through [`in_ascii`] before measuring, cutting, or wrapping.
    Ascii,
}

/// What a piece is told when it draws rows of terminal cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cells {
    pub glyphs: Glyphs,
    pub width: Width,
    pub motion: Motion,
    pub letters: Letters,
}

impl Default for Cells {
    fn default() -> Self {
        Self::plain()
    }
}

impl Cells {
    /// Default plain ASCII 80-column static context.
    #[must_use]
    pub fn plain() -> Self {
        Self {
            glyphs: Glyphs::Ascii,
            width: Width::of(None, None),
            motion: Motion::Still,
            letters: Letters::Ascii,
        }
    }

    /// Standard Unicode stream context at `columns`.
    #[must_use]
    pub fn unicode(columns: usize) -> Self {
        Self {
            glyphs: Glyphs::Unicode,
            width: Width::of(Some(columns), None),
            motion: Motion::Moves,
            letters: Letters::AsWritten,
        }
    }

    /// Returns a narrower child context inset by `cells` columns (e.g. inside a
    /// section or panel).
    #[must_use]
    pub fn inset(&self, cells: usize) -> Self {
        Self {
            width: self.width.inset(cells),
            ..*self
        }
    }

    /// Returns a context with an exact width override.
    #[must_use]
    pub fn with_width(&self, width: Width) -> Self {
        Self { width, ..*self }
    }

    /// Returns a context folding letters to ASCII when `Letters::Ascii` is set.
    #[must_use]
    pub fn text<'a>(&self, raw: &'a str) -> Cow<'a, str> {
        match self.letters {
            Letters::AsWritten => Cow::Borrowed(raw),
            Letters::Ascii => in_ascii(raw),
        }
    }

    /// Measures display width in cells, folding to ASCII first under [`Letters::Ascii`].
    #[must_use]
    pub fn measure(&self, raw: &str) -> usize {
        width::cell_width(&self.text(raw))
    }

    /// Builds a single-span [`Line`], applying [`Letters::Ascii`] folding when active.
    #[must_use]
    pub fn span(&self, raw: &str, tone: Tone) -> Line {
        Line::new().push(tone, self.text(raw).into_owned())
    }

    /// Normalizes a [`Line`] according to [`Letters`].
    #[must_use]
    pub fn normalize(&self, line: Line) -> Line {
        match self.letters {
            Letters::AsWritten => line,
            Letters::Ascii => line.folded_ascii(),
        }
    }

    /// Wraps `line` to this context's width, respecting [`Letters::Ascii`].
    #[must_use]
    pub fn wrap(&self, line: &Line) -> Vec<Line> {
        let norm = self.normalize(line.clone());
        norm.wrap(self.width.cells())
    }

    /// Wraps `line` strictly within `self.width.cells()` without overflowing.
    #[must_use]
    pub fn rows_within(&self, line: &Line) -> Vec<Line> {
        let norm = self.normalize(line.clone());
        norm.rows_within(self.width.cells())
    }

    /// Cuts `line` to this context's width with the context's ellipsis glyph.
    #[must_use]
    pub fn cut(&self, line: &Line) -> Line {
        let norm = self.normalize(line.clone());
        norm.cut(self.width.cells(), self.glyphs)
    }

    /// Cuts `line` to an explicit `cells` limit.
    #[must_use]
    pub fn cut_to(&self, line: &Line, cells: usize) -> Line {
        let norm = self.normalize(line.clone());
        norm.cut(cells, self.glyphs)
    }

    /// Wraps plain text to `width` cells, folding letters to ASCII first if configured.
    #[must_use]
    pub fn wrap_text(&self, raw: &str, width: usize) -> Vec<String> {
        width::wrap(&self.text(raw), width)
    }

    /// Wraps plain text without breaking words wider than `width`.
    #[must_use]
    pub fn wrap_unbroken(&self, raw: &str, width: usize) -> Vec<String> {
        width::wrap_unbroken(&self.text(raw), width)
    }

    /// Cuts plain text into `width`-cell slices between grapheme clusters.
    #[must_use]
    pub fn cut_text(&self, raw: &str, width: usize) -> Vec<String> {
        width::cut(&self.text(raw), width)
    }

    /// Truncates and pads `raw` to exactly `width` cells with the context's ellipsis.
    #[must_use]
    pub fn truncate(&self, raw: &str, width: usize) -> String {
        width::truncate(&self.text(raw), width, self.glyphs)
    }

    /// Truncates `raw` in the middle to exactly `width` cells.
    #[must_use]
    pub fn middle_cut(&self, raw: &str, width: usize) -> String {
        width::middle_cut(&self.text(raw), width, self.glyphs)
    }

    /// Breaks a shell command across lines with ` \` continuations.
    #[must_use]
    pub fn command_lines(&self, command: &str, width: usize) -> Vec<String> {
        width::command_lines(&self.text(command), width)
    }

    /// Packs items separated by ` {sep}` into lines of at most `room` cells.
    #[must_use]
    pub fn packed(&self, items: &[&str], sep: char, room: usize) -> Vec<String> {
        let owned: Vec<String> = items.iter().map(|s| self.text(s).into_owned()).collect();
        let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
        width::packed(&refs, sep, room)
    }

    /// Packs items separated by `sep` into lines of at most `room` cells.
    #[must_use]
    pub fn joined(&self, items: &[&str], sep: &str, room: usize) -> Vec<String> {
        let owned: Vec<String> = items.iter().map(|s| self.text(s).into_owned()).collect();
        let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
        let sep_text = self.text(sep);
        width::joined(&refs, &sep_text, room)
    }

    /// Widest cell width across a sequence of identifiers.
    #[must_use]
    pub fn id_column<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> usize {
        ids.into_iter()
            .map(|id| self.measure(id))
            .max()
            .unwrap_or(0)
    }
}

/// The cells one line on one stream may take, and what becomes of a line that passes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Width {
    cells: usize,
    edge: Edge,
    lent: usize,
    pane: Option<usize>,
}

impl Default for Width {
    fn default() -> Self {
        Self::of(None, None)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Edge {
    Wraps,
    Cuts,
}

impl Width {
    pub const FLOOR: usize = 60;
    pub const CEILING: usize = 120;

    #[must_use]
    pub fn of(measured: Option<usize>, columns: Option<usize>) -> Self {
        let cells = match columns.or(measured) {
            Some(cells) => cells.clamp(Self::FLOOR, Self::CEILING),
            None => LINE_WIDTH,
        };
        Self {
            cells,
            edge: Edge::Wraps,
            lent: 0,
            pane: None,
        }
    }

    #[must_use]
    pub fn within(self, edge: usize) -> Self {
        Self {
            cells: self.cells.min(edge),
            ..self
        }
    }

    #[must_use]
    pub fn row(edge: usize, columns: Option<usize>) -> Self {
        Self::of(Some(edge), columns).within(edge)
    }

    #[must_use]
    pub fn exact(cells: usize) -> Self {
        Self {
            cells,
            edge: Edge::Cuts,
            lent: 0,
            pane: None,
        }
    }

    #[must_use]
    pub fn inset(self, cells: usize) -> Self {
        Self {
            cells: self.cells.saturating_sub(cells),
            pane: self.pane.map(|p| p.saturating_sub(cells)),
            ..self
        }
    }

    #[must_use]
    pub fn lending(self, cells: usize) -> Self {
        Self {
            lent: cells,
            ..self
        }
    }

    #[must_use]
    pub fn in_a_pane(self, pane: usize) -> Self {
        Self {
            pane: Some(pane),
            ..self
        }
    }

    #[must_use]
    pub fn across(self) -> usize {
        self.pane.unwrap_or(self.cells).max(self.cells)
    }

    #[must_use]
    pub const fn cells(self) -> usize {
        self.cells
    }

    #[must_use]
    pub const fn reach(self) -> usize {
        self.cells.saturating_add(self.lent)
    }

    #[must_use]
    pub fn cuts(self) -> bool {
        self.edge == Edge::Cuts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_letters_fold_before_measuring() {
        let to = Cells {
            glyphs: Glyphs::Ascii,
            width: Width::exact(40),
            motion: Motion::Still,
            letters: Letters::Ascii,
        };
        assert_eq!(to.text("diseño — más"), "diseno -- mas");
        assert_eq!(to.measure("漢字"), 2);
        assert_eq!(to.span("✓ ok", Tone::Done).text(), "+ ok");
    }

    #[test]
    fn width_bounds_and_inset() {
        assert_eq!(Width::of(Some(40), None).cells(), Width::FLOOR);
        assert_eq!(Width::of(Some(300), None).cells(), Width::CEILING);
        assert_eq!(Width::exact(80).inset(4).cells(), 76);
        assert!(Width::exact(80).cuts());
        assert!(!Width::of(Some(80), None).cuts());
    }
}
