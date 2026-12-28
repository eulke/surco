//! Pure terminal renderer for portable [`Document`]s and every [`Block`].
//!
//! Emits zero ANSI escape sequences; all output is a pure [`CellGrid`] painted
//! to ANSI/OSC 8 by `surco-tty::paint` or exported to plain text via [`render_plain`].

use surco_core::doc::{
    Axis, Badge, BadgeVariant, Block, ChartKind, ChartSpec, CodeLine, ColumnAlign, ColumnWidth,
    Document, KeyValueRow, ListItem, ProgressKind, SeriesTone, TableColumn, TableRow,
    format_chart_number, sanitize_value,
};
use surco_core::text::{CodeLineRole, HeadingLevel, RichText, WrapMode};
use surco_tokens::{Theme, Tone, TypeRole};

use crate::bars::render_bars_grid;
use crate::color::{CellBg, CellStyle, ColorDepth};
use crate::glyph::{
    GlyphSet, display_width, icon_glyph, sanitize_inline_text, truncate_graphemes, wrap_graphemes,
};
use crate::grid::{CellGrid, Rect};
use crate::meter::render_meter_grid;
use crate::text::{paint_rich_line, paint_text_node};

pub use crate::graph::render_graph;

const TABLE_COLLAPSE_WIDTH: u16 = 34;

/// Two words, about: cut to this, a sentence in a table still says what it is about.
const SENTENCE_COLUMN: usize = 12;

/// An ID or a state. One this short is what tells a row from the next, and says nothing once it is
/// cut.
const SHORT_COLUMN: usize = 6;

/// Two letters and the ellipsis: a column any narrower says nothing.
const LEAST_COLUMN: usize = 3;

/// Rendering parameters for [`render_document`].
#[derive(Debug, Clone, Copy)]
pub struct TermOptions<'a> {
    pub width: u16,
    pub theme: &'a Theme,
    pub color_depth: ColorDepth,
    pub glyphs: GlyphSet,
}

impl<'a> TermOptions<'a> {
    /// Creates terminal render options with default truecolor and Unicode glyphs.
    #[must_use]
    pub const fn new(width: u16, theme: &'a Theme) -> Self {
        Self {
            width,
            theme,
            color_depth: ColorDepth::Truecolor,
            glyphs: GlyphSet::Unicode,
        }
    }

    #[must_use]
    pub const fn color_depth(mut self, depth: ColorDepth) -> Self {
        self.color_depth = depth;
        self
    }

    #[must_use]
    pub const fn glyphs(mut self, glyphs: GlyphSet) -> Self {
        self.glyphs = glyphs;
        self
    }
}

/// Renders a portable [`Document`] at exact `opts.width` into a [`CellGrid`].
#[must_use]
pub fn render_document(doc: &Document, opts: &TermOptions<'_>) -> CellGrid {
    if opts.width == 0 {
        return CellGrid::new(0, 0);
    }

    let mut sections: Vec<CellGrid> = Vec::new();

    if let Some(title) = &doc.title {
        let hdr = render_heading_grid(
            Some(HeadingLevel::H1),
            &RichText::plain(title),
            doc.subtitle.as_ref(),
            opts.width,
            opts.glyphs,
        );
        if hdr.height() > 0 {
            sections.push(hdr);
        }
    } else if let Some(sub) = &doc.subtitle {
        let grid = render_paragraph_grid(
            sub,
            TypeRole::Caption,
            WrapMode::Wrap,
            opts.width,
            opts.glyphs,
        );
        if grid.height() > 0 {
            sections.push(grid);
        }
    }

    if !doc.metadata.is_empty() {
        let kv = render_key_value_grid(&doc.metadata, opts.width, opts.glyphs);
        if kv.height() > 0 {
            sections.push(kv);
        }
    }

    for block in &doc.blocks {
        let g = render_block(block, opts.width, opts);
        if g.height() > 0 {
            sections.push(g);
        }
    }

    stack_grids(opts.width, &sections, 1)
}

/// Exports a rendered [`CellGrid`] as escape-free plain text.
#[must_use]
pub fn render_plain(grid: &CellGrid) -> String {
    grid.to_plain_string()
}

pub(crate) fn stack_grids(width: u16, grids: &[CellGrid], gap: u16) -> CellGrid {
    if grids.is_empty() || width == 0 {
        return CellGrid::new(width, 0);
    }
    let mut total_h: usize = 0;
    for (idx, g) in grids.iter().enumerate() {
        if idx > 0 {
            total_h = total_h.saturating_add(usize::from(gap));
        }
        total_h = total_h.saturating_add(usize::from(g.height()));
    }
    let h = total_h.min(usize::from(u16::MAX)) as u16;
    let mut out = CellGrid::new(width, h);
    let mut y = 0u16;
    for (idx, g) in grids.iter().enumerate() {
        if idx > 0 {
            y = y.saturating_add(gap);
        }
        if y >= h {
            break;
        }
        out.composite_overlay((0, y), g, false);
        y = y.saturating_add(g.height());
    }
    out
}

fn render_block(block: &Block, width: u16, opts: &TermOptions<'_>) -> CellGrid {
    if width == 0 {
        return CellGrid::new(0, 0);
    }
    match block {
        Block::Empty => CellGrid::new(width, 0),
        Block::Section {
            level,
            title,
            subtitle,
            children,
        } => {
            let mut parts = Vec::with_capacity(children.len() + 1);
            parts.push(render_heading_grid(
                *level,
                title,
                subtitle.as_ref(),
                width,
                opts.glyphs,
            ));
            for child in children {
                let rendered = render_block(child, width, opts);
                if rendered.height() > 0 {
                    parts.push(rendered);
                }
            }
            stack_grids(width, &parts, 1)
        }
        Block::Paragraph {
            role,
            wrap,
            content,
        } => render_paragraph_grid(content, *role, *wrap, width, opts.glyphs),
        Block::List { ordered, items } => render_list_grid(*ordered, items, width, opts),
        Block::KeyValue { rows } => render_key_value_grid(rows, width, opts.glyphs),
        Block::Table {
            caption,
            columns,
            rows,
            empty,
        } => render_table_grid(
            caption.as_deref(),
            columns,
            rows,
            empty.as_deref(),
            width,
            opts.glyphs,
        ),
        Block::CodeBlock {
            title,
            caption,
            language,
            lines,
        } => render_code_block_grid(
            title.as_deref(),
            caption.as_deref(),
            language.as_deref(),
            lines,
            width,
            opts.glyphs,
        ),
        Block::Callout {
            tone,
            icon,
            title,
            body,
        } => render_callout_grid(*tone, *icon, title.as_ref(), body, width, opts),
        Block::BadgeRow { badges } => render_badge_row_grid(badges, width, opts.glyphs),
        Block::Progress { kind } => render_progress_grid(kind, width, opts.glyphs),
        Block::Meter(meter) => render_meter_grid(meter, width, opts.color_depth, opts.glyphs),
        Block::Bars(bars) => render_bars_grid(bars, width, opts.glyphs),
        Block::Divider { label } => render_divider_grid(label.as_deref(), width, opts.glyphs),
        Block::Disclosure {
            summary,
            open,
            body,
        } => render_disclosure_grid(summary, *open, body, width, opts),
        Block::Chart(spec) => render_chart_grid(spec, width, opts.glyphs),
        Block::Graph(spec) => render_graph(spec, width, opts.theme, opts.color_depth, opts.glyphs),
        Block::AtDepth { child, .. } => render_block(child, width, opts),
    }
}

fn role_style(role: TypeRole) -> CellStyle {
    match role {
        TypeRole::Title1 | TypeRole::Title2 | TypeRole::Title3 => {
            CellStyle::plain().tone(Tone::Strong).bold()
        }
        TypeRole::Label => CellStyle::plain().tone(Tone::Strong),
        TypeRole::Caption => CellStyle::plain().tone(Tone::Muted),
        TypeRole::Body | TypeRole::Code => CellStyle::plain(),
    }
}

fn render_heading_grid(
    level: Option<HeadingLevel>,
    title: &RichText,
    subtitle: Option<&RichText>,
    width: u16,
    glyphs: GlyphSet,
) -> CellGrid {
    let is_h1 = matches!(level, Some(HeadingLevel::H1));
    let mut rows = vec![render_paragraph_grid(
        title,
        TypeRole::Title1,
        WrapMode::Wrap,
        width,
        glyphs,
    )];
    if is_h1 {
        let mut rule = CellGrid::new(width, 1);
        let r = glyphs.h_line().repeat(usize::from(width));
        let _ = rule.write_str(0, 0, width, &r, CellStyle::plain().tone(Tone::Accent), None);
        rows.push(rule);
    }
    if let Some(sub) = subtitle
        && !sub.is_empty()
    {
        rows.push(render_paragraph_grid(
            sub,
            TypeRole::Caption,
            WrapMode::Wrap,
            width,
            glyphs,
        ));
    }
    stack_grids(width, &rows, 0)
}

pub(crate) fn render_paragraph_grid(
    content: &RichText,
    role: TypeRole,
    wrap: WrapMode,
    width: u16,
    glyphs: GlyphSet,
) -> CellGrid {
    if width == 0 {
        return CellGrid::new(0, 0);
    }
    let height = match wrap {
        WrapMode::Wrap => wrap_graphemes(&content.plain_text(), usize::from(width))
            .len()
            .clamp(1, usize::from(u16::MAX)) as u16,
        WrapMode::NoWrap | WrapMode::Truncate => 1,
    };
    let mut grid = CellGrid::new(width, height);
    paint_text_node(
        &mut grid,
        Rect::new(0, 0, width, height),
        content,
        wrap,
        role_style(role),
        glyphs,
    );
    grid
}

fn render_list_grid(
    ordered: bool,
    items: &[ListItem],
    width: u16,
    opts: &TermOptions<'_>,
) -> CellGrid {
    if items.is_empty() {
        return CellGrid::new(width, 0);
    }
    let mut parts = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let prefix = if let Some(checked) = item.checked {
            format!("{} ", opts.glyphs.checkbox(Some(checked)))
        } else if let Some(ic) = item.marker {
            format!("{} ", icon_glyph(ic, opts.glyphs))
        } else if ordered {
            format!("{}. ", idx + 1)
        } else {
            format!("{} ", opts.glyphs.bullet())
        };
        let prefix_w = display_width(&prefix).min(usize::from(width.saturating_sub(1))) as u16;
        let text_w = width.saturating_sub(prefix_w).max(1);
        let text_h = wrap_graphemes(&item.content.plain_text(), usize::from(text_w))
            .len()
            .clamp(1, usize::from(u16::MAX)) as u16;
        let mut row_grid = CellGrid::new(width, text_h);
        let marker_style = CellStyle::plain().tone(if item.tone == Tone::Default {
            Tone::Accent
        } else {
            item.tone
        });
        let _ = row_grid.write_str(0, 0, prefix_w, &prefix, marker_style, None);
        let body_style = CellStyle::plain().tone(item.tone);
        paint_text_node(
            &mut row_grid,
            Rect::new(prefix_w, 0, width.saturating_sub(prefix_w), text_h),
            &item.content,
            WrapMode::Wrap,
            body_style,
            opts.glyphs,
        );
        parts.push(row_grid);

        if !item.children.is_empty() {
            let indent = if width <= 4 { 1 } else { prefix_w.max(2) };
            let child_w = width.saturating_sub(indent).max(1);
            for child in &item.children {
                let cg = render_block(child, child_w, opts);
                if cg.height() > 0 {
                    let mut indented = CellGrid::new(width, cg.height());
                    indented.composite_overlay(
                        (indent.min(width.saturating_sub(1)), 0),
                        &cg,
                        false,
                    );
                    parts.push(indented);
                }
            }
        }
    }
    stack_grids(width, &parts, 0)
}

fn render_key_value_grid(rows: &[KeyValueRow], width: u16, glyphs: GlyphSet) -> CellGrid {
    if rows.is_empty() || width == 0 {
        return CellGrid::new(width, 0);
    }
    let key_w = rows
        .iter()
        .map(|r| display_width(&r.key))
        .max()
        .unwrap_or(1)
        .min(usize::from(width / 2).max(1)) as u16;

    let mut parts = Vec::with_capacity(rows.len());
    for row in rows {
        let mut val = row.value.clone();
        if let Some(hint) = &row.hint
            && !hint.is_empty()
        {
            val = val
                .push_plain(format!(" {} ", glyphs.em_dash()))
                .push_tone(Tone::Muted, hint.clone());
        }
        if width <= 8 {
            let line = RichText::new()
                .push_tone(Tone::Muted, format!("{}: ", row.key))
                .push_plain(val.plain_text());
            parts.push(render_paragraph_grid(
                &line,
                TypeRole::Body,
                WrapMode::Wrap,
                width,
                glyphs,
            ));
        } else {
            let val_x = key_w.saturating_add(2);
            let val_w = width.saturating_sub(val_x).max(1);
            let h = wrap_graphemes(&val.plain_text(), usize::from(val_w))
                .len()
                .clamp(1, usize::from(u16::MAX)) as u16;
            let mut g = CellGrid::new(width, h);
            let k_fit = truncate_graphemes(&row.key, usize::from(key_w), glyphs.ellipsis());
            let _ = g.write_str(
                0,
                0,
                key_w,
                &k_fit,
                CellStyle::plain().tone(Tone::Muted),
                None,
            );
            paint_text_node(
                &mut g,
                Rect::new(val_x, 0, val_w, h),
                &val,
                WrapMode::Wrap,
                CellStyle::plain().tone(row.tone),
                glyphs,
            );
            parts.push(g);
        }
    }
    stack_grids(width, &parts, 0)
}

fn render_table_grid(
    caption: Option<&str>,
    columns: &[TableColumn],
    rows: &[TableRow],
    empty: Option<&str>,
    width: u16,
    glyphs: GlyphSet,
) -> CellGrid {
    let mut parts = Vec::new();
    if let Some(cap) = caption
        && !cap.is_empty()
    {
        let mut g = CellGrid::new(width, 1);
        let fitted = truncate_graphemes(cap, usize::from(width), glyphs.ellipsis());
        let _ = g.write_str(
            0,
            0,
            width,
            &fitted,
            CellStyle::plain().tone(Tone::Muted),
            None,
        );
        parts.push(g);
    }

    if rows.is_empty() {
        let msg = empty.unwrap_or("No entries");
        let mut g = CellGrid::new(width, 1);
        let fitted = truncate_graphemes(msg, usize::from(width), glyphs.ellipsis());
        let _ = g.write_str(
            0,
            0,
            width,
            &fitted,
            CellStyle::plain().tone(Tone::Muted).italic(),
            None,
        );
        parts.push(g);
        return stack_grids(width, &parts, 0);
    }

    if columns.is_empty() {
        return stack_grids(width, &parts, 0);
    }

    // Narrow card collapse when > 2 columns cannot fit readably side-by-side.
    if columns.len() > 2 && width < TABLE_COLLAPSE_WIDTH {
        for (ri, row) in rows.iter().enumerate() {
            let mut kv_rows = Vec::with_capacity(columns.len());
            for (ci, col) in columns.iter().enumerate() {
                let val = row.cells.get(ci).cloned().unwrap_or_default();
                let mut kv = KeyValueRow::new(col.title.clone(), val);
                if let Some(t) = row.tone {
                    kv.tone = t;
                }
                kv_rows.push(kv);
            }
            parts.push(render_key_value_grid(&kv_rows, width, glyphs));
            if ri + 1 < rows.len() {
                parts.push(render_divider_grid(None, width, glyphs));
            }
        }
        return stack_grids(width, &parts, 0);
    }

    let col_widths = allocate_table_widths(columns, rows, width);
    let total_rows = (2 + rows.len()).min(usize::from(u16::MAX)) as u16;
    let mut grid = CellGrid::new(width, total_rows);

    // Header row.
    let mut x = 0u16;
    let hdr_style = CellStyle::plain().tone(Tone::Strong).bold();
    for (col, &cw) in columns.iter().zip(&col_widths) {
        if x >= width {
            break;
        }
        let avail = cw.min(width.saturating_sub(x));
        let fitted = truncate_graphemes(&col.title, usize::from(avail), glyphs.ellipsis());
        let aligned = align_str(&fitted, usize::from(avail), col.align);
        let _ = grid.write_str(x, 0, avail, &aligned, hdr_style, None);
        x = x.saturating_add(cw).saturating_add(2);
    }

    // Rule row.
    let rule = glyphs.h_line().repeat(usize::from(width));
    let _ = grid.write_str(
        0,
        1,
        width,
        &rule,
        CellStyle::plain().tone(Tone::Muted).dim(),
        None,
    );

    // Data rows.
    for (ri, row) in rows.iter().enumerate() {
        let y = (2 + ri).min(usize::from(u16::MAX)) as u16;
        if y >= grid.height() {
            break;
        }
        let base_style = row
            .tone
            .map_or_else(CellStyle::plain, |t| CellStyle::plain().tone(t));
        let mut cx = 0u16;
        for (ci, (col, &cw)) in columns.iter().zip(&col_widths).enumerate() {
            if cx >= width {
                break;
            }
            let avail = cw.min(width.saturating_sub(cx));
            if let Some(cell) = row.cells.get(ci) {
                let plain = cell.plain_text();
                let w = display_width(&plain);
                if matches!(col.align, ColumnAlign::Left) || w >= usize::from(avail) {
                    let _ =
                        paint_rich_line(&mut grid, cx, y, avail, cell, base_style, true, glyphs);
                } else {
                    let pad = match col.align {
                        ColumnAlign::Right => usize::from(avail) - w,
                        ColumnAlign::Center => (usize::from(avail) - w) / 2,
                        ColumnAlign::Left => 0,
                    };
                    let start = cx.saturating_add(pad.min(usize::from(u16::MAX)) as u16);
                    let _ = paint_rich_line(
                        &mut grid,
                        start,
                        y,
                        avail.saturating_sub(pad as u16),
                        cell,
                        base_style,
                        true,
                        glyphs,
                    );
                }
            }
            cx = cx.saturating_add(cw).saturating_add(2);
        }
    }

    parts.push(grid);
    stack_grids(width, &parts, 0)
}

/// Takes `over` cells from the columns of a table that does not fit, from what says the least to
/// what says the most. `cells` is how wide the widest cell of each column is.
fn narrow(widths: &mut [usize], columns: &[TableColumn], cells: &[usize], over: usize) {
    let is_text = |ci: usize| columns[ci].width != ColumnWidth::Shrink;
    let sentence = |ci: usize, w: usize| match is_text(ci) {
        true => w.saturating_sub(SENTENCE_COLUMN),
        false => 0,
    };
    let heading = |ci: usize, w: usize| w.saturating_sub(cells[ci].max(LEAST_COLUMN));
    let text = |ci: usize, w: usize| match is_text(ci) && cells[ci] > SHORT_COLUMN {
        true => w.saturating_sub(LEAST_COLUMN),
        false => 0,
    };
    let figure_or_id = |_: usize, w: usize| w.saturating_sub(1);
    // How many cells a column can give, in the order they are asked for.
    let order: [&dyn Fn(usize, usize) -> usize; 4] = [&sentence, &heading, &text, &figure_or_id];

    for _ in 0..over {
        let gives = order.iter().find_map(|can_give| {
            let columns = widths.iter().enumerate();
            let (ci, most) = columns
                .map(|(ci, &w)| (ci, can_give(ci, w)))
                .max_by_key(|&(_, cells)| cells)?;
            (most > 0).then_some(ci)
        });
        let Some(ci) = gives else {
            return;
        };
        widths[ci] -= 1;
    }
}

fn allocate_table_widths(columns: &[TableColumn], rows: &[TableRow], width: u16) -> Vec<u16> {
    let n = columns.len();
    if n == 0 {
        return Vec::new();
    }
    let gutters = (n.saturating_sub(1) * 2).min(usize::from(width));
    let budget = usize::from(width).saturating_sub(gutters).max(n);

    let cells: Vec<usize> = (0..n)
        .map(|ci| {
            let cells = rows.iter().filter_map(|row| row.cells.get(ci));
            let widths = cells.map(|cell| display_width(&cell.plain_text()));
            widths.max().unwrap_or(0)
        })
        .collect();
    let mut natural: Vec<usize> = columns
        .iter()
        .zip(&cells)
        .map(|(col, &cells)| match col.width {
            ColumnWidth::Percent(p) => ((budget * usize::from(p.min(100))) / 100).max(1),
            ColumnWidth::Shrink | ColumnWidth::Auto | ColumnWidth::Grow(_) => {
                display_width(&col.title).max(cells).max(1)
            }
        })
        .collect();

    let total: usize = natural.iter().sum();
    if total > budget {
        narrow(&mut natural, columns, &cells, total - budget);
    } else if total < budget {
        // Distribute spare width to `Grow` columns if any exist.
        let grow_total: usize = columns
            .iter()
            .map(|c| match c.width {
                ColumnWidth::Grow(w) => usize::from(w.max(1)),
                _ => 0,
            })
            .sum();
        let spare = budget - total;
        for (ci, col) in columns.iter().enumerate() {
            if let ColumnWidth::Grow(w) = col.width
                && let Some(share) = (spare * usize::from(w.max(1))).checked_div(grow_total)
            {
                natural[ci] += share;
            }
        }
    }

    natural
        .into_iter()
        .map(|w| w.min(usize::from(u16::MAX)) as u16)
        .collect()
}

fn align_str(text: &str, width: usize, align: ColumnAlign) -> String {
    let w = display_width(text);
    if w >= width {
        return text.to_string();
    }
    let pad = width - w;
    match align {
        ColumnAlign::Left => format!("{text}{}", " ".repeat(pad)),
        ColumnAlign::Right => format!("{}{text}", " ".repeat(pad)),
        ColumnAlign::Center => {
            let left = pad / 2;
            format!("{}{text}{}", " ".repeat(left), " ".repeat(pad - left))
        }
    }
}

fn render_code_block_grid(
    title: Option<&str>,
    caption: Option<&str>,
    language: Option<&str>,
    lines: &[CodeLine],
    width: u16,
    glyphs: GlyphSet,
) -> CellGrid {
    let has_dual = lines.iter().any(|l| l.base.is_some() || l.head.is_some());
    let has_single = !has_dual && lines.iter().any(|l| l.number.is_some());
    let num_digits = if has_dual {
        lines
            .iter()
            .flat_map(|l| [l.base, l.head])
            .flatten()
            .max()
            .map_or(1, |m| m.to_string().len())
    } else if has_single {
        lines
            .iter()
            .filter_map(|l| l.number)
            .max()
            .map_or(1, |m| m.to_string().len())
    } else {
        0
    };

    let mut parts = Vec::new();
    if title.is_some() || language.is_some() {
        let mut hdr = CellGrid::filled(width, 1, CellStyle::plain().bg(CellBg::SurfaceSubtle));
        let label = match (title, language) {
            (Some(t), Some(l)) => format!("{t} ({l})"),
            (Some(t), None) => t.to_string(),
            (None, Some(l)) => l.to_string(),
            (None, None) => String::new(),
        };
        let fitted = truncate_graphemes(&label, usize::from(width), glyphs.ellipsis());
        let _ = hdr.write_str(
            0,
            0,
            width,
            &fitted,
            CellStyle::plain()
                .bg(CellBg::SurfaceSubtle)
                .tone(Tone::Muted)
                .bold(),
            None,
        );
        parts.push(hdr);
    }

    let gutter_w: u16 = if has_dual {
        (num_digits * 2 + 4).min(usize::from(width.saturating_sub(2))) as u16
    } else if has_single {
        (num_digits + 3).min(usize::from(width.saturating_sub(2))) as u16
    } else if lines
        .iter()
        .any(|l| l.role != CodeLineRole::Context || l.marked)
    {
        2.min(width.saturating_sub(1))
    } else {
        0
    };
    let code_w = width.saturating_sub(gutter_w).max(1);

    for cl in lines {
        let (row_bg, marker_sym, marker_tone) = match cl.role {
            CodeLineRole::Added => (CellBg::DiffAdded, "+", Tone::Success),
            CodeLineRole::Removed => (CellBg::DiffRemoved, "-", Tone::Danger),
            CodeLineRole::Folded => (CellBg::SurfaceSubtle, glyphs.ellipsis(), Tone::Muted),
            CodeLineRole::Context => (
                if cl.marked {
                    CellBg::ControlHighlight
                } else {
                    CellBg::SurfaceSubtle
                },
                if cl.marked { ">" } else { " " },
                if cl.marked { Tone::Accent } else { Tone::Muted },
            ),
        };
        let base_style = CellStyle::plain().bg(row_bg);
        let mut line_grid = CellGrid::filled(width, 1, base_style);
        if gutter_w > 0 {
            let gutter_str = if has_dual {
                let b = cl
                    .base
                    .map_or_else(|| " ".repeat(num_digits), |n| format!("{n:>num_digits$}"));
                let h = cl
                    .head
                    .map_or_else(|| " ".repeat(num_digits), |n| format!("{n:>num_digits$}"));
                format!("{b} {h} {marker_sym} ")
            } else if has_single {
                let n = cl
                    .number
                    .map_or_else(|| " ".repeat(num_digits), |n| format!("{n:>num_digits$}"));
                format!("{n} {marker_sym} ")
            } else {
                format!("{marker_sym} ")
            };
            let _ = line_grid.write_str(
                0,
                0,
                gutter_w,
                &gutter_str,
                base_style.tone(marker_tone),
                None,
            );
        }
        let _ = paint_rich_line(
            &mut line_grid,
            gutter_w,
            0,
            code_w,
            &cl.line,
            base_style,
            true,
            glyphs,
        );
        parts.push(line_grid);

        if let Some(note) = &cl.note
            && !note.is_empty()
        {
            let indent = gutter_w.min(width.saturating_sub(1));
            let nw = width.saturating_sub(indent).max(1);
            let mut ng = CellGrid::new(width, 1);
            let _ = paint_rich_line(
                &mut ng,
                indent,
                0,
                nw,
                note,
                CellStyle::plain().tone(Tone::Info).italic(),
                true,
                glyphs,
            );
            parts.push(ng);
        }
    }

    if let Some(cap) = caption
        && !cap.is_empty()
    {
        let mut cg = CellGrid::new(width, 1);
        let fitted = truncate_graphemes(cap, usize::from(width), glyphs.ellipsis());
        let _ = cg.write_str(
            0,
            0,
            width,
            &fitted,
            CellStyle::plain().tone(Tone::Muted),
            None,
        );
        parts.push(cg);
    }

    stack_grids(width, &parts, 0)
}

fn render_callout_grid(
    tone: Tone,
    icon: Option<surco_core::IconKind>,
    title: Option<&RichText>,
    body: &[Block],
    width: u16,
    opts: &TermOptions<'_>,
) -> CellGrid {
    // Relax horizontal padding on narrow widths (`<= 4` cols) so inner width never collapses to 0.
    let (bar_x, inner_x) = if width <= 4 {
        (0u16, 1u16.min(width.saturating_sub(1)))
    } else {
        (0u16, 2u16)
    };
    let inner_w = width.saturating_sub(inner_x).max(1);

    let has_title = title.is_some_and(|t| !t.is_empty());
    let mut inner_parts = Vec::new();
    if let Some(t) = title
        && !t.is_empty()
    {
        let mut prefixed = RichText::new();
        if let Some(ic) = icon {
            prefixed = prefixed.push_tone(tone, format!("{} ", icon_glyph(ic, opts.glyphs)));
        }
        for run in &t.runs {
            let mut r = run.clone();
            if r.tone == Tone::Default {
                r.tone = tone;
            }
            r.strong = true;
            prefixed.runs.push(r);
        }
        inner_parts.push(render_paragraph_grid(
            &prefixed,
            TypeRole::Label,
            WrapMode::Wrap,
            inner_w,
            opts.glyphs,
        ));
    }

    let leading_icon = !has_title && icon.is_some() && inner_w > 3;
    let body_w = if leading_icon { inner_w - 2 } else { inner_w };
    for b in body {
        let g = render_block(b, body_w, opts);
        if g.height() > 0 {
            inner_parts.push(g);
        }
    }

    let stack_w = if leading_icon { body_w } else { inner_w };
    let mut stacked = stack_grids(stack_w, &inner_parts, 0);
    let h = stacked.height().max(1);
    let bg_style = CellStyle::plain().bg(CellBg::ToneBg(tone));
    // Preserve callout tint across body cells that did not specify an explicit background.
    stacked.apply_fallback_bg(CellBg::ToneBg(tone));
    let mut out = CellGrid::filled(width, h, bg_style);
    for y in 0..h {
        let _ = out.put_grapheme(
            bar_x,
            y,
            opts.glyphs.thick_v_bar(),
            bg_style.tone(tone).bold(),
            None,
        );
    }
    let body_x = if leading_icon && let Some(ic) = icon {
        let _ = out.write_str(
            inner_x,
            0,
            2,
            icon_glyph(ic, opts.glyphs),
            bg_style.tone(tone).bold(),
            None,
        );
        inner_x + 2
    } else {
        inner_x
    };
    out.composite_overlay((body_x, 0), &stacked, false);
    out
}

fn render_badge_row_grid(badges: &[Badge], width: u16, glyphs: GlyphSet) -> CellGrid {
    if badges.is_empty() || width == 0 {
        return CellGrid::new(width, 0);
    }
    let mut rows: Vec<Vec<(String, CellStyle)>> = vec![Vec::new()];
    let mut cur_w = 0usize;
    let max_w = usize::from(width);

    for b in badges {
        let label = match b.icon {
            Some(ic) => format!(
                "[{} {}]",
                icon_glyph(ic, glyphs),
                sanitize_inline_text(&b.label)
            ),
            None => format!("[{}]", sanitize_inline_text(&b.label)),
        };
        let style = match b.variant {
            BadgeVariant::Solid => CellStyle::plain()
                .bg(CellBg::ToneSolid(b.tone))
                .inverse_ink()
                .bold(),
            BadgeVariant::Soft => CellStyle::plain()
                .bg(CellBg::ToneBg(b.tone))
                .tone(b.tone)
                .bold(),
            BadgeVariant::Outline => CellStyle::plain().tone(b.tone),
        };
        let bw = display_width(&label);
        let sep = usize::from(cur_w > 0);
        if cur_w > 0 && cur_w + sep + bw > max_w {
            rows.push(Vec::new());
            cur_w = 0;
        }
        if let Some(last) = rows.last_mut() {
            last.push((label, style));
            cur_w += usize::from(cur_w > 0) + bw;
        }
    }

    let h = rows.len().min(usize::from(u16::MAX)) as u16;
    let mut grid = CellGrid::new(width, h);
    for (y, row) in rows.iter().enumerate() {
        let mut x = 0u16;
        for (idx, (text, style)) in row.iter().enumerate() {
            if idx > 0 {
                x = x.saturating_add(1);
            }
            if x >= width {
                break;
            }
            let rem = width.saturating_sub(x);
            let fitted = truncate_graphemes(text, usize::from(rem), glyphs.ellipsis());
            let written = grid.write_str(x, y as u16, rem, &fitted, *style, None);
            x = x.saturating_add(written);
        }
    }
    grid
}

fn render_progress_grid(kind: &ProgressKind, width: u16, glyphs: GlyphSet) -> CellGrid {
    match kind {
        ProgressKind::Bar { value, label, tone } => {
            let mut grid = CellGrid::new(width, 1);
            let suffix = match value {
                Some(v) if v.is_finite() => {
                    format!(" {:>3}%", (v.clamp(0.0, 1.0) * 100.0).round() as u32)
                }
                _ => format!(" {}", glyphs.ellipsis()),
            };
            let prefix = if label.is_empty() {
                String::new()
            } else {
                format!("{} ", sanitize_inline_text(label))
            };
            let pre_w = display_width(&prefix).min(usize::from(width / 2)) as u16;
            let suf_w = display_width(&suffix).min(usize::from(width.saturating_sub(pre_w))) as u16;
            let bar_w = width.saturating_sub(pre_w + suf_w);
            if pre_w > 0 {
                let fit = truncate_graphemes(&prefix, usize::from(pre_w), glyphs.ellipsis());
                let _ = grid.write_str(
                    0,
                    0,
                    pre_w,
                    &fit,
                    CellStyle::plain().tone(Tone::Strong),
                    None,
                );
            }
            if bar_w > 0 {
                let filled = match value {
                    Some(v) if v.is_finite() => {
                        (v.clamp(0.0, 1.0) * f32::from(bar_w)).round() as u16
                    }
                    _ => bar_w / 3,
                }
                .min(bar_w);
                let fill_s = glyphs.bar_filled().repeat(usize::from(filled));
                let empty_s = glyphs.bar_empty().repeat(usize::from(bar_w - filled));
                let _ = grid.write_str(
                    pre_w,
                    0,
                    filled,
                    &fill_s,
                    CellStyle::plain().tone(*tone),
                    None,
                );
                let _ = grid.write_str(
                    pre_w + filled,
                    0,
                    bar_w - filled,
                    &empty_s,
                    CellStyle::plain().tone(Tone::Muted).dim(),
                    None,
                );
            }
            if suf_w > 0 {
                let _ = grid.write_str(
                    pre_w + bar_w,
                    0,
                    suf_w,
                    &suffix,
                    CellStyle::plain().tone(Tone::Muted),
                    None,
                );
            }
            grid
        }
        ProgressKind::Segmented {
            label,
            denominator,
            segments,
            show_legend,
        } => {
            let rows = if *show_legend { 2 } else { 1 };
            let mut grid = CellGrid::new(width, rows);
            let prefix = if label.is_empty() {
                String::new()
            } else {
                format!("{} ", sanitize_inline_text(label))
            };
            let pre_w = display_width(&prefix).min(usize::from(width / 2)) as u16;
            if pre_w > 0 {
                let fit = truncate_graphemes(&prefix, usize::from(pre_w), glyphs.ellipsis());
                let _ = grid.write_str(
                    0,
                    0,
                    pre_w,
                    &fit,
                    CellStyle::plain().tone(Tone::Strong),
                    None,
                );
            }
            let bar_w = width.saturating_sub(pre_w);
            let denom = (*denominator)
                .max(
                    segments
                        .iter()
                        .fold(0u64, |acc, s| acc.saturating_add(s.count)),
                )
                .max(1);
            let mut x = pre_w;
            for seg in segments {
                let rem = width.saturating_sub(x);
                if rem == 0 {
                    break;
                }
                let share = (((u128::from(seg.count) * u128::from(bar_w)) + u128::from(denom) / 2)
                    / u128::from(denom))
                .min(u128::from(rem)) as u16;
                if share > 0 {
                    let s = glyphs.bar_filled().repeat(usize::from(share));
                    let _ =
                        grid.write_str(x, 0, share, &s, CellStyle::plain().tone(seg.tone), None);
                    x = x.saturating_add(share);
                }
            }
            if x < width {
                let rem = width - x;
                let s = glyphs.bar_empty().repeat(usize::from(rem));
                let _ = grid.write_str(
                    x,
                    0,
                    rem,
                    &s,
                    CellStyle::plain().tone(Tone::Muted).dim(),
                    None,
                );
            }
            if *show_legend {
                let mut lx = 0u16;
                for (idx, seg) in segments.iter().enumerate() {
                    if idx > 0 {
                        lx = lx.saturating_add(2);
                    }
                    if lx >= width {
                        break;
                    }
                    let txt = format!(
                        "{} {} {}",
                        glyphs.bullet(),
                        sanitize_inline_text(&seg.label),
                        seg.count
                    );
                    let rem = width.saturating_sub(lx);
                    let fit = truncate_graphemes(&txt, usize::from(rem), glyphs.ellipsis());
                    let w =
                        grid.write_str(lx, 1, rem, &fit, CellStyle::plain().tone(seg.tone), None);
                    lx = lx.saturating_add(w);
                }
            }
            grid
        }
    }
}

fn render_divider_grid(label: Option<&str>, width: u16, glyphs: GlyphSet) -> CellGrid {
    let mut grid = CellGrid::new(width, 1);
    let style = CellStyle::plain().tone(Tone::Muted).dim();
    let Some(raw) = label.filter(|s| !s.is_empty()) else {
        let r = glyphs.h_line().repeat(usize::from(width));
        let _ = grid.write_str(0, 0, width, &r, style, None);
        return grid;
    };
    let clean = format!(" {} ", sanitize_inline_text(raw));
    let lw = display_width(&clean);
    if lw >= usize::from(width) {
        let fit = truncate_graphemes(raw, usize::from(width), glyphs.ellipsis());
        let _ = grid.write_str(
            0,
            0,
            width,
            &fit,
            CellStyle::plain().tone(Tone::Muted),
            None,
        );
        return grid;
    }
    let rem = usize::from(width) - lw;
    let left = rem / 2;
    let right = rem - left;
    let full = format!(
        "{}{}{}",
        glyphs.h_line().repeat(left),
        clean,
        glyphs.h_line().repeat(right)
    );
    let _ = grid.write_str(
        0,
        0,
        width,
        &full,
        CellStyle::plain().tone(Tone::Muted),
        None,
    );
    grid
}

fn render_disclosure_grid(
    summary: &RichText,
    open: bool,
    body: &[Block],
    width: u16,
    opts: &TermOptions<'_>,
) -> CellGrid {
    let icon = if open {
        opts.glyphs.disclosure_open()
    } else {
        opts.glyphs.disclosure_closed()
    };
    let mut header_rt = RichText::new().push_tone(Tone::Accent, format!("{icon} "));
    header_rt.runs.extend(summary.runs.iter().cloned());
    let mut parts = vec![render_paragraph_grid(
        &header_rt,
        TypeRole::Label,
        WrapMode::Wrap,
        width,
        opts.glyphs,
    )];
    if open && !body.is_empty() {
        let indent = if width <= 4 { 1 } else { 2 };
        let inner_w = width.saturating_sub(indent).max(1);
        for b in body {
            let g = render_block(b, inner_w, opts);
            if g.height() > 0 {
                let mut indented = CellGrid::new(width, g.height());
                indented.composite_overlay((indent.min(width.saturating_sub(1)), 0), &g, false);
                parts.push(indented);
            }
        }
    }
    stack_grids(width, &parts, 0)
}

fn render_chart_grid(spec: &ChartSpec, width: u16, glyphs: GlyphSet) -> CellGrid {
    let mut parts = Vec::new();
    if let Some(title) = &spec.title {
        let mut g = CellGrid::new(width, 1);
        let fit = truncate_graphemes(title, usize::from(width), glyphs.ellipsis());
        let _ = g.write_str(
            0,
            0,
            width,
            &fit,
            CellStyle::plain().tone(Tone::Strong).bold(),
            None,
        );
        parts.push(g);
    }
    if let Some(sub) = &spec.subtitle {
        let mut g = CellGrid::new(width, 1);
        let fit = truncate_graphemes(sub, usize::from(width), glyphs.ellipsis());
        let _ = g.write_str(
            0,
            0,
            width,
            &fit,
            CellStyle::plain().tone(Tone::Muted),
            None,
        );
        parts.push(g);
    }

    let Some((lo, hi)) = spec.value_domain() else {
        let msg = spec.empty_label.as_deref().unwrap_or("No data");
        let mut g = CellGrid::new(width, 1);
        let fit = truncate_graphemes(msg, usize::from(width), glyphs.ellipsis());
        let _ = g.write_str(
            0,
            0,
            width,
            &fit,
            CellStyle::plain().tone(Tone::Muted).italic(),
            None,
        );
        parts.push(g);
        return stack_grids(width, &parts, 0);
    };

    let unit = spec
        .y_axis
        .unit
        .as_deref()
        .filter(|u| !u.is_empty())
        .map(|u| format!(" {u}"))
        .unwrap_or_default();

    match spec.kind {
        ChartKind::Sparkline { .. } => {
            if let Some(series) = spec.series.first() {
                let sparks = match glyphs {
                    GlyphSet::Unicode => ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"],
                    GlyphSet::Ascii => [".", ".", "-", "-", "=", "=", "#", "#"],
                };
                let tone = series_tone_to_tone(series.tone);
                let mut g = CellGrid::new(width, 1);
                let mut x = 0u16;
                let span = (hi - lo).max(1e-9);
                for pt in &series.points {
                    if x >= width {
                        break;
                    }
                    let sym = match sanitize_value(pt.value) {
                        Some(v) => {
                            let idx = (((v - lo) / span).clamp(0.0, 1.0) * 7.0).round() as usize;
                            sparks[idx.min(7)]
                        }
                        None => " ",
                    };
                    let used = g.put_grapheme(x, 0, sym, CellStyle::plain().tone(tone), None);
                    x = x.saturating_add(used.max(1));
                }
                parts.push(g);
            }
        }
        ChartKind::Bar {
            orientation: Axis::Horizontal,
            ..
        }
        | ChartKind::Bar { .. }
        | ChartKind::Histogram { .. }
        | ChartKind::Line { .. }
        | ChartKind::Area { .. } => {
            let max_pts = spec
                .series
                .iter()
                .map(|s| s.points.len())
                .max()
                .unwrap_or(0);
            let label_w = spec
                .series
                .iter()
                .flat_map(|s| s.points.iter())
                .map(|p| display_width(&p.x_label))
                .max()
                .unwrap_or(1)
                .min(usize::from(width / 3).max(1)) as u16;
            let span = (hi - lo).max(1e-9);

            for series in &spec.series {
                if spec.series.len() > 1 && spec.show_legend {
                    let mut lg = CellGrid::new(width, 1);
                    let fit =
                        truncate_graphemes(&series.label, usize::from(width), glyphs.ellipsis());
                    let _ = lg.write_str(
                        0,
                        0,
                        width,
                        &fit,
                        CellStyle::plain()
                            .tone(series_tone_to_tone(series.tone))
                            .bold(),
                        None,
                    );
                    parts.push(lg);
                }
                let tone = series_tone_to_tone(series.tone);
                for pi in 0..max_pts {
                    let Some(pt) = series.points.get(pi) else {
                        continue;
                    };
                    let mut rg = CellGrid::new(width, 1);
                    let lbl =
                        truncate_graphemes(&pt.x_label, usize::from(label_w), glyphs.ellipsis());
                    let _ = rg.write_str(
                        0,
                        0,
                        label_w,
                        &lbl,
                        CellStyle::plain().tone(Tone::Muted),
                        None,
                    );
                    let val_str = match sanitize_value(pt.value) {
                        Some(v) => format!(" {}{unit}", format_chart_number(v)),
                        None => format!(" {}", glyphs.em_dash()),
                    };
                    let val_w = display_width(&val_str)
                        .min(usize::from(width.saturating_sub(label_w + 1)))
                        as u16;
                    let bar_x = label_w.saturating_add(1);
                    let bar_w = width.saturating_sub(bar_x + val_w);
                    if let Some(v) = sanitize_value(pt.value)
                        && bar_w > 0
                    {
                        let frac = ((v - lo) / span).clamp(0.0, 1.0);
                        let filled = (frac * f64::from(bar_w)).round() as u16;
                        let filled = filled.min(bar_w);
                        let bar = glyphs.bar_filled().repeat(usize::from(filled));
                        let _ = rg.write_str(
                            bar_x,
                            0,
                            filled,
                            &bar,
                            CellStyle::plain().tone(tone),
                            None,
                        );
                    }
                    if val_w > 0 {
                        let vx = bar_x.saturating_add(bar_w);
                        let fit =
                            truncate_graphemes(&val_str, usize::from(val_w), glyphs.ellipsis());
                        let _ = rg.write_str(vx, 0, val_w, &fit, CellStyle::plain(), None);
                    }
                    parts.push(rg);
                }
            }
        }
    }

    stack_grids(width, &parts, 0)
}

const fn series_tone_to_tone(tone: SeriesTone) -> Tone {
    match tone {
        SeriesTone::Semantic(t) => t,
        SeriesTone::Palette(idx) => match idx % 5 {
            0 => Tone::Accent,
            1 => Tone::Success,
            2 => Tone::Warning,
            3 => Tone::Danger,
            _ => Tone::Info,
        },
    }
}
