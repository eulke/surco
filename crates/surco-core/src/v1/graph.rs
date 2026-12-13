//! Static directed graph specification ([`GraphSpec`]), proportional
//! [`TextMetrics`], Sugiyama layered layout engine ([`layout_graph`]) with
//! `Through` dummy waypoints, ordered ports, and collision-free edge labels,
//! plus Mermaid (`to_mermaid`) and text outline (`outline`) projections.

use std::collections::{BTreeMap, BTreeSet};

use surco_tokens::v2::{Face, Tone, TypeRole, TypeScale};

use crate::v1::icon::IconKind;

/// Primary layout flow direction for a [`GraphSpec`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GraphDirection {
    #[default]
    Right,
    Left,
    Down,
    Up,
}

impl GraphDirection {
    /// Returns `true` for horizontal (`Right` / `Left`) flows.
    #[must_use]
    pub const fn is_horizontal(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }

    /// Returns `true` for reversed (`Left` / `Up`) flows.
    #[must_use]
    pub const fn is_reversed(self) -> bool {
        matches!(self, Self::Left | Self::Up)
    }
}

/// Edge curve routing style for SVG/vector rendering.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum EdgeRouting {
    #[default]
    Bezier,
    SmoothStep,
}

/// Visual node silhouette inside a [`GraphSpec`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GraphShape {
    #[default]
    Box,
    Round,
    Decision,
}

/// Visual stroke style of a [`GraphEdge`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum EdgeKind {
    #[default]
    Arrow,
    Open,
    Thick,
    Dotted,
}

impl EdgeKind {
    /// Returns `true` when this edge draws a directed arrowhead.
    #[must_use]
    pub const fn points(self) -> bool {
        !matches!(self, Self::Open)
    }
}

/// Semantic routing role of a [`GraphEdge`] in layered placement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum EdgeRole {
    #[default]
    Forward,
    Branch,
    LoopBack,
    SideLane,
}

/// Placement lane for a [`GraphGroup`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GraphLane {
    #[default]
    Primary,
    Secondary,
}

/// One static node inside a [`GraphSpec`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub note: Option<String>,
    pub shape: GraphShape,
    pub icon: Option<IconKind>,
    pub tone: Tone,
}

impl GraphNode {
    /// Creates a rectangular [`GraphNode`] with default tone.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            note: None,
            shape: GraphShape::Box,
            icon: None,
            tone: Tone::Default,
        }
    }

    /// Attaches a secondary subtitle note rendered inside the node box.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Sets the node silhouette [`GraphShape`].
    #[must_use]
    pub const fn shape(mut self, shape: GraphShape) -> Self {
        self.shape = shape;
        self
    }

    /// Attaches a leading semantic icon.
    #[must_use]
    pub const fn icon(mut self, icon: IconKind) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Sets the semantic tone for this node.
    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

/// Directed or undirected edge connecting two [`GraphNode`] IDs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GraphEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub kind: EdgeKind,
    pub role: EdgeRole,
}

impl GraphEdge {
    /// Creates a forward directed arrow edge with deterministic default ID.
    #[must_use]
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        let from = from.into();
        let to = to.into();
        let id = format!("{from}->{to}");
        Self {
            id,
            from,
            to,
            label: None,
            kind: EdgeKind::Arrow,
            role: EdgeRole::Forward,
        }
    }

    /// Overrides the edge's stable identifier.
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = id.into();
        self
    }

    /// Attaches an edge label.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets the visual stroke [`EdgeKind`].
    #[must_use]
    pub const fn kind(mut self, kind: EdgeKind) -> Self {
        self.kind = kind;
        self
    }

    /// Sets the routing [`EdgeRole`].
    #[must_use]
    pub const fn role(mut self, role: EdgeRole) -> Self {
        self.role = role;
        self
    }
}

/// Named group enclosing a set of member [`GraphNode`] IDs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GraphGroup {
    pub id: String,
    pub label: String,
    pub lane: GraphLane,
    pub nodes: Vec<String>,
}

impl GraphGroup {
    /// Creates a primary-lane group with member node IDs.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        nodes: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            lane: GraphLane::Primary,
            nodes: nodes.into_iter().map(Into::into).collect(),
        }
    }

    /// Assigns the placement [`GraphLane`].
    #[must_use]
    pub const fn lane(mut self, lane: GraphLane) -> Self {
        self.lane = lane;
        self
    }
}

/// Complete static directed graph specification.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct GraphSpec {
    pub title: Option<String>,
    pub direction: GraphDirection,
    pub routing: EdgeRouting,
    pub max_columns: Option<usize>,
    pub show_grid: bool,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub groups: Vec<GraphGroup>,
}

impl GraphSpec {
    /// Creates an empty left-to-right graph with Bézier routing and dot grid enabled.
    #[must_use]
    pub fn new() -> Self {
        Self {
            title: None,
            direction: GraphDirection::Right,
            routing: EdgeRouting::Bezier,
            max_columns: None,
            show_grid: true,
            nodes: Vec::new(),
            edges: Vec::new(),
            groups: Vec::new(),
        }
    }

    /// Sets the optional graph title.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Sets the layout flow direction.
    #[must_use]
    pub const fn direction(mut self, direction: GraphDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Sets the edge routing style.
    #[must_use]
    pub const fn routing(mut self, routing: EdgeRouting) -> Self {
        self.routing = routing;
        self
    }

    /// Limits horizontal layer bands to at most `cols` columns before wrapping.
    #[must_use]
    pub const fn max_columns(mut self, cols: usize) -> Self {
        self.max_columns = Some(cols);
        self
    }

    /// Toggles the SVG dot-grid background.
    #[must_use]
    pub const fn show_grid(mut self, show: bool) -> Self {
        self.show_grid = show;
        self
    }

    /// Appends a [`GraphNode`].
    #[must_use]
    pub fn node(mut self, node: GraphNode) -> Self {
        self.nodes.push(node);
        self
    }

    /// Appends a [`GraphEdge`].
    #[must_use]
    pub fn edge(mut self, edge: GraphEdge) -> Self {
        self.edges.push(edge);
        self
    }

    /// Appends a [`GraphGroup`].
    #[must_use]
    pub fn group(mut self, group: GraphGroup) -> Self {
        self.groups.push(group);
        self
    }

    /// Projects this graph into valid Mermaid `flowchart` source.
    #[must_use]
    pub fn to_mermaid(&self) -> String {
        let dir = match self.direction {
            GraphDirection::Right => "LR",
            GraphDirection::Left => "RL",
            GraphDirection::Down => "TD",
            GraphDirection::Up => "BT",
        };
        let mut out = format!("flowchart {dir}\n");

        // Assign deterministic Mermaid-safe IDs (`n0`, `n1`, ...) so arbitrary IDs or
        // reserved keywords like `end` never break Mermaid parsing.
        let mut id_map: BTreeMap<&str, String> = BTreeMap::new();
        for (idx, node) in self.nodes.iter().enumerate() {
            id_map.insert(node.id.as_str(), format!("n{idx}"));
        }

        let mut grouped_ids: BTreeSet<&str> = BTreeSet::new();
        for group in &self.groups {
            for member in &group.nodes {
                grouped_ids.insert(member.as_str());
            }
        }

        // Top-level ungrouped nodes.
        for node in &self.nodes {
            if !grouped_ids.contains(node.id.as_str())
                && let Some(mid) = id_map.get(node.id.as_str())
            {
                write_mermaid_node(&mut out, "  ", mid, node);
            }
        }

        // Groups as Mermaid subgraphs.
        for (gidx, group) in self.groups.iter().enumerate() {
            let label = escape_mermaid_label(&group.label);
            out.push_str(&format!("  subgraph g{gidx}[\"{label}\"]\n"));
            for member_id in &group.nodes {
                if let Some(node) = self.nodes.iter().find(|n| n.id == *member_id)
                    && let Some(mid) = id_map.get(node.id.as_str())
                {
                    write_mermaid_node(&mut out, "    ", mid, node);
                }
            }
            out.push_str("  end\n");
        }

        // Edges.
        for edge in &self.edges {
            let (Some(from_id), Some(to_id)) =
                (id_map.get(edge.from.as_str()), id_map.get(edge.to.as_str()))
            else {
                continue;
            };
            let arrow = match edge.kind {
                EdgeKind::Arrow => "-->",
                EdgeKind::Open => "---",
                EdgeKind::Thick => "==>",
                EdgeKind::Dotted => "-.->",
            };
            match &edge.label {
                Some(lbl) if !lbl.is_empty() => {
                    let clean = escape_mermaid_label(lbl);
                    out.push_str(&format!("  {from_id} {arrow}|\"{clean}\"| {to_id}\n"));
                }
                _ => {
                    out.push_str(&format!("  {from_id} {arrow} {to_id}\n"));
                }
            }
        }

        out
    }

    /// Projects this graph into a deterministic linear text outline (one chain
    /// per line, followed by unlinked nodes and group memberships).
    #[must_use]
    pub fn outline(&self) -> Vec<String> {
        let mut idx_by_id: BTreeMap<&str, usize> = BTreeMap::new();
        for (idx, node) in self.nodes.iter().enumerate() {
            idx_by_id.insert(node.id.as_str(), idx);
        }
        let valid_edges: Vec<(usize, usize, &GraphEdge)> = self
            .edges
            .iter()
            .filter_map(|e| {
                let from = *idx_by_id.get(e.from.as_str())?;
                let to = *idx_by_id.get(e.to.as_str())?;
                Some((from, to, e))
            })
            .collect();

        let incoming = |node: usize| valid_edges.iter().filter(|&&(_, to, _)| to == node).count();
        let outgoing = |node: usize| {
            valid_edges
                .iter()
                .filter(|&&(from, _, _)| from == node)
                .count()
        };

        let mut drawn = vec![false; valid_edges.len()];
        let mut lines = Vec::new();
        // Prioritize chain starts (nodes without a single predecessor) so reverse-ordered
        // edges like `[B->C, A->B]` merge cleanly into `A -> B -> C`.
        let mut order: Vec<usize> = (0..valid_edges.len()).collect();
        order.sort_by_key(|&ei| usize::from(incoming(valid_edges[ei].0) == 1));
        for start in order {
            if drawn[start] {
                continue;
            }
            drawn[start] = true;
            let (from_idx, to_idx, edge) = valid_edges[start];
            let mut line = format!(
                "{}{}",
                self.nodes[from_idx].label,
                format_outline_step(edge, &self.nodes[to_idx].label)
            );
            let mut at = to_idx;
            while incoming(at) == 1 && outgoing(at) == 1 {
                let Some(next) =
                    (0..valid_edges.len()).find(|&ei| !drawn[ei] && valid_edges[ei].0 == at)
                else {
                    break;
                };
                drawn[next] = true;
                let (_, next_to, next_edge) = valid_edges[next];
                line.push_str(&format_outline_step(next_edge, &self.nodes[next_to].label));
                at = next_to;
            }
            lines.push(line);
        }

        let mut linked = vec![false; self.nodes.len()];
        for &(from, to, _) in &valid_edges {
            linked[from] = true;
            linked[to] = true;
        }
        let mut grouped = vec![false; self.nodes.len()];
        for g in &self.groups {
            for m in &g.nodes {
                if let Some(&idx) = idx_by_id.get(m.as_str()) {
                    grouped[idx] = true;
                }
            }
        }
        for (idx, node) in self.nodes.iter().enumerate() {
            if !linked[idx] && !grouped[idx] {
                lines.push(node.label.clone());
            }
        }
        for g in &self.groups {
            let members: Vec<&str> = g
                .nodes
                .iter()
                .filter_map(|id| {
                    idx_by_id
                        .get(id.as_str())
                        .map(|&i| self.nodes[i].label.as_str())
                })
                .collect();
            if !members.is_empty() {
                lines.push(format!("{}: {}", g.label, members.join(", ")));
            }
        }
        lines
    }
}

fn escape_mermaid_label(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("#quot;"),
            '\n' => out.push_str("<br/>"),
            '\r' => {}
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}

fn write_mermaid_node(out: &mut String, indent: &str, mid: &str, node: &GraphNode) {
    let text = match &node.note {
        Some(note) if !note.is_empty() => format!(
            "{}<br/>{}",
            escape_mermaid_label(&node.label),
            escape_mermaid_label(note)
        ),
        _ => escape_mermaid_label(&node.label),
    };
    let (open, close) = match node.shape {
        GraphShape::Box => ("[\"", "\"]"),
        GraphShape::Round => ("([\"", "\"])"),
        GraphShape::Decision => ("{\"", "\"}"),
    };
    out.push_str(&format!("{indent}{mid}{open}{text}{close}\n"));
}

fn format_outline_step(edge: &GraphEdge, target_label: &str) -> String {
    let arrow = if edge.kind.points() { "->" } else { "--" };
    match &edge.label {
        Some(lbl) if !lbl.is_empty() => format!(" {arrow} ({lbl}) {target_label}"),
        _ => format!(" {arrow} {target_label}"),
    }
}

/// Host-independent proportional text measurement contract in unified logical units.
pub trait TextMetrics {
    /// Measures single-line `(width, height)` in logical units for `role` at `scale`.
    fn measure_line(&self, text: &str, role: TypeRole, scale: f32) -> (f32, f32);
}

/// Deterministic proportional text metrics calibrated to Surco's 14-unit Sans/Mono scale.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultProportionalMetrics {
    pub typography: TypeScale,
}

impl DefaultProportionalMetrics {
    /// Logical body base size (`14.0` units at `1.0x` scale).
    pub const BODY_BASE: f32 = 14.0;

    /// Constructs proportional metrics using the default [`TypeScale`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            typography: TypeScale::DEFAULT,
        }
    }
}

impl TextMetrics for DefaultProportionalMetrics {
    fn measure_line(&self, text: &str, role: TypeRole, scale: f32) -> (f32, f32) {
        let safe_scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let style = self.typography.style(role);
        let font_size = style.size_from(Self::BODY_BASE) * safe_scale;
        let line_height = font_size * style.line_height();
        let is_mono = matches!(style.face, Face::Mono);

        let mut advance = 0.0_f32;
        let mut advancing_chars = 0usize;
        for ch in text.chars() {
            let width = unicode_width::UnicodeWidthChar::width(ch);
            // Skip both zero-width combining marks (`Some(0)`) and control characters (`None`).
            if matches!(width, None | Some(0)) {
                continue;
            }
            advancing_chars += 1;
            let factor = if is_mono {
                if width.unwrap_or(1) >= 2 { 1.20 } else { 0.60 }
            } else {
                proportional_char_factor(ch, width)
            };
            advance += factor * font_size;
        }
        let tracking_units = style.tracking_em() * font_size;
        if advancing_chars > 1 {
            advance = (advance + tracking_units * (advancing_chars - 1) as f32).max(0.0);
        }
        (advance, line_height)
    }
}

fn proportional_char_factor(ch: char, width: Option<usize>) -> f32 {
    if width.unwrap_or(1) >= 2 {
        return 1.00;
    }
    match ch {
        ' ' => 0.28,
        'i' | 'l' | 'I' | '|' | '!' | '.' | ',' | ':' | ';' | '\'' | '`' => 0.26,
        'f' | 'j' | 'r' | 't' | '(' | ')' | '[' | ']' | '{' | '}' | '/' | '\\' | '-' => 0.36,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '&' => 0.82,
        'A'..='Z' => 0.66,
        '0'..='9' => 0.56,
        _ => 0.54,
    }
}

/// Logical axis-aligned rectangle computed by [`layout_graph`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LayoutRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl LayoutRect {
    fn intersects(self, other: Self) -> bool {
        self.x < other.x + other.width
            && self.x + self.width > other.x
            && self.y < other.y + other.height
            && self.y + self.height > other.y
    }
}

/// One positioned node produced by [`layout_graph`].
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedNode {
    pub id: String,
    pub label: String,
    pub note: Option<String>,
    pub shape: GraphShape,
    pub icon: Option<IconKind>,
    pub tone: Tone,
    pub rect: LayoutRect,
}

/// One routed edge produced by [`layout_graph`], preserving `Through` waypoints
/// and collision-free label placement.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub kind: EdgeKind,
    pub role: EdgeRole,
    pub back: bool,
    /// Ordered waypoints from source port, through any intermediate `Through`
    /// layer coordinates, to target port.
    pub waypoints: Vec<(f32, f32)>,
    /// Collision-free bounding box for `label`, if present.
    pub label_rect: Option<LayoutRect>,
}

/// One enclosing group rectangle produced by [`layout_graph`].
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedGroup {
    pub id: String,
    pub label: String,
    pub lane: GraphLane,
    pub rect: LayoutRect,
}

/// Complete deterministic 2D Sugiyama layout computed by [`layout_graph`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GraphLayout {
    pub width: f32,
    pub height: f32,
    pub nodes: Vec<PlacedNode>,
    pub edges: Vec<PlacedEdge>,
    pub groups: Vec<PlacedGroup>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum LayerItem {
    Node(usize),
    Through(usize),
}

struct SugiyamaResult {
    layers: Vec<Vec<LayerItem>>,
    depths: Vec<usize>,
    back_edges: BTreeSet<usize>,
}

/// Computes a deterministic Sugiyama layered layout for `spec` in logical units
/// using `metrics`, preserving `Through` dummy waypoints, ordered entry/exit
/// ports, `max_columns` band wrapping, `GraphLane::Secondary` placement, and
/// collision-free edge labels.
#[must_use]
pub fn layout_graph(spec: &GraphSpec, metrics: &dyn TextMetrics) -> GraphLayout {
    const MARGIN: f32 = 24.0;
    const NODE_PAD_X: f32 = 28.0;
    const NODE_PAD_Y: f32 = 16.0;
    const NODE_MIN_W: f32 = 112.0;
    const NODE_MIN_H: f32 = 44.0;
    const LAYER_GAP_X: f32 = 76.0;
    const LAYER_GAP_Y: f32 = 56.0;
    const SIBLING_GAP_X: f32 = 28.0;
    const SIBLING_GAP_Y: f32 = 24.0;
    const THROUGH_SLOT_SPAN: f32 = 18.0;
    const BAND_GAP: f32 = 64.0;

    if spec.nodes.is_empty() {
        return GraphLayout::default();
    }

    let n = spec.nodes.len();
    let mut id_to_idx: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, node) in spec.nodes.iter().enumerate() {
        id_to_idx.insert(node.id.as_str(), i);
    }

    let mut secondary_nodes = BTreeSet::new();
    for group in &spec.groups {
        if group.lane == GraphLane::Secondary {
            for member in &group.nodes {
                if let Some(&idx) = id_to_idx.get(member.as_str()) {
                    secondary_nodes.insert(idx);
                }
            }
        }
    }

    // Measure every node box using the supplied TextMetrics.
    let sizes: Vec<(f32, f32)> = spec
        .nodes
        .iter()
        .map(|node| {
            let (lw, lh) = metrics.measure_line(&node.label, TypeRole::Label, 1.0);
            let icon_w = if node.icon.is_some() { 20.0 } else { 0.0 };
            let (nw, nh) = node.note.as_deref().map_or((0.0, 0.0), |note| {
                let (w, h) = metrics.measure_line(note, TypeRole::Caption, 1.0);
                (w, h + 4.0)
            });
            let mut w = ((lw + icon_w).max(nw) + NODE_PAD_X).max(NODE_MIN_W);
            let mut h = (lh + nh + NODE_PAD_Y).max(NODE_MIN_H);
            if node.shape == GraphShape::Decision {
                w += 24.0;
                h += 12.0;
            }
            (w, h)
        })
        .collect();

    // Index valid edges (ignoring dangling node IDs cleanly).
    let indexed_edges: Vec<(usize, usize, usize)> = spec
        .edges
        .iter()
        .enumerate()
        .filter_map(|(ei, e)| {
            let from = *id_to_idx.get(e.from.as_str())?;
            let to = *id_to_idx.get(e.to.as_str())?;
            Some((ei, from, to))
        })
        .collect();

    // Run Sugiyama layering + Through dummy insertion + barycenter crossing reduction
    // on primary-lane nodes.
    let primary_indices: Vec<usize> = (0..n).filter(|i| !secondary_nodes.contains(i)).collect();
    let sugiyama = compute_sugiyama(n, &primary_indices, &indexed_edges, &spec.edges);

    let horizontal = spec.direction.is_horizontal();
    let reversed = spec.direction.is_reversed();
    let max_cols = spec.max_columns.unwrap_or(usize::MAX).max(1);

    let mut ordered_layers = sugiyama.layers.clone();
    if reversed {
        ordered_layers.reverse();
    }

    // Place primary nodes AND Through waypoints deterministically in logical coordinates.
    let mut node_rects: Vec<Option<LayoutRect>> = vec![None; n];
    // Map (edge_idx, original_layer) -> waypoint (x, y)
    let mut through_coords: BTreeMap<(usize, usize), (f32, f32)> = BTreeMap::new();
    let total_layers = ordered_layers.len();
    let mut max_x = MARGIN;
    let mut max_y = MARGIN;

    let top_margin = if spec.groups.is_empty() {
        MARGIN
    } else {
        MARGIN + 30.0
    };

    if horizontal {
        let mut band_y = top_margin;
        for (band_idx, band) in ordered_layers.chunks(max_cols).enumerate() {
            let mut col_x = MARGIN;
            let mut band_h = 0.0_f32;
            for (in_band_idx, layer) in band.iter().enumerate() {
                let visual_layer = band_idx * max_cols + in_band_idx;
                let orig_layer = if reversed {
                    total_layers.saturating_sub(1 + visual_layer)
                } else {
                    visual_layer
                };
                let col_w = layer
                    .iter()
                    .map(|item| match item {
                        LayerItem::Node(idx) => sizes[*idx].0,
                        LayerItem::Through(_) => THROUGH_SLOT_SPAN,
                    })
                    .fold(NODE_MIN_W, f32::max);

                let mut row_y = band_y;
                for item in layer {
                    match *item {
                        LayerItem::Node(idx) => {
                            let (w, h) = sizes[idx];
                            let x = col_x + (col_w - w) * 0.5;
                            node_rects[idx] = Some(LayoutRect {
                                x,
                                y: row_y,
                                width: w,
                                height: h,
                            });
                            row_y += h + SIBLING_GAP_Y;
                            max_x = max_x.max(x + w + MARGIN);
                            max_y = max_y.max(row_y + MARGIN);
                        }
                        LayerItem::Through(edge_idx) => {
                            let wx = col_x + col_w * 0.5;
                            let wy = row_y + THROUGH_SLOT_SPAN * 0.5;
                            through_coords.insert((edge_idx, orig_layer), (wx, wy));
                            row_y += THROUGH_SLOT_SPAN + SIBLING_GAP_Y * 0.5;
                            max_x = max_x.max(wx + MARGIN);
                            max_y = max_y.max(row_y + MARGIN);
                        }
                    }
                }
                band_h = band_h.max(row_y - band_y);
                col_x += col_w + LAYER_GAP_X;
            }
            band_y += band_h + BAND_GAP;
        }
    } else {
        let mut row_y = top_margin;
        for (visual_layer, layer) in ordered_layers.iter().enumerate() {
            let orig_layer = if reversed {
                total_layers.saturating_sub(1 + visual_layer)
            } else {
                visual_layer
            };
            let row_h = layer
                .iter()
                .map(|item| match item {
                    LayerItem::Node(idx) => sizes[*idx].1,
                    LayerItem::Through(_) => THROUGH_SLOT_SPAN,
                })
                .fold(NODE_MIN_H, f32::max);

            let mut col_x = MARGIN;
            for item in layer {
                match *item {
                    LayerItem::Node(idx) => {
                        let (w, h) = sizes[idx];
                        let y = row_y + (row_h - h) * 0.5;
                        node_rects[idx] = Some(LayoutRect {
                            x: col_x,
                            y,
                            width: w,
                            height: h,
                        });
                        col_x += w + SIBLING_GAP_X;
                        max_x = max_x.max(col_x + MARGIN);
                        max_y = max_y.max(y + h + MARGIN);
                    }
                    LayerItem::Through(edge_idx) => {
                        let wx = col_x + THROUGH_SLOT_SPAN * 0.5;
                        let wy = row_y + row_h * 0.5;
                        through_coords.insert((edge_idx, orig_layer), (wx, wy));
                        col_x += THROUGH_SLOT_SPAN + SIBLING_GAP_X * 0.5;
                        max_x = max_x.max(col_x + MARGIN);
                        max_y = max_y.max(wy + MARGIN);
                    }
                }
            }
            row_y += row_h + LAYER_GAP_Y;
        }
    }

    // Place secondary-lane nodes neatly below primary bands.
    if !secondary_nodes.is_empty() {
        let mut lane_x = MARGIN + 16.0;
        let lane_y = max_y + BAND_GAP * 0.5;
        for &idx in &secondary_nodes {
            let (w, h) = sizes[idx];
            node_rects[idx] = Some(LayoutRect {
                x: lane_x,
                y: lane_y,
                width: w,
                height: h,
            });
            lane_x += w + SIBLING_GAP_X;
            max_x = max_x.max(lane_x + MARGIN + 16.0);
            max_y = max_y.max(lane_y + h + MARGIN + 16.0);
        }
    }

    // Materialize placed nodes (falling back cleanly to margin if somehow unplaced).
    let mut placed_nodes = Vec::with_capacity(n);
    let mut obstacle_rects = Vec::with_capacity(n);
    for (idx, node) in spec.nodes.iter().enumerate() {
        let rect = node_rects[idx].unwrap_or(LayoutRect {
            x: MARGIN,
            y: MARGIN,
            width: sizes[idx].0,
            height: sizes[idx].1,
        });
        node_rects[idx] = Some(rect);
        obstacle_rects.push(rect);
        placed_nodes.push(PlacedNode {
            id: node.id.clone(),
            label: node.label.clone(),
            note: node.note.clone(),
            shape: node.shape,
            icon: node.icon,
            tone: node.tone,
            rect,
        });
    }

    // Build group bounding rectangles from their member nodes.
    let mut placed_groups = Vec::with_capacity(spec.groups.len());
    for group in &spec.groups {
        let mut min_gx = f32::INFINITY;
        let mut min_gy = f32::INFINITY;
        let mut max_gx = f32::NEG_INFINITY;
        let mut max_gy = f32::NEG_INFINITY;
        for member in &group.nodes {
            if let Some(&idx) = id_to_idx.get(member.as_str())
                && let Some(r) = node_rects[idx]
            {
                min_gx = min_gx.min(r.x);
                min_gy = min_gy.min(r.y);
                max_gx = max_gx.max(r.x + r.width);
                max_gy = max_gy.max(r.y + r.height);
            }
        }
        if min_gx.is_finite() {
            let pad = 16.0;
            let header = 22.0;
            let gx = (min_gx - pad).max(4.0);
            let gy = (min_gy - pad - header).max(4.0);
            let gw = (max_gx - min_gx) + pad * 2.0;
            let gh = (max_gy - min_gy) + pad * 2.0 + header;
            max_x = max_x.max(gx + gw + MARGIN);
            max_y = max_y.max(gy + gh + MARGIN);
            placed_groups.push(PlacedGroup {
                id: group.id.clone(),
                label: group.label.clone(),
                lane: group.lane,
                rect: LayoutRect {
                    x: gx,
                    y: gy,
                    width: gw,
                    height: gh,
                },
            });
        }
    }

    // Compute ordered port indices for outgoing and incoming forward edges per node.
    let (out_ports, in_ports) = compute_ordered_ports(
        &indexed_edges,
        &node_rects,
        &sugiyama.back_edges,
        &spec.edges,
        horizontal,
    );

    // Index Through layers spanned by each forward primary edge.
    let mut edge_through_layers: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (edge_idx, from, to) in &indexed_edges {
        if !sugiyama.back_edges.contains(edge_idx)
            && !secondary_nodes.contains(from)
            && !secondary_nodes.contains(to)
        {
            let d_from = sugiyama.depths[*from];
            let d_to = sugiyama.depths[*to];
            if d_to > d_from + 1 {
                edge_through_layers.insert(*edge_idx, ((d_from + 1)..d_to).collect());
            }
        }
    }

    // Route edges through ordered ports + `Through` waypoints, then place labels collision-free.
    let mut placed_edges = Vec::with_capacity(indexed_edges.len());
    let mut placed_label_rects: Vec<LayoutRect> = Vec::new();
    let mut back_lane_idx = 0usize;
    let base_max_x = max_x;

    for &(edge_idx, from_idx, to_idx) in &indexed_edges {
        let edge = &spec.edges[edge_idx];
        let Some(from_rect) = node_rects[from_idx] else {
            continue;
        };
        let Some(to_rect) = node_rects[to_idx] else {
            continue;
        };
        let is_back = sugiyama.back_edges.contains(&edge_idx) || edge.role == EdgeRole::LoopBack;

        let waypoints = if from_idx == to_idx {
            // Self-loop arching above the top-right corner of the node.
            let x0 = from_rect.x + from_rect.width - 18.0;
            let y0 = from_rect.y;
            let top = y0 - 24.0;
            vec![
                (x0, y0),
                (x0, top),
                (from_rect.x + from_rect.width + 18.0, top),
                (from_rect.x + from_rect.width + 18.0, y0 + 16.0),
                (from_rect.x + from_rect.width, y0 + 16.0),
            ]
        } else if is_back {
            let lane_offset = 24.0 + (back_lane_idx as f32) * 18.0;
            back_lane_idx += 1;
            if horizontal {
                let arch_y = from_rect.y.min(to_rect.y) - lane_offset;
                let sx = from_rect.x + from_rect.width * 0.5;
                let tx = to_rect.x + to_rect.width * 0.5;
                vec![
                    (sx, from_rect.y),
                    (sx, arch_y),
                    (tx, arch_y),
                    (tx, to_rect.y),
                ]
            } else {
                let arch_x = base_max_x - MARGIN + lane_offset;
                let sy = from_rect.y + from_rect.height * 0.5;
                let ty = to_rect.y + to_rect.height * 0.5;
                vec![
                    (from_rect.x + from_rect.width, sy),
                    (arch_x, sy),
                    (arch_x, ty),
                    (to_rect.x + to_rect.width, ty),
                ]
            }
        } else {
            let out_frac = out_ports.get(&edge_idx).copied().unwrap_or(0.5);
            let in_frac = in_ports.get(&edge_idx).copied().unwrap_or(0.5);
            let start = port_coord(from_rect, spec.direction, true, out_frac);
            let end = port_coord(to_rect, spec.direction, false, in_frac);

            let mut pts = Vec::new();
            pts.push(start);
            if let Some(layers) = edge_through_layers.get(&edge_idx) {
                for &layer_num in layers {
                    if let Some(&wp) = through_coords.get(&(edge_idx, layer_num)) {
                        pts.push(wp);
                    }
                }
            }
            pts.push(end);
            pts
        };

        for &(px, py) in &waypoints {
            max_x = max_x.max(px + MARGIN);
            max_y = max_y.max(py + MARGIN);
        }

        let label_rect = edge.label.as_deref().filter(|s| !s.is_empty()).map(|lbl| {
            let (lw, lh) = metrics.measure_line(lbl, TypeRole::Caption, 1.0);
            let pill_w = lw + 14.0;
            let pill_h = lh + 6.0;
            let (mx, my) = polyline_midpoint(&waypoints);
            let chosen = place_label_no_overlap(
                mx - pill_w * 0.5,
                my - pill_h * 0.5,
                pill_w,
                pill_h,
                &obstacle_rects,
                &placed_label_rects,
            );
            placed_label_rects.push(chosen);
            max_x = max_x.max(chosen.x + chosen.width + MARGIN);
            max_y = max_y.max(chosen.y + chosen.height + MARGIN);
            chosen
        });

        placed_edges.push(PlacedEdge {
            id: edge.id.clone(),
            from: edge.from.clone(),
            to: edge.to.clone(),
            label: edge.label.clone(),
            kind: edge.kind,
            role: edge.role,
            back: is_back,
            waypoints,
            label_rect,
        });
    }

    // Shift layout downward if overhead back-edges, self-loops, or labels
    // extended above `y = 12.0` so distinct back-edge lanes never collapse.
    let mut min_y = f32::INFINITY;
    for node in &placed_nodes {
        min_y = min_y.min(node.rect.y);
    }
    for group in &placed_groups {
        min_y = min_y.min(group.rect.y);
    }
    for edge in &placed_edges {
        for &(_, py) in &edge.waypoints {
            min_y = min_y.min(py);
        }
        if let Some(lr) = edge.label_rect {
            min_y = min_y.min(lr.y);
        }
    }
    let shift_y = if min_y.is_finite() && min_y < 12.0 {
        12.0 - min_y
    } else {
        0.0
    };
    if shift_y > 0.0 {
        for node in &mut placed_nodes {
            node.rect.y += shift_y;
        }
        for group in &mut placed_groups {
            group.rect.y += shift_y;
        }
        for edge in &mut placed_edges {
            for (_, py) in &mut edge.waypoints {
                *py += shift_y;
            }
            if let Some(lr) = &mut edge.label_rect {
                lr.y += shift_y;
            }
        }
        max_y += shift_y;
    }

    GraphLayout {
        width: max_x,
        height: max_y,
        nodes: placed_nodes,
        edges: placed_edges,
        groups: placed_groups,
    }
}

fn compute_sugiyama(
    n: usize,
    primary_nodes: &[usize],
    indexed_edges: &[(usize, usize, usize)],
    raw_edges: &[GraphEdge],
) -> SugiyamaResult {
    let primary_set: BTreeSet<usize> = primary_nodes.iter().copied().collect();

    // 1. Cycle-breaking DFS over primary nodes.
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for &(ei, from, to) in indexed_edges {
        if primary_set.contains(&from) && primary_set.contains(&to) {
            adj[from].push((ei, to));
        }
    }

    let mut back_edges = BTreeSet::new();
    let mut state = vec![0u8; n]; // 0 = unseen, 1 = on stack, 2 = done
    for &start in primary_nodes {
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
            if raw_edges[ei].role == EdgeRole::LoopBack || node == to {
                back_edges.insert(ei);
                continue;
            }
            match state[to] {
                1 => {
                    back_edges.insert(ei);
                }
                0 => {
                    state[to] = 1;
                    stack.push((to, 0));
                }
                _ => {}
            }
        }
    }

    // 2. Longest-path layering on forward edges.
    let forward: Vec<(usize, usize, usize)> = indexed_edges
        .iter()
        .copied()
        .filter(|&(ei, from, to)| {
            primary_set.contains(&from) && primary_set.contains(&to) && !back_edges.contains(&ei)
        })
        .collect();

    let mut depths = vec![0usize; n];
    for _ in 0..primary_nodes.len() {
        let mut moved = false;
        for &(_, from, to) in &forward {
            if depths[to] < depths[from] + 1 {
                depths[to] = depths[from] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }

    let layer_count = primary_nodes
        .iter()
        .map(|&i| depths[i] + 1)
        .max()
        .unwrap_or(0);
    let mut layers: Vec<Vec<LayerItem>> = vec![Vec::new(); layer_count];
    for &idx in primary_nodes {
        layers[depths[idx]].push(LayerItem::Node(idx));
    }

    // 3. Insert `Through(edge_idx)` dummy waypoints for edges spanning > 1 layer.
    let mut adj_down: Vec<BTreeMap<LayerItem, Vec<LayerItem>>> = vec![BTreeMap::new(); layer_count];
    let mut adj_up: Vec<BTreeMap<LayerItem, Vec<LayerItem>>> = vec![BTreeMap::new(); layer_count];
    for &(ei, from, to) in &forward {
        let mut prev = LayerItem::Node(from);
        let mut prev_layer = depths[from];
        for (offset, between) in layers
            .iter_mut()
            .enumerate()
            .take(depths[to])
            .skip(depths[from] + 1)
        {
            let dummy = LayerItem::Through(ei);
            between.push(dummy);
            adj_down[prev_layer].entry(prev).or_default().push(dummy);
            adj_up[offset].entry(dummy).or_default().push(prev);
            prev = dummy;
            prev_layer = offset;
        }
        let target = LayerItem::Node(to);
        if prev_layer + 1 < layer_count {
            adj_down[prev_layer].entry(prev).or_default().push(target);
            adj_up[depths[to]].entry(target).or_default().push(prev);
        }
    }

    let sweeps = layer_count.min(4);
    for _ in 0..sweeps {
        for (l, neighbors) in adj_up.iter().enumerate().skip(1) {
            reorder_layer(&mut layers, l, l - 1, neighbors);
        }
        for (l, neighbors) in adj_down
            .iter()
            .enumerate()
            .take(layer_count.saturating_sub(1))
            .rev()
        {
            reorder_layer(&mut layers, l, l + 1, neighbors);
        }
    }

    SugiyamaResult {
        layers,
        depths,
        back_edges,
    }
}

fn reorder_layer(
    layers: &mut [Vec<LayerItem>],
    layer: usize,
    ref_layer: usize,
    neighbors: &BTreeMap<LayerItem, Vec<LayerItem>>,
) {
    let ref_pos: BTreeMap<LayerItem, usize> = layers[ref_layer]
        .iter()
        .enumerate()
        .map(|(i, &item)| (item, i))
        .collect();
    let mut scored: Vec<(LayerItem, f64, usize)> = layers[layer]
        .iter()
        .enumerate()
        .map(|(orig, &item)| {
            let score = neighbors.get(&item).map_or(orig as f64, |nbrs| {
                let mut sum = 0.0_f64;
                let mut count = 0usize;
                for nbr in nbrs {
                    if let Some(&pos) = ref_pos.get(nbr) {
                        sum += pos as f64;
                        count += 1;
                    }
                }
                if count == 0 {
                    orig as f64
                } else {
                    sum / count as f64
                }
            });
            (item, score, orig)
        })
        .collect();
    scored.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2.cmp(&b.2)));
    layers[layer] = scored.into_iter().map(|(item, _, _)| item).collect();
}

fn compute_ordered_ports(
    indexed_edges: &[(usize, usize, usize)],
    node_rects: &[Option<LayoutRect>],
    back_edges: &BTreeSet<usize>,
    raw_edges: &[GraphEdge],
    horizontal: bool,
) -> (BTreeMap<usize, f32>, BTreeMap<usize, f32>) {
    let mut outgoing: BTreeMap<usize, Vec<(usize, f32)>> = BTreeMap::new();
    let mut incoming: BTreeMap<usize, Vec<(usize, f32)>> = BTreeMap::new();

    for &(ei, from, to) in indexed_edges {
        if from == to || back_edges.contains(&ei) || raw_edges[ei].role == EdgeRole::LoopBack {
            continue;
        }
        let (Some(fr), Some(tr)) = (node_rects[from], node_rects[to]) else {
            continue;
        };
        let target_orth = if horizontal {
            tr.y + tr.height * 0.5
        } else {
            tr.x + tr.width * 0.5
        };
        let source_orth = if horizontal {
            fr.y + fr.height * 0.5
        } else {
            fr.x + fr.width * 0.5
        };
        outgoing.entry(from).or_default().push((ei, target_orth));
        incoming.entry(to).or_default().push((ei, source_orth));
    }

    let assign_fractions = |groups: BTreeMap<usize, Vec<(usize, f32)>>| -> BTreeMap<usize, f32> {
        let mut map = BTreeMap::new();
        for (_, mut edges) in groups {
            edges.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
            let len = edges.len();
            for (rank, (ei, _)) in edges.into_iter().enumerate() {
                let frac = (rank as f32 + 1.0) / (len as f32 + 1.0);
                map.insert(ei, frac);
            }
        }
        map
    };

    (assign_fractions(outgoing), assign_fractions(incoming))
}

fn port_coord(rect: LayoutRect, dir: GraphDirection, outgoing: bool, frac: f32) -> (f32, f32) {
    let t = frac.clamp(0.15, 0.85);
    match (dir, outgoing) {
        (GraphDirection::Right, true) | (GraphDirection::Left, false) => {
            (rect.x + rect.width, rect.y + rect.height * t)
        }
        (GraphDirection::Right, false) | (GraphDirection::Left, true) => {
            (rect.x, rect.y + rect.height * t)
        }
        (GraphDirection::Down, true) | (GraphDirection::Up, false) => {
            (rect.x + rect.width * t, rect.y + rect.height)
        }
        (GraphDirection::Down, false) | (GraphDirection::Up, true) => {
            (rect.x + rect.width * t, rect.y)
        }
    }
}

fn polyline_midpoint(pts: &[(f32, f32)]) -> (f32, f32) {
    if pts.is_empty() {
        return (0.0, 0.0);
    }
    if pts.len() == 1 {
        return pts[0];
    }
    let seg_lens: Vec<f32> = pts
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .collect();
    let total: f32 = seg_lens.iter().sum();
    if total <= 1e-4 {
        return pts[0];
    }
    let half = total * 0.5;
    let mut acc = 0.0_f32;
    for (idx, &len) in seg_lens.iter().enumerate() {
        if acc + len >= half && len > 1e-4 {
            let t = (half - acc) / len;
            let a = pts[idx];
            let b = pts[idx + 1];
            return (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        }
        acc += len;
    }
    pts[pts.len() / 2]
}

fn place_label_no_overlap(
    base_x: f32,
    base_y: f32,
    width: f32,
    height: f32,
    obstacles: &[LayoutRect],
    labels: &[LayoutRect],
) -> LayoutRect {
    let collides = |r: LayoutRect| {
        obstacles.iter().any(|o| r.intersects(*o)) || labels.iter().any(|l| r.intersects(*l))
    };
    let start_x = base_x.max(4.0);
    let start_y = base_y.max(4.0);
    let candidate = LayoutRect {
        x: start_x,
        y: start_y,
        width,
        height,
    };
    if !collides(candidate) {
        return candidate;
    }
    for step in 1..=28 {
        let d = (step as f32) * 14.0;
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
            let r = LayoutRect {
                x: (start_x + dx).max(4.0),
                y: (start_y + dy).max(4.0),
                width,
                height,
            };
            if !collides(r) {
                return r;
            }
        }
    }
    candidate
}
