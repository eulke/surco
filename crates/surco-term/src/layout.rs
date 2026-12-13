//! 2-pass vertical flex height solver, hardware caret tracker, [`HitMap`],
//! [`FocusOrder`], 1/2/3-pane [`Shell`] layout, and wide-grapheme-safe stacked
//! [`Layer`] compositing.

use std::collections::BTreeMap;

use surco_core::v1::{
    Axis, CardSurface, Flex, GridColumns, IconKind, InputKind, Justify, Layer, LayerKind,
    LayerSize, Measure, Node, NodeId, Pane, PaneWidth, ProgressKind, ScrollAnchor, SelectMode,
    SheetEdge, Shell, TrackSize, ViewportClass,
};
use surco_tokens::v2::{Space, Tone, TypeRole};

use crate::color::{CellBg, CellStyle};
use crate::glyph::{GlyphSet, display_width, icon_glyph, sanitize_inline_text, truncate_graphemes};
use crate::grid::{CellGrid, Rect};
use crate::widgets::{
    TABLE_CARD_COLLAPSE_WIDTH, count_tree_rows, flatten_node_inline, measure_chart_height,
    measure_flow_height, measure_menu_height, measure_text_height, paint_badge, paint_button,
    paint_chart, paint_code_block, paint_data_table, paint_flow, paint_list, paint_menu,
    paint_progress, paint_select, paint_text_input, paint_text_node, paint_toggle, paint_tree,
};

/// Upper bound on temporary virtual grid height allocated when slicing a
/// scrolled [`Node::ScrollArea`] so huge documents never exhaust memory.
const MAX_SCROLL_AREA_SLICE_ROWS: usize = 4096;

/// Active pane focus when a 3-pane [`Shell`] collapses on `Compact`/`Medium` viewports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ActivePane {
    #[default]
    Primary,
    Left,
    Right,
}

/// Hardware cursor position inside a focused [`Node::TextInput`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CaretState {
    pub col: u16,
    pub row: u16,
    /// When `true`, terminal hosts emitting DECSCUSR show a steady bar cursor (`CSI 6 SP q`).
    pub bar: bool,
}

/// Painted scrollbar geometry for a scrollable container (`ScrollArea`, `List`, `DataTable`, `CodeBlock`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrollbarMetrics {
    pub id: NodeId,
    pub rect: Rect,
    pub total_rows: usize,
    pub visible_rows: usize,
    pub offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HitEntry {
    id: NodeId,
    rect: Rect,
    layer_depth: usize,
}

/// Paint-ordered interactive hit-testing map respecting modal layer occlusion.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HitMap {
    entries: Vec<HitEntry>,
    modal_layer_depth: Option<usize>,
}

impl HitMap {
    /// Creates an empty [`HitMap`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn push(&mut self, id: NodeId, rect: Rect, layer_depth: usize) {
        if !rect.is_empty() {
            self.entries.push(HitEntry {
                id,
                rect,
                layer_depth,
            });
        }
    }

    /// Resolves the topmost interactive [`NodeId`] at terminal cell `(col, row)`.
    ///
    /// When a blocking modal layer (`Dialog`, `Confirm`, `Sheet`) is active,
    /// background entries below `modal_layer_depth` are occluded cleanly.
    #[must_use]
    pub fn hit_test(&self, col: u16, row: u16) -> Option<&NodeId> {
        let min_depth = self.modal_layer_depth.unwrap_or(0);
        self.entries
            .iter()
            .rev()
            .find(|e| e.layer_depth >= min_depth && e.rect.contains(col, row))
            .map(|e| &e.id)
    }

    /// Returns the most recently painted [`Rect`] for `id`, if present.
    #[must_use]
    pub fn rect_of(&self, id: &NodeId) -> Option<Rect> {
        self.entries
            .iter()
            .rev()
            .find(|e| &e.id == id)
            .map(|e| e.rect)
    }

    /// Returns the number of recorded hit regions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no hit regions were recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Iterates over all `(NodeId, Rect)` entries in paint order.
    pub fn iter(&self) -> impl Iterator<Item = (&NodeId, Rect)> {
        self.entries.iter().map(|e| (&e.id, e.rect))
    }
}

/// Ordered sequence of keyboard-focusable [`NodeId`]s for `Tab`/`Shift+Tab` cycling.
///
/// When a blocking modal layer is open, `FocusOrder` traps focus to controls
/// inside that topmost modal layer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FocusOrder {
    ids: Vec<NodeId>,
}

impl FocusOrder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn push_unique(&mut self, id: NodeId) {
        if !self.ids.contains(&id) {
            self.ids.push(id);
        }
    }

    /// Ordered slice of focusable [`NodeId`]s.
    #[must_use]
    pub fn ids(&self) -> &[NodeId] {
        &self.ids
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Returns the next focusable [`NodeId`] after `current` (wrapping cleanly).
    #[must_use]
    pub fn next_after(&self, current: Option<&NodeId>) -> Option<&NodeId> {
        if self.ids.is_empty() {
            return None;
        }
        match current.and_then(|c| self.ids.iter().position(|id| id == c)) {
            Some(idx) => Some(&self.ids[(idx + 1) % self.ids.len()]),
            None => self.ids.first(),
        }
    }

    /// Returns the previous focusable [`NodeId`] before `current` (wrapping cleanly).
    #[must_use]
    pub fn prev_before(&self, current: Option<&NodeId>) -> Option<&NodeId> {
        if self.ids.is_empty() {
            return None;
        }
        match current.and_then(|c| self.ids.iter().position(|id| id == c)) {
            Some(idx) => Some(&self.ids[(idx + self.ids.len() - 1) % self.ids.len()]),
            None => self.ids.last(),
        }
    }
}

/// Pure, zero-IO render options controlling terminal viewport bounds and state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderOptions {
    pub width: u16,
    pub height: u16,
    pub glyphs: GlyphSet,
    pub focus: Option<NodeId>,
    pub active_pane: ActivePane,
    pub scroll_offsets: BTreeMap<NodeId, usize>,
    pub key_style: surco_core::v1::KeyLabelStyle,
}

impl RenderOptions {
    /// Creates options for an exact `width × height` terminal viewport.
    #[must_use]
    pub fn new(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            glyphs: GlyphSet::Unicode,
            focus: None,
            active_pane: ActivePane::Primary,
            scroll_offsets: BTreeMap::new(),
            key_style: surco_core::v1::KeyLabelStyle::Standard,
        }
    }

    #[must_use]
    pub const fn glyphs(mut self, glyphs: GlyphSet) -> Self {
        self.glyphs = glyphs;
        self
    }

    #[must_use]
    pub fn focus(mut self, focus: Option<NodeId>) -> Self {
        self.focus = focus;
        self
    }

    #[must_use]
    pub const fn active_pane(mut self, pane: ActivePane) -> Self {
        self.active_pane = pane;
        self
    }

    #[must_use]
    pub fn scroll_offset(mut self, id: NodeId, row: usize) -> Self {
        self.scroll_offsets.insert(id, row);
        self
    }

    #[must_use]
    pub const fn key_style(mut self, style: surco_core::v1::KeyLabelStyle) -> Self {
        self.key_style = style;
        self
    }
}

/// Complete bounded terminal frame output from [`render_node`] or [`render_shell`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderResult {
    pub grid: CellGrid,
    pub hit_map: HitMap,
    pub focus_order: FocusOrder,
    pub caret: Option<CaretState>,
    pub scrollbars: Vec<ScrollbarMetrics>,
}

/// Internal paint context threaded through Pass 2 painters.
pub(crate) struct PaintCtx<'a> {
    pub grid: &'a mut CellGrid,
    pub hit_map: &'a mut HitMap,
    pub focus_order: &'a mut FocusOrder,
    pub caret: &'a mut Option<CaretState>,
    pub scrollbars: &'a mut Vec<ScrollbarMetrics>,
    pub glyphs: GlyphSet,
    pub key_style: surco_core::v1::KeyLabelStyle,
    pub focus: Option<&'a NodeId>,
    pub scroll_offsets: &'a BTreeMap<NodeId, usize>,
    pub layer_depth: usize,
    pub origin_offset: (u16, u16),
}

impl PaintCtx<'_> {
    pub(crate) fn is_focused(&self, id: &NodeId) -> bool {
        self.focus == Some(id)
    }

    pub(crate) fn scroll_offset(&self, id: &NodeId) -> usize {
        self.scroll_offsets.get(id).copied().unwrap_or(0)
    }

    pub(crate) fn explicit_scroll_offset(&self, id: &NodeId) -> Option<usize> {
        self.scroll_offsets.get(id).copied()
    }

    pub(crate) fn register_hit(&mut self, id: NodeId, local_rect: Rect) {
        let global = Rect::new(
            local_rect.x.saturating_add(self.origin_offset.0),
            local_rect.y.saturating_add(self.origin_offset.1),
            local_rect.width,
            local_rect.height,
        );
        self.hit_map.push(id, global, self.layer_depth);
    }

    pub(crate) fn register_focusable(&mut self, id: NodeId) {
        self.focus_order.push_unique(id);
    }

    pub(crate) fn set_caret(&mut self, mut state: CaretState) {
        state.col = state.col.saturating_add(self.origin_offset.0);
        state.row = state.row.saturating_add(self.origin_offset.1);
        *self.caret = Some(state);
    }

    pub(crate) fn paint_scrollbar(
        &mut self,
        id: NodeId,
        rect: Rect,
        total_rows: usize,
        visible_rows: usize,
        offset: usize,
    ) {
        if rect.is_empty() || total_rows <= visible_rows || visible_rows == 0 {
            return;
        }
        let h = u128::from(rect.height);
        let total = total_rows as u128;
        let vis = visible_rows as u128;
        let thumb_h = ((vis * h) / total).clamp(1, h);
        let max_scroll = total.saturating_sub(vis).max(1);
        let max_thumb_y = h.saturating_sub(thumb_h);
        let clamped_off = (offset as u128).min(max_scroll);
        let thumb_y = (clamped_off * max_thumb_y) / max_scroll;

        for dy in 0..rect.height {
            let dy_u = u128::from(dy);
            let is_thumb = dy_u >= thumb_y && dy_u < thumb_y + thumb_h;
            let sym = if is_thumb {
                self.glyphs.scroll_thumb()
            } else {
                self.glyphs.scroll_track()
            };
            let style = if is_thumb {
                CellStyle::plain().tone(Tone::Accent)
            } else {
                CellStyle::plain().tone(Tone::Muted).dim()
            };
            let _ = self
                .grid
                .put_grapheme(rect.x, rect.y + dy, sym, style, None);
        }

        let global_rect = Rect::new(
            rect.x.saturating_add(self.origin_offset.0),
            rect.y.saturating_add(self.origin_offset.1),
            rect.width,
            rect.height,
        );
        self.scrollbars.push(ScrollbarMetrics {
            id,
            rect: global_rect,
            total_rows,
            visible_rows,
            offset,
        });
    }

    pub(crate) fn paint_child(&mut self, node: &Node, rect: Rect) {
        paint_node(self, node, rect);
    }
}

/// Converts a semantic [`Space`] token into compact terminal cell spacing.
#[must_use]
const fn space_cells(space: Space) -> u16 {
    match space {
        Space::None | Space::Xxs => 0,
        Space::Xs | Space::Sm | Space::Md => 1,
        Space::Lg | Space::Xl | Space::Xxl => 2,
    }
}

fn node_contains_interactive(node: &Node) -> bool {
    match node {
        Node::Button { .. }
        | Node::TextInput { .. }
        | Node::Select { .. }
        | Node::Toggle { .. }
        | Node::Menu { .. }
        | Node::Disclosure { .. }
        | Node::Tabs { .. } => true,
        Node::Badge { remove_id, .. } => remove_id.is_some(),
        Node::Card {
            interactive,
            header,
            body,
            footer,
            ..
        } => {
            *interactive
                || header.as_deref().is_some_and(node_contains_interactive)
                || node_contains_interactive(body)
                || footer.as_deref().is_some_and(node_contains_interactive)
        }
        Node::Heading {
            title,
            subtitle,
            trailing,
            ..
        } => {
            node_contains_interactive(title)
                || subtitle.as_deref().is_some_and(node_contains_interactive)
                || trailing.as_deref().is_some_and(node_contains_interactive)
        }
        Node::Stack { children, .. } => children.iter().any(|c| node_contains_interactive(&c.node)),
        Node::Grid { items, .. } => items.iter().any(|i| node_contains_interactive(&i.node)),
        Node::Frame { child, .. }
        | Node::ScrollArea { child, .. }
        | Node::AtDepth { child, .. } => node_contains_interactive(child),
        Node::Memo { child, .. } => node_contains_interactive(child),
        Node::Callout {
            title,
            body,
            actions,
            ..
        } => {
            !actions.is_empty()
                || title.as_deref().is_some_and(node_contains_interactive)
                || node_contains_interactive(body)
        }
        Node::FlowCanvas(spec) => spec.interactive,
        _ => false,
    }
}

fn card_header_in_border(surface: CardSurface, header: Option<&Node>, inner_w: u16) -> bool {
    if matches!(surface, CardSurface::Plain) {
        return false;
    }
    let Some(hdr) = header else {
        return false;
    };
    !node_contains_interactive(hdr) && measure_node_height(hdr, inner_w) <= 1
}

/// Pass 1: Measures the natural terminal row height of `node` at `width` columns.
#[must_use]
pub fn measure_node_height(node: &Node, width: u16) -> u16 {
    if width == 0 {
        return 0;
    }
    match node {
        Node::Empty => 0,
        Node::Spacer | Node::Icon { .. } | Node::Divider { .. } | Node::Badge { .. } => 1,
        Node::Text { content, wrap, .. } => measure_text_height(content, *wrap, width),
        Node::Heading { subtitle, .. } => 1 + u16::from(subtitle.is_some()),
        Node::Button { .. } => 1,
        Node::TextInput { kind, .. } => match kind {
            InputKind::Multiline => 3,
            _ => 1,
        },
        Node::Select { mode, options, .. } => match mode {
            SelectMode::Compact | SelectMode::Inline => 1,
            SelectMode::List => options.len().clamp(1, 8) as u16,
            SelectMode::Searchable => (options.len().clamp(1, 8) + 1) as u16,
        },
        Node::Toggle { description, .. } => 1 + u16::from(description.is_some()),
        Node::Menu { entries, .. } => measure_menu_height(entries),
        Node::Card {
            header,
            body,
            footer,
            surface,
            padding,
            ..
        } => {
            let bordered = !matches!(surface, CardSurface::Plain) && width >= 2;
            let inset = u16::from(bordered);
            let pad = if bordered && width > 4 {
                space_cells(*padding).min(1)
            } else {
                0
            };
            let inner_w = width.saturating_sub((inset + pad).saturating_mul(2)).max(1);
            let in_border = card_header_in_border(*surface, header.as_deref(), inner_w);
            let h_h = if in_border {
                0
            } else {
                header
                    .as_deref()
                    .map_or(0, |h| measure_node_height(h, inner_w))
            };
            let b_h = measure_node_height(body, inner_w);
            let f_h = footer
                .as_deref()
                .map_or(0, |f| measure_node_height(f, inner_w));
            inset
                .saturating_mul(2)
                .saturating_add(h_h)
                .saturating_add(b_h)
                .saturating_add(f_h)
                .max(1)
        }
        Node::Disclosure {
            open,
            summary,
            body,
            ..
        } => {
            let s_h = measure_node_height(summary, width.saturating_sub(2).max(1)).max(1);
            if *open {
                s_h.saturating_add(measure_node_height(body, width.saturating_sub(2).max(1)))
            } else {
                s_h
            }
        }
        Node::Tabs { panel, .. } => {
            let p_h = measure_node_height(panel, width);
            2u16.saturating_add(p_h)
        }
        Node::Callout {
            icon,
            title,
            body,
            actions,
            ..
        } => {
            let inner_w = width.saturating_sub(2).max(1);
            let t_h = title
                .as_deref()
                .map_or(0, |t| measure_node_height(t, inner_w));
            let body_w = if title.is_none() && icon.is_some() {
                inner_w.saturating_sub(2).max(1)
            } else {
                inner_w
            };
            let b_h = measure_node_height(body, body_w);
            let a_h = u16::from(!actions.is_empty());
            t_h.saturating_add(b_h).saturating_add(a_h).max(1)
        }
        Node::DataTable {
            columns,
            rows,
            virtual_window,
            empty,
            ..
        } => {
            if rows.is_empty() {
                return empty
                    .as_deref()
                    .map_or(1, |e| measure_node_height(e, width));
            }
            let total = virtual_window.map_or(rows.len(), |vw| vw.total_rows.max(rows.len()));
            if columns.len() > 2 && width < TABLE_CARD_COLLAPSE_WIDTH {
                let per_row = columns.len().saturating_add(1);
                return total.saturating_mul(per_row).min(usize::from(u16::MAX)) as u16;
            }
            2u16.saturating_add(total.min(usize::from(u16::MAX) - 2) as u16)
        }
        Node::List {
            items,
            virtual_window,
            empty,
            ..
        } => {
            if items.is_empty() {
                empty
                    .as_deref()
                    .map_or(1, |e| measure_node_height(e, width))
            } else {
                let total = virtual_window.map_or(items.len(), |vw| vw.total_rows.max(items.len()));
                total.min(usize::from(u16::MAX)) as u16
            }
        }
        Node::Tree { nodes, .. } => count_tree_rows(nodes).clamp(1, usize::from(u16::MAX)) as u16,
        Node::CodeBlock {
            title,
            language,
            lines,
            virtual_window,
            ..
        } => {
            let hdr = u16::from(title.is_some() || language.is_some());
            let mut body = 0u16;
            for l in lines {
                body = body.saturating_add(1);
                if let Some(u) = &l.under {
                    body =
                        body.saturating_add(measure_node_height(u, width.saturating_sub(6).max(1)));
                }
            }
            let total_body = virtual_window.map_or(body, |vw| {
                body.max(vw.total_rows.min(usize::from(u16::MAX)) as u16)
            });
            hdr.saturating_add(total_body.max(1))
        }
        Node::Progress { kind } => match kind {
            ProgressKind::Segmented {
                show_legend: true, ..
            } => 2,
            _ => 1,
        },
        Node::Chart(spec) => measure_chart_height(spec),
        Node::FlowCanvas(spec) => measure_flow_height(spec),
        Node::Stack {
            axis,
            gap,
            padding,
            children,
            ..
        } => {
            let raw_pad = space_cells(*padding).min(1);
            let pad = if width <= 4 { 0 } else { raw_pad };
            let inner_w = width.saturating_sub(pad.saturating_mul(2)).max(1);
            let g = space_cells(*gap);
            match axis {
                Axis::Vertical => {
                    let mut total = pad.saturating_mul(2);
                    let mut count = 0u16;
                    for item in children {
                        if matches!(item.node, Node::Empty) {
                            continue;
                        }
                        if count > 0 {
                            total = total.saturating_add(g);
                        }
                        let ch = measure_node_height(&item.node, inner_w);
                        total = total.saturating_add(ch);
                        count = count.saturating_add(1);
                    }
                    total
                }
                Axis::Horizontal => {
                    let non_empty: Vec<&Node> = children
                        .iter()
                        .map(|c| &c.node)
                        .filter(|n| !matches!(n, Node::Empty | Node::Spacer))
                        .collect();
                    if non_empty.is_empty() {
                        return pad.saturating_mul(2);
                    }
                    let count_u16 = u16::try_from(non_empty.len()).unwrap_or(u16::MAX).max(1);
                    let cell_w = (inner_w / count_u16).max(1);
                    let max_h = non_empty
                        .iter()
                        .map(|n| measure_node_height(n, cell_w))
                        .max()
                        .unwrap_or(1);
                    max_h.saturating_add(pad.saturating_mul(2))
                }
            }
        }
        Node::Grid {
            columns,
            gap,
            items,
        } => {
            let cols = resolve_grid_columns(*columns, width);
            let g = space_cells(*gap);
            let col_w = width
                .saturating_sub(g.saturating_mul(cols.saturating_sub(1)))
                .checked_div(cols)
                .unwrap_or(1)
                .max(1);
            let mut total = 0u16;
            let mut row_h = 0u16;
            let mut col_used = 0u16;
            for item in items {
                let span = u16::from(item.col_span).clamp(1, cols);
                if col_used + span > cols && col_used > 0 {
                    total = total.saturating_add(row_h).saturating_add(g);
                    row_h = 0;
                    col_used = 0;
                }
                let span_w = col_w
                    .saturating_mul(span)
                    .saturating_add(g.saturating_mul(span.saturating_sub(1)));
                row_h = row_h.max(measure_node_height(&item.node, span_w));
                col_used += span;
            }
            total.saturating_add(row_h)
        }
        Node::Split {
            axis,
            ratio_percent,
            collapse_below,
            primary,
            secondary,
            ..
        } => {
            let collapsed = ViewportClass::from_columns(width) < *collapse_below;
            if collapsed || matches!(axis, Axis::Vertical) {
                measure_node_height(primary, width)
                    .saturating_add(1)
                    .saturating_add(measure_node_height(secondary, width))
            } else {
                let (w1, w2) = split_span(width, *ratio_percent);
                measure_node_height(primary, w1).max(measure_node_height(secondary, w2))
            }
        }
        Node::Frame {
            max_width,
            padding,
            child,
            ..
        } => {
            let clamped = apply_measure(width, *max_width);
            let pad = if clamped <= 4 {
                0
            } else {
                space_cells(*padding).min(1)
            };
            let inner_w = clamped.saturating_sub(pad.saturating_mul(2)).max(1);
            measure_node_height(child, inner_w).saturating_add(pad.saturating_mul(2))
        }
        Node::ScrollArea {
            sticky_header,
            sticky_footer,
            child,
            ..
        } => {
            let h = sticky_header
                .as_deref()
                .map_or(0, |n| measure_node_height(n, width));
            let f = sticky_footer
                .as_deref()
                .map_or(0, |n| measure_node_height(n, width));
            let b = measure_node_height(child, width.saturating_sub(1).max(1)).max(1);
            h.saturating_add(b).saturating_add(f)
        }
        Node::AtDepth { child, .. } => measure_node_height(child, width),
        Node::Memo { child, .. } => measure_node_height(child, width),
    }
}

/// Renders a standalone [`Node`] into a strictly bounded [`CellGrid`] of
/// `opts.width × opts.height` cells using the 2-pass flex & caret solver.
#[must_use]
pub fn render_node(node: &Node, opts: &RenderOptions) -> RenderResult {
    let mut grid = CellGrid::new(opts.width, opts.height);
    let mut hit_map = HitMap::new();
    let mut focus_order = FocusOrder::new();
    let mut caret = None;
    let mut scrollbars = Vec::new();

    let mut ctx = PaintCtx {
        grid: &mut grid,
        hit_map: &mut hit_map,
        focus_order: &mut focus_order,
        caret: &mut caret,
        scrollbars: &mut scrollbars,
        glyphs: opts.glyphs,
        key_style: opts.key_style,
        focus: opts.focus.as_ref(),
        scroll_offsets: &opts.scroll_offsets,
        layer_depth: 0,
        origin_offset: (0, 0),
    };
    paint_node(&mut ctx, node, Rect::new(0, 0, opts.width, opts.height));

    RenderResult {
        grid,
        hit_map,
        focus_order,
        caret,
        scrollbars,
    }
}

/// Renders a complete multi-pane [`Shell`] (breadcrumbs, header, 1/2/3 panes,
/// footer, notices, and stacked [`Layer`]s) into an exact `opts.width × opts.height`
/// [`CellGrid`], returning exact [`HitMap`], [`FocusOrder`], and hardware [`CaretState`].
#[must_use]
pub fn render_shell(shell: &Shell, opts: &RenderOptions) -> RenderResult {
    let mut grid = CellGrid::new(opts.width, opts.height);
    let mut hit_map = HitMap::new();
    let mut focus_order = FocusOrder::new();
    let mut caret = None;
    let mut scrollbars = Vec::new();
    let effective_focus = opts.focus.as_ref().or(shell.focus.as_ref());

    if opts.width == 0 || opts.height == 0 {
        return RenderResult {
            grid,
            hit_map,
            focus_order,
            caret,
            scrollbars,
        };
    }

    // --- Pass 1: Measure fixed top & bottom chrome so body panes stay 100% bounded ---
    let bread_h: u16 = u16::from(!shell.breadcrumbs.is_empty());
    let header_h = shell
        .header
        .as_ref()
        .map_or(0, |h| measure_node_height(h, opts.width))
        .min(opts.height.saturating_sub(bread_h));
    let footer_h = shell
        .footer
        .as_ref()
        .map_or(0, |f| measure_node_height(f, opts.width))
        .min(opts.height.saturating_sub(bread_h + header_h));
    let notices_h = (shell.notices.len().min(3) as u16)
        .min(opts.height.saturating_sub(bread_h + header_h + footer_h));

    let body_y = bread_h.saturating_add(header_h);
    let bottom_chrome_h = footer_h.saturating_add(notices_h);
    let body_h = opts
        .height
        .saturating_sub(body_y.saturating_add(bottom_chrome_h));

    // --- Pass 2a: Paint base shell chrome & panes at layer_depth = 0 ---
    {
        let mut ctx = PaintCtx {
            grid: &mut grid,
            hit_map: &mut hit_map,
            focus_order: &mut focus_order,
            caret: &mut caret,
            scrollbars: &mut scrollbars,
            glyphs: opts.glyphs,
            key_style: opts.key_style,
            focus: effective_focus,
            scroll_offsets: &opts.scroll_offsets,
            layer_depth: 0,
            origin_offset: (0, 0),
        };

        if bread_h > 0 {
            paint_breadcrumbs(&mut ctx, Rect::new(0, 0, opts.width, 1), &shell.breadcrumbs);
        }
        if let Some(header) = &shell.header
            && header_h > 0
        {
            paint_node(
                &mut ctx,
                header,
                Rect::new(0, bread_h, opts.width, header_h),
            );
        }

        if body_h > 0 {
            paint_shell_panes(
                &mut ctx,
                Rect::new(0, body_y, opts.width, body_h),
                &shell.panes,
                opts.active_pane,
            );
        }

        let notices_y = body_y.saturating_add(body_h);
        if notices_h > 0 {
            paint_notices(
                &mut ctx,
                Rect::new(0, notices_y, opts.width, notices_h),
                &shell.notices,
            );
        }
        if let Some(footer) = &shell.footer
            && footer_h > 0
        {
            let footer_y = notices_y.saturating_add(notices_h);
            paint_node(
                &mut ctx,
                footer,
                Rect::new(0, footer_y, opts.width, footer_h),
            );
        }
    }

    // --- Pass 2b: Composite stacked Shell.layers cleanly over the base grid ---
    for (idx, layer) in shell.layers.iter().enumerate() {
        let layer_depth = idx + 1;
        let is_modal = matches!(
            layer.kind,
            LayerKind::Dialog | LayerKind::Confirm | LayerKind::Sheet { .. }
        );
        let layer_rect = resolve_layer_rect(layer, opts.width, opts.height, &hit_map);
        if layer_rect.is_empty() {
            continue;
        }

        let mut overlay_grid = CellGrid::new(layer_rect.width, layer_rect.height);
        let mut layer_focus = FocusOrder::new();
        let mut layer_caret = None;

        {
            let mut lctx = PaintCtx {
                grid: &mut overlay_grid,
                hit_map: &mut hit_map,
                focus_order: if is_modal {
                    &mut layer_focus
                } else {
                    &mut focus_order
                },
                caret: &mut layer_caret,
                scrollbars: &mut scrollbars,
                glyphs: opts.glyphs,
                key_style: opts.key_style,
                focus: effective_focus,
                scroll_offsets: &opts.scroll_offsets,
                layer_depth,
                origin_offset: (layer_rect.x, layer_rect.y),
            };

            let title_str = flatten_node_inline(&layer.title, opts.glyphs);
            let fill_style = CellStyle::plain().bg(CellBg::SurfaceOverlay);
            let border_style = CellStyle::plain().focus_border().bg(CellBg::SurfaceOverlay);
            lctx.grid.draw_box(
                Rect::new(0, 0, layer_rect.width, layer_rect.height),
                (!title_str.is_empty()).then_some(title_str.as_str()),
                border_style,
                fill_style,
                opts.glyphs,
            );
            lctx.register_hit(
                layer.id.clone(),
                Rect::new(0, 0, layer_rect.width, layer_rect.height),
            );

            let inner = Rect::new(0, 0, layer_rect.width, layer_rect.height).inset(1, 1);
            if !inner.is_empty() {
                let foot_h = layer
                    .footer
                    .as_ref()
                    .map_or(0, |f| measure_node_height(f, inner.width))
                    .min(inner.height.saturating_sub(1));
                let sep_h = u16::from(foot_h > 0 && inner.height > foot_h + 1);
                let lbody_h = inner.height.saturating_sub(foot_h + sep_h);
                if lbody_h > 0 {
                    paint_node(
                        &mut lctx,
                        &layer.body,
                        Rect::new(inner.x, inner.y, inner.width, lbody_h),
                    );
                }
                if sep_h > 0 {
                    let rule = opts.glyphs.h_line().repeat(usize::from(inner.width));
                    let _ = lctx.grid.write_str(
                        inner.x,
                        inner.y + lbody_h,
                        inner.width,
                        &rule,
                        CellStyle::plain()
                            .bg(CellBg::SurfaceOverlay)
                            .tone(Tone::Muted)
                            .dim(),
                        None,
                    );
                }
                if let Some(footer) = &layer.footer
                    && foot_h > 0
                {
                    paint_node(
                        &mut lctx,
                        footer,
                        Rect::new(inner.x, inner.y + lbody_h + sep_h, inner.width, foot_h),
                    );
                }
            }
        }

        grid.composite_overlay((layer_rect.x, layer_rect.y), &overlay_grid, is_modal);

        if is_modal {
            hit_map.modal_layer_depth = Some(layer_depth);
            focus_order = layer_focus;
            caret = layer_caret;
        } else if layer_caret.is_some() {
            caret = layer_caret;
        }
    }

    RenderResult {
        grid,
        hit_map,
        focus_order,
        caret,
        scrollbars,
    }
}

fn paint_breadcrumbs(ctx: &mut PaintCtx<'_>, rect: Rect, items: &[surco_core::v1::BreadcrumbItem]) {
    let mut x = rect.x;
    let sep = format!(" {} ", icon_glyph(IconKind::ChevronRight, ctx.glyphs));
    for (idx, item) in items.iter().enumerate() {
        if x >= rect.right() {
            break;
        }
        if idx > 0 {
            let sw = ctx.grid.write_str(
                x,
                rect.y,
                rect.right().saturating_sub(x),
                &sep,
                CellStyle::plain().tone(Tone::Muted).dim(),
                None,
            );
            x = x.saturating_add(sw);
        }
        let rem = rect.right().saturating_sub(x);
        if rem == 0 {
            break;
        }
        let focused = ctx.is_focused(&item.id);
        let style = if focused {
            CellStyle::plain().focus_border().bold().reverse()
        } else if item.current {
            CellStyle::plain().tone(Tone::Strong).bold()
        } else {
            CellStyle::plain().tone(Tone::Muted)
        };
        let label = truncate_graphemes(&item.label, usize::from(rem), ctx.glyphs.ellipsis());
        let w = ctx.grid.write_str(x, rect.y, rem, &label, style, None);
        if !item.current {
            ctx.register_focusable(item.id.clone());
        }
        ctx.register_hit(item.id.clone(), Rect::new(x, rect.y, w.max(1), 1));
        x = x.saturating_add(w);
    }
}

fn paint_notices(ctx: &mut PaintCtx<'_>, rect: Rect, notices: &[surco_core::v1::Notice]) {
    for (i, notice) in notices.iter().take(usize::from(rect.height)).enumerate() {
        let y = rect.y + i as u16;
        let row_rect = Rect::new(rect.x, y, rect.width, 1);
        let style = CellStyle::plain()
            .bg(CellBg::ToneBg(notice.tone))
            .tone(notice.tone)
            .bold();
        ctx.grid.fill_rect(row_rect, style);
        let mut msg = sanitize_inline_text(&notice.title);
        if let Some(body) = &notice.body {
            msg.push(' ');
            msg.push_str(ctx.glyphs.em_dash());
            msg.push(' ');
            msg.push_str(&sanitize_inline_text(body));
        }
        let mut action_w = 0u16;
        if let Some(act) = &notice.action {
            let act_txt = format!(" [{}] ", sanitize_inline_text(&act.label));
            let w = display_width(&act_txt).min(usize::from(u16::MAX)) as u16;
            if w > 0 && w < rect.width {
                action_w = w;
                let ax = rect.right().saturating_sub(action_w);
                let _ = ctx
                    .grid
                    .write_str(ax, y, action_w, &act_txt, style.reverse(), None);
                ctx.register_focusable(act.id.clone());
                ctx.register_hit(act.id.clone(), Rect::new(ax, y, action_w, 1));
            }
        }
        let msg_w = rect.width.saturating_sub(action_w);
        let fitted = truncate_graphemes(&msg, usize::from(msg_w), ctx.glyphs.ellipsis());
        let _ = ctx.grid.write_str(rect.x, y, msg_w, &fitted, style, None);
        ctx.register_hit(notice.id.clone(), Rect::new(rect.x, y, msg_w, 1));
    }
}

fn pane_target_width(width: PaneWidth, total: u16) -> u16 {
    let ideal = match width {
        PaneWidth::Narrow => 24,
        PaneWidth::Standard => 30,
        PaneWidth::Wide => 38,
    };
    ideal.min(total / 3).max(16.min(total))
}

fn paint_shell_panes(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    panes: &surco_core::v1::ShellPanes,
    active_pane: ActivePane,
) {
    if rect.is_empty() {
        return;
    }
    let vp = ViewportClass::from_columns(rect.width);
    let has_left = panes.left.is_some();
    let has_right = panes.right.is_some();

    match vp {
        ViewportClass::Expanded => {
            let left_w = panes
                .left
                .as_ref()
                .map_or(0, |p| pane_target_width(p.width, rect.width));
            let right_w = panes
                .right
                .as_ref()
                .map_or(0, |p| pane_target_width(p.width, rect.width));
            let div_left = u16::from(has_left);
            let div_right = u16::from(has_right);
            let primary_w = rect
                .width
                .saturating_sub(left_w + right_w + div_left + div_right);

            let mut x = rect.x;
            if let Some(left) = &panes.left
                && left_w > 0
            {
                paint_pane(
                    ctx,
                    left,
                    Rect::new(x, rect.y, left_w, rect.height),
                    active_pane == ActivePane::Left,
                );
                x = x.saturating_add(left_w);
                paint_v_divider(ctx.grid, x, rect.y, rect.height, ctx.glyphs);
                x = x.saturating_add(1);
            }
            if primary_w > 0 {
                paint_pane(
                    ctx,
                    &panes.primary,
                    Rect::new(x, rect.y, primary_w, rect.height),
                    active_pane == ActivePane::Primary,
                );
                x = x.saturating_add(primary_w);
            }
            if let Some(right) = &panes.right
                && right_w > 0
            {
                paint_v_divider(ctx.grid, x, rect.y, rect.height, ctx.glyphs);
                x = x.saturating_add(1);
                paint_pane(
                    ctx,
                    right,
                    Rect::new(x, rect.y, right_w, rect.height),
                    active_pane == ActivePane::Right,
                );
            }
        }
        ViewportClass::Medium => {
            if active_pane == ActivePane::Right
                && let Some(right) = &panes.right
            {
                let rw = pane_target_width(right.width, rect.width);
                let pw = rect.width.saturating_sub(rw + 1);
                paint_pane(
                    ctx,
                    &panes.primary,
                    Rect::new(rect.x, rect.y, pw, rect.height),
                    false,
                );
                paint_v_divider(ctx.grid, rect.x + pw, rect.y, rect.height, ctx.glyphs);
                paint_pane(
                    ctx,
                    right,
                    Rect::new(rect.x + pw + 1, rect.y, rw, rect.height),
                    true,
                );
            } else if let Some(left) = &panes.left {
                let lw = pane_target_width(left.width, rect.width);
                let pw = rect.width.saturating_sub(lw + 1);
                paint_pane(
                    ctx,
                    left,
                    Rect::new(rect.x, rect.y, lw, rect.height),
                    active_pane == ActivePane::Left,
                );
                paint_v_divider(ctx.grid, rect.x + lw, rect.y, rect.height, ctx.glyphs);
                paint_pane(
                    ctx,
                    &panes.primary,
                    Rect::new(rect.x + lw + 1, rect.y, pw, rect.height),
                    active_pane == ActivePane::Primary,
                );
            } else if let Some(right) = &panes.right {
                let rw = pane_target_width(right.width, rect.width);
                let pw = rect.width.saturating_sub(rw + 1);
                paint_pane(
                    ctx,
                    &panes.primary,
                    Rect::new(rect.x, rect.y, pw, rect.height),
                    true,
                );
                paint_v_divider(ctx.grid, rect.x + pw, rect.y, rect.height, ctx.glyphs);
                paint_pane(
                    ctx,
                    right,
                    Rect::new(rect.x + pw + 1, rect.y, rw, rect.height),
                    false,
                );
            } else {
                paint_pane(ctx, &panes.primary, rect, true);
            }
        }
        ViewportClass::Compact => {
            let mut body_rect = rect;
            if (has_left || has_right) && rect.height >= 2 {
                let mut tabs = Vec::new();
                if let Some(l) = &panes.left {
                    let lbl = l.title.as_deref().unwrap_or("Nav");
                    tabs.push((ActivePane::Left, lbl));
                }
                tabs.push((
                    ActivePane::Primary,
                    panes.primary.title.as_deref().unwrap_or("Main"),
                ));
                if let Some(r) = &panes.right {
                    let lbl = r.title.as_deref().unwrap_or("Details");
                    tabs.push((ActivePane::Right, lbl));
                }
                let effective = match active_pane {
                    ActivePane::Left if has_left => ActivePane::Left,
                    ActivePane::Right if has_right => ActivePane::Right,
                    _ => ActivePane::Primary,
                };
                let mut x = rect.x;
                for (kind, lbl) in tabs {
                    let is_cur = kind == effective;
                    let text = if is_cur {
                        format!("[{}]", sanitize_inline_text(lbl))
                    } else {
                        format!(" {} ", sanitize_inline_text(lbl))
                    };
                    let st = if is_cur {
                        CellStyle::plain().tone(Tone::Accent).bold()
                    } else {
                        CellStyle::plain().tone(Tone::Muted)
                    };
                    let w = ctx.grid.write_str(
                        x,
                        rect.y,
                        rect.right().saturating_sub(x),
                        &text,
                        st,
                        None,
                    );
                    x = x.saturating_add(w).saturating_add(1);
                }
                body_rect = Rect::new(rect.x, rect.y + 1, rect.width, rect.height - 1);
            }

            let shown: &Pane = match active_pane {
                ActivePane::Left => panes.left.as_ref().unwrap_or(&panes.primary),
                ActivePane::Right => panes.right.as_ref().unwrap_or(&panes.primary),
                ActivePane::Primary => &panes.primary,
            };
            paint_pane(ctx, shown, body_rect, true);
        }
    }
}

fn paint_pane(ctx: &mut PaintCtx<'_>, pane: &Pane, rect: Rect, active: bool) {
    if rect.is_empty() {
        return;
    }
    ctx.register_hit(pane.id.clone(), rect);
    let mut inner = rect;
    if let Some(title) = &pane.title
        && rect.height >= 2
    {
        let fitted = truncate_graphemes(title, usize::from(rect.width), ctx.glyphs.ellipsis());
        let style = if active {
            CellStyle::plain().focus_border().bold()
        } else {
            CellStyle::plain().tone(Tone::Muted).bold()
        };
        let _ = ctx
            .grid
            .write_str(rect.x, rect.y, rect.width, &fitted, style, None);
        inner = Rect::new(rect.x, rect.y + 1, rect.width, rect.height - 1);
    }
    paint_node(ctx, &pane.body, inner);
}

fn paint_v_divider(grid: &mut CellGrid, x: u16, y: u16, height: u16, glyphs: GlyphSet) {
    let style = CellStyle::plain().tone(Tone::Muted).dim();
    for dy in 0..height {
        let _ = grid.put_grapheme(x, y + dy, glyphs.v_line(), style, None);
    }
}

fn resolve_layer_rect(layer: &Layer, vp_w: u16, vp_h: u16, hit_map: &HitMap) -> Rect {
    if vp_w < 4 || vp_h < 3 {
        return Rect::new(0, 0, vp_w, vp_h);
    }
    match &layer.kind {
        LayerKind::Dialog | LayerKind::Confirm => {
            let pct_w: u32 = match layer.size {
                LayerSize::Sm => 44,
                LayerSize::Md => 62,
                LayerSize::Lg => 80,
                LayerSize::Full => 94,
            };
            let max_w = vp_w.saturating_sub(2).max(4).min(vp_w);
            let min_w = vp_w.min(24).min(max_w);
            let w =
                ((u32::from(vp_w) * pct_w) / 100).clamp(u32::from(min_w), u32::from(max_w)) as u16;
            let inner_w = w.saturating_sub(2).max(1);
            let body_h = measure_node_height(&layer.body, inner_w);
            let foot_h = layer
                .footer
                .as_ref()
                .map_or(0, |f| measure_node_height(f, inner_w).saturating_add(1));
            let max_h = vp_h.saturating_sub(2).max(3).min(vp_h);
            let min_h = vp_h.min(5).min(max_h);
            let h = body_h
                .saturating_add(foot_h)
                .saturating_add(2)
                .clamp(min_h, max_h);
            let x = vp_w.saturating_sub(w) / 2;
            let y = vp_h.saturating_sub(h) / 2;
            Rect::new(x, y, w, h)
        }
        LayerKind::Sheet { edge } => {
            let compact = ViewportClass::from_columns(vp_w) == ViewportClass::Compact;
            if compact || matches!(edge, SheetEdge::Bottom) {
                let min_h = vp_h.min(6);
                let h = (vp_h / 2).clamp(min_h, vp_h);
                Rect::new(0, vp_h.saturating_sub(h), vp_w, h)
            } else {
                let pct_w: u32 = match layer.size {
                    LayerSize::Sm => 34,
                    LayerSize::Md => 46,
                    LayerSize::Lg => 62,
                    LayerSize::Full => 88,
                };
                let min_w = vp_w.min(24);
                let w = ((u32::from(vp_w) * pct_w) / 100).clamp(u32::from(min_w), u32::from(vp_w))
                    as u16;
                let x = match edge {
                    SheetEdge::Left => 0,
                    SheetEdge::Right | SheetEdge::Bottom => vp_w.saturating_sub(w),
                };
                Rect::new(x, 0, w, vp_h)
            }
        }
        LayerKind::Anchored { anchor } => {
            let w = match layer.size {
                LayerSize::Sm => 24,
                LayerSize::Md => 34,
                LayerSize::Lg => 48,
                LayerSize::Full => vp_w,
            }
            .min(vp_w);
            let inner_w = w.saturating_sub(2).max(1);
            let body_h = measure_node_height(&layer.body, inner_w);
            let foot_h = layer
                .footer
                .as_ref()
                .map_or(0, |f| measure_node_height(f, inner_w).saturating_add(1));
            let min_h = 3u16.min(vp_h);
            let h = body_h
                .saturating_add(foot_h)
                .saturating_add(2)
                .clamp(min_h, vp_h);
            let (x, y) = if let Some(ar) = hit_map.rect_of(anchor) {
                let below_y = ar.bottom();
                let y = if below_y.saturating_add(h) <= vp_h {
                    below_y
                } else if ar.y >= h {
                    ar.y.saturating_sub(h)
                } else {
                    vp_h.saturating_sub(h)
                };
                let x = ar.x.min(vp_w.saturating_sub(w));
                (x, y)
            } else {
                (vp_w.saturating_sub(w) / 2, vp_h.saturating_sub(h) / 2)
            };
            Rect::new(x, y, w, h)
        }
    }
}

fn text_role_style(role: TypeRole) -> CellStyle {
    match role {
        TypeRole::Title1 | TypeRole::Title2 | TypeRole::Title3 | TypeRole::Label => {
            CellStyle::plain().tone(Tone::Strong).bold()
        }
        TypeRole::Caption => CellStyle::plain().tone(Tone::Muted),
        TypeRole::Body | TypeRole::Code => CellStyle::plain(),
    }
}

/// Pass 2 recursive dispatcher painting every one of the 30 [`Node`] variants.
fn paint_node(ctx: &mut PaintCtx<'_>, node: &Node, rect: Rect) {
    if rect.is_empty() {
        return;
    }
    match node {
        Node::Empty | Node::Spacer => {}
        Node::AtDepth { child, .. } => paint_node(ctx, child, rect),
        Node::Memo { child, .. } => paint_node(ctx, child, rect),
        Node::Stack {
            axis,
            gap,
            justify,
            padding,
            children,
            ..
        } => paint_stack(ctx, rect, *axis, *gap, *justify, *padding, children),
        Node::Grid {
            columns,
            gap,
            items,
        } => paint_grid(ctx, rect, *columns, *gap, items),
        Node::Split {
            id,
            axis,
            ratio_percent,
            collapse_below,
            primary,
            secondary,
            ..
        } => {
            ctx.register_hit(id.clone(), rect);
            let collapsed = ViewportClass::from_columns(rect.width) < *collapse_below;
            if collapsed || matches!(axis, Axis::Vertical) {
                let (h1, h2) = split_span(rect.height, *ratio_percent);
                paint_node(ctx, primary, Rect::new(rect.x, rect.y, rect.width, h1));
                if rect.height > h1 {
                    let rule = ctx.glyphs.h_line().repeat(usize::from(rect.width));
                    let _ = ctx.grid.write_str(
                        rect.x,
                        rect.y + h1,
                        rect.width,
                        &rule,
                        CellStyle::plain().tone(Tone::Muted).dim(),
                        None,
                    );
                }
                if h2 > 0 {
                    paint_node(
                        ctx,
                        secondary,
                        Rect::new(rect.x, rect.y + h1 + 1, rect.width, h2),
                    );
                }
            } else {
                let (w1, w2) = split_span(rect.width, *ratio_percent);
                paint_node(ctx, primary, Rect::new(rect.x, rect.y, w1, rect.height));
                if rect.width > w1 {
                    paint_v_divider(ctx.grid, rect.x + w1, rect.y, rect.height, ctx.glyphs);
                }
                if w2 > 0 {
                    paint_node(
                        ctx,
                        secondary,
                        Rect::new(rect.x + w1 + 1, rect.y, w2, rect.height),
                    );
                }
            }
        }
        Node::Frame {
            max_width,
            padding,
            drop_target,
            child,
        } => {
            let target_w = apply_measure(rect.width, *max_width);
            let base_pad = space_cells(*padding).min(1);
            let pad_x = if target_w <= 4 { 0 } else { base_pad };
            let pad_y = if rect.height <= 2 { 0 } else { base_pad };
            let dx = rect.width.saturating_sub(target_w) / 2;
            let frame_rect = Rect::new(rect.x + dx, rect.y, target_w, rect.height);
            if let Some(dt) = drop_target {
                ctx.register_hit(dt.id.clone(), frame_rect);
            }
            let inner = frame_rect.inset(pad_x, pad_y);
            paint_node(ctx, child, inner);
        }
        Node::ScrollArea {
            id,
            anchor,
            sticky_header,
            sticky_footer,
            child,
            ..
        } => {
            ctx.register_hit(id.clone(), rect);
            let h_h = sticky_header
                .as_deref()
                .map_or(0, |n| measure_node_height(n, rect.width))
                .min(rect.height);
            let f_h = sticky_footer
                .as_deref()
                .map_or(0, |n| measure_node_height(n, rect.width))
                .min(rect.height.saturating_sub(h_h));
            if let Some(hdr) = sticky_header
                && h_h > 0
            {
                paint_node(ctx, hdr, Rect::new(rect.x, rect.y, rect.width, h_h));
            }
            let body_h = rect.height.saturating_sub(h_h + f_h);
            if body_h > 0 {
                let visible_h = usize::from(body_h);
                let probe_h = usize::from(measure_node_height(child, rect.width));
                let needs_rail = probe_h > visible_h && rect.width >= 4;
                let content_w = if needs_rail {
                    rect.width.saturating_sub(1)
                } else {
                    rect.width
                };
                // Re-measure at `content_w` when the scrollbar consumes 1 column so wrapped lines fit cleanly.
                let natural_h = if needs_rail {
                    usize::from(measure_node_height(child, content_w))
                } else {
                    probe_h
                };
                let max_scroll = natural_h.saturating_sub(visible_h);
                let default_scroll = match anchor {
                    ScrollAnchor::Start | ScrollAnchor::Item(_) => 0,
                    ScrollAnchor::End => max_scroll,
                    ScrollAnchor::Index(idx) => (*idx).min(max_scroll),
                };
                let scroll = ctx
                    .explicit_scroll_offset(id)
                    .unwrap_or(default_scroll)
                    .min(max_scroll);
                let body_y = rect.y + h_h;

                if natural_h <= visible_h {
                    paint_node(ctx, child, Rect::new(rect.x, body_y, content_w, body_h));
                } else {
                    // Render child into a bounded virtual grid consistently for scroll == 0 and > 0
                    // so FocusOrder, nested scrollbars, and ScrollAnchor behave identically.
                    let full_h = natural_h.min(MAX_SCROLL_AREA_SLICE_ROWS) as u16;
                    let clamped_scroll = scroll.min(usize::from(full_h).saturating_sub(visible_h));
                    let mut virtual_grid = CellGrid::new(content_w, full_h);
                    let mut v_hit = HitMap::new();
                    let mut v_focus = FocusOrder::new();
                    let mut v_caret = None;
                    let mut v_bars = Vec::new();
                    let mut vctx = PaintCtx {
                        grid: &mut virtual_grid,
                        hit_map: &mut v_hit,
                        focus_order: &mut v_focus,
                        caret: &mut v_caret,
                        scrollbars: &mut v_bars,
                        glyphs: ctx.glyphs,
                        key_style: ctx.key_style,
                        focus: ctx.focus,
                        scroll_offsets: ctx.scroll_offsets,
                        layer_depth: ctx.layer_depth,
                        origin_offset: (0, 0),
                    };
                    paint_node(&mut vctx, child, Rect::new(0, 0, content_w, full_h));

                    let slice_end = (clamped_scroll + visible_h).min(usize::from(full_h));
                    for (dst_dy, src_y) in (clamped_scroll..slice_end).enumerate() {
                        let dst_y = body_y + dst_dy as u16;
                        if let Some(src_row) = virtual_grid.row(src_y as u16) {
                            let mut sx = 0u16;
                            while sx < content_w {
                                let cell = &src_row[usize::from(sx)];
                                if cell.width == 0 {
                                    sx += 1;
                                    continue;
                                }
                                let used = ctx.grid.put_grapheme(
                                    rect.x + sx,
                                    dst_y,
                                    &cell.symbol,
                                    cell.style,
                                    cell.link.clone(),
                                );
                                sx = sx.saturating_add(used.max(1));
                            }
                        }
                    }

                    for fid in v_focus.ids() {
                        ctx.register_focusable(fid.clone());
                    }
                    let slice_rect = Rect::new(0, clamped_scroll as u16, content_w, body_h);
                    for (hid, hrect) in v_hit.iter() {
                        let clipped = hrect.intersect(slice_rect);
                        if !clipped.is_empty() {
                            ctx.register_hit(
                                hid.clone(),
                                Rect::new(
                                    rect.x + clipped.x,
                                    body_y + clipped.y.saturating_sub(clamped_scroll as u16),
                                    clipped.width,
                                    clipped.height,
                                ),
                            );
                        }
                    }
                    for mut bar in v_bars {
                        let clipped = bar.rect.intersect(slice_rect);
                        if !clipped.is_empty() {
                            bar.rect = Rect::new(
                                rect.x
                                    .saturating_add(ctx.origin_offset.0)
                                    .saturating_add(clipped.x),
                                body_y.saturating_add(ctx.origin_offset.1).saturating_add(
                                    clipped.y.saturating_sub(clamped_scroll as u16),
                                ),
                                clipped.width,
                                clipped.height,
                            );
                            ctx.scrollbars.push(bar);
                        }
                    }
                    if let Some(mut c) = v_caret
                        && usize::from(c.row) >= clamped_scroll
                        && usize::from(c.row) < slice_end
                    {
                        c.col = rect.x.saturating_add(c.col);
                        c.row = body_y.saturating_add(c.row.saturating_sub(clamped_scroll as u16));
                        ctx.set_caret(c);
                    }
                }
                if needs_rail {
                    ctx.paint_scrollbar(
                        id.clone(),
                        Rect::new(rect.right() - 1, body_y, 1, body_h),
                        natural_h,
                        visible_h,
                        scroll,
                    );
                }
            }
            if let Some(ftr) = sticky_footer
                && f_h > 0
            {
                paint_node(
                    ctx,
                    ftr,
                    Rect::new(rect.x, rect.bottom() - f_h, rect.width, f_h),
                );
            }
        }
        Node::Divider { axis, label } => match axis {
            Axis::Vertical => paint_v_divider(ctx.grid, rect.x, rect.y, rect.height, ctx.glyphs),
            Axis::Horizontal => {
                let style = CellStyle::plain().tone(Tone::Muted).dim();
                let rule = ctx.glyphs.h_line().repeat(usize::from(rect.width));
                let _ = ctx
                    .grid
                    .write_str(rect.x, rect.y, rect.width, &rule, style, None);
                if let Some(lbl_node) = label {
                    let lbl = flatten_node_inline(lbl_node, ctx.glyphs);
                    if !lbl.is_empty() && rect.width >= 6 {
                        let text = format!(
                            " {} ",
                            truncate_graphemes(
                                &lbl,
                                usize::from(rect.width.saturating_sub(4)),
                                ctx.glyphs.ellipsis()
                            )
                        );
                        let tw = display_width(&text) as u16;
                        let tx = rect.x + rect.width.saturating_sub(tw) / 2;
                        let _ = ctx.grid.write_str(
                            tx,
                            rect.y,
                            tw,
                            &text,
                            CellStyle::plain().tone(Tone::Muted),
                            None,
                        );
                    }
                }
            }
        },
        Node::Text {
            id,
            role,
            content,
            wrap,
        } => {
            if let Some(tid) = id {
                ctx.register_hit(tid.clone(), rect);
            }
            paint_text_node(
                ctx.grid,
                rect,
                content,
                *wrap,
                text_role_style(*role),
                ctx.glyphs,
            );
        }
        Node::Heading {
            title,
            subtitle,
            trailing,
            ..
        } => {
            let trail_str = trailing
                .as_deref()
                .map(|t| flatten_node_inline(t, ctx.glyphs))
                .unwrap_or_default();
            let trail_w = if trail_str.is_empty() {
                0
            } else {
                (display_width(&trail_str).min(usize::from(u16::MAX)) as u16).min(rect.width / 2)
            };
            let title_w = rect.width.saturating_sub(trail_w + u16::from(trail_w > 0));
            let title_str = flatten_node_inline(title, ctx.glyphs);
            let fitted =
                truncate_graphemes(&title_str, usize::from(title_w), ctx.glyphs.ellipsis());
            let _ = ctx.grid.write_str(
                rect.x,
                rect.y,
                title_w,
                &fitted,
                CellStyle::plain().tone(Tone::Strong).bold(),
                None,
            );
            if let Some(tr) = trailing
                && trail_w > 0
            {
                let tx = rect.right().saturating_sub(trail_w);
                paint_node(ctx, tr, Rect::new(tx, rect.y, trail_w, 1));
            }
            if let Some(sub) = subtitle
                && rect.height > 1
            {
                let sub_str = flatten_node_inline(sub, ctx.glyphs);
                let fitted_sub =
                    truncate_graphemes(&sub_str, usize::from(rect.width), ctx.glyphs.ellipsis());
                let _ = ctx.grid.write_str(
                    rect.x,
                    rect.y + 1,
                    rect.width,
                    &fitted_sub,
                    CellStyle::plain().tone(Tone::Muted),
                    None,
                );
            }
        }
        Node::Icon {
            icon, tone, label, ..
        } => {
            let mut s = icon_glyph(*icon, ctx.glyphs).to_string();
            if let Some(l) = label
                && !l.is_empty()
            {
                s.push(' ');
                s.push_str(&sanitize_inline_text(l));
            }
            let _ = ctx.grid.write_str(
                rect.x,
                rect.y,
                rect.width,
                &s,
                CellStyle::plain().tone(*tone),
                None,
            );
        }
        Node::Card {
            id,
            surface,
            padding,
            header,
            body,
            footer,
            interactive,
            selected,
            disabled,
        } => {
            let focused = id.as_ref().is_some_and(|cid| ctx.is_focused(cid));
            if let Some(cid) = id {
                if *interactive && !disabled {
                    ctx.register_focusable(cid.clone());
                }
                ctx.register_hit(cid.clone(), rect);
            }
            let bg = match surface {
                CardSurface::Bordered | CardSurface::Plain => CellBg::SurfaceBase,
                CardSurface::Subtle => CellBg::SurfaceSubtle,
                CardSurface::Raised => CellBg::SurfaceRaised,
                CardSurface::Accent(t) => CellBg::ToneBg(*t),
            };
            let fill_style = if *selected {
                CellStyle::plain().bg(CellBg::ControlSelected)
            } else {
                CellStyle::plain().bg(bg)
            };
            let border_style = if focused {
                CellStyle::plain().focus_border().bg(bg)
            } else if *selected {
                CellStyle::plain().tone(Tone::Accent).bg(bg)
            } else if let CardSurface::Accent(t) = surface {
                CellStyle::plain().tone(*t).bg(bg)
            } else {
                CellStyle::plain().tone(Tone::Muted).bg(bg)
            };

            let bordered =
                !matches!(surface, CardSurface::Plain) && rect.width >= 2 && rect.height >= 2;
            let pad = if bordered && rect.width > 4 {
                space_cells(*padding).min(1)
            } else {
                0
            };
            let inner = if bordered {
                rect.inset(1 + pad.min(rect.width.saturating_sub(2) / 2), 1)
            } else {
                rect
            };
            let in_border =
                bordered && card_header_in_border(*surface, header.as_deref(), inner.width);

            if bordered {
                let title_text = if in_border {
                    header
                        .as_deref()
                        .map(|h| flatten_node_inline(h, ctx.glyphs))
                        .filter(|s| !s.is_empty())
                } else {
                    None
                };
                ctx.grid.draw_box(
                    rect,
                    title_text.as_deref(),
                    border_style,
                    fill_style,
                    ctx.glyphs,
                );
            } else {
                ctx.grid.fill_rect(rect, fill_style);
            }
            if inner.is_empty() {
                return;
            }

            let mut cur_y = inner.y;
            let mut rem_h = inner.height;
            if !in_border
                && let Some(hdr) = header
                && rem_h > 0
            {
                let h_h = measure_node_height(hdr, inner.width).min(rem_h);
                if h_h > 0 {
                    paint_node(ctx, hdr, Rect::new(inner.x, cur_y, inner.width, h_h));
                    cur_y = cur_y.saturating_add(h_h);
                    rem_h = rem_h.saturating_sub(h_h);
                }
            }
            let f_h = footer
                .as_deref()
                .map_or(0, |f| measure_node_height(f, inner.width))
                .min(rem_h.saturating_sub(1));
            let b_h = rem_h.saturating_sub(f_h);
            if b_h > 0 {
                paint_node(ctx, body, Rect::new(inner.x, cur_y, inner.width, b_h));
            }
            if let Some(ftr) = footer
                && f_h > 0
            {
                paint_node(
                    ctx,
                    ftr,
                    Rect::new(inner.x, cur_y.saturating_add(b_h), inner.width, f_h),
                );
            }
        }
        Node::Disclosure {
            id,
            open,
            summary,
            body,
            disabled,
        } => {
            let focused = ctx.is_focused(id);
            if !disabled {
                ctx.register_focusable(id.clone());
            }
            ctx.register_hit(id.clone(), Rect::new(rect.x, rect.y, rect.width, 1));
            let glyph = if *open {
                ctx.glyphs.disclosure_open()
            } else {
                ctx.glyphs.disclosure_closed()
            };
            let st = if *disabled {
                CellStyle::plain().tone(Tone::Muted).dim()
            } else if focused {
                CellStyle::plain().focus_border().bold().reverse()
            } else {
                CellStyle::plain().tone(Tone::Strong).bold()
            };
            let line = format!("{glyph} {}", flatten_node_inline(summary, ctx.glyphs));
            let fitted = truncate_graphemes(&line, usize::from(rect.width), ctx.glyphs.ellipsis());
            let _ = ctx
                .grid
                .write_str(rect.x, rect.y, rect.width, &fitted, st, None);
            if *open && rect.height > 1 && rect.width > 2 {
                paint_node(
                    ctx,
                    body,
                    Rect::new(rect.x + 2, rect.y + 1, rect.width - 2, rect.height - 1),
                );
            }
        }
        Node::Tabs {
            id,
            active,
            tabs,
            panel,
            ..
        } => {
            ctx.register_hit(id.clone(), Rect::new(rect.x, rect.y, rect.width, 1));
            let mut x = rect.x;
            for tab in tabs {
                if x >= rect.right() {
                    break;
                }
                let is_active = tab.key == *active;
                let focused = ctx.is_focused(&tab.id);
                if !tab.disabled {
                    ctx.register_focusable(tab.id.clone());
                }
                let mut text = flatten_node_inline(&tab.label, ctx.glyphs);
                if let Some(badge) = &tab.badge {
                    let b = flatten_node_inline(badge, ctx.glyphs);
                    if !b.is_empty() {
                        text.push(' ');
                        text.push_str(&b);
                    }
                }
                let chip = if is_active {
                    format!("[{text}]")
                } else {
                    format!(" {text} ")
                };
                let style = if tab.disabled {
                    CellStyle::plain().tone(Tone::Muted).dim()
                } else if focused {
                    CellStyle::plain().focus_border().bold().reverse()
                } else if is_active {
                    CellStyle::plain().tone(Tone::Accent).bold().underline()
                } else {
                    CellStyle::plain().tone(Tone::Muted)
                };
                let rem = rect.right().saturating_sub(x);
                let w = ctx.grid.write_str(x, rect.y, rem, &chip, style, None);
                ctx.register_hit(tab.id.clone(), Rect::new(x, rect.y, w.max(1), 1));
                x = x.saturating_add(w).saturating_add(1);
            }
            if rect.height >= 2 {
                let rule = ctx.glyphs.h_line().repeat(usize::from(rect.width));
                let _ = ctx.grid.write_str(
                    rect.x,
                    rect.y + 1,
                    rect.width,
                    &rule,
                    CellStyle::plain().tone(Tone::Muted).dim(),
                    None,
                );
            }
            if rect.height > 2 {
                paint_node(
                    ctx,
                    panel,
                    Rect::new(rect.x, rect.y + 2, rect.width, rect.height - 2),
                );
            }
        }
        Node::Callout {
            id,
            tone,
            icon,
            title,
            body,
            actions,
            ..
        } => {
            if let Some(cid) = id {
                ctx.register_hit(cid.clone(), rect);
            }
            let bg = CellStyle::plain().bg(CellBg::ToneBg(*tone));
            ctx.grid.fill_rect(rect, bg);
            let bar_style = bg.tone(*tone).bold();
            for dy in 0..rect.height {
                let _ = ctx.grid.put_grapheme(
                    rect.x,
                    rect.y + dy,
                    ctx.glyphs.thick_v_bar(),
                    bar_style,
                    None,
                );
            }
            let inner_x = rect.x.saturating_add(2);
            let inner_w = rect.width.saturating_sub(2);
            if inner_w == 0 {
                return;
            }
            let mut y = rect.y;
            let mut body_x = inner_x;
            let mut body_w = inner_w;
            if let Some(t) = title {
                let prefix = icon
                    .map(|ic| format!("{} ", icon_glyph(ic, ctx.glyphs)))
                    .unwrap_or_default();
                let line = format!("{prefix}{}", flatten_node_inline(t, ctx.glyphs));
                let fitted = truncate_graphemes(&line, usize::from(inner_w), ctx.glyphs.ellipsis());
                let _ =
                    ctx.grid
                        .write_str(inner_x, y, inner_w, &fitted, bg.tone(*tone).bold(), None);
                y = y.saturating_add(1);
            } else if let Some(ic) = icon {
                let g = icon_glyph(*ic, ctx.glyphs);
                let w = ctx
                    .grid
                    .write_str(inner_x, y, inner_w, g, bg.tone(*tone).bold(), None);
                let shift = w.saturating_add(1).min(inner_w);
                body_x = inner_x.saturating_add(shift);
                body_w = inner_w.saturating_sub(shift);
            }
            let act_h = u16::from(!actions.is_empty());
            let body_h = rect.bottom().saturating_sub(y).saturating_sub(act_h);
            if body_h > 0 && body_w > 0 {
                paint_node(ctx, body, Rect::new(body_x, y, body_w, body_h));
                y = y.saturating_add(body_h);
            }
            if act_h > 0 && y < rect.bottom() {
                let mut ax = inner_x;
                for act in actions {
                    if ax >= rect.right() {
                        break;
                    }
                    let aw = (display_width(&flatten_node_inline(act, ctx.glyphs))
                        .min(usize::from(u16::MAX) - 4) as u16
                        + 4)
                    .min(rect.right().saturating_sub(ax));
                    paint_node(ctx, act, Rect::new(ax, y, aw, 1));
                    ax = ax.saturating_add(aw).saturating_add(1);
                }
            }
        }
        Node::Button {
            id,
            variant,
            tone,
            label,
            icon,
            shortcut,
            disabled,
            loading,
            ..
        } => paint_button(
            ctx, rect, id, *variant, *tone, label, *icon, *shortcut, *disabled, *loading,
        ),
        Node::TextInput {
            id,
            kind,
            value,
            selection,
            placeholder,
            disabled,
            invalid,
            ..
        } => paint_text_input(
            ctx,
            rect,
            id,
            *kind,
            value,
            *selection,
            placeholder,
            *disabled,
            *invalid,
        ),
        Node::Select {
            id,
            mode,
            options,
            selected,
            placeholder,
            filter,
            disabled,
            invalid,
            ..
        } => paint_select(
            ctx,
            rect,
            id,
            *mode,
            options,
            selected,
            placeholder.as_deref(),
            filter.as_deref(),
            *disabled,
            *invalid,
        ),
        Node::Toggle {
            id,
            kind,
            state,
            label,
            description,
            disabled,
            invalid,
            ..
        } => paint_toggle(
            ctx,
            rect,
            id,
            *kind,
            *state,
            label,
            description.as_deref(),
            *disabled,
            *invalid,
        ),
        Node::Menu { id, entries, .. } => paint_menu(ctx, rect, id, entries),
        Node::Badge {
            variant,
            tone,
            icon,
            dot,
            label,
            remove_id,
        } => paint_badge(
            ctx,
            rect,
            *variant,
            *tone,
            *icon,
            *dot,
            label,
            remove_id.as_ref(),
        ),
        Node::DataTable {
            id,
            columns,
            rows,
            virtual_window,
            empty,
            ..
        } => paint_data_table(
            ctx,
            rect,
            id,
            columns,
            rows,
            *virtual_window,
            empty.as_deref(),
        ),
        Node::List {
            id,
            items,
            virtual_window,
            empty,
            ..
        } => paint_list(ctx, rect, id, items, *virtual_window, empty.as_deref()),
        Node::Tree { id, nodes, .. } => paint_tree(ctx, rect, id, nodes),
        Node::CodeBlock {
            id,
            title,
            language,
            lines,
            virtual_window,
            ..
        } => paint_code_block(
            ctx,
            rect,
            id,
            title.as_deref(),
            language.as_deref(),
            lines,
            *virtual_window,
        ),
        Node::Progress { kind } => paint_progress(ctx, rect, kind),
        Node::Chart(spec) => paint_chart(ctx, rect, spec),
        Node::FlowCanvas(spec) => paint_flow(ctx, rect, spec),
    }
}

fn is_naturally_scrollable(node: &Node) -> bool {
    match node {
        Node::ScrollArea { .. }
        | Node::List { .. }
        | Node::DataTable { .. }
        | Node::CodeBlock { .. } => true,
        Node::AtDepth { child, .. } | Node::Frame { child, .. } => is_naturally_scrollable(child),
        Node::Memo { child, .. } => is_naturally_scrollable(child),
        _ => false,
    }
}

fn paint_stack(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    axis: Axis,
    gap: Space,
    justify: Justify,
    padding: Space,
    children: &[surco_core::v1::StackItem],
) {
    let raw_pad = space_cells(padding).min(1);
    let pad_x = if rect.width <= 4 { 0 } else { raw_pad };
    let pad_y = if rect.height <= 2 { 0 } else { raw_pad };
    let inner = rect.inset(pad_x, pad_y);
    if inner.is_empty() || children.is_empty() {
        return;
    }
    let g = space_cells(gap);
    let active: Vec<&surco_core::v1::StackItem> = children
        .iter()
        .filter(|c| !matches!(c.node, Node::Empty))
        .collect();
    if active.is_empty() {
        return;
    }

    match axis {
        Axis::Vertical => {
            let gap_count = u16::try_from(active.len().saturating_sub(1)).unwrap_or(u16::MAX);
            let total_gaps = g.saturating_mul(gap_count);
            let avail_h = inner.height.saturating_sub(total_gaps);

            let mut weights = vec![0u32; active.len()];
            let mut fixed = vec![0u16; active.len()];
            let mut fixed_sum = 0u32;
            let mut weight_sum = 0u32;

            for (i, item) in active.iter().enumerate() {
                if matches!(item.node, Node::Spacer) {
                    weights[i] = 1;
                    weight_sum += 1;
                } else {
                    match item.flex {
                        Flex::Grow(w) => {
                            let eff = u32::from(w.max(1));
                            weights[i] = eff;
                            weight_sum += eff;
                        }
                        Flex::Fixed | Flex::Auto => {
                            let h = measure_node_height(&item.node, inner.width);
                            fixed[i] = h;
                            fixed_sum += u32::from(h);
                        }
                    }
                }
            }

            if fixed_sum > u32::from(avail_h) {
                for (i, item) in active.iter().enumerate() {
                    if weights[i] == 0
                        && matches!(item.flex, Flex::Auto)
                        && is_naturally_scrollable(&item.node)
                    {
                        fixed_sum = fixed_sum.saturating_sub(u32::from(fixed[i]));
                        fixed[i] = 0;
                        weights[i] = 1;
                        weight_sum += 1;
                    }
                }
            }

            let mut heights = fixed;
            let remaining = avail_h.saturating_sub(fixed_sum.min(u32::from(u16::MAX)) as u16);
            if weight_sum > 0 && remaining > 0 {
                let mut distributed = 0u16;
                let mut flex_indices = Vec::new();
                for (i, &w) in weights.iter().enumerate() {
                    if w > 0 {
                        let share = ((u32::from(remaining) * w) / weight_sum) as u16;
                        heights[i] = share;
                        distributed = distributed.saturating_add(share);
                        flex_indices.push(i);
                    }
                }
                let mut extra = remaining.saturating_sub(distributed);
                for &idx in &flex_indices {
                    if extra == 0 {
                        break;
                    }
                    heights[idx] = heights[idx].saturating_add(1);
                    extra -= 1;
                }
            }

            let used_sum: u16 = heights
                .iter()
                .copied()
                .fold(0u16, u16::saturating_add)
                .saturating_add(total_gaps);
            let spare = inner.height.saturating_sub(used_sum);
            let (mut y, extra_gap) = match justify {
                Justify::Start => (inner.y, 0u16),
                Justify::Center => (inner.y.saturating_add(spare / 2), 0),
                Justify::End => (inner.y.saturating_add(spare), 0),
                Justify::SpaceBetween if active.len() > 1 => (inner.y, spare / gap_count.max(1)),
                Justify::SpaceAround => {
                    let denom = u16::try_from(active.len()).unwrap_or(u16::MAX).max(1);
                    let per = spare / denom;
                    (inner.y.saturating_add(per / 2), per)
                }
                Justify::SpaceBetween => (inner.y, 0),
            };

            for (i, item) in active.iter().enumerate() {
                if y >= inner.bottom() {
                    break;
                }
                let h = heights[i].min(inner.bottom().saturating_sub(y));
                if h > 0 {
                    paint_node(ctx, &item.node, Rect::new(inner.x, y, inner.width, h));
                }
                y = y
                    .saturating_add(h)
                    .saturating_add(g)
                    .saturating_add(extra_gap);
            }
        }
        Axis::Horizontal => {
            let gap_count = u16::try_from(active.len().saturating_sub(1)).unwrap_or(u16::MAX);
            let total_gaps = g.saturating_mul(gap_count);
            let avail_w = inner.width.saturating_sub(total_gaps);
            let mut widths = vec![0u16; active.len()];
            let mut weights = vec![0u32; active.len()];
            let mut fixed_sum = 0u32;
            let mut weight_sum = 0u32;

            for (i, item) in active.iter().enumerate() {
                if matches!(item.node, Node::Spacer) {
                    weights[i] = 1;
                    weight_sum += 1;
                } else {
                    match item.flex {
                        Flex::Grow(w) => {
                            let eff = u32::from(w.max(1));
                            weights[i] = eff;
                            weight_sum += eff;
                        }
                        Flex::Fixed | Flex::Auto => {
                            let est = estimate_inline_width(&item.node, ctx.glyphs, ctx.key_style);
                            widths[i] = est;
                            fixed_sum += u32::from(est);
                        }
                    }
                }
            }

            // When Flex::Auto items overflow `avail_w`, shrink them proportionally so trailing
            // controls (such as action buttons) remain visible and reachable in HitMap/FocusOrder.
            if fixed_sum > u32::from(avail_w) && avail_w > 0 {
                let mut auto_sum = 0u32;
                let mut non_auto_sum = 0u32;
                for (i, item) in active.iter().enumerate() {
                    if weights[i] == 0 {
                        if matches!(item.flex, Flex::Auto) {
                            auto_sum += u32::from(widths[i]);
                        } else {
                            non_auto_sum += u32::from(widths[i]);
                        }
                    }
                }
                if auto_sum > 0 {
                    let target_auto = u32::from(avail_w).saturating_sub(non_auto_sum);
                    let mut shrunk_total = 0u32;
                    for (i, item) in active.iter().enumerate() {
                        if weights[i] == 0 && matches!(item.flex, Flex::Auto) {
                            let scaled = ((u128::from(widths[i]) * u128::from(target_auto))
                                / u128::from(auto_sum))
                                as u16;
                            widths[i] = scaled.max(u16::from(target_auto > 0));
                            shrunk_total += u32::from(widths[i]);
                        }
                    }
                    // Trim excess if rounding pushed sum slightly over target_auto.
                    while shrunk_total > target_auto {
                        let Some((idx, _)) = active
                            .iter()
                            .enumerate()
                            .filter(|&(i, it)| {
                                weights[i] == 0 && matches!(it.flex, Flex::Auto) && widths[i] > 1
                            })
                            .max_by_key(|&(i, _)| widths[i])
                        else {
                            break;
                        };
                        widths[idx] -= 1;
                        shrunk_total -= 1;
                    }
                    fixed_sum = non_auto_sum + shrunk_total;
                }
            }

            let remaining = avail_w.saturating_sub(fixed_sum.min(u32::from(u16::MAX)) as u16);
            if weight_sum > 0 && remaining > 0 {
                let mut distributed = 0u16;
                let mut flex_indices = Vec::new();
                for (i, &w) in weights.iter().enumerate() {
                    if w > 0 {
                        let share = ((u32::from(remaining) * w) / weight_sum) as u16;
                        widths[i] = share;
                        distributed = distributed.saturating_add(share);
                        flex_indices.push(i);
                    }
                }
                let mut extra = remaining.saturating_sub(distributed);
                for &idx in &flex_indices {
                    if extra == 0 {
                        break;
                    }
                    widths[idx] = widths[idx].saturating_add(1);
                    extra -= 1;
                }
            }

            let used_sum: u16 = widths
                .iter()
                .copied()
                .fold(0u16, u16::saturating_add)
                .saturating_add(total_gaps);
            let spare = inner.width.saturating_sub(used_sum);
            let (mut x, extra_gap) = match justify {
                Justify::Start => (inner.x, 0u16),
                Justify::Center => (inner.x.saturating_add(spare / 2), 0),
                Justify::End => (inner.x.saturating_add(spare), 0),
                Justify::SpaceBetween if active.len() > 1 => (inner.x, spare / gap_count.max(1)),
                Justify::SpaceAround => {
                    let denom = u16::try_from(active.len()).unwrap_or(u16::MAX).max(1);
                    let per = spare / denom;
                    (inner.x.saturating_add(per / 2), per)
                }
                Justify::SpaceBetween => (inner.x, 0),
            };

            for (i, item) in active.iter().enumerate() {
                if x >= inner.right() {
                    break;
                }
                let w = widths[i].min(inner.right().saturating_sub(x));
                if w > 0 {
                    paint_node(ctx, &item.node, Rect::new(x, inner.y, w, inner.height));
                }
                x = x
                    .saturating_add(w)
                    .saturating_add(g)
                    .saturating_add(extra_gap);
            }
        }
    }
}

fn estimate_inline_width(
    node: &Node,
    glyphs: GlyphSet,
    key_style: surco_core::v1::KeyLabelStyle,
) -> u16 {
    let w = match node {
        Node::Button {
            label,
            icon,
            shortcut,
            loading,
            ..
        } => {
            let mut n = display_width(&flatten_node_inline(label, glyphs)) + 4;
            if *loading || icon.is_some() {
                n += 2;
            }
            if let Some(sc) = shortcut {
                n += display_width(&sc.format_label(key_style)) + 3;
            }
            n
        }
        Node::TextInput {
            value, placeholder, ..
        } => display_width(if value.is_empty() { placeholder } else { value }).clamp(12, 28) + 4,
        Node::Select { .. } => display_width(&flatten_node_inline(node, glyphs)).clamp(8, 24) + 6,
        _ => display_width(&flatten_node_inline(node, glyphs)).max(1),
    };
    w.min(usize::from(u16::MAX)) as u16
}

fn paint_grid(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    columns: GridColumns,
    gap: Space,
    items: &[surco_core::v1::GridItem],
) {
    let cols = resolve_grid_columns(columns, rect.width);
    let g = space_cells(gap);
    let col_w = rect
        .width
        .saturating_sub(g.saturating_mul(cols.saturating_sub(1)))
        .checked_div(cols)
        .unwrap_or(1)
        .max(1);

    let mut y = rect.y;
    let mut i = 0usize;
    while i < items.len() && y < rect.bottom() {
        let mut row_items = Vec::new();
        let mut col_used = 0u16;
        let mut row_h = 0u16;
        while i < items.len() {
            let span = u16::from(items[i].col_span).clamp(1, cols);
            if col_used + span > cols && col_used > 0 {
                break;
            }
            let span_w = col_w
                .saturating_mul(span)
                .saturating_add(g.saturating_mul(span.saturating_sub(1)));
            row_h = row_h.max(measure_node_height(&items[i].node, span_w));
            row_items.push((col_used, span_w, &items[i].node));
            col_used += span;
            i += 1;
        }
        let clipped_h = row_h.min(rect.bottom().saturating_sub(y));
        for (start_col, span_w, node) in row_items {
            let x = rect
                .x
                .saturating_add(start_col.saturating_mul(col_w.saturating_add(g)));
            let w = span_w.min(rect.right().saturating_sub(x));
            paint_node(ctx, node, Rect::new(x, y, w, clipped_h));
        }
        y = y.saturating_add(clipped_h).saturating_add(g);
    }
}

fn resolve_grid_columns(columns: GridColumns, width: u16) -> u16 {
    match columns {
        GridColumns::Fixed(n) => u16::from(n).max(1),
        GridColumns::Responsive(track) => {
            let min_track = match track {
                TrackSize::Sm => 18,
                TrackSize::Md => 28,
                TrackSize::Lg => 40,
            };
            (width / min_track).max(1)
        }
    }
}

fn apply_measure(width: u16, measure: Option<Measure>) -> u16 {
    let Some(m) = measure else {
        return width;
    };
    let cap = match m {
        Measure::Narrow => 56,
        Measure::Reading => 78,
        Measure::Wide => 120,
        Measure::Full => width,
        Measure::Viewport(ViewportClass::Compact) => 45,
        Measure::Viewport(ViewportClass::Medium) => 80,
        Measure::Viewport(ViewportClass::Expanded) => 120,
    };
    width.min(cap)
}

fn split_span(total: u16, ratio_percent: u8) -> (u16, u16) {
    if total <= 1 {
        return (total, 0);
    }
    let avail = total - 1;
    let pct = u32::from(ratio_percent.clamp(10, 90));
    let first =
        ((u32::from(avail) * pct) / 100).clamp(1, u32::from(avail.saturating_sub(1).max(1))) as u16;
    let second = avail.saturating_sub(first);
    (first, second)
}
