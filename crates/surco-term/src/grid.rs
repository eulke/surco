//! Bounded 2D terminal cell grid ([`CellGrid`]) with UAX #29 wide-grapheme
//! orphan hygiene, corner-safe box drawing, overlay compositing, and live
//! [`Node`] preview projection.

use surco_core::v1::doc::{Block, CodeLine as DocCodeLine};
use surco_core::v1::{CodeLine, Link, Node, NodeId, RichText, TextFill, TextRun};
use surco_tokens::v2::{Theme, Tone};
use unicode_segmentation::UnicodeSegmentation;

use crate::color::{CellBg, CellStyle};
use crate::glyph::{GlyphSet, grapheme_width, sanitize_inline_text, truncate_graphemes};

/// Axis-aligned rectangle in terminal `(col, row)` cell coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl Rect {
    /// Creates a [`Rect`] from origin `(x, y)` and extent `(width, height)`.
    #[must_use]
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Exclusive right column (`x + width`, saturating).
    #[must_use]
    pub const fn right(self) -> u16 {
        self.x.saturating_add(self.width)
    }

    /// Exclusive bottom row (`y + height`, saturating).
    #[must_use]
    pub const fn bottom(self) -> u16 {
        self.y.saturating_add(self.height)
    }

    /// Returns `true` when either dimension is zero.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Returns `true` when cell `(col, row)` falls inside this rectangle.
    #[must_use]
    pub const fn contains(self, col: u16, row: u16) -> bool {
        col >= self.x && col < self.right() && row >= self.y && row < self.bottom()
    }

    /// Returns the intersection of `self` and `other` (empty rect if disjoint).
    #[must_use]
    pub const fn intersect(self, other: Self) -> Self {
        let x1 = if self.x > other.x { self.x } else { other.x };
        let y1 = if self.y > other.y { self.y } else { other.y };
        let r_self = self.right();
        let r_other = other.right();
        let x2 = if r_self < r_other { r_self } else { r_other };
        let b_self = self.bottom();
        let b_other = other.bottom();
        let y2 = if b_self < b_other { b_self } else { b_other };
        Self {
            x: x1,
            y: y1,
            width: x2.saturating_sub(x1),
            height: y2.saturating_sub(y1),
        }
    }

    /// Shrinks the rectangle inward by `dx` on left/right and `dy` on top/bottom.
    #[must_use]
    pub const fn inset(self, dx: u16, dy: u16) -> Self {
        let nx = self.x.saturating_add(dx);
        let ny = self.y.saturating_add(dy);
        let nw = self.width.saturating_sub(dx.saturating_mul(2));
        let nh = self.height.saturating_sub(dy.saturating_mul(2));
        Self::new(nx, ny, nw, nh)
    }
}

/// One cell in a [`CellGrid`].
///
/// Invariant enforced across all writes and composites:
/// - `width == 1`: standard single-column grapheme cluster (`!symbol.is_empty()`).
/// - `width == 2`: leading half of a wide grapheme cluster; cell `(x + 1, y)`
///   ALWAYS has `width == 0` and `symbol == ""`.
/// - `width == 0`: trailing continuation half; cell `(x - 1, y)` ALWAYS has
///   `width == 2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub symbol: String,
    pub width: u8,
    pub style: CellStyle,
    pub link: Option<Link>,
}

impl Default for Cell {
    fn default() -> Self {
        Self::blank(CellStyle::plain())
    }
}

impl Cell {
    /// Creates a single-width blank space cell with `style`.
    #[must_use]
    pub fn blank(style: CellStyle) -> Self {
        Self {
            symbol: String::from(" "),
            width: 1,
            style,
            link: None,
        }
    }

    /// Creates a trailing continuation half (`width == 0`) paired with a wide cell.
    #[must_use]
    pub const fn continuation(style: CellStyle, link: Option<Link>) -> Self {
        Self {
            symbol: String::new(),
            width: 0,
            style,
            link,
        }
    }

    /// Returns `true` when this cell is the trailing half of a 2-column grapheme.
    #[must_use]
    pub const fn is_continuation(&self) -> bool {
        self.width == 0
    }
}

/// Pure, bounded 2D terminal cell buffer preserving grapheme-cluster integrity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellGrid {
    width: u16,
    height: u16,
    cells: Vec<Cell>,
}

impl CellGrid {
    /// Allocates a `width × height` blank cell grid.
    #[must_use]
    pub fn new(width: u16, height: u16) -> Self {
        let len = usize::from(width) * usize::from(height);
        Self {
            width,
            height,
            cells: vec![Cell::blank(CellStyle::plain()); len],
        }
    }

    /// Allocates a `width × height` grid filled with `style`.
    #[must_use]
    pub fn filled(width: u16, height: u16, style: CellStyle) -> Self {
        let len = usize::from(width) * usize::from(height);
        Self {
            width,
            height,
            cells: vec![Cell::blank(style); len],
        }
    }

    #[must_use]
    pub const fn width(&self) -> u16 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> u16 {
        self.height
    }

    #[must_use]
    pub const fn area(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    fn index(&self, x: u16, y: u16) -> Option<usize> {
        if x < self.width && y < self.height {
            Some(usize::from(y) * usize::from(self.width) + usize::from(x))
        } else {
            None
        }
    }

    /// Returns the cell at `(x, y)`, or `None` if out of bounds.
    #[must_use]
    pub fn get(&self, x: u16, y: u16) -> Option<&Cell> {
        let idx = self.index(x, y)?;
        self.cells.get(idx)
    }

    /// Returns the slice of cells for row `y`, or `None` if `y >= height`.
    #[must_use]
    pub fn row(&self, y: u16) -> Option<&[Cell]> {
        if y >= self.height {
            return None;
        }
        let start = usize::from(y) * usize::from(self.width);
        let end = start + usize::from(self.width);
        self.cells.get(start..end)
    }

    /// Clears any wide-grapheme partner cell orphaned by overwriting `(x, y)`.
    fn clear_orphan_at(&mut self, x: u16, y: u16) {
        let Some(idx) = self.index(x, y) else {
            return;
        };
        let cur_width = self.cells[idx].width;
        if cur_width == 0 {
            // Overwriting the trailing half of a wide grapheme: clear its leading half at x - 1.
            if let Some(prev_x) = x.checked_sub(1)
                && let Some(prev_idx) = self.index(prev_x, y)
                && self.cells[prev_idx].width == 2
            {
                let bg_style = CellStyle {
                    bg: self.cells[prev_idx].style.bg,
                    ..CellStyle::plain()
                };
                self.cells[prev_idx] = Cell::blank(bg_style);
            }
        } else if cur_width == 2 {
            // Overwriting the leading half of a wide grapheme: clear its trailing half at x + 1.
            if let Some(next_idx) = self.index(x.saturating_add(1), y)
                && self.cells[next_idx].width == 0
            {
                let bg_style = CellStyle {
                    bg: self.cells[next_idx].style.bg,
                    ..CellStyle::plain()
                };
                self.cells[next_idx] = Cell::blank(bg_style);
            }
        }
    }

    /// Writes a single UAX #29 grapheme cluster at `(x, y)` with strict
    /// wide-grapheme orphan clearing, expanding `\t` into up to two single-column
    /// spaces cleanly and returning the number of columns consumed (`0`, `1`, or `2`).
    pub fn put_grapheme(
        &mut self,
        x: u16,
        y: u16,
        grapheme: &str,
        style: CellStyle,
        link: Option<Link>,
    ) -> u16 {
        let Some(idx) = self.index(x, y) else {
            return 0;
        };
        if grapheme == "\t" {
            self.clear_orphan_at(x, y);
            self.cells[idx] = Cell {
                symbol: String::from(" "),
                width: 1,
                style,
                link: link.clone(),
            };
            if x.saturating_add(1) < self.width
                && let Some(next_idx) = self.index(x + 1, y)
            {
                self.clear_orphan_at(x + 1, y);
                self.cells[next_idx] = Cell {
                    symbol: String::from(" "),
                    width: 1,
                    style,
                    link,
                };
                return 2;
            }
            return 1;
        }
        let w = grapheme_width(grapheme);
        if w == 0 {
            return 0;
        }
        if w == 2 {
            if x.saturating_add(1) >= self.width {
                // Wide grapheme cannot fit on the final column; clear orphan and leave blank.
                self.clear_orphan_at(x, y);
                self.cells[idx] = Cell::blank(style);
                return 0;
            }
            self.clear_orphan_at(x, y);
            self.clear_orphan_at(x + 1, y);
            self.cells[idx] = Cell {
                symbol: grapheme.to_string(),
                width: 2,
                style,
                link: link.clone(),
            };
            if let Some(next_idx) = self.index(x + 1, y) {
                self.cells[next_idx] = Cell::continuation(style, link);
            }
            return 2;
        }
        self.clear_orphan_at(x, y);
        self.cells[idx] = Cell {
            symbol: grapheme.to_string(),
            width: 1,
            style,
            link,
        };
        1
    }

    /// Writes sanitized text starting at `(x, y)` clipped to `max_cols` columns
    /// without ever splitting a wide grapheme cluster. Returns columns written.
    pub fn write_str(
        &mut self,
        x: u16,
        y: u16,
        max_cols: u16,
        text: &str,
        style: CellStyle,
        link: Option<&Link>,
    ) -> u16 {
        if y >= self.height || x >= self.width || max_cols == 0 {
            return 0;
        }
        let clean = sanitize_inline_text(text);
        let limit = x.saturating_add(max_cols).min(self.width);
        let mut col = x;
        for g in clean.graphemes(true) {
            let w = grapheme_width(g) as u16;
            if w == 0 {
                continue;
            }
            if col.saturating_add(w) > limit {
                break;
            }
            let used = self.put_grapheme(col, y, g, style, link.cloned());
            if used == 0 {
                break;
            }
            col = col.saturating_add(used);
        }
        col.saturating_sub(x)
    }

    /// Fills `rect` with blank spaces carrying `style`, preserving wide-grapheme
    /// boundary hygiene along the left and right edges.
    pub fn fill_rect(&mut self, rect: Rect, style: CellStyle) {
        let clipped = rect.intersect(self.area());
        if clipped.is_empty() {
            return;
        }
        for y in clipped.y..clipped.bottom() {
            for x in clipped.x..clipped.right() {
                self.clear_orphan_at(x, y);
                if let Some(idx) = self.index(x, y) {
                    self.cells[idx] = Cell::blank(style);
                }
            }
        }
    }

    /// Dims all cells in the grid with a scrim backdrop (used beneath blocking modal layers).
    pub fn apply_scrim(&mut self) {
        for cell in &mut self.cells {
            cell.style.dim = true;
            cell.style.bg = Some(CellBg::Scrim);
            cell.link = None;
        }
    }

    /// Draws a rounded Unicode or ASCII box around `rect`, filling its interior
    /// with `fill_style` and cleanly truncating an optional `title` before the
    /// top-right corner so corners NEVER break even on narrow rectangles.
    pub fn draw_box(
        &mut self,
        rect: Rect,
        title: Option<&str>,
        border_style: CellStyle,
        fill_style: CellStyle,
        glyphs: GlyphSet,
    ) {
        let clipped = rect.intersect(self.area());
        if clipped.width < 2 || clipped.height < 2 {
            self.fill_rect(clipped, fill_style);
            return;
        }
        self.fill_rect(clipped, fill_style);

        let left = clipped.x;
        let right = clipped.right() - 1;
        let top = clipped.y;
        let bottom = clipped.bottom() - 1;

        let _ = self.put_grapheme(left, top, glyphs.top_left(), border_style, None);
        let _ = self.put_grapheme(right, top, glyphs.top_right(), border_style, None);
        let _ = self.put_grapheme(left, bottom, glyphs.bottom_left(), border_style, None);
        let _ = self.put_grapheme(right, bottom, glyphs.bottom_right(), border_style, None);

        for x in (left + 1)..right {
            let _ = self.put_grapheme(x, top, glyphs.h_line(), border_style, None);
            let _ = self.put_grapheme(x, bottom, glyphs.h_line(), border_style, None);
        }
        for y in (top + 1)..bottom {
            let _ = self.put_grapheme(left, y, glyphs.v_line(), border_style, None);
            let _ = self.put_grapheme(right, y, glyphs.v_line(), border_style, None);
        }

        // Paint optional title strictly within (left + 1)..right so top-right corner is untouched.
        if let Some(raw_title) = title {
            let clean = sanitize_inline_text(raw_title);
            let inner_span = right.saturating_sub(left + 1);
            if !clean.is_empty() && inner_span >= 3 {
                // Reserve 2 columns for the leading and trailing padding spaces in " {fitted} ".
                let text_budget = usize::from(inner_span - 2);
                let fitted = truncate_graphemes(&clean, text_budget, glyphs.ellipsis());
                let title_str = format!(" {fitted} ");
                let title_style = CellStyle {
                    bold: true,
                    tone: border_style.tone.or(Some(Tone::Strong)),
                    bg: fill_style.bg,
                    focus_border: border_style.focus_border,
                    ..CellStyle::plain()
                };
                let _ = self.write_str(left + 1, top, inner_span, &title_str, title_style, None);
            }
        }
    }

    /// Composites `overlay` onto `self` at `origin`, optionally dimming the
    /// background first (`backdrop_scrim`), while preserving untouched cells
    /// around the overlay and clearing orphaned boundary halves of any wide
    /// graphemes intersected by the overlay edges.
    pub fn composite_overlay(&mut self, origin: (u16, u16), overlay: &Self, backdrop_scrim: bool) {
        if backdrop_scrim {
            self.apply_scrim();
        }
        let (ox, oy) = origin;
        for row in 0..overlay.height {
            let dst_y = oy.saturating_add(row);
            if dst_y >= self.height {
                break;
            }
            let mut col = 0u16;
            while col < overlay.width {
                let dst_x = ox.saturating_add(col);
                if dst_x >= self.width {
                    break;
                }
                let Some(src) = overlay.get(col, row) else {
                    break;
                };
                if src.width == 0 {
                    col = col.saturating_add(1);
                    continue;
                }
                if src.width == 2 {
                    if dst_x.saturating_add(1) < self.width && col.saturating_add(1) < overlay.width
                    {
                        let _ = self.put_grapheme(
                            dst_x,
                            dst_y,
                            &src.symbol,
                            src.style,
                            src.link.clone(),
                        );
                    } else {
                        self.clear_orphan_at(dst_x, dst_y);
                        if let Some(idx) = self.index(dst_x, dst_y) {
                            self.cells[idx] = Cell::blank(src.style);
                        }
                    }
                    col = col.saturating_add(2);
                } else {
                    self.clear_orphan_at(dst_x, dst_y);
                    if let Some(idx) = self.index(dst_x, dst_y) {
                        self.cells[idx] = src.clone();
                    }
                    col = col.saturating_add(1);
                }
            }
        }
    }

    /// Verifies that every wide grapheme cell (`width == 2`) is paired with an
    /// adjacent continuation cell (`width == 0`) and vice versa.
    #[must_use]
    pub fn has_valid_grapheme_invariants(&self) -> bool {
        for y in 0..self.height {
            let mut x = 0u16;
            while x < self.width {
                let Some(cell) = self.get(x, y) else {
                    return false;
                };
                match cell.width {
                    0 => return false, // Orphan continuation without leading width-2 cell!
                    1 => x += 1,
                    2 => {
                        if x + 1 >= self.width {
                            return false;
                        }
                        let Some(next) = self.get(x + 1, y) else {
                            return false;
                        };
                        if next.width != 0 || !next.symbol.is_empty() {
                            return false;
                        }
                        x += 2;
                    }
                    _ => return false,
                }
            }
        }
        true
    }

    /// Exports the grid as deterministic plain text (one row per line, trailing
    /// spaces trimmed, skipping wide-grapheme continuation halves).
    #[must_use]
    pub fn to_plain_string(&self) -> String {
        let mut lines = Vec::with_capacity(usize::from(self.height));
        for y in 0..self.height {
            let mut line = String::new();
            if let Some(row) = self.row(y) {
                for cell in row {
                    if !cell.is_continuation() {
                        line.push_str(&cell.symbol);
                    }
                }
            }
            lines.push(line.trim_end_matches(' ').to_string());
        }
        lines.join("\n")
    }

    /// Projects this styled [`CellGrid`] into a pure semantic [`Node`]
    /// (`Node::CodeBlock` with coalesced semantic [`TextRun`] rows) so leaf Studio
    /// binaries can display live styled terminal previews without round-tripping
    /// raw escape codes or exposing `CellGrid` to `surco-catalog`.
    ///
    /// Semantic tones, syntax roles, and background fills are preserved directly
    /// as pure tokens for the host's active `theme` to style.
    #[must_use]
    pub fn to_preview_node(&self, _theme: &Theme) -> Node {
        let mut code_lines = Vec::with_capacity(usize::from(self.height));
        for y in 0..self.height {
            let mut runs: Vec<TextRun> = Vec::new();
            if let Some(row) = self.row(y) {
                let mut cur_key: Option<(CellStyle, Option<Link>)> = None;
                let mut buf = String::new();
                for cell in row {
                    if cell.is_continuation() {
                        continue;
                    }
                    let key = (cell.style, cell.link.clone());
                    if cur_key.as_ref() != Some(&key) {
                        if let Some((style, link)) = cur_key.take()
                            && !buf.is_empty()
                        {
                            runs.push(cell_style_to_text_run(
                                core::mem::take(&mut buf),
                                style,
                                link,
                            ));
                        }
                        cur_key = Some(key);
                    }
                    buf.push_str(&cell.symbol);
                }
                if let Some((style, link)) = cur_key
                    && !buf.is_empty()
                {
                    runs.push(cell_style_to_text_run(buf, style, link));
                }
            }
            code_lines.push(CodeLine::new(RichText { runs }));
        }

        Node::CodeBlock {
            id: NodeId::new("terminal-preview"),
            title: None,
            caption: None,
            language: None,
            copy_text: Some(self.to_plain_string()),
            lines: code_lines,
            virtual_window: None,
        }
    }

    /// Projects this styled [`CellGrid`] into a portable [`Block::CodeBlock`]
    /// with coalesced semantic [`TextRun`] rows so static HTML and Markdown
    /// showcases render live colored terminal previews without escape-sequence
    /// round-tripping.
    #[must_use]
    pub fn to_preview_block(&self) -> Block {
        let mut lines = Vec::with_capacity(usize::from(self.height));
        for y in 0..self.height {
            let mut runs: Vec<TextRun> = Vec::new();
            if let Some(row) = self.row(y) {
                let mut cur_key: Option<(CellStyle, Option<Link>)> = None;
                let mut buf = String::new();
                for cell in row {
                    if cell.is_continuation() {
                        continue;
                    }
                    let key = (cell.style, cell.link.clone());
                    if cur_key.as_ref() != Some(&key) {
                        if let Some((style, link)) = cur_key.take()
                            && !buf.is_empty()
                        {
                            runs.push(cell_style_to_text_run(
                                core::mem::take(&mut buf),
                                style,
                                link,
                            ));
                        }
                        cur_key = Some(key);
                    }
                    buf.push_str(&cell.symbol);
                }
                if let Some((style, link)) = cur_key
                    && !buf.is_empty()
                {
                    runs.push(cell_style_to_text_run(buf, style, link));
                }
            }
            lines.push(DocCodeLine::new(RichText { runs }));
        }
        Block::CodeBlock {
            title: None,
            caption: None,
            language: None,
            lines,
        }
    }
}

fn cell_style_to_text_run(text: String, style: CellStyle, link: Option<Link>) -> TextRun {
    let tone = if style.focus_border {
        Tone::Accent
    } else if style.dim && style.tone.is_none() {
        Tone::Muted
    } else {
        style.tone.unwrap_or(Tone::Default)
    };
    let bg = style.bg.and_then(|bg| match bg {
        CellBg::ControlSelected | CellBg::Focused => Some(TextFill::Selected),
        CellBg::SurfaceSubtle
        | CellBg::SurfaceRaised
        | CellBg::SurfaceOverlay
        | CellBg::ControlHighlight
        | CellBg::Scrim => Some(TextFill::Subtle),
        CellBg::ToneBg(t) | CellBg::ToneSolid(t) => Some(TextFill::Tone(t)),
        CellBg::DiffAdded | CellBg::DiffAddedEmphasis => Some(TextFill::DiffAdded),
        CellBg::DiffRemoved | CellBg::DiffRemovedEmphasis => Some(TextFill::DiffRemoved),
        CellBg::SurfaceCanvas | CellBg::SurfaceBase => None,
    });
    let mut run = TextRun {
        text,
        tone,
        syntax: style.syntax,
        bg,
        strong: style.bold,
        emphasis: style.italic,
        code: true,
        strikethrough: style.strikethrough,
        diff_mark: None,
        link,
    };
    if style.reverse && run.bg.is_none() {
        run.bg = Some(TextFill::Selected);
    }
    run
}
