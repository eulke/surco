//! Box sizing measurement for overlays.

use super::{AROUND_TITLE, UPRIGHT, insets};
use crate::surface::terminal::Terminal;
use surco_core::Line;
use surco_core::components::Overlay;
use surco_core::width::cell_width;

const PAST_THE_WIDEST: usize = 2;

/// Dimensions (`cells` wide by `rows` tall) of a boxed [`Overlay`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoxSize {
    pub cells: usize,
    pub rows: usize,
}

impl Terminal {
    /// Computes the bounding [`BoxSize`] for `overlay` given at most `most`
    /// columns.
    #[must_use]
    pub fn box_size(&self, overlay: &Overlay, most: usize) -> BoxSize {
        let rows = self.boxed(overlay, most, usize::MAX).lines.len();
        if overlay.confirms {
            return BoxSize { cells: most, rows };
        }
        let (inset, _) = insets(overlay);
        let held = self.held_in_a_box(overlay, most, usize::MAX);
        let needs = |line: &Line| match line.fill().is_some()
            || line.spans().iter().any(|span| span.fill.is_some())
        {
            true => most,
            false => {
                let opened = Line::new().plain(" ".repeat(inset)).then(line.clone());
                2 * UPRIGHT + cell_width(opened.text().trim_end()) + PAST_THE_WIDEST
            }
        };
        let widest = held.lines.iter().map(needs).max().unwrap_or(0);
        let titled = cell_width(&overlay.title) + AROUND_TITLE;
        BoxSize {
            cells: widest.max(titled).min(most),
            rows,
        }
    }
}
