//! Pure unitless 2D vector diagram layout (`in_points`) in code-face advance units.
//!
//! Shared identically by static HTML/SVG, interactive WASM browser, and GPUI
//! desktop hosts. Respects `Direction`, `max_columns` horizontal band wrapping,
//! `Lane::Secondary` standby groups, `EdgeRole`, self-loops, parallel edges,
//! and runs a deterministic bounding-box collision pass so no edge label
//! overlaps any node box or another edge label.

use std::collections::{BTreeMap, HashSet};

use crate::boxes::{PlacedBox, PlacedDrawing, PlacedEdge};
use crate::diagram::flowchart::{Direction, EdgeRole, Flowchart, Lane, Shape};
use crate::diagram::layer::{Element as LayerElement, layered};
use crate::diagram::outline::outline;
use crate::glyphs::Glyphs;
use crate::width::cell_width;

const BOX_PAD_X: f32 = 4.0;
const BOX_MIN_W: f32 = 10.0;
const BOX_BASE_H: f32 = 3.0;
const BOX_NOTE_H: f32 = 1.4;
const LAYER_GAP_X: f32 = 8.0;
const LAYER_GAP_Y: f32 = 5.0;
const SIBLING_GAP_X: f32 = 4.0;
const SIBLING_GAP_Y: f32 = 3.0;
const BAND_GAP_Y: f32 = 6.0;
const MARGIN: f32 = 2.0;

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn intersects(self, other: Self) -> bool {
        self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }
}

/// Computes deterministic unitless geometry (in monospace-advance units) for `chart`.
#[must_use]
pub fn in_points(chart: &Flowchart) -> PlacedDrawing {
    let summary = outline(chart, Glyphs::Unicode).join("; ");
    if chart.nodes.is_empty() {
        return PlacedDrawing {
            width: 0.0,
            height: 0.0,
            summary,
            boxes: Vec::new(),
            edges: Vec::new(),
        };
    }

    let n = chart.nodes.len();
    let group_nodes: HashSet<usize> = chart.groups.iter().map(|g| g.node).collect();
    let secondary_members: HashSet<usize> = chart
        .groups
        .iter()
        .filter(|g| g.lane == Lane::Secondary)
        .flat_map(|g| g.members.iter().copied())
        .collect();

    // Measure each node box in monospace-advance units.
    let sizes: Vec<(f32, f32)> = chart
        .nodes
        .iter()
        .map(|node| {
            let mark_w = if node.mark.is_some() { 2 } else { 0 };
            let label_w = cell_width(&node.label) + mark_w;
            let note_w = node.note.as_deref().map_or(0, cell_width);
            let w = ((label_w.max(note_w) as f32) + BOX_PAD_X).max(BOX_MIN_W);
            let h = if node.note.is_some() {
                BOX_BASE_H + BOX_NOTE_H
            } else {
                BOX_BASE_H
            };
            (w, h)
        })
        .collect();

    let sides = vec![(0.0, 0.0); chart.edges.len()];
    let laid = layered(chart, &sides);
    let mut layer_nodes: Vec<Vec<usize>> = laid
        .layers
        .iter()
        .map(|layer| {
            layer
                .iter()
                .filter_map(|el| match el {
                    LayerElement::Node(idx)
                        if !group_nodes.contains(idx) && !secondary_members.contains(idx) =>
                    {
                        Some(*idx)
                    }
                    _ => None,
                })
                .collect()
        })
        .filter(|l: &Vec<usize>| !l.is_empty())
        .collect();

    if layer_nodes.is_empty() {
        layer_nodes.push(
            (0..n)
                .filter(|i| !group_nodes.contains(i) && !secondary_members.contains(i))
                .collect(),
        );
    }

    if chart.direction.reversed() {
        layer_nodes.reverse();
    }

    let mut positions: Vec<Option<(f32, f32)>> = vec![None; n];
    let across = chart.direction.across();
    let max_cols = chart.max_columns.unwrap_or(usize::MAX).max(1);

    let mut max_x = MARGIN;
    let mut max_y = MARGIN;

    if across {
        let mut band_y = MARGIN;
        for band in layer_nodes.chunks(max_cols) {
            let mut col_x = MARGIN;
            let mut band_h = 0.0_f32;
            for layer in band {
                let col_w = layer
                    .iter()
                    .map(|&idx| sizes[idx].0)
                    .fold(BOX_MIN_W, f32::max);
                let mut row_y = band_y;
                for &idx in layer {
                    let (w, h) = sizes[idx];
                    let x = col_x + (col_w - w) * 0.5;
                    positions[idx] = Some((x, row_y));
                    row_y += h + SIBLING_GAP_Y;
                    max_x = max_x.max(x + w + MARGIN);
                    max_y = max_y.max(row_y + MARGIN);
                }
                band_h = band_h.max(row_y - band_y);
                col_x += col_w + LAYER_GAP_X;
            }
            band_y += band_h + BAND_GAP_Y;
        }
    } else {
        let mut row_y = MARGIN;
        for layer in &layer_nodes {
            let row_h = layer
                .iter()
                .map(|&idx| sizes[idx].1)
                .fold(BOX_BASE_H, f32::max);
            let mut col_x = MARGIN;
            for &idx in layer {
                let (w, h) = sizes[idx];
                let y = row_y + (row_h - h) * 0.5;
                positions[idx] = Some((col_x, y));
                col_x += w + SIBLING_GAP_X;
                max_x = max_x.max(col_x + MARGIN);
                max_y = max_y.max(y + h + MARGIN);
            }
            row_y += row_h + LAYER_GAP_Y;
        }
    }

    // Place secondary (standby) lane groups below primary bands.
    if !secondary_members.is_empty() {
        let mut lane_x = MARGIN + 2.0;
        let lane_y = max_y + BAND_GAP_Y;
        for idx in 0..n {
            if secondary_members.contains(&idx) && !group_nodes.contains(&idx) {
                let (w, h) = sizes[idx];
                positions[idx] = Some((lane_x, lane_y));
                lane_x += w + SIBLING_GAP_X;
                max_x = max_x.max(lane_x + MARGIN + 2.0);
                max_y = max_y.max(lane_y + h + MARGIN + 2.0);
            }
        }
    }

    // Build group bounding boxes from their placed members.
    let mut placed_boxes: Vec<PlacedBox> = Vec::with_capacity(n);
    let mut node_rects: Vec<Option<Rect>> = vec![None; n];
    for group in &chart.groups {
        let mut min_gx = f32::INFINITY;
        let mut min_gy = f32::INFINITY;
        let mut max_gx = f32::NEG_INFINITY;
        let mut max_gy = f32::NEG_INFINITY;
        for &m in &group.members {
            if let Some((mx, my)) = positions.get(m).copied().flatten() {
                let (mw, mh) = sizes[m];
                min_gx = min_gx.min(mx);
                min_gy = min_gy.min(my);
                max_gx = max_gx.max(mx + mw);
                max_gy = max_gy.max(my + mh);
            }
        }
        if min_gx.is_finite() {
            let pad = 1.5;
            let gx = (min_gx - pad).max(0.5);
            let gy = (min_gy - pad - 1.2).max(0.5);
            let gw = (max_gx - min_gx) + pad * 2.0;
            let gh = (max_gy - min_gy) + pad * 2.0 + 1.2;
            let label = if group.label.is_empty() {
                chart
                    .nodes
                    .get(group.node)
                    .map_or_else(|| group.id.clone(), |gn| gn.label.clone())
            } else {
                group.label.clone()
            };
            if let Some(slot) = node_rects.get_mut(group.node) {
                *slot = Some(Rect {
                    x: gx,
                    y: gy,
                    w: gw,
                    h: gh,
                });
            }
            max_x = max_x.max(gx + gw + MARGIN);
            max_y = max_y.max(gy + gh + MARGIN);
            placed_boxes.push(PlacedBox {
                id: group.id.clone(),
                label,
                note: None,
                mark: None,
                x: gx,
                y: gy,
                width: gw,
                height: gh,
                group: true,
                diamond: false,
                rounded: false,
                selected: false,
                fault: None,
            });
        }
    }

    // Emit placed node boxes.
    let mut obstacle_rects: Vec<Rect> = Vec::new();
    for (idx, node) in chart.nodes.iter().enumerate() {
        if group_nodes.contains(&idx) {
            continue;
        }
        let (x, y) = positions[idx].unwrap_or((MARGIN, MARGIN));
        let (w, h) = sizes[idx];
        let rect = Rect { x, y, w, h };
        node_rects[idx] = Some(rect);
        obstacle_rects.push(rect);
        placed_boxes.push(PlacedBox {
            id: node.id.clone(),
            label: node.label.clone(),
            note: node.note.clone(),
            mark: node.mark,
            x,
            y,
            width: w,
            height: h,
            group: false,
            diamond: node.shape == Shape::Decision,
            rounded: node.shape == Shape::Round,
            selected: false,
            fault: None,
        });
    }

    // Group parallel edges sharing `(from, to)` so they share one path with stacked labels.
    let mut parallel_count: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut placed_edges: Vec<PlacedEdge> = Vec::with_capacity(chart.edges.len());
    let mut placed_label_rects: Vec<Rect> = Vec::new();

    for (edge_idx, edge) in chart.edges.iter().enumerate() {
        let (Some(from_rect), Some(to_rect)) = (
            node_rects.get(edge.from).copied().flatten(),
            node_rects.get(edge.to).copied().flatten(),
        ) else {
            continue;
        };
        let from_id = chart.nodes[edge.from].id.clone();
        let to_id = chart.nodes[edge.to].id.clone();
        let is_back = laid.back.contains(&edge_idx) || edge.role == EdgeRole::LoopBack;

        let occ = parallel_count.entry((edge.from, edge.to)).or_insert(0);
        let offset = (*occ as f32) * 1.4;
        *occ += 1;

        let points = if edge.from == edge.to {
            // Self-loop badge above the node's top-right corner.
            let x0 = from_rect.x + from_rect.w - 2.0;
            let y0 = from_rect.y;
            vec![
                (x0, y0),
                (x0, (y0 - 2.0).max(0.5)),
                (x0 + 3.0, (y0 - 2.0).max(0.5)),
                (x0 + 3.0, y0 + 1.0),
                (from_rect.x + from_rect.w, y0 + 1.0),
            ]
        } else if is_back {
            // Arch above both nodes cleanly.
            let arch_y = (from_rect.y.min(to_rect.y) - 2.2 - offset).max(0.5);
            let x0 = from_rect.x + from_rect.w * 0.5;
            let x1 = to_rect.x + to_rect.w * 0.5;
            vec![
                (x0, from_rect.y),
                (x0, arch_y),
                (x1, arch_y),
                (x1, to_rect.y),
            ]
        } else {
            route_forward(from_rect, to_rect, chart.direction, offset)
        };

        for &(px, py) in &points {
            max_x = max_x.max(px + MARGIN);
            max_y = max_y.max(py + MARGIN);
        }

        // Bounding-box collision resolution for edge labels so no label overlaps
        // any node box or previously placed edge label.
        let label_at = edge.label.as_deref().map(|lbl| {
            let lw = (cell_width(lbl) as f32).max(2.0) + 1.0;
            let lh = 1.3;
            let (mx, my) = midpoint(&points);
            let chosen = place_label_no_overlap(
                mx - lw * 0.5,
                my - lh * 0.5,
                lw,
                lh,
                &obstacle_rects,
                &placed_label_rects,
            );
            placed_label_rects.push(chosen);
            max_x = max_x.max(chosen.x + chosen.w + MARGIN);
            max_y = max_y.max(chosen.y + chosen.h + MARGIN);
            (chosen.x, chosen.y, chosen.w, chosen.h)
        });

        placed_edges.push(PlacedEdge {
            id: edge.id.clone(),
            from: from_id,
            to: to_id,
            label: edge.label.clone(),
            label_at,
            points,
            arrow: edge.kind.points(),
            dotted: edge.kind == crate::glyphs::EdgeKind::Dotted,
            thick: edge.kind == crate::glyphs::EdgeKind::Thick,
            back: is_back,
            selected: false,
            fault: None,
        });
    }

    PlacedDrawing {
        width: max_x,
        height: max_y,
        summary,
        boxes: placed_boxes,
        edges: placed_edges,
    }
}

fn route_forward(from: Rect, to: Rect, direction: Direction, offset: f32) -> Vec<(f32, f32)> {
    match direction {
        Direction::Right => {
            let x0 = from.x + from.w;
            let y0 = from.y + from.h * 0.5 + offset;
            let x1 = to.x;
            let y1 = to.y + to.h * 0.5 + offset;
            let mid_x = (x0 + x1) * 0.5;
            if (y0 - y1).abs() < 0.01 && x1 >= x0 {
                vec![(x0, y0), (x1, y1)]
            } else {
                vec![(x0, y0), (mid_x, y0), (mid_x, y1), (x1, y1)]
            }
        }
        Direction::Left => {
            let x0 = from.x;
            let y0 = from.y + from.h * 0.5 + offset;
            let x1 = to.x + to.w;
            let y1 = to.y + to.h * 0.5 + offset;
            let mid_x = (x0 + x1) * 0.5;
            if (y0 - y1).abs() < 0.01 && x0 >= x1 {
                vec![(x0, y0), (x1, y1)]
            } else {
                vec![(x0, y0), (mid_x, y0), (mid_x, y1), (x1, y1)]
            }
        }
        Direction::Down => {
            let x0 = from.x + from.w * 0.5 + offset;
            let y0 = from.y + from.h;
            let x1 = to.x + to.w * 0.5 + offset;
            let y1 = to.y;
            let mid_y = (y0 + y1) * 0.5;
            if (x0 - x1).abs() < 0.01 && y1 >= y0 {
                vec![(x0, y0), (x1, y1)]
            } else {
                vec![(x0, y0), (x0, mid_y), (x1, mid_y), (x1, y1)]
            }
        }
        Direction::Up => {
            let x0 = from.x + from.w * 0.5 + offset;
            let y0 = from.y;
            let x1 = to.x + to.w * 0.5 + offset;
            let y1 = to.y + to.h;
            let mid_y = (y0 + y1) * 0.5;
            if (x0 - x1).abs() < 0.01 && y0 >= y1 {
                vec![(x0, y0), (x1, y1)]
            } else {
                vec![(x0, y0), (x0, mid_y), (x1, mid_y), (x1, y1)]
            }
        }
    }
}

fn midpoint(points: &[(f32, f32)]) -> (f32, f32) {
    if points.is_empty() {
        return (0.0, 0.0);
    }
    if points.len() == 1 {
        return points[0];
    }
    let mid_seg = points.len() / 2;
    let a = points[mid_seg - 1];
    let b = points[mid_seg];
    ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5)
}

fn place_label_no_overlap(
    base_x: f32,
    base_y: f32,
    w: f32,
    h: f32,
    obstacles: &[Rect],
    labels: &[Rect],
) -> Rect {
    let collides = |r: Rect| {
        obstacles.iter().any(|o| r.intersects(*o)) || labels.iter().any(|l| r.intersects(*l))
    };
    let start_x = base_x.max(0.5);
    let start_y = base_y.max(0.5);
    let candidate = Rect {
        x: start_x,
        y: start_y,
        w,
        h,
    };
    if !collides(candidate) {
        return candidate;
    }
    // Deterministic spiral search outward in half-line steps.
    for step in 1..=24 {
        let d = (step as f32) * 1.4;
        for (dx, dy) in [
            (0.0, -d),
            (0.0, d),
            (d, 0.0),
            (-d, 0.0),
            (d, -d),
            (-d, -d),
            (d, d),
            (-d, d),
        ] {
            let r = Rect {
                x: (start_x + dx).max(0.5),
                y: (start_y + dy).max(0.5),
                w,
                h,
            };
            if !collides(r) {
                return r;
            }
        }
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::flowchart::{Edge, Node};

    #[test]
    fn in_points_resolves_edge_label_collisions() {
        let chart = Flowchart::new(Direction::Right)
            .with_node(Node::new("a", "Start"))
            .with_node(Node::new("b", "Gate"))
            .with_node(Node::new("c", "Build"))
            .with_edge(Edge::new(0, 1).with_label("first branch"))
            .with_edge(Edge::new(0, 1).with_id("e2").with_label("second branch"))
            .with_edge(Edge::new(1, 2).with_label("approved"));

        let drawing = in_points(&chart);
        let box_rects: Vec<Rect> = drawing
            .boxes
            .iter()
            .filter(|b| !b.group)
            .map(|b| Rect {
                x: b.x,
                y: b.y,
                w: b.width,
                h: b.height,
            })
            .collect();
        let label_rects: Vec<Rect> = drawing
            .edges
            .iter()
            .filter_map(|e| e.label_at.map(|(x, y, w, h)| Rect { x, y, w, h }))
            .collect();

        for (i, lr) in label_rects.iter().enumerate() {
            for br in &box_rects {
                assert!(!lr.intersects(*br), "label {i} overlapped box {br:?}");
            }
            for (j, other) in label_rects.iter().enumerate() {
                if i != j {
                    assert!(!lr.intersects(*other), "label {i} overlapped label {j}");
                }
            }
        }
    }
}
