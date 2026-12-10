//! In-place live region for streaming progress updates over a [`Doc`].

use std::io::{self, Write};

use surco_core::{Cells, Doc};
use surco_tokens::Theme;
use surco_tty::{InlineRegion, Paint, line_with_theme};

/// Draws progress updates of a [`Doc`] in place on an interactive terminal,
/// degrading cleanly to appended lines on a pipe or `TERM=dumb`.
pub struct LiveRegion<W: Write> {
    out: W,
    cells: Cells,
    paint: Paint,
    theme: Theme,
    interactive: bool,
    region: InlineRegion,
    last_plain: Option<String>,
}

impl<W: Write> LiveRegion<W> {
    /// Creates a [`LiveRegion`] writing to `out`.
    ///
    /// Pass `interactive = true` when `out` is a real non-dumb terminal so
    /// frames redraw in place; pass `false` for pipes/logs so updates emit only
    /// when text changes without escape cursor motion.
    #[must_use]
    pub fn new(out: W, cells: Cells, paint: Paint, interactive: bool) -> Self {
        let theme = Theme::for_ground(paint.ground());
        Self {
            out,
            cells,
            paint,
            theme,
            interactive,
            region: InlineRegion::passive(),
            last_plain: None,
        }
    }

    /// Overrides the [`Theme`] used when 24-bit color is active.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Updates the width used by future frames (for example after a resize).
    pub fn set_cells(&mut self, cells: Cells) {
        self.cells = cells;
    }

    /// Draws `doc` as the current live frame.
    pub fn update(&mut self, doc: &Doc) -> io::Result<()> {
        let lines = doc.cells(&self.cells);
        let painted: Vec<String> = lines
            .iter()
            .map(|l| line_with_theme(&self.theme, self.paint, l))
            .collect();
        if self.interactive {
            self.region.draw(&mut self.out, &painted, None)
        } else {
            let joined = painted.join("\n");
            if self.last_plain.as_deref() == Some(joined.as_str()) {
                return Ok(());
            }
            self.last_plain = Some(joined.clone());
            if !joined.is_empty() {
                writeln!(self.out, "{joined}")?;
                self.out.flush()?;
            }
            Ok(())
        }
    }

    /// Clears the live region on interactive terminals (no-op on pipes).
    pub fn clear(&mut self) -> io::Result<()> {
        if self.interactive {
            self.region.clear(&mut self.out)?;
        }
        Ok(())
    }

    /// Replaces the live region with a final permanent `doc` followed by a
    /// newline.
    pub fn finish(mut self, doc: &Doc) -> io::Result<W> {
        self.clear()?;
        let lines = doc.cells(&self.cells);
        for line in &lines {
            writeln!(
                self.out,
                "{}",
                line_with_theme(&self.theme, self.paint, line)
            )?;
        }
        self.out.flush()?;
        Ok(self.out)
    }
}
