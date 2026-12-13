//! In-place live region for streaming progress updates over a [`Document`].

use std::io::{self, Write};

use surco_core::Document;
use surco_term::{CellGrid, ColorDepth, GlyphSet, TermOptions, render_document, render_plain};
use surco_tokens::Theme;
use surco_tty::{InlineRegion, render_ansi_lines};

/// Draws progress updates of a [`Document`] in place on an interactive
/// terminal, deduplicating identical [`CellGrid`] frames, restoring cursor
/// visibility on [`clear`](Self::clear), [`finish`](Self::finish), and [`Drop`],
/// and degrading cleanly to appended lines on pipes or `TERM=dumb`.
pub struct LiveRegion<W: Write> {
    out: Option<W>,
    width: u16,
    theme: Theme,
    color_depth: ColorDepth,
    glyphs: GlyphSet,
    hyperlinks: bool,
    interactive: bool,
    region: InlineRegion,
    last_grid: Option<CellGrid>,
}

impl<W: Write> LiveRegion<W> {
    /// Creates a [`LiveRegion`] writing to `out`.
    ///
    /// Pass `interactive = true` when `out` is a real non-dumb terminal so
    /// frames redraw in place; pass `false` for pipes/logs so updates emit only
    /// when the rendered frame changes without escape cursor motion.
    #[must_use]
    pub fn new(
        out: W,
        width: u16,
        theme: Theme,
        color_depth: ColorDepth,
        glyphs: GlyphSet,
        hyperlinks: bool,
        interactive: bool,
    ) -> Self {
        Self {
            out: Some(out),
            width,
            theme,
            color_depth,
            glyphs,
            hyperlinks,
            interactive,
            region: InlineRegion::passive(),
            last_grid: None,
        }
    }

    /// Overrides the [`Theme`] used when rendering.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Updates the width used by future frames (for example after a resize).
    pub fn set_width(&mut self, width: u16) {
        self.width = width;
    }

    /// Draws `doc` as the current live frame, skipping identical frames.
    pub fn update(&mut self, doc: &Document) -> io::Result<()> {
        let opts = TermOptions::new(self.width, &self.theme)
            .color_depth(self.color_depth)
            .glyphs(self.glyphs);
        let grid = render_document(doc, &opts);
        if self.last_grid.as_ref() == Some(&grid) {
            return Ok(());
        }
        let painted = self.paint_lines(&grid);
        self.last_grid = Some(grid);
        let Some(out) = self.out.as_mut() else {
            return Ok(());
        };
        if self.interactive {
            self.region.draw(out, &painted, None)
        } else {
            let joined = painted.join("\n");
            if !joined.is_empty() {
                writeln!(out, "{joined}")?;
                out.flush()?;
            }
            Ok(())
        }
    }

    /// Clears the live region and restores cursor visibility on interactive
    /// terminals (no-op on pipes).
    pub fn clear(&mut self) -> io::Result<()> {
        if self.interactive
            && let Some(out) = self.out.as_mut()
        {
            self.region.clear(out)?;
        }
        self.last_grid = None;
        Ok(())
    }

    /// Suspends the process on `Ctrl+Z` (Unix `SIGTSTP`), clearing the inline
    /// region and restoring cursor visibility before stopping.
    pub fn suspend(&mut self) -> io::Result<()> {
        if self.interactive
            && let Some(out) = self.out.as_mut()
        {
            self.region.suspend(out)?;
            self.last_grid = None;
        }
        Ok(())
    }

    /// Replaces the live region with a final permanent `doc` followed by a
    /// newline, restoring cursor visibility and returning the inner writer.
    pub fn finish(mut self, doc: &Document) -> io::Result<W> {
        self.clear()?;
        let opts = TermOptions::new(self.width, &self.theme)
            .color_depth(self.color_depth)
            .glyphs(self.glyphs);
        let grid = render_document(doc, &opts);
        let painted = self.paint_lines(&grid);
        if let Some(out) = self.out.as_mut() {
            for line in painted {
                writeln!(out, "{line}")?;
            }
            out.flush()?;
        }
        self.out
            .take()
            .ok_or_else(|| io::Error::other("live region output already consumed"))
    }

    fn paint_lines(&self, grid: &CellGrid) -> Vec<String> {
        if self.color_depth == ColorDepth::Plain {
            if grid.height() == 0 {
                return Vec::new();
            }
            render_plain(grid)
                .split('\n')
                .map(ToOwned::to_owned)
                .collect()
        } else {
            render_ansi_lines(grid, &self.theme, self.color_depth, self.hyperlinks)
        }
    }
}

impl<W: Write> Drop for LiveRegion<W> {
    fn drop(&mut self) {
        if self.interactive
            && let Some(out) = self.out.as_mut()
        {
            let _ = self.region.show_cursor_if_hidden(out);
        }
    }
}
