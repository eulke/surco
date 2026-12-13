//! Pure static data-visualization specifications ([`ChartSpec`]), Heckbert
//! nice-tick calculation, `NaN`/`Infinity` sanitization, and accessible table
//! projection.

use surco_tokens::Tone;

use crate::doc::{Axis, Block, ColumnAlign, TableColumn, TableRow};
use crate::text::RichText;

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

/// One static datum inside a [`ChartSeries`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChartPoint {
    pub x_label: String,
    pub x_num: Option<f64>,
    pub value: f64,
    pub baseline: Option<f64>,
    pub detail: Option<String>,
}

impl ChartPoint {
    #[must_use]
    pub fn new(x_label: impl Into<String>, value: f64) -> Self {
        Self {
            x_label: x_label.into(),
            x_num: None,
            value,
            baseline: None,
            detail: None,
        }
    }

    #[must_use]
    pub const fn x_num(mut self, x: f64) -> Self {
        self.x_num = Some(x);
        self
    }

    #[must_use]
    pub const fn baseline(mut self, baseline: f64) -> Self {
        self.baseline = Some(baseline);
        self
    }

    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// One static named series inside a [`ChartSpec`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChartSeries {
    pub id: String,
    pub label: String,
    pub tone: SeriesTone,
    pub points: Vec<ChartPoint>,
}

impl ChartSeries {
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, points: Vec<ChartPoint>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tone: SeriesTone::Palette(0),
            points,
        }
    }

    #[must_use]
    pub const fn tone(mut self, tone: SeriesTone) -> Self {
        self.tone = tone;
        self
    }
}

/// Purely static data-visualization specification inside [`Block::Chart`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChartSpec {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub kind: ChartKind,
    pub series: Vec<ChartSeries>,
    pub x_axis: AxisSpec,
    pub y_axis: AxisSpec,
    pub denominator: Option<f64>,
    pub show_grid: bool,
    pub show_legend: bool,
    pub show_values: bool,
    pub height: ChartHeight,
    pub empty_label: Option<String>,
}

impl ChartSpec {
    /// Creates a static chart specification with sensible defaults.
    #[must_use]
    pub fn new(kind: ChartKind) -> Self {
        Self {
            title: None,
            subtitle: None,
            kind,
            series: Vec::new(),
            x_axis: AxisSpec::default(),
            y_axis: AxisSpec::default(),
            denominator: None,
            show_grid: true,
            show_legend: true,
            show_values: false,
            height: ChartHeight::Standard,
            empty_label: None,
        }
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    #[must_use]
    pub fn series(mut self, series: ChartSeries) -> Self {
        self.series.push(series);
        self
    }

    #[must_use]
    pub fn x_axis(mut self, axis: AxisSpec) -> Self {
        self.x_axis = axis;
        self
    }

    #[must_use]
    pub fn y_axis(mut self, axis: AxisSpec) -> Self {
        self.y_axis = axis;
        self
    }

    #[must_use]
    pub const fn denominator(mut self, denominator: f64) -> Self {
        self.denominator = Some(denominator);
        self
    }

    #[must_use]
    pub const fn show_values(mut self, show: bool) -> Self {
        self.show_values = show;
        self
    }

    #[must_use]
    pub const fn height(mut self, height: ChartHeight) -> Self {
        self.height = height;
        self
    }

    /// Computes sanitized `(min, max)` value domain across all finite points,
    /// honoring explicit `y_axis.min`/`y_axis.max` and `denominator`.
    #[must_use]
    pub fn value_domain(&self) -> Option<(f64, f64)> {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let stacked = matches!(
            self.kind,
            ChartKind::Bar {
                mode: BarMode::Stacked,
                ..
            } | ChartKind::Area { stacked: true, .. }
        );
        if stacked && !self.series.is_empty() {
            let max_pts = self
                .series
                .iter()
                .map(|s| s.points.len())
                .max()
                .unwrap_or(0);
            for i in 0..max_pts {
                let mut pos_sum = 0.0_f64;
                let mut neg_sum = 0.0_f64;
                let mut saw = false;
                for s in &self.series {
                    if let Some(pt) = s.points.get(i)
                        && let Some(v) = sanitize_value(pt.value)
                    {
                        saw = true;
                        if v >= 0.0 {
                            pos_sum += v;
                        } else {
                            neg_sum += v;
                        }
                    }
                }
                if saw {
                    lo = lo.min(neg_sum).min(0.0);
                    hi = hi.max(pos_sum);
                }
            }
        } else {
            for s in &self.series {
                for pt in &s.points {
                    if let Some(v) = sanitize_value(pt.value) {
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                }
            }
        }
        if !lo.is_finite() || !hi.is_finite() {
            return None;
        }
        let include_zero = match self.kind {
            ChartKind::Bar { .. } | ChartKind::Histogram { .. } => true,
            ChartKind::Sparkline { include_zero, .. } => include_zero,
            ChartKind::Line { .. } | ChartKind::Area { .. } => false,
        };
        if include_zero {
            lo = lo.min(0.0);
            hi = hi.max(0.0);
        }
        if let Some(denom) = self.denominator.and_then(sanitize_value)
            && denom > 0.0
        {
            hi = hi.max(denom);
        }
        if let Some(min) = self.y_axis.min.and_then(sanitize_value) {
            lo = min;
        }
        if let Some(max) = self.y_axis.max.and_then(sanitize_value) {
            hi = max;
        }
        if hi < lo {
            core::mem::swap(&mut lo, &mut hi);
        }
        if (hi - lo).abs() < 1e-12 {
            hi = lo + 1.0;
        }
        Some((lo, hi))
    }

    /// Projects this chart's data into an accessible [`Block::Table`] for Markdown
    /// and screen-reader HTML `<details>` disclosures.
    #[must_use]
    pub fn to_table(&self) -> Block {
        let x_title = self
            .x_axis
            .label
            .clone()
            .unwrap_or_else(|| String::from("Category"));
        let unit_suffix = self
            .y_axis
            .unit
            .as_deref()
            .filter(|u| !u.is_empty())
            .map(|u| format!(" {u}"))
            .unwrap_or_default();

        let mut columns = vec![TableColumn::new(x_title)];
        for s in &self.series {
            columns.push(TableColumn::new(s.label.clone()).align(ColumnAlign::Right));
        }

        let max_len = self
            .series
            .iter()
            .map(|s| s.points.len())
            .max()
            .unwrap_or(0);
        let mut rows = Vec::with_capacity(max_len);
        for idx in 0..max_len {
            let label = self
                .series
                .iter()
                .find_map(|s| s.points.get(idx).map(|p| p.x_label.clone()))
                .unwrap_or_else(|| format!("#{idx}"));
            let mut cells = Vec::with_capacity(columns.len());
            cells.push(RichText::plain(label));
            for s in &self.series {
                let cell_text = match s.points.get(idx).and_then(|p| sanitize_value(p.value)) {
                    Some(v) => format!("{}{unit_suffix}", format_chart_number(v)),
                    None => String::from("-"),
                };
                cells.push(RichText::plain(cell_text));
            }
            rows.push(TableRow::new(cells));
        }

        Block::Table {
            caption: self.title.clone(),
            columns,
            rows,
            empty: self
                .empty_label
                .clone()
                .or_else(|| Some(String::from("No data"))),
        }
    }
}

/// Sanitizes an arbitrary `f64`, discarding `NaN` and `+/-Infinity`.
#[must_use]
pub fn sanitize_value(value: f64) -> Option<f64> {
    value
        .is_finite()
        .then_some(if value == 0.0 { 0.0 } else { value })
}

/// Computes human-friendly axis tick values covering `[min, max]` using
/// Heckbert's "nice numbers" (`1, 2, 5 × 10^k`) algorithm.
#[must_use]
pub fn nice_ticks(min: f64, max: f64, target_ticks: usize) -> Vec<f64> {
    let (Some(mut lo), Some(mut hi)) = (sanitize_value(min), sanitize_value(max)) else {
        return Vec::new();
    };
    if hi < lo {
        core::mem::swap(&mut lo, &mut hi);
    }
    let count = target_ticks.clamp(2, 12);
    let span = hi - lo;
    if span <= 1e-12 {
        return vec![lo, lo + 1.0];
    }
    let range = nice_number(span, false);
    let step = nice_number(range / (count - 1) as f64, true);
    if !step.is_finite() || step <= 0.0 {
        return vec![lo, hi];
    }
    let graph_min = (lo / step).floor() * step;
    let graph_max = (hi / step).ceil() * step;
    if !graph_min.is_finite() || !graph_max.is_finite() {
        return vec![lo, hi];
    }
    let mut ticks = Vec::new();
    let mut cur = graph_min;
    // Cap iterations tightly to guarantee termination even for tiny floating steps.
    for _ in 0..32 {
        let clean = if cur.abs() < step * 1e-6 { 0.0 } else { cur };
        ticks.push(clean);
        if cur >= graph_max - step * 1e-6 {
            break;
        }
        cur += step;
    }
    ticks
}

fn nice_number(range: f64, round: bool) -> f64 {
    let exp = range.log10().floor();
    let pow10 = 10.0_f64.powf(exp);
    let frac = range / pow10;
    let nice = if round {
        if frac < 1.5 {
            1.0
        } else if frac < 3.0 {
            2.0
        } else if frac < 7.0 {
            5.0
        } else {
            10.0
        }
    } else if frac <= 1.0 {
        1.0
    } else if frac <= 2.0 {
        2.0
    } else if frac <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * pow10
}

/// Formats a finite numeric chart datum concisely without trailing `.00` noise.
#[must_use]
pub fn format_chart_number(value: f64) -> String {
    let Some(v) = sanitize_value(value) else {
        return String::from("-");
    };
    if (v - v.round()).abs() < 1e-6 && v.abs() < 1e12 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.2}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        if trimmed == "-0" || trimmed.is_empty() {
            String::from("0")
        } else {
            trimmed.to_string()
        }
    }
}
