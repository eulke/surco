//! Pure terminal cell box-drawing renderer for [`GraphSpec`].
//!
//! Draws directed layered DAGs directly into [`CellGrid`] with Unicode or
//! strict ASCII box corners, orthogonal edge joints, `Through` corridor routing,
//! cycle back-edges, edge labels, and automatic orientation/outline fallback
//! when the viewport is too narrow. Emits zero ANSI escape sequences.

use std::collections::{BTreeMap, BTreeSet};

use surco_core::v1::graph::{EdgeKind, EdgeRole, GraphNode, GraphSpec};
use surco_tokens::v2::{Theme, Tone};

use crate::color::{CellStyle, ColorDepth};
use crate::glyph::{
    GlyphSet, display_width, icon_glyph, sanitize_inline_text, truncate_graphemes, wrap_graphemes,
};
use crate::grid::CellGrid;

const MAX_LABEL_CELLS: usize = 24;
const SIBLING_GAP_H: usize = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Ways {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CanvasCell {
    Empty,
    Glyph(String, CellStyle),
    Line(Ways, EdgeKind, CellStyle),
}

struct LineCanvas {
    width: usize,
    height: usize,
    cells: Vec<Vec<CanvasCell>>,
}

impl LineCanvas {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            cells: vec![vec![CanvasCell::Empty; width]; height],
        }
    }

    fn put_glyph(&mut self, x: usize, y: usize, glyph: impl Into<String>, style: CellStyle) {
        if let Some(slot) = self.cells.get_mut(y).and_then(|row| row.get_mut(x)) {
            *slot = CanvasCell::Glyph(glyph.into(), style);
        }
    }

    fn write_text(&mut self, x: usize, y: usize, text: &str, style: CellStyle) {
        let Some(row) = self.cells.get_mut(y) else {
            return;
        };
        let clean = sanitize_inline_text(text);
        let mut col = x;
        for g in unicode_segmentation::UnicodeSegmentation::graphemes(clean.as_str(), true) {
            let w = crate::glyph::grapheme_width(g);
            if w == 0 {
                continue;
            }
            if col + w > self.width {
                break;
            }
            row[col] = CanvasCell::Glyph(g.to_string(), style);
            for off in 1..w {
                row[col + off] = CanvasCell::Empty;
            }
            col += w;
        }
    }

    fn through(&mut self, x: usize, y: usize, ways: Ways, kind: EdgeKind, style: CellStyle) {
        let Some(slot) = self.cells.get_mut(y).and_then(|row| row.get_mut(x)) else {
            return;
        };
        match slot {
            CanvasCell::Empty => *slot = CanvasCell::Line(ways, kind, style),
            CanvasCell::Line(was, prev_kind, _) => {
                *slot = CanvasCell::Line(
                    Ways {
                        up: was.up || ways.up,
                        down: was.down || ways.down,
                        left: was.left || ways.left,
                        right: was.right || ways.right,
                    },
                    if *prev_kind == kind {
                        kind
                    } else {
                        EdgeKind::Arrow
                    },
                    style,
                );
            }
            CanvasCell::Glyph(_, _) => {}
        }
    }

    fn horizontal(&mut self, y: usize, x0: usize, x1: usize, kind: EdgeKind, style: CellStyle) {
        let (left, right) = (x0.min(x1), x0.max(x1));
        for x in left..=right {
            self.through(
                x,
                y,
                Ways {
                    left: x > left,
                    right: x < right,
                    ..Ways::default()
                },
                kind,
                style,
            );
        }
    }

    fn vertical(&mut self, x: usize, y0: usize, y1: usize, kind: EdgeKind, style: CellStyle) {
        let (top, bottom) = (y0.min(y1), y0.max(y1));
        for y in top..=bottom {
            self.through(
                x,
                y,
                Ways {
                    up: y > top,
                    down: y < bottom,
                    ..Ways::default()
                },
                kind,
                style,
            );
        }
    }

    fn is_lines_only(&self, x: usize, y: usize, width: usize) -> bool {
        if x + width > self.width || y >= self.height {
            return false;
        }
        (x..x + width).all(|col| {
            matches!(
                self.cells[y][col],
                CanvasCell::Empty | CanvasCell::Line(_, _, _)
            )
        })
    }

    fn is_free(&self, x: usize, y: usize, width: usize) -> bool {
        if x + width > self.width || y >= self.height {
            return false;
        }
        (x..x + width).all(|col| matches!(self.cells[y][col], CanvasCell::Empty))
    }

    fn into_cell_grid(self, target_width: u16, title: Option<&str>, glyphs: GlyphSet) -> CellGrid {
        let title_rows = usize::from(title.is_some());
        let total_h = (self.height + title_rows).min(usize::from(u16::MAX)) as u16;
        let mut grid = CellGrid::new(target_width, total_h);
        if let Some(t) = title {
            let clean = sanitize_inline_text(t);
            let fitted = truncate_graphemes(&clean, usize::from(target_width), glyphs.ellipsis());
            let _ = grid.write_str(
                0,
                0,
                target_width,
                &fitted,
                CellStyle::plain().tone(Tone::Strong).bold(),
                None,
            );
        }
        for (y, row) in self.cells.iter().enumerate() {
            let dst_y = (y + title_rows).min(usize::from(u16::MAX)) as u16;
            if dst_y >= grid.height() {
                break;
            }
            let mut x = 0usize;
            while x < row.len() && x < usize::from(target_width) {
                match &row[x] {
                    CanvasCell::Empty => {
                        x += 1;
                    }
                    CanvasCell::Glyph(sym, style) => {
                        let used = grid.put_grapheme(x as u16, dst_y, sym, *style, None);
                        x += usize::from(used.max(1));
                    }
                    CanvasCell::Line(ways, kind, style) => {
                        let ch = glyphs.box_joint(ways.up, ways.down, ways.left, ways.right, *kind);
                        let mut buf = [0u8; 4];
                        let s = ch.encode_utf8(&mut buf);
                        let _ = grid.put_grapheme(x as u16, dst_y, s, *style, None);
                        x += 1;
                    }
                }
            }
        }
        grid
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum LayerEl {
    Node(usize),
    Through(usize),
}

struct PreparedEdge {
    from: usize,
    to: usize,
    label: Option<String>,
    kind: EdgeKind,
    role: EdgeRole,
}

struct PreparedGraph {
    nodes: Vec<GraphNode>,
    box_lines: Vec<Vec<String>>,
    sizes: Vec<(usize, usize)>,
    edges: Vec<PreparedEdge>,
    layers: Vec<Vec<LayerEl>>,
    depths: Vec<usize>,
    routes: Vec<(usize, Vec<LayerEl>)>,
    back: Vec<usize>,
}

/// Renders a static [`GraphSpec`] into a bounded [`CellGrid`] using layered
/// box-drawing with Unicode or ASCII glyphs, falling back cleanly to the
/// alternate axis or compact outline when `width` is too narrow.
#[must_use]
pub fn render_graph(
    spec: &GraphSpec,
    width: u16,
    _theme: &Theme,
    _color_depth: ColorDepth,
    glyphs: GlyphSet,
) -> CellGrid {
    if width == 0 {
        return CellGrid::new(0, 0);
    }
    if spec.nodes.is_empty() {
        let h = u16::from(spec.title.is_some());
        let mut grid = CellGrid::new(width, h);
        if let Some(t) = &spec.title {
            let fitted = truncate_graphemes(t, usize::from(width), glyphs.ellipsis());
            let _ = grid.write_str(
                0,
                0,
                width,
                &fitted,
                CellStyle::plain().tone(Tone::Strong).bold(),
                None,
            );
        }
        return grid;
    }

    let prepared = prepare_graph(spec, glyphs);
    let max_w = usize::from(width);
    let prefer_horizontal = spec.direction.is_horizontal();
    let reversed = spec.direction.is_reversed();

    let drawn = draw_oriented(&prepared, prefer_horizontal, reversed, max_w, glyphs)
        .or_else(|| draw_oriented(&prepared, !prefer_horizontal, false, max_w, glyphs));

    if let Some(canvas) = drawn {
        return canvas.into_cell_grid(width, spec.title.as_deref(), glyphs);
    }

    render_outline_fallback(spec, width, glyphs)
}

fn prepare_graph(spec: &GraphSpec, glyphs: GlyphSet) -> PreparedGraph {
    let mut id_map: BTreeMap<&str, usize> = BTreeMap::new();
    let mut nodes = spec.nodes.clone();
    for (i, n) in nodes.iter().enumerate() {
        id_map.insert(n.id.as_str(), i);
    }

    // Fold self-loops into node notes and coalesce parallel edges sharing `(from, to)`.
    let mut self_loops: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut merged: Vec<PreparedEdge> = Vec::new();
    let mut seen_pair: BTreeMap<(usize, usize), usize> = BTreeMap::new();

    for e in &spec.edges {
        let (Some(&from), Some(&to)) = (id_map.get(e.from.as_str()), id_map.get(e.to.as_str()))
        else {
            continue;
        };
        if from == to {
            let tag = match &e.label {
                Some(lbl) if !lbl.is_empty() => format!("{} {lbl}", glyphs.arrow_right()),
                _ => glyphs.arrow_right().to_string(),
            };
            self_loops.entry(from).or_default().push(tag);
            continue;
        }
        if let Some(&idx) = seen_pair.get(&(from, to)) {
            if let Some(lbl) = &e.label
                && !lbl.is_empty()
            {
                let cur = &mut merged[idx];
                cur.label = Some(match &cur.label {
                    Some(prev) => format!("{prev} / {lbl}"),
                    None => lbl.clone(),
                });
            }
        } else {
            seen_pair.insert((from, to), merged.len());
            merged.push(PreparedEdge {
                from,
                to,
                label: e.label.clone().filter(|s| !s.is_empty()),
                kind: e.kind,
                role: e.role,
            });
        }
    }

    for (idx, tags) in self_loops {
        if let Some(node) = nodes.get_mut(idx) {
            let joined = tags.join(", ");
            node.note = Some(match &node.note {
                Some(prev) => format!("{prev} ({joined})"),
                None => joined,
            });
        }
    }

    let box_lines: Vec<Vec<String>> = nodes
        .iter()
        .map(|node| {
            let head = match node.icon {
                Some(ic) => format!("{} {}", icon_glyph(ic, glyphs), node.label),
                None => node.label.clone(),
            };
            let mut lines = wrap_graphemes(&head, MAX_LABEL_CELLS);
            if let Some(note) = &node.note {
                lines.extend(wrap_graphemes(note, MAX_LABEL_CELLS));
            }
            lines
        })
        .collect();

    let sizes: Vec<(usize, usize)> = box_lines
        .iter()
        .map(|lines| {
            let widest = lines.iter().map(|l| display_width(l)).max().unwrap_or(1);
            (widest + 4, lines.len() + 2)
        })
        .collect();

    let n = nodes.len();
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (ei, e) in merged.iter().enumerate() {
        adj[e.from].push((ei, e.to));
    }

    // Cycle-breaking DFS.
    let mut back_set = BTreeSet::new();
    let mut state = vec![0u8; n];
    for start in 0..n {
        if state[start] != 0 {
            continue;
        }
        let mut stack = vec![(start, 0usize)];
        state[start] = 1;
        while let Some(&(node, next)) = stack.last() {
            if next >= adj[node].len() {
                state[node] = 2;
                stack.pop();
                continue;
            }
            if let Some(top) = stack.last_mut() {
                top.1 = next + 1;
            }
            let (ei, to) = adj[node][next];
            if merged[ei].role == EdgeRole::LoopBack {
                back_set.insert(ei);
                continue;
            }
            match state[to] {
                1 => {
                    back_set.insert(ei);
                }
                0 => {
                    state[to] = 1;
                    stack.push((to, 0));
                }
                _ => {}
            }
        }
    }

    let forward: Vec<usize> = (0..merged.len())
        .filter(|ei| !back_set.contains(ei))
        .collect();
    let mut depths = vec![0usize; n];
    for _ in 0..n {
        let mut moved = false;
        for &ei in &forward {
            let (from, to) = (merged[ei].from, merged[ei].to);
            if depths[to] < depths[from] + 1 {
                depths[to] = depths[from] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }

    let layer_count = depths.iter().copied().max().map_or(0, |d| d + 1);
    let mut layers: Vec<Vec<LayerEl>> = vec![Vec::new(); layer_count];
    for (idx, &d) in depths.iter().enumerate() {
        layers[d].push(LayerEl::Node(idx));
    }

    let mut routes = Vec::with_capacity(forward.len());
    for &ei in &forward {
        let (from, to) = (merged[ei].from, merged[ei].to);
        let mut path = vec![LayerEl::Node(from)];
        for between in layers.iter_mut().take(depths[to]).skip(depths[from] + 1) {
            between.push(LayerEl::Through(ei));
            path.push(LayerEl::Through(ei));
        }
        path.push(LayerEl::Node(to));
        routes.push((ei, path));
    }

    let back: Vec<usize> = back_set.into_iter().collect();

    PreparedGraph {
        nodes,
        box_lines,
        sizes,
        edges: merged,
        layers,
        depths,
        routes,
        back,
    }
}

fn draw_oriented(
    prep: &PreparedGraph,
    horizontal: bool,
    reversed: bool,
    max_width: usize,
    glyphs: GlyphSet,
) -> Option<LineCanvas> {
    if prep
        .edges
        .iter()
        .filter_map(|e| e.label.as_deref())
        .any(|l| display_width(l) > MAX_LABEL_CELLS)
    {
        return None;
    }
    if horizontal {
        draw_horizontal(prep, reversed, max_width, glyphs)
    } else {
        draw_vertical(prep, reversed, max_width, glyphs)
    }
}

fn draw_node_box(
    canvas: &mut LineCanvas,
    prep: &PreparedGraph,
    node_idx: usize,
    (x, y): (usize, usize),
    glyphs: GlyphSet,
) {
    let node = &prep.nodes[node_idx];
    let (w, h) = prep.sizes[node_idx];
    let [tl, tr, bl, br] = glyphs.graph_corners(node.shape);
    let border_style = if node.tone == Tone::Default {
        CellStyle::plain().tone(Tone::Muted)
    } else {
        CellStyle::plain().tone(node.tone)
    };
    let text_style = CellStyle::plain()
        .tone(if node.tone == Tone::Default {
            Tone::Strong
        } else {
            node.tone
        })
        .bold();
    let note_style = CellStyle::plain().tone(Tone::Muted);

    let h_bar = glyphs.h_line();
    let v_bar = glyphs.v_line();

    canvas.put_glyph(x, y, tl.to_string(), border_style);
    canvas.put_glyph(x + w - 1, y, tr.to_string(), border_style);
    canvas.put_glyph(x, y + h - 1, bl.to_string(), border_style);
    canvas.put_glyph(x + w - 1, y + h - 1, br.to_string(), border_style);
    for col in (x + 1)..(x + w - 1) {
        canvas.put_glyph(col, y, h_bar, border_style);
        canvas.put_glyph(col, y + h - 1, h_bar, border_style);
    }
    for row in 1..(h - 1) {
        canvas.put_glyph(x, y + row, v_bar, border_style);
        canvas.put_glyph(x + w - 1, y + row, v_bar, border_style);
        if let Some(line) = prep.box_lines[node_idx].get(row - 1) {
            let st = if row == 1 { text_style } else { note_style };
            canvas.write_text(x + 2, y + row, line, st);
        }
    }
}

fn draw_horizontal(
    prep: &PreparedGraph,
    reversed: bool,
    max_width: usize,
    glyphs: GlyphSet,
) -> Option<LineCanvas> {
    let layer_count = prep.layers.len();
    if layer_count == 0 {
        return None;
    }

    // Channel layout between layers: channels[0..=layer_count], indexed in visual order.
    let vis_ch = |logical_ch: usize| -> usize {
        if reversed {
            layer_count - logical_ch
        } else {
            logical_ch
        }
    };
    let mut ch_runs = vec![0usize; layer_count + 1];
    let mut ch_arrives = vec![false; layer_count + 1];
    let mut ch_label = vec![0usize; layer_count + 1];
    let mut route_lanes: Vec<Vec<usize>> = Vec::with_capacity(prep.routes.len());

    for (ei, path) in &prep.routes {
        let first = prep.depths[prep.edges[*ei].from];
        let steps = path.len().saturating_sub(1);
        let mut lanes = Vec::with_capacity(steps);
        for step in 0..steps {
            let ch = vis_ch(first + step + 1);
            let lane = ch_runs[ch];
            ch_runs[ch] += 1;
            if step + 1 == steps {
                ch_arrives[ch] = true;
                if let Some(lbl) = &prep.edges[*ei].label {
                    ch_label[ch] = ch_label[ch].max(display_width(lbl));
                }
            }
            lanes.push(lane);
        }
        route_lanes.push(lanes);
    }

    let mut back_lanes = Vec::with_capacity(prep.back.len());
    for &ei in &prep.back {
        let from_l = prep.depths[prep.edges[ei].from];
        let to_l = prep.depths[prep.edges[ei].to];
        let out_ch = vis_ch(from_l + 1);
        let in_ch = vis_ch(to_l);
        let out_lane = ch_runs[out_ch];
        ch_runs[out_ch] += 1;
        let in_lane = ch_runs[in_ch];
        ch_runs[in_ch] += 1;
        ch_arrives[in_ch] = true;
        if let Some(lbl) = &prep.edges[ei].label {
            ch_label[in_ch] = ch_label[in_ch].max(display_width(lbl));
        }
        back_lanes.push((out_lane, in_lane));
    }

    // Vertical centering per layer.
    let layer_heights: Vec<usize> = prep
        .layers
        .iter()
        .map(|layer| {
            layer
                .iter()
                .map(|el| match *el {
                    LayerEl::Node(i) => prep.sizes[i].1,
                    LayerEl::Through(_) => 1,
                })
                .sum::<usize>()
                + layer.len().saturating_sub(1)
        })
        .collect();
    let max_h = layer_heights.iter().copied().max().unwrap_or(1);
    let mut ys: Vec<Vec<usize>> = Vec::with_capacity(layer_count);
    for (layer, &lh) in prep.layers.iter().zip(&layer_heights) {
        let mut y = (max_h - lh) / 2;
        let mut row = Vec::with_capacity(layer.len());
        for el in layer {
            row.push(y);
            let span = match *el {
                LayerEl::Node(i) => prep.sizes[i].1,
                LayerEl::Through(_) => 1,
            };
            y += span + 1;
        }
        ys.push(row);
    }

    // Compute horizontal column/channel X positions.
    let mut channels: Vec<(usize, usize)> = Vec::with_capacity(layer_count + 1);
    let mut columns: Vec<(usize, usize)> = Vec::with_capacity(layer_count);
    let mut x = 0usize;
    for ch in 0..=layer_count {
        let between = ch > 0 && ch < layer_count;
        let lbl_w = if ch_label[ch] > 0 {
            ch_label[ch] + 2
        } else {
            0
        };
        let stub = usize::from(ch_runs[ch] > 0);
        let mut w = stub + ch_runs[ch] + lbl_w + usize::from(ch_arrives[ch]);
        if between {
            w = w.max(3);
        }
        channels.push((x, w));
        x += w;
        if ch < layer_count {
            let logical_l = if reversed { layer_count - 1 - ch } else { ch };
            let layer = &prep.layers[logical_l];
            let widest = layer
                .iter()
                .filter_map(|el| match *el {
                    LayerEl::Node(i) => Some(prep.sizes[i].0),
                    LayerEl::Through(_) => None,
                })
                .max()
                .unwrap_or(1);
            columns.push((x, widest));
            x += widest;
        }
    }

    let total_w = x;
    if total_w > max_width {
        return None;
    }
    let back_h = if prep.back.is_empty() {
        0
    } else {
        prep.back.len() * 2
    };
    let total_h = max_h + back_h;

    let mut canvas = LineCanvas::new(total_w, total_h);
    let mut node_pos: Vec<(usize, usize)> = vec![(0, 0); prep.nodes.len()];
    let mut through_pos: BTreeMap<(usize, usize), usize> = BTreeMap::new();

    for (l_idx, layer) in prep.layers.iter().enumerate() {
        let visual_l = if reversed {
            layer_count - 1 - l_idx
        } else {
            l_idx
        };
        let col_x = columns[visual_l].0;
        for (at, &el) in layer.iter().enumerate() {
            let y = ys[l_idx][at];
            match el {
                LayerEl::Node(ni) => {
                    draw_node_box(&mut canvas, prep, ni, (col_x, y), glyphs);
                    node_pos[ni] = (col_x, y);
                }
                LayerEl::Through(ei) => {
                    through_pos.insert((ei, l_idx), y);
                }
            }
        }
    }

    let edge_style = CellStyle::plain().tone(Tone::Muted);
    let label_style = CellStyle::plain().tone(Tone::Default);

    // Draw forward routes (if reversed, route right-to-left cleanly).
    for ((ei, path), lanes) in prep.routes.iter().zip(&route_lanes) {
        let edge = &prep.edges[*ei];
        let first = prep.depths[edge.from];
        for (step, pair) in path.windows(2).enumerate() {
            let (from_l, to_l) = (first + step, first + step + 1);
            let (vis_from, vis_to) = if reversed {
                (layer_count - 1 - from_l, layer_count - 1 - to_l)
            } else {
                (from_l, to_l)
            };
            let (sy, sx) = match pair[0] {
                LayerEl::Node(ni) => {
                    let (nx, ny) = node_pos[ni];
                    let (nw, nh) = prep.sizes[ni];
                    let edge_x = if reversed { nx } else { nx + nw - 1 };
                    (ny + nh / 2, edge_x)
                }
                LayerEl::Through(te) => {
                    let ty = through_pos.get(&(te, from_l)).copied().unwrap_or(0);
                    let (cx, cw) = columns[vis_from];
                    let edge_x = if reversed { cx } else { cx + cw - 1 };
                    (ty, edge_x)
                }
            };
            let ch_idx = if reversed { vis_from } else { vis_to };
            let (ch_x, ch_w) = channels[ch_idx];
            if ch_w == 0 {
                continue;
            }
            let lane_x = if reversed {
                (ch_x + ch_w.saturating_sub(1))
                    .saturating_sub(lanes[step])
                    .max(ch_x)
            } else {
                (ch_x + 1 + lanes[step]).min(ch_x + ch_w - 1)
            };
            let (ty, tx) = match pair[1] {
                LayerEl::Node(ni) => {
                    let (nx, ny) = node_pos[ni];
                    let (nw, nh) = prep.sizes[ni];
                    let head_x = if reversed {
                        nx + nw
                    } else {
                        nx.saturating_sub(1)
                    };
                    (ny + nh / 2, head_x)
                }
                LayerEl::Through(te) => {
                    let y = through_pos.get(&(te, to_l)).copied().unwrap_or(0);
                    let (cx, cw) = columns[vis_to];
                    let far_x = if reversed { cx } else { cx + cw - 1 };
                    (y, far_x)
                }
            };

            canvas.horizontal(sy, sx, lane_x, edge.kind, edge_style);
            canvas.vertical(lane_x, sy, ty, edge.kind, edge_style);
            canvas.horizontal(ty, lane_x, tx, edge.kind, edge_style);

            if let LayerEl::Node(_) = pair[1] {
                if edge.kind.points() {
                    let arrow = if reversed {
                        glyphs.arrow_left()
                    } else {
                        glyphs.arrow_right()
                    };
                    canvas.put_glyph(tx, ty, arrow.to_string(), edge_style);
                }
                if let Some(lbl) = &edge.label {
                    let said = format!(" {lbl} ");
                    let lw = display_width(&said);
                    let (start, fits) = if reversed {
                        let s = tx + 1;
                        (s, s + lw <= lane_x)
                    } else {
                        let s = (lane_x + 1).min(tx.saturating_sub(lw));
                        (s, s + lw <= tx)
                    };
                    if fits && canvas.is_lines_only(start, ty, lw) {
                        canvas.write_text(start, ty, &said, label_style);
                    }
                }
            }
        }
    }

    // Draw back-edges along dedicated rows beneath the layers.
    for (idx, (&ei, &(out_lane, in_lane))) in prep.back.iter().zip(&back_lanes).enumerate() {
        let edge = &prep.edges[ei];
        let (fnx, fny) = node_pos[edge.from];
        let (fnw, fnh) = prep.sizes[edge.from];
        let (tnx, tny) = node_pos[edge.to];
        let (tnw, tnh) = prep.sizes[edge.to];
        let sy = fny + fnh / 2;
        let ty = tny + tnh / 2;
        let lane_y = max_h + 1 + idx * 2;
        if lane_y >= total_h {
            break;
        }
        let from_l = prep.depths[edge.from];
        let to_l = prep.depths[edge.to];
        let out_ch = if reversed {
            layer_count - 1 - from_l
        } else {
            from_l + 1
        };
        let in_ch = if reversed { layer_count - to_l } else { to_l };
        let out_x = if reversed {
            (channels[out_ch].0 + channels[out_ch].1.saturating_sub(1))
                .saturating_sub(out_lane)
                .max(channels[out_ch].0)
        } else {
            (channels[out_ch].0 + 1 + out_lane)
                .min(channels[out_ch].0 + channels[out_ch].1.saturating_sub(1))
        };
        let in_x = if reversed {
            (channels[in_ch].0 + channels[in_ch].1.saturating_sub(1))
                .saturating_sub(in_lane)
                .max(channels[in_ch].0)
        } else {
            (channels[in_ch].0 + 1 + in_lane)
                .min(channels[in_ch].0 + channels[in_ch].1.saturating_sub(1))
        };
        let sx = if reversed { fnx } else { fnx + fnw - 1 };
        let head_x = if reversed {
            tnx + tnw
        } else {
            tnx.saturating_sub(1)
        };
        canvas.horizontal(sy, sx, out_x, edge.kind, edge_style);
        canvas.vertical(out_x, sy, lane_y, edge.kind, edge_style);
        canvas.horizontal(lane_y, in_x, out_x, edge.kind, edge_style);
        canvas.vertical(in_x, ty, lane_y, edge.kind, edge_style);
        canvas.horizontal(ty, in_x, head_x, edge.kind, edge_style);
        if edge.kind.points() {
            let arrow = if reversed {
                glyphs.arrow_left()
            } else {
                glyphs.arrow_right()
            };
            canvas.put_glyph(head_x, ty, arrow.to_string(), edge_style);
        }
    }

    Some(canvas)
}

fn draw_vertical(
    prep: &PreparedGraph,
    reversed: bool,
    max_width: usize,
    glyphs: GlyphSet,
) -> Option<LineCanvas> {
    let layer_count = prep.layers.len();
    if layer_count == 0 {
        return None;
    }

    let vis_ch = |logical_ch: usize| -> usize {
        if reversed {
            layer_count - logical_ch
        } else {
            logical_ch
        }
    };
    let mut ch_runs = vec![0usize; layer_count + 1];
    let mut ch_arrives = vec![false; layer_count + 1];
    let mut ch_label = vec![0usize; layer_count + 1];
    let mut route_lanes: Vec<Vec<usize>> = Vec::with_capacity(prep.routes.len());

    for (ei, path) in &prep.routes {
        let first = prep.depths[prep.edges[*ei].from];
        let steps = path.len().saturating_sub(1);
        let mut lanes = Vec::with_capacity(steps);
        for step in 0..steps {
            let ch = vis_ch(first + step + 1);
            let lane = ch_runs[ch];
            ch_runs[ch] += 1;
            if step + 1 == steps {
                ch_arrives[ch] = true;
                if let Some(lbl) = &prep.edges[*ei].label {
                    ch_label[ch] = ch_label[ch].max(display_width(lbl));
                }
            }
            lanes.push(lane);
        }
        route_lanes.push(lanes);
    }

    let mut back_lanes = Vec::with_capacity(prep.back.len());
    for &ei in &prep.back {
        let from_l = prep.depths[prep.edges[ei].from];
        let to_l = prep.depths[prep.edges[ei].to];
        let out_ch = vis_ch(from_l + 1);
        let in_ch = vis_ch(to_l);
        let out_lane = ch_runs[out_ch];
        ch_runs[out_ch] += 1;
        let in_lane = ch_runs[in_ch];
        ch_runs[in_ch] += 1;
        ch_arrives[in_ch] = true;
        back_lanes.push((out_lane, in_lane));
    }

    // Horizontal centering per layer.
    let layer_widths: Vec<usize> = prep
        .layers
        .iter()
        .map(|layer| {
            layer
                .iter()
                .map(|el| match *el {
                    LayerEl::Node(i) => prep.sizes[i].0,
                    LayerEl::Through(_) => 1,
                })
                .sum::<usize>()
                + SIBLING_GAP_H * layer.len().saturating_sub(1)
        })
        .collect();
    let max_inner_w = layer_widths.iter().copied().max().unwrap_or(1);
    let mut xs: Vec<Vec<usize>> = Vec::with_capacity(layer_count);
    for (layer, &lw) in prep.layers.iter().zip(&layer_widths) {
        let mut x = (max_inner_w - lw) / 2;
        let mut row = Vec::with_capacity(layer.len());
        for el in layer {
            row.push(x);
            let span = match *el {
                LayerEl::Node(i) => prep.sizes[i].0,
                LayerEl::Through(_) => 1,
            };
            x += span + SIBLING_GAP_H;
        }
        xs.push(row);
    }

    let mut channels: Vec<(usize, usize)> = Vec::with_capacity(layer_count + 1);
    let mut rows: Vec<(usize, usize)> = Vec::with_capacity(layer_count);
    let mut y = 0usize;
    for ch in 0..=layer_count {
        let between = ch > 0 && ch < layer_count;
        let mut tall = ch_runs[ch] + usize::from(ch_label[ch] > 0) + usize::from(ch_arrives[ch]);
        if between {
            tall = tall.max(2);
        }
        channels.push((y, tall));
        y += tall;
        if ch < layer_count {
            let logical_l = if reversed { layer_count - 1 - ch } else { ch };
            let layer = &prep.layers[logical_l];
            let high = layer
                .iter()
                .filter_map(|el| match *el {
                    LayerEl::Node(i) => Some(prep.sizes[i].1),
                    LayerEl::Through(_) => None,
                })
                .max()
                .unwrap_or(1);
            rows.push((y, high));
            y += high;
        }
    }

    let label_pad = ch_label
        .iter()
        .copied()
        .max()
        .map_or(0, |m| if m == 0 { 0 } else { m + 2 });
    let back_w = if prep.back.is_empty() {
        0
    } else {
        prep.back.len() * 2 + 1
    };
    let total_w = max_inner_w + label_pad + back_w;
    if total_w > max_width {
        return None;
    }
    let total_h = y;

    let mut canvas = LineCanvas::new(total_w, total_h);
    let mut node_pos: Vec<(usize, usize)> = vec![(0, 0); prep.nodes.len()];
    let mut through_x: BTreeMap<(usize, usize), usize> = BTreeMap::new();

    for (l_idx, layer) in prep.layers.iter().enumerate() {
        let visual_l = if reversed {
            layer_count - 1 - l_idx
        } else {
            l_idx
        };
        let row_y = rows[visual_l].0;
        for (at, &el) in layer.iter().enumerate() {
            let x = xs[l_idx][at];
            match el {
                LayerEl::Node(ni) => {
                    draw_node_box(&mut canvas, prep, ni, (x, row_y), glyphs);
                    node_pos[ni] = (x, row_y);
                }
                LayerEl::Through(ei) => {
                    through_x.insert((ei, l_idx), x);
                }
            }
        }
    }

    let edge_style = CellStyle::plain().tone(Tone::Muted);
    let label_style = CellStyle::plain().tone(Tone::Default);

    for ((ei, path), lanes) in prep.routes.iter().zip(&route_lanes) {
        let edge = &prep.edges[*ei];
        let first = prep.depths[edge.from];
        for (step, pair) in path.windows(2).enumerate() {
            let (from_l, to_l) = (first + step, first + step + 1);
            let (vis_from, vis_to) = if reversed {
                (layer_count - 1 - from_l, layer_count - 1 - to_l)
            } else {
                (from_l, to_l)
            };
            let (sx, sy) = match pair[0] {
                LayerEl::Node(ni) => {
                    let (nx, ny) = node_pos[ni];
                    let (nw, nh) = prep.sizes[ni];
                    let edge_y = if reversed { ny } else { ny + nh - 1 };
                    (nx + nw / 2, edge_y)
                }
                LayerEl::Through(te) => {
                    let tx = through_x.get(&(te, from_l)).copied().unwrap_or(0);
                    let (ry, rh) = rows[vis_from];
                    let edge_y = if reversed { ry } else { ry + rh - 1 };
                    (tx, edge_y)
                }
            };
            let ch_idx = if reversed { vis_from } else { vis_to };
            let (ch_y, ch_h) = channels[ch_idx];
            if ch_h == 0 {
                continue;
            }
            let lane_y = if reversed {
                (ch_y + ch_h.saturating_sub(1))
                    .saturating_sub(lanes[step])
                    .max(ch_y)
            } else {
                (ch_y + lanes[step]).min(ch_y + ch_h - 1)
            };
            let (tx, ty) = match pair[1] {
                LayerEl::Node(ni) => {
                    let (nx, ny) = node_pos[ni];
                    let (nw, nh) = prep.sizes[ni];
                    let head_y = if reversed {
                        ny + nh
                    } else {
                        ny.saturating_sub(1)
                    };
                    (nx + nw / 2, head_y)
                }
                LayerEl::Through(te) => {
                    let x = through_x.get(&(te, to_l)).copied().unwrap_or(0);
                    let (ry, rh) = rows[vis_to];
                    let far_y = if reversed { ry } else { ry + rh - 1 };
                    (x, far_y)
                }
            };

            canvas.vertical(sx, sy, lane_y, edge.kind, edge_style);
            canvas.horizontal(lane_y, sx, tx, edge.kind, edge_style);
            canvas.vertical(tx, lane_y, ty, edge.kind, edge_style);

            if let LayerEl::Node(_) = pair[1] {
                if edge.kind.points() {
                    let arrow = if reversed {
                        glyphs.arrow_up()
                    } else {
                        glyphs.arrow_down()
                    };
                    canvas.put_glyph(tx, ty, arrow.to_string(), edge_style);
                }
                if let Some(lbl) = &edge.label {
                    let lw = display_width(lbl);
                    let label_row = if reversed {
                        (ty + 1).min(ch_y + ch_h.saturating_sub(1))
                    } else {
                        (ch_y + ch_runs[ch_idx]).min(ty)
                    };
                    if canvas.is_free(tx + 2, label_row, lw) {
                        canvas.write_text(tx + 2, label_row, lbl, label_style);
                    } else if let Some(lx) = tx.checked_sub(lw + 1)
                        && canvas.is_free(lx, label_row, lw)
                    {
                        canvas.write_text(lx, label_row, lbl, label_style);
                    }
                }
            }
        }
    }

    for (idx, (&ei, &(out_lane, in_lane))) in prep.back.iter().zip(&back_lanes).enumerate() {
        let edge = &prep.edges[ei];
        let (fnx, fny) = node_pos[edge.from];
        let (fnw, fnh) = prep.sizes[edge.from];
        let (tnx, tny) = node_pos[edge.to];
        let (tnw, tnh) = prep.sizes[edge.to];
        let sx = fnx + fnw / 2;
        let tx = tnx + tnw / 2;
        let lane_x = max_inner_w + label_pad + 1 + idx * 2;
        if lane_x >= total_w {
            break;
        }
        let from_l = prep.depths[edge.from];
        let to_l = prep.depths[edge.to];
        let out_ch = if reversed {
            layer_count - 1 - from_l
        } else {
            from_l + 1
        };
        let in_ch = if reversed { layer_count - to_l } else { to_l };
        let out_y = if reversed {
            (channels[out_ch].0 + channels[out_ch].1.saturating_sub(1))
                .saturating_sub(out_lane)
                .max(channels[out_ch].0)
        } else {
            (channels[out_ch].0 + out_lane)
                .min(channels[out_ch].0 + channels[out_ch].1.saturating_sub(1))
        };
        let in_y = if reversed {
            (channels[in_ch].0 + channels[in_ch].1.saturating_sub(1))
                .saturating_sub(in_lane)
                .max(channels[in_ch].0)
        } else {
            (channels[in_ch].0 + in_lane)
                .min(channels[in_ch].0 + channels[in_ch].1.saturating_sub(1))
        };
        let sy = if reversed { fny } else { fny + fnh - 1 };
        let head_y = if reversed {
            tny + tnh
        } else {
            tny.saturating_sub(1)
        };
        canvas.vertical(sx, sy, out_y, edge.kind, edge_style);
        canvas.horizontal(out_y, sx, lane_x, edge.kind, edge_style);
        canvas.vertical(lane_x, in_y, out_y, edge.kind, edge_style);
        canvas.horizontal(in_y, tx, lane_x, edge.kind, edge_style);
        canvas.vertical(tx, in_y, head_y, edge.kind, edge_style);
        if edge.kind.points() {
            let arrow = if reversed {
                glyphs.arrow_up()
            } else {
                glyphs.arrow_down()
            };
            canvas.put_glyph(tx, head_y, arrow.to_string(), edge_style);
        }
    }

    Some(canvas)
}

fn render_outline_fallback(spec: &GraphSpec, width: u16, glyphs: GlyphSet) -> CellGrid {
    let outline = spec.outline();
    let title_rows = usize::from(spec.title.is_some());
    let total_h = (title_rows + outline.len().max(1)).min(usize::from(u16::MAX)) as u16;
    let mut grid = CellGrid::new(width, total_h);
    let mut y = 0u16;
    if let Some(title) = &spec.title {
        let fitted = truncate_graphemes(title, usize::from(width), glyphs.ellipsis());
        let _ = grid.write_str(
            0,
            y,
            width,
            &fitted,
            CellStyle::plain().tone(Tone::Strong).bold(),
            None,
        );
        y = y.saturating_add(1);
    }
    let arrow = match glyphs {
        GlyphSet::Unicode => "→",
        GlyphSet::Ascii => "->",
    };
    for line in outline {
        if y >= grid.height() {
            break;
        }
        let formatted = line.replace("->", arrow);
        let bullet = format!("{} {formatted}", glyphs.bullet());
        let fitted = truncate_graphemes(&bullet, usize::from(width), glyphs.ellipsis());
        let _ = grid.write_str(0, y, width, &fitted, CellStyle::plain(), None);
        y = y.saturating_add(1);
    }
    grid
}
