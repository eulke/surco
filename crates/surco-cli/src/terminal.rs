//! Stream renderer: draws a [`Doc`] into painted ANSI lines.

use std::io::{self, Write};

use surco_core::{Cells, Doc, Line};
use surco_tokens::Theme;
use surco_tty::{Paint, line_with_theme};

/// Terminal stream surface that renders [`Doc`] values into styled text.
#[derive(Debug, Clone)]
pub struct Terminal {
    cells: Cells,
    paint: Paint,
    theme: Theme,
}

impl Terminal {
    /// Creates a [`Terminal`] with explicit [`Cells`] layout settings and
    /// [`Paint`] color policy, selecting Surco's built-in dark or light theme
    /// from `paint`'s ground.
    #[must_use]
    pub fn new(cells: Cells, paint: Paint) -> Self {
        let theme = Theme::for_ground(paint.ground());
        Self {
            cells,
            paint,
            theme,
        }
    }

    /// Overrides the [`Theme`] used when 24-bit color is active.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Returns the [`Cells`] context.
    #[must_use]
    pub const fn cells(&self) -> &Cells {
        &self.cells
    }

    /// Returns the [`Paint`] policy.
    #[must_use]
    pub const fn paint(&self) -> Paint {
        self.paint
    }

    /// Renders `doc` into a newline-joined string (trailing newline when
    /// non-empty).
    #[must_use]
    pub fn draw(&self, doc: &Doc) -> String {
        let lines = doc.cells(&self.cells);
        if lines.is_empty() {
            return String::new();
        }
        let mut out = String::new();
        for line in &lines {
            out.push_str(&line_with_theme(&self.theme, self.paint, line));
            out.push('\n');
        }
        out
    }

    /// Renders `doc` into individual painted lines (without trailing `\n`).
    #[must_use]
    pub fn draw_lines(&self, doc: &Doc) -> Vec<String> {
        doc.cells(&self.cells)
            .iter()
            .map(|line| line_with_theme(&self.theme, self.paint, line))
            .collect()
    }

    /// Paints a single [`Line`].
    #[must_use]
    pub fn paint_line(&self, line: &Line) -> String {
        line_with_theme(&self.theme, self.paint, line)
    }

    /// Writes `doc` to `out` and flushes.
    pub fn write_to(&self, doc: &Doc, out: &mut impl Write) -> io::Result<()> {
        let rendered = self.draw(doc);
        out.write_all(rendered.as_bytes())?;
        out.flush()
    }
}
