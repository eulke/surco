//! Pure semantic data-visualization specifications ([`ChartSpec`]).
//!
//! Applications construct lightweight `ChartSpec` values with a monotonic
//! `revision`; hosts compute and cache proportional SVG/GPU/terminal chart
//! layouts from `(NodeId, revision, width_bucket, font_scale)`.

use surco_tokens::v2::Tone;

use crate::v1::id::NodeId;
use crate::v1::node::Axis;

/// Stacking / grouping arrangement for [`ChartKind::Bar`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum BarMode {
    #[default]
    Single,
    Grouped,
    Stacked,
}

/// Path interpolation style for [`ChartKind::Line`] and [`ChartKind::Area`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum CurveStyle {
    #[default]
    Linear,
    /// Monotone cubic spline (Fritsch-Carlson) that never overshoots data bounds.
    Smooth,
    /// Horizontal-then-vertical step curve.
    Step,
}

/// Logical vertical height class for a chart container.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ChartHeight {
    Compact,
    #[default]
    Standard,
    Tall,
}

/// Chart family and rendering options.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ChartKind {
    Bar {
        orientation: Axis,
        mode: BarMode,
    },
    Histogram {
        bins: Option<usize>,
    },
    Line {
        curve: CurveStyle,
        show_points: bool,
    },
    Area {
        curve: CurveStyle,
        stacked: bool,
    },
    Sparkline {
        include_zero: bool,
        show_area: bool,
        show_endpoint: bool,
    },
}

/// Optional axis label, unit suffix, and domain bounds for [`ChartSpec`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AxisSpec {
    pub label: Option<String>,
    pub unit: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// Color assignment for one [`ChartSeries`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SeriesTone {
    /// Uses a semantic [`Tone`] solid/foreground color.
    Semantic(Tone),
    /// Indexes into the 8-color OKLCH `DataVizPalette` (modulo 8).
    Palette(u8),
}

impl Default for SeriesTone {
    fn default() -> Self {
        Self::Palette(0)
    }
}

/// One data point within a [`ChartSeries`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChartPoint {
    pub x_label: String,
    pub x_num: Option<f64>,
    pub value: f64,
    pub baseline: Option<f64>,
    pub detail: Option<String>,
    pub id: Option<NodeId>,
}

impl ChartPoint {
    /// Creates a labeled numeric point with no baseline or detail.
    #[must_use]
    pub fn new(x_label: impl Into<String>, value: f64) -> Self {
        Self {
            x_label: x_label.into(),
            x_num: None,
            value,
            baseline: None,
            detail: None,
            id: None,
        }
    }

    /// Attaches a numeric X coordinate for continuous or unevenly spaced axes.
    #[must_use]
    pub const fn x_num(mut self, x: f64) -> Self {
        self.x_num = Some(x);
        self
    }

    /// Attaches a comparison baseline value.
    #[must_use]
    pub const fn baseline(mut self, baseline: f64) -> Self {
        self.baseline = Some(baseline);
        self
    }

    /// Attaches human-readable crosshair detail text.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Attaches a stable [`NodeId`] so activating or hovering this datum emits targeted events.
    #[must_use]
    pub fn id(mut self, id: NodeId) -> Self {
        self.id = Some(id);
        self
    }
}

/// One named series inside a [`ChartSpec`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChartSeries {
    pub id: String,
    pub label: String,
    pub tone: SeriesTone,
    pub points: Vec<ChartPoint>,
}

impl ChartSeries {
    /// Creates a series using palette color index `0`.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, points: Vec<ChartPoint>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tone: SeriesTone::Palette(0),
            points,
        }
    }

    /// Assigns a [`SeriesTone`].
    #[must_use]
    pub const fn tone(mut self, tone: SeriesTone) -> Self {
        self.tone = tone;
        self
    }
}

/// Complete declarative chart specification carried inside [`crate::v1::Node::Chart`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChartSpec {
    pub id: NodeId,
    /// Monotonic revision driving `O(1)` host-side layout caching.
    pub revision: u64,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub kind: ChartKind,
    pub series: Vec<ChartSeries>,
    pub x_axis: AxisSpec,
    pub y_axis: AxisSpec,
    pub show_grid: bool,
    pub show_legend: bool,
    pub show_values: bool,
    pub height: ChartHeight,
    pub empty_label: Option<String>,
}

impl ChartSpec {
    /// Creates a chart specification with sensible defaults.
    #[must_use]
    pub fn new(id: NodeId, kind: ChartKind) -> Self {
        Self {
            id,
            revision: 0,
            title: None,
            subtitle: None,
            kind,
            series: Vec::new(),
            x_axis: AxisSpec::default(),
            y_axis: AxisSpec::default(),
            show_grid: true,
            show_legend: true,
            show_values: false,
            height: ChartHeight::Standard,
            empty_label: None,
        }
    }

    /// Sets the cache revision key.
    #[must_use]
    pub const fn revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    /// Sets the chart title.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Sets the chart subtitle.
    #[must_use]
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Appends a [`ChartSeries`].
    #[must_use]
    pub fn series(mut self, series: ChartSeries) -> Self {
        self.series.push(series);
        self
    }

    /// Sets the height class.
    #[must_use]
    pub const fn height(mut self, height: ChartHeight) -> Self {
        self.height = height;
        self
    }
}
