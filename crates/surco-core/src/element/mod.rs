//! Composable, GPUI-style layout and UI element tree for [`surco_core`](crate).
//!
//! Callers compose [`Element`] trees using ergonomic builders ([`vstack`],
//! [`hstack`], [`grid`], [`panel`], [`split`], [`divider`], [`badge`],
//! [`pill`], [`bar`], [`sparkline`], [`tree`], [`spacer`], [`text`]) and
//! reusable [`Component`] implementations, then either embed them in a [`Doc`]
//! via [`Block::Element`] or lower them directly
//! into width-bounded [`Line`] sequences via [`Element::to_lines`].

mod lower;

#[cfg(test)]
mod tests;

use surco_tokens::{Fill, Tone};

use crate::components::{Segment, SegmentBar};
use crate::doc::{Block, Depth, Doc};
use crate::glyphs::{InAscii, Mark};
use crate::line::Line;
use crate::look::{Look, Width};

/// Horizontal or vertical alignment within a stack, grid cell, or text block.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Align {
    /// Align to the leading edge (left or top).
    #[default]
    Start,
    /// Center within available cells or rows.
    Center,
    /// Align to the trailing edge (right or bottom).
    End,
}

impl InAscii for Align {
    fn in_ascii(&self) -> Self {
        *self
    }
}

/// Border treatment around a [`Element::Panel`].
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum PanelBorder {
    /// No outer frame; optional fill and padding still apply.
    None,
    /// Square box corners (`┌─┐│└─┘` in Unicode, `+-\n|` in ASCII).
    Square,
    /// Rounded box corners (`╭─╮│╰─╯` in Unicode, `+-\n|` in ASCII).
    #[default]
    Rounded,
    /// Left accent bar (`▎` in Unicode, `|` in ASCII) with optional tint fill.
    AccentEdge,
}

impl InAscii for PanelBorder {
    fn in_ascii(&self) -> Self {
        *self
    }
}

/// Visual styling for a [`Element::Panel`].
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct PanelStyle {
    /// Border style around the panel.
    pub border: PanelBorder,
    /// Optional interior background fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Fill>,
    /// Optional semantic tone for the border or accent edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_tone: Option<Tone>,
    /// Horizontal interior padding in display cells.
    #[serde(default)]
    pub padding: u16,
}

impl PanelStyle {
    /// Rounded border with one cell of horizontal padding.
    #[must_use]
    pub const fn rounded() -> Self {
        Self {
            border: PanelBorder::Rounded,
            fill: None,
            border_tone: None,
            padding: 1,
        }
    }

    /// Square border with one cell of horizontal padding.
    #[must_use]
    pub const fn bordered() -> Self {
        Self {
            border: PanelBorder::Square,
            fill: None,
            border_tone: None,
            padding: 1,
        }
    }

    /// Borderless panel with [`Fill::Tint`] background and one cell of padding.
    #[must_use]
    pub const fn tinted() -> Self {
        Self {
            border: PanelBorder::None,
            fill: Some(Fill::Tint),
            border_tone: None,
            padding: 1,
        }
    }

    /// Accent-edge panel (`▎` / `|`) with `tone` and [`Fill::Tint`].
    #[must_use]
    pub const fn accent(tone: Tone) -> Self {
        Self {
            border: PanelBorder::AccentEdge,
            fill: Some(Fill::Tint),
            border_tone: Some(tone),
            padding: 1,
        }
    }

    /// Sets the panel border treatment.
    #[must_use]
    pub const fn with_border(mut self, border: PanelBorder) -> Self {
        self.border = border;
        self
    }

    /// Sets the interior background fill.
    #[must_use]
    pub const fn with_fill(mut self, fill: Fill) -> Self {
        self.fill = Some(fill);
        self
    }

    /// Sets the border or accent-edge tone.
    #[must_use]
    pub const fn with_border_tone(mut self, tone: Tone) -> Self {
        self.border_tone = Some(tone);
        self
    }

    /// Sets horizontal interior padding in display cells.
    #[must_use]
    pub const fn with_padding(mut self, padding: u16) -> Self {
        self.padding = padding;
        self
    }
}

impl InAscii for PanelStyle {
    fn in_ascii(&self) -> Self {
        *self
    }
}

/// Width allocation strategy for [`Element::Split`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SplitRatio {
    /// Proportional weights `(left, right)`. Falls back to 50/50 if both are `0`.
    Ratio(u16, u16),
    /// Fixed cell width for the left pane; the right pane takes the remainder.
    FixedLeft(usize),
    /// Fixed cell width for the right pane; the left pane takes the remainder.
    FixedRight(usize),
}

impl Default for SplitRatio {
    fn default() -> Self {
        Self::half()
    }
}

impl SplitRatio {
    /// Equal 50/50 split.
    #[must_use]
    pub const fn half() -> Self {
        Self::Ratio(1, 1)
    }

    /// Percentage allocated to the left pane (clamped to `0..=100`).
    #[must_use]
    pub const fn percent(pct: u8) -> Self {
        let clamped = if pct > 100 { 100 } else { pct };
        Self::Ratio(clamped as u16, (100 - clamped) as u16)
    }
}

impl InAscii for SplitRatio {
    fn in_ascii(&self) -> Self {
        *self
    }
}

/// Data model for [`Element::Bar`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum BarKind {
    /// Single value measured against a scale in eighth-cell steps.
    Fine { value: f64, scale: f64, tone: Tone },
    /// Proportional multi-segment status track.
    Segmented {
        segments: Vec<Segment>,
        gapped: bool,
    },
}

fn f64_eq(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a == 0.0 && b == 0.0) || (a.is_nan() && b.is_nan())
}

impl PartialEq for BarKind {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Fine {
                    value: av,
                    scale: ascale,
                    tone: at,
                },
                Self::Fine {
                    value: bv,
                    scale: bscale,
                    tone: bt,
                },
            ) => f64_eq(*av, *bv) && f64_eq(*ascale, *bscale) && at == bt,
            (
                Self::Segmented {
                    segments: aseg,
                    gapped: ag,
                },
                Self::Segmented {
                    segments: bseg,
                    gapped: bg,
                },
            ) => aseg == bseg && ag == bg,
            _ => false,
        }
    }
}

impl Eq for BarKind {}

impl InAscii for BarKind {
    fn in_ascii(&self) -> Self {
        match self {
            Self::Fine { value, scale, tone } => Self::Fine {
                value: *value,
                scale: *scale,
                tone: *tone,
            },
            Self::Segmented { segments, gapped } => Self::Segmented {
                segments: segments.in_ascii(),
                gapped: *gapped,
            },
        }
    }
}

/// A node in an [`Element::Tree`] hierarchy.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TreeNode {
    /// Primary node label.
    pub label: Line,
    /// Optional trailing annotation (for example hop counts or locations).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation: Option<Line>,
    /// Nested child nodes rendered under this node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    /// Creates a tree node with a plain text label.
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: Line::new().plain(label),
            annotation: None,
            children: Vec::new(),
        }
    }

    /// Creates a tree node from a styled [`Line`].
    #[must_use]
    pub fn line(label: Line) -> Self {
        Self {
            label,
            annotation: None,
            children: Vec::new(),
        }
    }

    /// Attaches a trailing annotation [`Line`] to this node.
    #[must_use]
    pub fn annotation(mut self, annotation: Line) -> Self {
        self.annotation = Some(annotation);
        self
    }

    /// Attaches or appends a toned inline badge text to this node's annotation.
    #[must_use]
    pub fn badge(mut self, tone: Tone, label: impl Into<String>) -> Self {
        let label = label.into();
        if !label.is_empty() {
            self.annotation = Some(match self.annotation.take() {
                Some(existing) => existing.plain(" ").push(tone, label),
                None => Line::new().push(tone, label),
            });
        }
        self
    }

    /// Appends a single child node.
    #[must_use]
    pub fn child(mut self, child: TreeNode) -> Self {
        self.children.push(child);
        self
    }

    /// Appends multiple child nodes.
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = TreeNode>) -> Self {
        self.children.extend(children);
        self
    }
}

impl InAscii for TreeNode {
    fn in_ascii(&self) -> Self {
        Self {
            label: self.label.in_ascii(),
            annotation: self.annotation.in_ascii(),
            children: self.children.in_ascii(),
        }
    }
}

/// Context passed into [`Component::render`] describing surface look and detail depth.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct RenderContext {
    /// Target surface look (glyph set, paint policy, width, motion).
    pub look: Look,
    /// Detail depth requested by the caller.
    pub depth: Depth,
}

impl RenderContext {
    /// Creates a context for `look` at [`Depth::Glance`].
    #[must_use]
    pub fn new(look: Look) -> Self {
        Self {
            look,
            depth: Depth::Glance,
        }
    }

    /// Creates a context with explicit `look` and `depth`.
    #[must_use]
    pub fn with_depth(look: Look, depth: Depth) -> Self {
        Self { look, depth }
    }

    /// Returns a copy of this context targeting `width`.
    #[must_use]
    pub fn at_width(mut self, width: Width) -> Self {
        self.look.width = width;
        self
    }

    /// Returns a copy of this context at `depth`.
    #[must_use]
    pub fn at_depth(mut self, depth: Depth) -> Self {
        self.depth = depth;
        self
    }
}

impl InAscii for RenderContext {
    fn in_ascii(&self) -> Self {
        let mut copy = *self;
        copy.look.glyphs = crate::glyphs::Glyphs::Ascii;
        copy
    }
}

/// Reusable UI component that renders into a composable [`Element`] tree.
pub trait Component {
    /// Renders this component as an [`Element`] tree for `cx`.
    fn render(&self, cx: &RenderContext) -> Element;

    /// Renders and lowers this component directly to [`Line`]s at `cx.look`.
    fn render_lines(&self, cx: &RenderContext) -> Vec<Line> {
        self.render(cx).to_lines(&cx.look, cx.look.width)
    }

    /// Renders and lowers this component into a [`Doc`] at `cx.look`.
    fn render_doc(&self, cx: &RenderContext) -> Doc {
        self.render(cx).to_doc(&cx.look, cx.look.width)
    }
}

/// Composable, surface-agnostic UI element AST.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub enum Element {
    /// Renders nothing and occupies zero space.
    #[default]
    Empty,
    /// Single styled [`Line`] with optional wrapping and alignment.
    Text {
        line: Line,
        #[serde(default)]
        wrap: bool,
        #[serde(default)]
        align: Align,
    },
    /// Fixed or flexible blank spacing.
    Spacer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<usize>,
    },
    /// Horizontal or vertical rule with optional label.
    Divider {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        tone: Tone,
        #[serde(default)]
        vertical: bool,
    },
    /// Inline status badge with optional [`Mark`].
    Badge {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mark: Option<Mark>,
        tone: Tone,
        label: String,
    },
    /// High-contrast solid pill tag (`Fill::Pill` in Unicode, `[label]` in ASCII).
    Pill { tone: Tone, label: String },
    /// Progress or ratio bar with optional trailing label.
    Bar {
        kind: BarKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cells: Option<usize>,
    },
    /// Inline sparkline over numeric samples.
    Sparkline {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        values: Vec<f64>,
        tone: Tone,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cells: Option<usize>,
    },
    /// Hierarchical tree with guide lines.
    Tree {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        roots: Vec<TreeNode>,
    },
    /// Vertical stack of child elements.
    VStack {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<Element>,
        #[serde(default)]
        gap: u16,
        #[serde(default)]
        align: Align,
    },
    /// Horizontal stack of child elements.
    HStack {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<Element>,
        #[serde(default)]
        gap: u16,
        #[serde(default)]
        align: Align,
    },
    /// Multi-column grid of child elements.
    Grid {
        columns: usize,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<Element>,
        #[serde(default)]
        row_gap: u16,
        #[serde(default)]
        col_gap: u16,
        #[serde(default)]
        align: Align,
    },
    /// Two-pane horizontal split.
    Split {
        left: Box<Element>,
        right: Box<Element>,
        ratio: SplitRatio,
        #[serde(default)]
        gap: u16,
        #[serde(default)]
        rule: bool,
    },
    /// Framed, tinted, or accent-edged container with optional title and subtitle.
    Panel {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subtitle: Option<String>,
        style: PanelStyle,
        child: Box<Element>,
    },
}

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Empty, Self::Empty) => true,
            (
                Self::Text {
                    line: al,
                    wrap: aw,
                    align: aa,
                },
                Self::Text {
                    line: bl,
                    wrap: bw,
                    align: ba,
                },
            ) => al == bl && aw == bw && aa == ba,
            (Self::Spacer { size: a }, Self::Spacer { size: b }) => a == b,
            (
                Self::Divider {
                    label: al,
                    tone: at,
                    vertical: av,
                },
                Self::Divider {
                    label: bl,
                    tone: bt,
                    vertical: bv,
                },
            ) => al == bl && at == bt && av == bv,
            (
                Self::Badge {
                    mark: am,
                    tone: at,
                    label: al,
                },
                Self::Badge {
                    mark: bm,
                    tone: bt,
                    label: bl,
                },
            ) => am == bm && at == bt && al == bl,
            (
                Self::Pill {
                    tone: at,
                    label: al,
                },
                Self::Pill {
                    tone: bt,
                    label: bl,
                },
            ) => at == bt && al == bl,
            (
                Self::Bar {
                    kind: ak,
                    label: al,
                    cells: ac,
                },
                Self::Bar {
                    kind: bk,
                    label: bl,
                    cells: bc,
                },
            ) => ak == bk && al == bl && ac == bc,
            (
                Self::Sparkline {
                    values: av,
                    tone: at,
                    label: al,
                    cells: ac,
                },
                Self::Sparkline {
                    values: bv,
                    tone: bt,
                    label: bl,
                    cells: bc,
                },
            ) => {
                av.len() == bv.len()
                    && av.iter().zip(bv).all(|(a, b)| f64_eq(*a, *b))
                    && at == bt
                    && al == bl
                    && ac == bc
            }
            (Self::Tree { roots: a }, Self::Tree { roots: b }) => a == b,
            (
                Self::VStack {
                    children: ac,
                    gap: ag,
                    align: aa,
                },
                Self::VStack {
                    children: bc,
                    gap: bg,
                    align: ba,
                },
            ) => ac == bc && ag == bg && aa == ba,
            (
                Self::HStack {
                    children: ac,
                    gap: ag,
                    align: aa,
                },
                Self::HStack {
                    children: bc,
                    gap: bg,
                    align: ba,
                },
            ) => ac == bc && ag == bg && aa == ba,
            (
                Self::Grid {
                    columns: acol,
                    children: ac,
                    row_gap: arg,
                    col_gap: acg,
                    align: aa,
                },
                Self::Grid {
                    columns: bcol,
                    children: bc,
                    row_gap: brg,
                    col_gap: bcg,
                    align: ba,
                },
            ) => acol == bcol && ac == bc && arg == brg && acg == bcg && aa == ba,
            (
                Self::Split {
                    left: al,
                    right: ar,
                    ratio: arat,
                    gap: ag,
                    rule: arule,
                },
                Self::Split {
                    left: bl,
                    right: br,
                    ratio: brat,
                    gap: bg,
                    rule: brule,
                },
            ) => al == bl && ar == br && arat == brat && ag == bg && arule == brule,
            (
                Self::Panel {
                    title: at,
                    subtitle: asub,
                    style: as_,
                    child: ac,
                },
                Self::Panel {
                    title: bt,
                    subtitle: bsub,
                    style: bs,
                    child: bc,
                },
            ) => at == bt && asub == bsub && as_ == bs && ac == bc,
            _ => false,
        }
    }
}

impl Eq for Element {}

impl InAscii for Element {
    fn in_ascii(&self) -> Self {
        match self {
            Self::Empty => Self::Empty,
            Self::Text { line, wrap, align } => Self::Text {
                line: line.in_ascii(),
                wrap: *wrap,
                align: *align,
            },
            Self::Spacer { size } => Self::Spacer { size: *size },
            Self::Divider {
                label,
                tone,
                vertical,
            } => Self::Divider {
                label: label.in_ascii(),
                tone: *tone,
                vertical: *vertical,
            },
            Self::Badge { mark, tone, label } => Self::Badge {
                mark: *mark,
                tone: *tone,
                label: label.in_ascii(),
            },
            Self::Pill { tone, label } => Self::Pill {
                tone: *tone,
                label: label.in_ascii(),
            },
            Self::Bar { kind, label, cells } => Self::Bar {
                kind: kind.in_ascii(),
                label: label.in_ascii(),
                cells: *cells,
            },
            Self::Sparkline {
                values,
                tone,
                label,
                cells,
            } => Self::Sparkline {
                values: values.clone(),
                tone: *tone,
                label: label.in_ascii(),
                cells: *cells,
            },
            Self::Tree { roots } => Self::Tree {
                roots: roots.in_ascii(),
            },
            Self::VStack {
                children,
                gap,
                align,
            } => Self::VStack {
                children: children.in_ascii(),
                gap: *gap,
                align: *align,
            },
            Self::HStack {
                children,
                gap,
                align,
            } => Self::HStack {
                children: children.in_ascii(),
                gap: *gap,
                align: *align,
            },
            Self::Grid {
                columns,
                children,
                row_gap,
                col_gap,
                align,
            } => Self::Grid {
                columns: *columns,
                children: children.in_ascii(),
                row_gap: *row_gap,
                col_gap: *col_gap,
                align: *align,
            },
            Self::Split {
                left,
                right,
                ratio,
                gap,
                rule,
            } => Self::Split {
                left: left.in_ascii(),
                right: right.in_ascii(),
                ratio: *ratio,
                gap: *gap,
                rule: *rule,
            },
            Self::Panel {
                title,
                subtitle,
                style,
                child,
            } => Self::Panel {
                title: title.in_ascii(),
                subtitle: subtitle.in_ascii(),
                style: style.in_ascii(),
                child: child.in_ascii(),
            },
        }
    }
}

impl Element {
    /// Renders a [`Component`] into an [`Element`] using `cx`.
    #[must_use]
    pub fn component(component: &impl Component, cx: &RenderContext) -> Self {
        component.render(cx)
    }

    /// Creates a segmented progress bar from explicit [`Segment`] weights.
    #[must_use]
    pub fn bar_segmented(segments: impl IntoIterator<Item = Segment>) -> Self {
        Self::Bar {
            kind: BarKind::Segmented {
                segments: segments.into_iter().collect(),
                gapped: false,
            },
            label: None,
            cells: None,
        }
    }

    /// Creates a segmented ratio bar clamped to `[0.0, 1.0]`.
    #[must_use]
    pub fn bar_ratio(ratio: f64) -> Self {
        Self::Bar {
            kind: BarKind::Segmented {
                segments: SegmentBar::ratio(ratio).segments,
                gapped: false,
            },
            label: None,
            cells: None,
        }
    }

    /// Lowers this element tree into display [`Line`]s bounded to `width` under `look`.
    #[must_use]
    pub fn to_lines(&self, look: &Look, width: Width) -> Vec<Line> {
        lower::to_lines(self, look, width)
    }

    /// Lowers this element tree into [`Block`]s bounded to `width` under `look`.
    #[must_use]
    pub fn to_blocks(&self, look: &Look, width: Width) -> Vec<Block> {
        let lines = self.to_lines(look, width);
        if lines.is_empty() {
            Vec::new()
        } else {
            vec![Block::Lines(lines)]
        }
    }

    /// Lowers this element tree into a [`Doc`] bounded to `width` under `look`.
    #[must_use]
    pub fn to_doc(&self, look: &Look, width: Width) -> Doc {
        Doc::new().with_all(self.to_blocks(look, width))
    }

    /// Sets gap spacing on `VStack`, `HStack`, `Split`, or both axes of `Grid`.
    #[must_use]
    pub fn gap(mut self, gap: u16) -> Self {
        match &mut self {
            Self::VStack { gap: g, .. }
            | Self::HStack { gap: g, .. }
            | Self::Split { gap: g, .. } => *g = gap,
            Self::Grid {
                row_gap, col_gap, ..
            } => {
                *row_gap = gap;
                *col_gap = gap;
            }
            _ => {}
        }
        self
    }

    /// Sets vertical row gap spacing on `Grid`.
    #[must_use]
    pub fn row_gap(mut self, gap: u16) -> Self {
        if let Self::Grid { row_gap, .. } = &mut self {
            *row_gap = gap;
        }
        self
    }

    /// Sets horizontal column gap spacing on `Grid`.
    #[must_use]
    pub fn col_gap(mut self, gap: u16) -> Self {
        if let Self::Grid { col_gap, .. } = &mut self {
            *col_gap = gap;
        }
        self
    }

    /// Sets alignment on `Text`, `VStack`, `HStack`, or `Grid`.
    #[must_use]
    pub fn align(mut self, align: Align) -> Self {
        match &mut self {
            Self::Text { align: a, .. }
            | Self::VStack { align: a, .. }
            | Self::HStack { align: a, .. }
            | Self::Grid { align: a, .. } => *a = align,
            _ => {}
        }
        self
    }

    /// Replaces or appends children on `VStack`, `HStack`, `Grid`, or `Panel`.
    #[must_use]
    pub fn children(mut self, items: impl IntoIterator<Item = Element>) -> Self {
        let items: Vec<Element> = items.into_iter().collect();
        match &mut self {
            Self::VStack { children, .. }
            | Self::HStack { children, .. }
            | Self::Grid { children, .. } => {
                children.extend(items);
            }
            Self::Panel { child, .. } => {
                let prev = std::mem::take(child.as_mut());
                let mut all = match prev {
                    Self::Empty => Vec::new(),
                    Self::VStack {
                        children: existing, ..
                    } => existing,
                    other => vec![other],
                };
                all.extend(items);
                **child = vstack(all);
            }
            _ => {}
        }
        self
    }

    /// Sets the title on `Panel`.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        if let Self::Panel { title: t, .. } = &mut self {
            *t = Some(title.into());
        }
        self
    }

    /// Sets the subtitle on `Panel`.
    #[must_use]
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        if let Self::Panel { subtitle: s, .. } = &mut self {
            *s = Some(subtitle.into());
        }
        self
    }

    /// Sets the complete [`PanelStyle`] on `Panel`.
    #[must_use]
    pub fn style(mut self, style: PanelStyle) -> Self {
        if let Self::Panel { style: s, .. } = &mut self {
            *s = style;
        }
        self
    }

    /// Sets the [`PanelBorder`] on `Panel`.
    #[must_use]
    pub fn border(mut self, border: PanelBorder) -> Self {
        if let Self::Panel { style, .. } = &mut self {
            style.border = border;
        }
        self
    }

    /// Sets [`PanelBorder::Square`] on `Panel`.
    #[must_use]
    pub fn bordered(self) -> Self {
        self.border(PanelBorder::Square)
    }

    /// Sets [`PanelBorder::Rounded`] on `Panel`.
    #[must_use]
    pub fn rounded(self) -> Self {
        self.border(PanelBorder::Rounded)
    }

    /// Applies [`Fill::Tint`] to `Panel`.
    #[must_use]
    pub fn tinted(mut self) -> Self {
        if let Self::Panel { style, .. } = &mut self {
            style.fill = Some(Fill::Tint);
        }
        self
    }

    /// Applies [`PanelBorder::AccentEdge`] with default [`Tone::NeedsYou`] and [`Fill::Tint`] if unset.
    #[must_use]
    pub fn accent_edge(mut self) -> Self {
        if let Self::Panel { style, .. } = &mut self {
            style.border = PanelBorder::AccentEdge;
            if style.border_tone.is_none() {
                style.border_tone = Some(Tone::NeedsYou);
            }
            if style.fill.is_none() {
                style.fill = Some(Fill::Tint);
            }
        }
        self
    }

    /// Sets interior [`Fill`] on `Panel` or line fill on `Text`.
    #[must_use]
    pub fn fill(mut self, fill: Fill) -> Self {
        match &mut self {
            Self::Panel { style, .. } => style.fill = Some(fill),
            Self::Text { line, .. } => {
                *line = std::mem::take(line).filled(fill);
            }
            _ => {}
        }
        self
    }

    /// Sets horizontal padding on `Panel`.
    #[must_use]
    pub fn padding(mut self, padding: u16) -> Self {
        if let Self::Panel { style, .. } = &mut self {
            style.padding = padding;
        }
        self
    }

    /// Sets semantic [`Tone`] on `Text`, `Divider`, `Badge`, `Pill`, `Bar` (`Fine`), `Sparkline`, or `Panel` (`border_tone`).
    #[must_use]
    pub fn toned(mut self, tone: Tone) -> Self {
        match &mut self {
            Self::Text { line, .. } => {
                *line = line.retoned(tone);
            }
            Self::Divider { tone: t, .. }
            | Self::Badge { tone: t, .. }
            | Self::Pill { tone: t, .. }
            | Self::Sparkline { tone: t, .. } => *t = tone,
            Self::Bar {
                kind: BarKind::Fine { tone: t, .. },
                ..
            } => *t = tone,
            Self::Panel { style, .. } => style.border_tone = Some(tone),
            _ => {}
        }
        self
    }

    /// Sets whether a segmented bar uses single-cell gaps between segments.
    #[must_use]
    pub fn gapped(mut self, gapped: bool) -> Self {
        if let Self::Bar {
            kind: BarKind::Segmented { gapped: g, .. },
            ..
        } = &mut self
        {
            *g = gapped;
        }
        self
    }

    /// Sets the leading [`Mark`] on `Badge`.
    #[must_use]
    pub fn mark(mut self, mark: Mark) -> Self {
        if let Self::Badge { mark: m, .. } = &mut self {
            *m = Some(mark);
        }
        self
    }

    /// Sets the descriptive label on `Divider`, `Bar`, or `Sparkline`.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        match &mut self {
            Self::Divider { label: l, .. }
            | Self::Bar { label: l, .. }
            | Self::Sparkline { label: l, .. } => *l = Some(label),
            _ => {}
        }
        self
    }

    /// Sets the target cell count on `Bar`, `Sparkline`, or `Spacer`.
    #[must_use]
    pub fn cells(mut self, cells: usize) -> Self {
        match &mut self {
            Self::Bar { cells: c, .. } | Self::Sparkline { cells: c, .. } => *c = Some(cells),
            Self::Spacer { size } => *size = Some(cells),
            _ => {}
        }
        self
    }

    /// Sets the [`SplitRatio`] on `Split`.
    #[must_use]
    pub fn ratio(mut self, ratio: SplitRatio) -> Self {
        if let Self::Split { ratio: r, .. } = &mut self {
            *r = ratio;
        }
        self
    }

    /// Controls whether `Split` draws a vertical divider rule between panes.
    #[must_use]
    pub fn rule(mut self, rule: bool) -> Self {
        if let Self::Split { rule: r, .. } = &mut self {
            *r = rule;
        }
        self
    }

    /// Controls whether `Divider` renders vertically (`true`) or horizontally (`false`).
    #[must_use]
    pub fn vertical(mut self, vertical: bool) -> Self {
        if let Self::Divider { vertical: v, .. } = &mut self {
            *v = vertical;
        }
        self
    }

    /// Controls whether `Text` wraps (`true`) or truncates with an ellipsis (`false`).
    #[must_use]
    pub fn wrap(mut self, wrap: bool) -> Self {
        if let Self::Text { wrap: w, .. } = &mut self {
            *w = wrap;
        }
        self
    }
}

/// Vertical stack of `children` with zero default gap.
#[must_use]
pub fn vstack(children: impl IntoIterator<Item = Element>) -> Element {
    Element::VStack {
        children: children.into_iter().collect(),
        gap: 0,
        align: Align::Start,
    }
}

/// Horizontal stack of `children` with zero default gap.
#[must_use]
pub fn hstack(children: impl IntoIterator<Item = Element>) -> Element {
    Element::HStack {
        children: children.into_iter().collect(),
        gap: 0,
        align: Align::Start,
    }
}

/// Multi-column grid of `children` (`columns` clamped to `>= 1` at layout time).
#[must_use]
pub fn grid(columns: usize, children: impl IntoIterator<Item = Element>) -> Element {
    Element::Grid {
        columns,
        children: children.into_iter().collect(),
        row_gap: 0,
        col_gap: 0,
        align: Align::Start,
    }
}

/// Rounded panel wrapping `child`.
#[must_use]
pub fn panel(child: Element) -> Element {
    Element::Panel {
        title: None,
        subtitle: None,
        style: PanelStyle::rounded(),
        child: Box::new(child),
    }
}

/// Rounded panel wrapping a vertical stack of `children`.
#[must_use]
pub fn panel_stack(children: impl IntoIterator<Item = Element>) -> Element {
    panel(vstack(children))
}

/// Two-pane horizontal split with default 50/50 ratio and a 1-cell gap.
#[must_use]
pub fn split(left: Element, right: Element) -> Element {
    Element::Split {
        left: Box::new(left),
        right: Box::new(right),
        ratio: SplitRatio::half(),
        gap: 1,
        rule: false,
    }
}

/// Horizontal divider in [`Tone::Faint`].
#[must_use]
pub fn divider() -> Element {
    Element::Divider {
        label: None,
        tone: Tone::Faint,
        vertical: false,
    }
}

/// Vertical divider in [`Tone::Faint`].
#[must_use]
pub fn vdivider() -> Element {
    Element::Divider {
        label: None,
        tone: Tone::Faint,
        vertical: true,
    }
}

/// Inline status badge with `tone` and `label`.
#[must_use]
pub fn badge(tone: Tone, label: impl Into<String>) -> Element {
    Element::Badge {
        mark: None,
        tone,
        label: label.into(),
    }
}

/// High-contrast solid pill tag with `tone` and `label`.
#[must_use]
pub fn pill(tone: Tone, label: impl Into<String>) -> Element {
    Element::Pill {
        tone,
        label: label.into(),
    }
}

/// Fine progress bar measuring `value` against `scale` in [`Tone::Done`].
#[must_use]
pub fn bar(value: f64, scale: f64) -> Element {
    Element::Bar {
        kind: BarKind::Fine {
            value,
            scale,
            tone: Tone::Done,
        },
        label: None,
        cells: None,
    }
}

/// Inline sparkline over numeric `values`.
#[must_use]
pub fn sparkline(values: impl IntoIterator<Item = f64>) -> Element {
    Element::Sparkline {
        values: values.into_iter().collect(),
        tone: Tone::Plain,
        label: None,
        cells: None,
    }
}

/// Hierarchical tree view from `roots`.
#[must_use]
pub fn tree(roots: impl IntoIterator<Item = TreeNode>) -> Element {
    Element::Tree {
        roots: roots.into_iter().collect(),
    }
}

/// Fixed-size spacer (`size` rows in `VStack`, `size` cells in `HStack`).
#[must_use]
pub fn spacer(size: usize) -> Element {
    Element::Spacer { size: Some(size) }
}

/// Flexible spacer expanding to fill remaining space in `HStack`.
#[must_use]
pub fn spacer_flex() -> Element {
    Element::Spacer { size: None }
}

/// Wrapping plain text element.
#[must_use]
pub fn text(content: impl Into<String>) -> Element {
    Element::Text {
        line: Line::new().plain(content),
        wrap: true,
        align: Align::Start,
    }
}

/// Wrapping text element in `tone`.
#[must_use]
pub fn text_toned(tone: Tone, content: impl Into<String>) -> Element {
    Element::Text {
        line: Line::new().push(tone, content),
        wrap: true,
        align: Align::Start,
    }
}

/// Wrapping element built from a pre-styled [`Line`].
#[must_use]
pub fn line(line: Line) -> Element {
    Element::Text {
        line,
        wrap: true,
        align: Align::Start,
    }
}
