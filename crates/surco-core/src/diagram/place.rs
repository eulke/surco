//! Flowchart placement in cells ([`in_cells`], [`drawn`]) and in unitless
//! vector coordinates ([`in_points`]).

use std::collections::BTreeMap;

use crate::cells::Cells;
use crate::diagram::flowchart::{Edge, EdgeKind, Flowchart, Shape};
use crate::diagram::grid::Grid;
use crate::diagram::layer::{Element, Layered, Sides, layered};
use crate::diagram::nest::{Ends, Nest};
pub use crate::diagram::points::in_points;
use crate::glyphs::Glyphs;
use crate::width::{cell_width, wrap};

pub(super) const LABEL_CELLS: usize = 24;
pub(super) const GAP: usize = 4;
const GROUP_INSET: usize = 2;
const GROUP_TITLE: usize = 6;

/// Cell-level placement of a flowchart: rendered rows plus bounding rectangles
/// `(x, y, width, height)` for each top-level node index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellDiagram {
    pub rows: Vec<String>,
    pub boxes: Vec<(usize, usize, usize, usize)>,
}

/// Draws `chart` in cells respecting its declared `Direction` (`Down`, `Up`,
/// `Right`, `Left`), falling back to the alternate axis if needed. Returns
/// `None` only when neither orientation fits `to.width.cells()`.
#[must_use]
pub fn in_cells(chart: &Flowchart, to: &Cells) -> Option<CellDiagram> {
    if !chart.faults().is_empty() {
        return None;
    }
    let width = to.width.cells();
    let glyphs = to.glyphs;
    let across = chart.direction.across();
    let reversed = chart.direction.reversed();
    placed_with_direction(chart, across, reversed, width, glyphs)
        .or_else(|| placed_with_direction(chart, !across, false, width, glyphs))
}

/// Draws `chart` reading down or across in at most `width` cells.
#[must_use]
pub fn drawn(chart: &Flowchart, across: bool, width: usize, glyphs: Glyphs) -> Option<Vec<String>> {
    let reversed = chart.direction.reversed() && chart.direction.across() == across;
    placed_with_direction(chart, across, reversed, width, glyphs).map(|d| d.rows)
}

fn placed_with_direction(
    chart: &Flowchart,
    across: bool,
    reversed: bool,
    width: usize,
    glyphs: Glyphs,
) -> Option<CellDiagram> {
    let prepared = prepare_for_cells(chart, glyphs);
    let long = prepared.edges.iter().filter_map(|e| e.label.as_ref());
    if long
        .into_iter()
        .any(|label| cell_width(label) > LABEL_CELLS)
    {
        return None;
    }
    let nest = Nest::of(&prepared)?;
    let placed = placed(&nest, across, width, glyphs)?;
    let (grid, boxes) = if reversed {
        if across {
            mirror_horizontal(&placed, &nest.chart, glyphs)
        } else {
            mirror_vertical(&placed, &nest.chart, glyphs)
        }
    } else {
        let rects = placed
            .boxes
            .iter()
            .zip(&placed.sizes)
            .map(|(&(x, y), &(w, h))| (x, y, w, h))
            .collect();
        (placed.grid, rects)
    };
    Some(CellDiagram {
        rows: grid.rows(glyphs),
        boxes,
    })
}

/// Prepares a chart for cell routing: folds self-loops into box notes,
/// combines parallel edges sharing `(from, to)`, and includes node `mark`s.
fn prepare_for_cells(chart: &Flowchart, glyphs: Glyphs) -> Flowchart {
    let mut prepared = chart.clone();
    // Fold self-loops onto their node's note so they are shown on the box without routing.
    let mut kept_edges: Vec<Edge> = Vec::with_capacity(chart.edges.len());
    let mut self_loops: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for edge in &chart.edges {
        if edge.from == edge.to {
            let tag = match &edge.label {
                Some(lbl) => format!("{} {lbl}", glyphs.arrow()),
                None => glyphs.arrow().to_string(),
            };
            self_loops.entry(edge.from).or_default().push(tag);
        } else {
            kept_edges.push(edge.clone());
        }
    }
    for (idx, tags) in self_loops {
        if let Some(node) = prepared.nodes.get_mut(idx) {
            let joined = tags.join(", ");
            node.note = Some(match &node.note {
                Some(existing) => format!("{existing} ({joined})"),
                None => joined,
            });
        }
    }
    // Combine parallel edges between the same `(from, to)` into one routed edge.
    let mut merged: Vec<Edge> = Vec::new();
    let mut seen: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for edge in kept_edges {
        if let Some(&existing_idx) = seen.get(&(edge.from, edge.to)) {
            if let Some(lbl) = edge.label {
                let target = &mut merged[existing_idx];
                target.label = Some(match &target.label {
                    Some(prev) => format!("{prev} / {lbl}"),
                    None => lbl,
                });
            }
        } else {
            seen.insert((edge.from, edge.to), merged.len());
            merged.push(edge);
        }
    }
    prepared.edges = merged;
    prepared
}

fn mirror_vertical(
    placed: &Placed,
    chart: &Flowchart,
    glyphs: Glyphs,
) -> (Grid, Vec<(usize, usize, usize, usize)>) {
    let rows = placed.grid.rows(glyphs);
    let (w, h) = placed.grid.size();
    let mut out = Grid::new(w, h);
    for (y, row) in rows.iter().enumerate() {
        let ny = h - 1 - y;
        let mut x = 0;
        for ch in row.chars() {
            let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(1);
            let mapped = flip_char_v(ch, glyphs);
            out.put(x, ny, mapped);
            x += cw;
        }
    }
    let mut rects = Vec::with_capacity(placed.boxes.len());
    for (idx, (&(bx, by), &(bw, bh))) in placed.boxes.iter().zip(&placed.sizes).enumerate() {
        let ny = h - by - bh;
        rects.push((bx, ny, bw, bh));
        if let Some(node) = chart.nodes.get(idx) {
            // Re-write box interior lines right-side-up.
            let lines = node_box_lines(node, glyphs);
            for r in 1..bh.saturating_sub(1) {
                for cx in (bx + 1)..(bx + bw - 1) {
                    out.put(cx, ny + r, ' ');
                }
                if let Some(text) = lines.get(r - 1) {
                    out.write(bx + 2, ny + r, text);
                }
            }
        }
    }
    (out, rects)
}

fn mirror_horizontal(
    placed: &Placed,
    chart: &Flowchart,
    glyphs: Glyphs,
) -> (Grid, Vec<(usize, usize, usize, usize)>) {
    let rows = placed.grid.rows(glyphs);
    let (w, h) = placed.grid.size();
    let mut out = Grid::new(w, h);
    for (y, row) in rows.iter().enumerate() {
        let mut x = 0;
        for ch in row.chars() {
            let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(1);
            if x + cw <= w {
                let nx = w - x - cw;
                let mapped = flip_char_h(ch, glyphs);
                out.put(nx, y, mapped);
            }
            x += cw;
        }
    }
    let mut rects = Vec::with_capacity(placed.boxes.len());
    for (idx, (&(bx, by), &(bw, bh))) in placed.boxes.iter().zip(&placed.sizes).enumerate() {
        let nx = w - bx - bw;
        rects.push((nx, by, bw, bh));
        if let Some(node) = chart.nodes.get(idx) {
            let lines = node_box_lines(node, glyphs);
            for r in 1..bh.saturating_sub(1) {
                for cx in (nx + 1)..(nx + bw - 1) {
                    out.put(cx, by + r, ' ');
                }
                if let Some(text) = lines.get(r - 1) {
                    out.write(nx + 2, by + r, text);
                }
            }
        }
    }
    // Un-reverse horizontal text runs (such as edge labels) outside boxes so they
    // read left-to-right after horizontal mirroring.
    let mirrored_rows = out.rows(glyphs);
    for (y, row) in mirrored_rows.iter().enumerate() {
        let chars: Vec<char> = row.chars().collect();
        let mut x = 0usize;
        while x < chars.len() {
            let inside_box = rects
                .iter()
                .any(|&(rx, ry, rw, rh)| x >= rx && x < rx + rw && y >= ry && y < ry + rh);
            if !inside_box && is_label_char(chars[x]) {
                let start = x;
                while x < chars.len()
                    && !rects
                        .iter()
                        .any(|&(rx, ry, rw, rh)| x >= rx && x < rx + rw && y >= ry && y < ry + rh)
                    && (is_label_char(chars[x])
                        || (chars[x] == ' ' && x + 1 < chars.len() && is_label_char(chars[x + 1])))
                {
                    x += 1;
                }
                let run: String = chars[start..x].iter().rev().collect();
                out.write(start, y, &run);
            } else {
                x += 1;
            }
        }
    }
    (out, rects)
}

fn is_label_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '/' | '.' | ':' | '(' | ')')
}

fn flip_char_v(ch: char, glyphs: Glyphs) -> char {
    match ch {
        '▼' => glyphs.head_up(),
        '▲' => glyphs.head(false),
        'v' if glyphs == Glyphs::Ascii => '^',
        '^' if glyphs == Glyphs::Ascii => 'v',
        '╭' => '╰',
        '╰' => '╭',
        '╮' => '╯',
        '╯' => '╮',
        '┌' => '└',
        '└' => '┌',
        '┐' => '┘',
        '┘' => '┐',
        '┬' => '┴',
        '┴' => '┬',
        other => other,
    }
}

fn flip_char_h(ch: char, glyphs: Glyphs) -> char {
    match ch {
        '▶' => glyphs.head_left(),
        '◀' => glyphs.head(true),
        '>' if glyphs == Glyphs::Ascii => '<',
        '<' if glyphs == Glyphs::Ascii => '>',
        '╭' => '╮',
        '╮' => '╭',
        '╰' => '╯',
        '╯' => '╰',
        '┌' => '┐',
        '┐' => '┌',
        '└' => '┘',
        '┘' => '└',
        '├' => '┤',
        '┤' => '├',
        other => other,
    }
}

fn node_box_lines(node: &crate::diagram::flowchart::Node, glyphs: Glyphs) -> Vec<String> {
    let headline = match node.mark {
        Some(mark) => format!("{} {}", glyphs.mark(mark), node.label),
        None => node.label.clone(),
    };
    let mut lines = wrap(&headline, LABEL_CELLS);
    if let Some(note) = &node.note {
        lines.extend(wrap(note, LABEL_CELLS));
    }
    lines
}

pub(super) struct Placed {
    pub grid: Grid,
    pub boxes: Vec<(usize, usize)>,
    pub sizes: Vec<(usize, usize)>,
}

fn placed(nest: &Nest, across: bool, width: usize, glyphs: Glyphs) -> Option<Placed> {
    let interiors = nest
        .inner
        .iter()
        .map(|inner| match inner {
            Some(inner) => placed(inner, across, width, glyphs).map(Some),
            None => Some(None),
        })
        .collect::<Option<Vec<_>>>()?;
    let laid = Laid::of(nest, interiors, across, glyphs);
    match across {
        false => crate::diagram::down::drawn(&laid, width, glyphs),
        true => crate::diagram::across::drawn(&laid, width, glyphs),
    }
}

pub(super) struct Laid<'a> {
    pub chart: &'a Flowchart,
    pub layered: Layered,
    pub labels: Vec<Vec<String>>,
    pub sizes: Vec<(usize, usize)>,
    pub interiors: Vec<Option<Placed>>,
    pub ends: &'a [Ends],
    pub lanes: Lanes,
}

impl<'a> Laid<'a> {
    fn of(nest: &'a Nest, interiors: Vec<Option<Placed>>, across: bool, glyphs: Glyphs) -> Self {
        let chart = &nest.chart;
        let labels: Vec<Vec<String>> = chart
            .nodes
            .iter()
            .map(|node| node_box_lines(node, glyphs))
            .collect();
        let sizes = chart
            .nodes
            .iter()
            .zip(&labels)
            .zip(&interiors)
            .map(|((node, lines), interior)| match interior {
                Some(interior) => {
                    let (wide, high) = interior.grid.size();
                    let titled = cell_width(&node.label) + GROUP_TITLE;
                    ((wide + 2 * GROUP_INSET).max(titled), high + 2 * GROUP_INSET)
                }
                None => {
                    let widest = lines.iter().map(|line| cell_width(line)).max();
                    (widest.unwrap_or(0) + 4, lines.len() + 2)
                }
            })
            .collect();
        let mut laid = Laid {
            chart,
            layered: Layered::default(),
            labels,
            sizes,
            interiors,
            ends: &nest.ends,
            lanes: Lanes::default(),
        };
        laid.layered = layered(chart, &laid.sides(across));
        laid.lanes = lanes(chart, &laid.layered);
        laid
    }

    fn sides(&self, across: bool) -> Sides {
        let side = |node: usize, member: Option<usize>| {
            let Some(((x, y), (wide, high))) = member.and_then(|m| self.member(node, m)) else {
                return 0.0;
            };
            let (group_wide, group_high) = self.sizes[node];
            match across {
                false => (x + wide / 2) as f64 / group_wide as f64 - 0.5,
                true => (y + high / 2) as f64 / group_high as f64 - 0.5,
            }
        };
        self.chart
            .edges
            .iter()
            .zip(self.ends)
            .map(|(edge, ends)| (side(edge.from, ends.from), side(edge.to, ends.to)))
            .collect()
    }

    pub(super) fn member(
        &self,
        node: usize,
        member: usize,
    ) -> Option<((usize, usize), (usize, usize))> {
        let interior = self.interiors[node].as_ref()?;
        let (x, y) = self.inset(node, interior);
        let (mx, my) = *interior.boxes.get(member)?;
        Some(((x + mx, y + my), *interior.sizes.get(member)?))
    }

    fn inset(&self, node: usize, interior: &Placed) -> (usize, usize) {
        let (wide, _) = interior.grid.size();
        let spare = self.sizes[node].0 - wide - 2 * GROUP_INSET;
        (GROUP_INSET + spare / 2, GROUP_INSET)
    }

    pub(super) fn kind(&self, edge: usize) -> EdgeKind {
        self.chart.edges[edge].kind
    }

    pub(super) fn label(&self, edge: usize) -> Option<&str> {
        self.chart.edges[edge].label.as_deref()
    }

    pub(super) fn draw_box(
        &self,
        grid: &mut Grid,
        node: usize,
        (x, y): (usize, usize),
        glyphs: Glyphs,
    ) {
        if let Some(interior) = &self.interiors[node] {
            self.draw_group(grid, node, (x, y), interior);
            return;
        }
        let (width, height) = self.sizes[node];
        let shape: Shape = self.chart.nodes[node].shape;
        let [top_left, top_right, bottom_left, bottom_right] = glyphs.corners(shape);
        let level = glyphs.joint(false, false, true, true, EdgeKind::Arrow);
        let upright = glyphs.joint(true, true, false, false, EdgeKind::Arrow);
        let edge: String = std::iter::repeat_n(level, width - 2).collect();
        grid.write(x, y, &format!("{top_left}{edge}{top_right}"));
        grid.write(
            x,
            y + height - 1,
            &format!("{bottom_left}{edge}{bottom_right}"),
        );
        for row in 1..height - 1 {
            grid.put(x, y + row, upright);
            grid.put(x + width - 1, y + row, upright);
            let line = self.labels[node].get(row - 1).map_or("", String::as_str);
            grid.write(x + 2, y + row, line);
        }
    }

    fn draw_group(&self, grid: &mut Grid, node: usize, (x, y): (usize, usize), interior: &Placed) {
        let (width, height) = self.sizes[node];
        let (right, bottom) = (x + width - 1, y + height - 1);
        grid.horizontal(y, x, right, EdgeKind::Arrow);
        grid.horizontal(bottom, x, right, EdgeKind::Arrow);
        grid.vertical(x, y, bottom, EdgeKind::Arrow);
        grid.vertical(right, y, bottom, EdgeKind::Arrow);
        grid.write(x + 2, y, &format!(" {} ", self.chart.nodes[node].label));
        let (inset_x, inset_y) = self.inset(node, interior);
        grid.inlaid((x + inset_x, y + inset_y), &interior.grid);
    }
}

pub(super) fn centered(
    layers: &[Vec<Element>],
    span: impl Fn(&Element) -> usize,
    gap: usize,
) -> (Vec<Vec<usize>>, usize) {
    let lengths: Vec<usize> = layers
        .iter()
        .map(|layer| layer.iter().map(&span).sum::<usize>() + gap * layer.len().saturating_sub(1))
        .collect();
    let longest = lengths.iter().copied().max().unwrap_or(0);
    let starts = layers
        .iter()
        .zip(&lengths)
        .map(|(layer, length)| {
            let mut at = (longest - length) / 2;
            layer
                .iter()
                .map(|element| {
                    let start = at;
                    at += span(element) + gap;
                    start
                })
                .collect()
        })
        .collect();
    (starts, longest)
}

#[derive(Debug, Clone, Default)]
pub(super) struct Channel {
    pub runs: usize,
    pub arrives: bool,
    pub label: usize,
}

#[derive(Default)]
pub(super) struct Lanes {
    pub channels: Vec<Channel>,
    pub steps: Vec<Vec<usize>>,
    pub back: Vec<(usize, usize)>,
}

fn lanes(chart: &Flowchart, layered: &Layered) -> Lanes {
    let mut channels = vec![Channel::default(); layered.layers.len() + 1];
    let mut take = |channel: usize, ends: Option<usize>| {
        let lane = channels[channel].runs;
        channels[channel].runs += 1;
        if let Some(edge) = ends {
            channels[channel].arrives = true;
            let label = chart.edges[edge].label.as_deref().map_or(0, cell_width);
            channels[channel].label = channels[channel].label.max(label);
        }
        lane
    };
    let steps = layered
        .routes
        .iter()
        .map(|route| {
            let first = layered.layer_of(chart.edges[route.link].from);
            let last = route.path.len() - 2;
            (0..=last)
                .map(|step| take(first + step + 1, (step == last).then_some(route.link)))
                .collect()
        })
        .collect();
    let back = layered
        .back
        .iter()
        .map(|edge| {
            let (from, to) = (chart.edges[*edge].from, chart.edges[*edge].to);
            let leaving = take(layered.layer_of(from) + 1, None);
            let arriving = take(layered.layer_of(to), Some(*edge));
            (leaving, arriving)
        })
        .collect();
    Lanes {
        channels,
        steps,
        back,
    }
}
