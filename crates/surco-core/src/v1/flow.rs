//! Declarative flow/diagram specifications ([`FlowSpec`], [`FlowNode`],
//! [`FlowEdge`], [`FlowGroup`], [`FlowEvent`]) and proportional [`TextMetrics`].
//!
//! `FlowNode` is explicitly named to avoid colliding with [`crate::v1::Node`].

use std::collections::BTreeMap;

use surco_tokens::v2::{Tone, TypeRole, TypeScale};

use crate::v1::icon::IconKind;
use crate::v1::id::NodeId;

/// Primary layout flow direction for a [`FlowSpec`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FlowDirection {
    #[default]
    Right,
    Left,
    Down,
    Up,
}

/// Edge curve routing style for a [`FlowSpec`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum EdgeRouting {
    #[default]
    Bezier,
    SmoothStep,
}

/// Visual node silhouette inside a [`FlowSpec`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FlowShape {
    #[default]
    Box,
    Round,
    Decision,
}

/// Visual stroke style of a [`FlowEdge`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FlowEdgeKind {
    #[default]
    Arrow,
    Open,
    Dotted,
    Thick,
}

/// Routing role of a [`FlowEdge`] in layered placement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FlowEdgeRole {
    #[default]
    Forward,
    LoopBack,
    Branch,
    SideLane,
}

/// Stable identifier of a selectable element inside a [`FlowSpec`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FlowChosen {
    Node(String),
    Edge(String),
    Group(String),
}

/// One node inside a [`FlowSpec`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FlowNode {
    pub id: String,
    pub label: String,
    pub note: Option<String>,
    pub shape: FlowShape,
    pub icon: Option<IconKind>,
    pub tone: Tone,
    pub group: Option<String>,
}

impl FlowNode {
    /// Creates a standard rectangular [`FlowNode`].
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            note: None,
            shape: FlowShape::Box,
            icon: None,
            tone: Tone::Default,
            group: None,
        }
    }

    /// Attaches a secondary subtitle note rendered inside the node card.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Sets the node silhouette [`FlowShape`].
    #[must_use]
    pub const fn shape(mut self, shape: FlowShape) -> Self {
        self.shape = shape;
        self
    }

    /// Attaches a leading semantic icon.
    #[must_use]
    pub const fn icon(mut self, icon: IconKind) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Sets the semantic accent tone for this node.
    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Assigns this node to a enclosing [`FlowGroup`] id.
    #[must_use]
    pub fn group(mut self, group_id: impl Into<String>) -> Self {
        self.group = Some(group_id.into());
        self
    }
}

/// Directed or undirected edge between two [`FlowNode`] ids.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FlowEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub kind: FlowEdgeKind,
    pub role: FlowEdgeRole,
}

impl FlowEdge {
    /// Creates a forward directed arrow edge with a deterministic default id.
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
            kind: FlowEdgeKind::Arrow,
            role: FlowEdgeRole::Forward,
        }
    }

    /// Overrides the edge's stable identifier.
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = id.into();
        self
    }

    /// Attaches a compact label anchored along the edge curve.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets the visual stroke style.
    #[must_use]
    pub const fn kind(mut self, kind: FlowEdgeKind) -> Self {
        self.kind = kind;
        self
    }

    /// Sets the routing role.
    #[must_use]
    pub const fn role(mut self, role: FlowEdgeRole) -> Self {
        self.role = role;
        self
    }
}

/// Named enclosing group container around member [`FlowNode`]s.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FlowGroup {
    pub id: String,
    pub label: String,
    pub parent: Option<String>,
}

impl FlowGroup {
    /// Creates a top-level flow group.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            parent: None,
        }
    }

    /// Nests this group inside `parent_id`.
    #[must_use]
    pub fn parent(mut self, parent_id: impl Into<String>) -> Self {
        self.parent = Some(parent_id.into());
        self
    }
}

/// Complete declarative flow/diagram specification carried by [`crate::v1::Node::FlowCanvas`].
///
/// Hosts cache computed vector layout keyed by `(NodeId, revision, font_scale)`.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowSpec {
    pub id: NodeId,
    pub revision: u64,
    pub direction: FlowDirection,
    pub routing: EdgeRouting,
    pub interactive: bool,
    pub show_grid: bool,
    pub show_controls: bool,
    pub show_minimap: bool,
    pub nodes: Vec<FlowNode>,
    pub edges: Vec<FlowEdge>,
    pub groups: Vec<FlowGroup>,
    /// Optional manual logical-coordinate `(x, y)` pins; absent nodes use auto-layout.
    pub positions: BTreeMap<String, (f32, f32)>,
    pub selected: Vec<FlowChosen>,
    pub connecting_from: Option<String>,
    pub faults: Vec<(FlowChosen, String)>,
}

impl FlowSpec {
    /// Creates an empty static [`FlowSpec`] flowing left-to-right with Bézier routing.
    #[must_use]
    pub fn new(id: NodeId) -> Self {
        Self {
            id,
            revision: 0,
            direction: FlowDirection::Right,
            routing: EdgeRouting::Bezier,
            interactive: false,
            show_grid: true,
            show_controls: false,
            show_minimap: false,
            nodes: Vec::new(),
            edges: Vec::new(),
            groups: Vec::new(),
            positions: BTreeMap::new(),
            selected: Vec::new(),
            connecting_from: None,
            faults: Vec::new(),
        }
    }

    /// Enables interactive selection, port wiring, and node dragging.
    #[must_use]
    pub const fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self.show_controls = interactive;
        self
    }

    /// Sets the cache revision key.
    #[must_use]
    pub const fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// Appends a [`FlowNode`].
    #[must_use]
    pub fn node(mut self, node: FlowNode) -> Self {
        self.nodes.push(node);
        self
    }

    /// Appends a [`FlowEdge`].
    #[must_use]
    pub fn edge(mut self, edge: FlowEdge) -> Self {
        self.edges.push(edge);
        self
    }

    /// Appends a [`FlowGroup`].
    #[must_use]
    pub fn group(mut self, group: FlowGroup) -> Self {
        self.groups.push(group);
        self
    }
}

/// Interactive canvas event emitted inside [`crate::v1::Input::Flow`].
#[derive(Debug, Clone, PartialEq)]
pub enum FlowEvent {
    /// Single click, Shift+click multi-select, or Escape clear.
    Select(Vec<FlowChosen>),
    /// Secondary drill-down (double-click or Enter).
    Inspect(FlowChosen),
    /// Magnetic port wire drop or keyboard connection.
    Connect { from: String, to: String },
    /// Emitted once on pointer release so app undo stacks record one entry per drag.
    NodeMoved { id: String, x: f32, y: f32 },
    /// Requests adding a new node after an optional anchor node id.
    AddAfter(Option<String>),
    /// Requests deleting the selected elements.
    Remove(Vec<FlowChosen>),
    /// Requests clearing manual `positions` overrides and running fresh auto-layout.
    AutoLayout,
}

/// Host-independent proportional text measurement contract in unified logical units.
///
/// One logical unit equals the host's base design unit at `1.0x` UI scale.
pub trait TextMetrics {
    /// Measures single-line `(width, height)` in logical units for `role` at `scale`.
    fn measure_line(&self, text: &str, role: TypeRole, scale: f32) -> (f32, f32);
}

/// Deterministic proportional text metrics calibrated to Surco's 14-unit Sans/Mono scale.
///
/// Used for SSR, static exports, pure layout engines, and headless tests where
/// a live GPU text shaper is absent.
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
        let is_mono = matches!(style.face, surco_tokens::v2::Face::Mono);

        let mut advance = 0.0_f32;
        let mut advancing_chars = 0usize;
        for ch in text.chars() {
            let width = unicode_width::UnicodeWidthChar::width(ch);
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
