//! Ratatui buffer renderer, differential frame encoder, and OSC 8 hyperlink
//! diff tracker over [`surco_tty`].
//!
//! Ratatui cells carry glyph text and SGR styles, not hyperlinks. [`FrameDiffer`]
//! pairs each frame's [`ratatui::buffer::Buffer`] with a compact table of
//! active OSC 8 link spans so that opening, closing, or changing a link's
//! target URL under unchanged text re-emits the affected cells cleanly.

use std::io::{self, Write};

use ratatui::backend::{Backend, ClearType, WindowSize};
use ratatui::buffer::{Buffer, Cell, CellDiffOption};
use ratatui::layout::{Position, Rect, Size};
use ratatui::style::{Color as RColor, Modifier, Style as RStyle};
use surco_core::{Line, width::cell_width};
use surco_tokens::{Ansi, Color, Layer, Style, Theme};
use surco_tty::{
    CLEAR_DOWN, CLEAR_LINE, HIDE_CURSOR, HOME, OSC8_CLOSE, Paint, SGR_RESET, SHOW_CURSOR,
    SYNC_BEGIN, SYNC_END, harmless, move_to, osc8_open, sgr_sequence, terminal_link_url,
    terminal_size,
};
use unicode_segmentation::UnicodeSegmentation;

/// Minimal [`ratatui::backend::Backend`] writing through [`surco_tty`] control
/// sequences so `ratatui` builds cleanly with `default-features = false`.
pub struct TtyBackend<W: Write> {
    out: W,
    size: Size,
    cursor: Position,
}

impl<W: Write> TtyBackend<W> {
    /// Creates a backend writing to `out` with the given initial `size`.
    #[must_use]
    pub const fn new(out: W, size: Size) -> Self {
        Self {
            out,
            size,
            cursor: Position::ORIGIN,
        }
    }

    /// Updates the cached viewport size.
    pub fn set_size(&mut self, size: Size) {
        self.size = size;
    }

    /// Consumes the backend and returns the underlying writer.
    #[must_use]
    pub fn into_inner(self) -> W {
        self.out
    }
}

impl<W: Write> Backend for TtyBackend<W> {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let mut last_pos: Option<(u16, u16)> = None;
        for (x, y, cell) in content {
            let need_move = match last_pos {
                Some((px, py)) => py != y || px + 1 != x,
                None => true,
            };
            if need_move {
                self.out.write_all(move_to(x, y).as_bytes())?;
            }
            let sgr = ratatui_style_sgr(cell.style());
            if !sgr.is_empty() {
                self.out.write_all(sgr.as_bytes())?;
            }
            self.out.write_all(cell.symbol().as_bytes())?;
            if !sgr.is_empty() {
                self.out.write_all(SGR_RESET.as_bytes())?;
            }
            last_pos = Some((x, y));
        }
        Ok(())
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.out.write_all(HIDE_CURSOR.as_bytes())
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.out.write_all(SHOW_CURSOR.as_bytes())
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        Ok(self.cursor)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        let pos = position.into();
        self.cursor = pos;
        self.out.write_all(move_to(pos.x, pos.y).as_bytes())
    }

    fn clear(&mut self) -> io::Result<()> {
        self.out.write_all(HOME.as_bytes())?;
        self.out.write_all(CLEAR_DOWN.as_bytes())
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        match clear_type {
            ClearType::All => self.clear(),
            ClearType::AfterCursor => self.out.write_all(CLEAR_DOWN.as_bytes()),
            ClearType::UntilNewLine | ClearType::CurrentLine => {
                self.out.write_all(CLEAR_LINE.as_bytes())
            }
            ClearType::BeforeCursor => self.clear(),
        }
    }

    fn size(&self) -> io::Result<Size> {
        Ok(self.size)
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        let (cols, rows) = terminal_size().unwrap_or((self.size.width, self.size.height));
        Ok(WindowSize {
            columns_rows: Size::new(cols, rows),
            pixels: Size::new(0, 0),
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// One contiguous linked span on a single frame row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSpan {
    pub row: u16,
    pub start_col: u16,
    pub end_col: u16,
    pub url: String,
}

/// Stateful differential frame encoder built on [`ratatui::buffer::Buffer`]
/// plus per-frame row-indexed OSC 8 hyperlink tracking.
pub struct FrameDiffer {
    paint: Paint,
    theme: Theme,
    prev_buf: Option<Buffer>,
    prev_links: Vec<Vec<LinkSpan>>,
    prev_cursor: Option<(u16, u16)>,
}

impl FrameDiffer {
    /// Creates a new [`FrameDiffer`] with the given [`Paint`] and [`Theme`].
    #[must_use]
    pub fn new(paint: Paint, theme: Theme) -> Self {
        Self {
            paint,
            theme,
            prev_buf: None,
            prev_links: Vec::new(),
            prev_cursor: None,
        }
    }

    /// Forces the next [`Self::diff`] call to emit a complete full-screen
    /// frame (used after suspend/resume or size change).
    pub fn reset(&mut self) {
        self.prev_buf = None;
        self.prev_links.clear();
        self.prev_cursor = None;
    }

    /// Converts `lines` into a Ratatui [`Buffer`] + [`LinkSpan`] list, diffs
    /// against the previous frame, and returns the exact bytes to write to the
    /// terminal (empty when nothing changed).
    pub fn diff(
        &mut self,
        lines: &[Line],
        width: u16,
        height: u16,
        cursor: Option<(u16, u16)>,
    ) -> Vec<u8> {
        let (next_buf, next_links) = build_buffer(lines, width, height, self.paint, &self.theme);
        let full_redraw = match &self.prev_buf {
            None => true,
            Some(prev) => prev.area != next_buf.area,
        };

        let mut changed: Vec<(u16, u16)> = Vec::new();
        if full_redraw {
            for y in 0..height {
                for x in 0..width {
                    changed.push((x, y));
                }
            }
        } else if let Some(prev) = &self.prev_buf {
            for y in 0..height {
                let prev_row_links = self.prev_links.get(usize::from(y)).map(Vec::as_slice);
                let next_row_links = next_links.get(usize::from(y)).map(Vec::as_slice);
                let row_has_links = prev_row_links.is_some_and(|l| !l.is_empty())
                    || next_row_links.is_some_and(|l| !l.is_empty());
                for x in 0..width {
                    let prev_cell = prev.cell((x, y));
                    let next_cell = next_buf.cell((x, y));
                    let link_changed = row_has_links
                        && link_in_row(prev_row_links, x) != link_in_row(next_row_links, x);
                    let skip_changed =
                        prev_cell.map(|c| c.diff_option) != next_cell.map(|c| c.diff_option);
                    if prev_cell != next_cell || skip_changed || link_changed {
                        changed.push((x, y));
                    }
                }
            }
        }

        if changed.is_empty() && !full_redraw && self.prev_cursor == cursor {
            return Vec::new();
        }

        let mut out = Vec::with_capacity(changed.len().saturating_mul(8) + 64);
        out.extend_from_slice(SYNC_BEGIN.as_bytes());
        out.extend_from_slice(HIDE_CURSOR.as_bytes());
        if full_redraw {
            out.extend_from_slice(HOME.as_bytes());
            out.extend_from_slice(CLEAR_DOWN.as_bytes());
        }

        let mut active_link: Option<&str> = None;
        let mut active_style = RStyle::default();
        let mut cursor_at: Option<(u16, u16)> = None;

        for (x, y) in changed {
            let Some(cell) = next_buf.cell((x, y)) else {
                continue;
            };
            // Skip trailing placeholder cell of a wide character.
            if matches!(cell.diff_option, CellDiffOption::Skip) {
                continue;
            }
            let target_link = link_at(&next_links, y, x);
            let need_move = match cursor_at {
                Some((cx, cy)) => cy != y || cx != x,
                None => true,
            };
            if need_move {
                if active_link.is_some() {
                    out.extend_from_slice(OSC8_CLOSE.as_bytes());
                    active_link = None;
                }
                out.extend_from_slice(move_to(x, y).as_bytes());
            }
            if active_link != target_link {
                if active_link.is_some() {
                    out.extend_from_slice(OSC8_CLOSE.as_bytes());
                }
                if let Some(url) = target_link {
                    out.extend_from_slice(osc8_open(url).as_bytes());
                }
                active_link = target_link;
            }
            let cell_style = cell.style();
            if cell_style != active_style {
                out.extend_from_slice(SGR_RESET.as_bytes());
                let sgr = ratatui_style_sgr(cell_style);
                if !sgr.is_empty() {
                    out.extend_from_slice(sgr.as_bytes());
                }
                active_style = cell_style;
            }
            let sym = cell.symbol();
            out.extend_from_slice(sym.as_bytes());
            let step = u16::try_from(cell_width(sym).max(1)).unwrap_or(1);
            cursor_at = Some((x.saturating_add(step), y));
        }

        if active_link.is_some() {
            out.extend_from_slice(OSC8_CLOSE.as_bytes());
        }
        if active_style != RStyle::default() {
            out.extend_from_slice(SGR_RESET.as_bytes());
        }

        if let Some((cx, cy)) = cursor
            && cx < width
            && cy < height
        {
            out.extend_from_slice(move_to(cx, cy).as_bytes());
            out.extend_from_slice(SHOW_CURSOR.as_bytes());
        }

        out.extend_from_slice(SYNC_END.as_bytes());

        self.prev_buf = Some(next_buf);
        self.prev_links = next_links;
        self.prev_cursor = cursor;
        out
    }
}

fn link_in_row(row_links: Option<&[LinkSpan]>, col: u16) -> Option<&str> {
    let spans = row_links?;
    if spans.is_empty() {
        return None;
    }
    // Spans on each row are appended strictly in ascending `start_col` order.
    let idx = spans.partition_point(|span| span.end_col <= col);
    spans
        .get(idx)
        .filter(|span| col >= span.start_col && col < span.end_col)
        .map(|span| span.url.as_str())
}

fn link_at(links: &[Vec<LinkSpan>], row: u16, col: u16) -> Option<&str> {
    link_in_row(links.get(usize::from(row)).map(Vec::as_slice), col)
}

fn build_buffer(
    lines: &[Line],
    width: u16,
    height: u16,
    paint: Paint,
    theme: &Theme,
) -> (Buffer, Vec<Vec<LinkSpan>>) {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    let max_rows = usize::from(height);
    let max_cols = usize::from(width);
    let mut links: Vec<Vec<LinkSpan>> = vec![Vec::new(); max_rows];

    for (row_idx, line) in lines.iter().take(max_rows).enumerate() {
        let y = row_idx as u16;
        let line_fill = line.fill();
        let erase_style = match paint {
            Paint::Plain => RStyle::default(),
            Paint::Color { layer, .. } => match theme.erase(layer, line_fill) {
                Some(bg) => RStyle::default().bg(to_ratatui_color(bg)),
                None => RStyle::default(),
            },
        };

        if erase_style != RStyle::default() {
            for x in 0..width {
                if let Some(cell) = buf.cell_mut((x, y)) {
                    cell.set_style(erase_style);
                }
            }
        }

        let mut col = 0usize;
        for span in line.spans() {
            if col >= max_cols {
                break;
            }
            let rstyle = match paint {
                Paint::Plain => RStyle::default(),
                Paint::Color { layer, .. } => {
                    to_ratatui_style(theme.style(layer, span.tone, span.fill, line_fill))
                }
            };
            let clean = harmless(&span.text);
            let span_start = col;
            for raw_grapheme in UnicodeSegmentation::graphemes(clean.as_str(), true) {
                let grapheme = match raw_grapheme {
                    "\t" | "\n" | "\r" | "\r\n" => " ",
                    other => other,
                };
                let w = cell_width(grapheme);
                if w == 0 {
                    continue;
                }
                if col + w > max_cols {
                    break;
                }
                if let Some(cell) = buf.cell_mut((col as u16, y)) {
                    cell.set_symbol(grapheme);
                    cell.set_style(rstyle);
                }
                for trail in 1..w {
                    if let Some(next_cell) = buf.cell_mut(((col + trail) as u16, y)) {
                        next_cell.set_symbol(" ");
                        next_cell.set_style(rstyle);
                        next_cell.set_diff_option(CellDiffOption::Skip);
                    }
                }
                col += w;
            }
            if paint.links()
                && col > span_start
                && let Some(link) = &span.link
                && let Some(url) = terminal_link_url(link)
                && let Some(row_links) = links.get_mut(row_idx)
            {
                row_links.push(LinkSpan {
                    row: y,
                    start_col: span_start as u16,
                    end_col: col as u16,
                    url,
                });
            }
        }
    }

    (buf, links)
}

fn to_ratatui_style(style: Style) -> RStyle {
    let mut out = RStyle::default();
    if style.bold {
        out = out.add_modifier(Modifier::BOLD);
    }
    if style.dim {
        out = out.add_modifier(Modifier::DIM);
    }
    if let Some(fg) = style.fg {
        out = out.fg(to_ratatui_color(fg));
    }
    if let Some(bg) = style.bg {
        out = out.bg(to_ratatui_color(bg));
    }
    out
}

const fn to_ratatui_color(color: Color) -> RColor {
    match color {
        Color::Ansi(Ansi::Red) => RColor::Red,
        Color::Ansi(Ansi::Green) => RColor::Green,
        Color::Ansi(Ansi::Yellow) => RColor::Yellow,
        Color::Ansi(Ansi::Magenta) => RColor::Magenta,
        Color::Ansi(Ansi::Cyan) => RColor::Cyan,
        Color::Rgb(r, g, b) => RColor::Rgb(r, g, b),
    }
}

fn ratatui_style_sgr(rstyle: RStyle) -> String {
    let style = Style {
        bold: rstyle.add_modifier.contains(Modifier::BOLD),
        dim: rstyle.add_modifier.contains(Modifier::DIM),
        fg: rstyle.fg.and_then(from_ratatui_color),
        bg: rstyle.bg.and_then(from_ratatui_color),
    };
    sgr_sequence(style)
}

const fn from_ratatui_color(color: RColor) -> Option<Color> {
    match color {
        RColor::Red => Some(Color::Ansi(Ansi::Red)),
        RColor::Green => Some(Color::Ansi(Ansi::Green)),
        RColor::Yellow => Some(Color::Ansi(Ansi::Yellow)),
        RColor::Magenta => Some(Color::Ansi(Ansi::Magenta)),
        RColor::Cyan => Some(Color::Ansi(Ansi::Cyan)),
        RColor::Rgb(r, g, b) => Some(Color::Rgb(r, g, b)),
        _ => None,
    }
}

/// Converts a [`surco_core::Screen`] + viewport size into the `Layer` ground
/// theme helper used by tests and hosts.
#[must_use]
pub(crate) fn default_theme_for_paint(paint: Paint) -> Theme {
    match paint {
        Paint::Color {
            layer: Layer::Truecolor(ground),
            ..
        } => Theme::for_ground(ground),
        _ => Theme::dark(),
    }
}
