//! Pure SVG `VNode` builders for [`surco_core::v1::ChartSpec`] and
//! [`surco_core::v1::FlowSpec`].
//!
//! Shared between static HTML export and live WASM DOM patching. Uses only
//! inline `<svg><defs><pattern>` for canvas dot-grids (zero `data:` URIs) and
//! per-SVG scoped arrowhead `<marker>` IDs so multiple canvases on the same
//! page never collide across Chrome, Firefox, and Safari.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use surco_core::v1::{
    Axis, BarMode, ChartHeight, ChartKind, ChartSpec, CurveStyle, DefaultProportionalMetrics,
    EdgeRouting, FlowChosen, FlowDirection, FlowEdgeKind, FlowShape, FlowSpec, IconKind,
    SeriesTone, TextMetrics,
};
use surco_tokens::v2::{Tone, TypeRole};

use super::icons::icon_paths;
use super::vdom::{VElement, VNode, WebUiState, encode_dom_id};

/// Resolves a [`SeriesTone`] to its CSS custom property reference.
fn series_color_var(tone: SeriesTone) -> &'static str {
    match tone {
        SeriesTone::Palette(idx) => match idx % 8 {
            0 => "var(--s-viz-0)",
            1 => "var(--s-viz-1)",
            2 => "var(--s-viz-2)",
            3 => "var(--s-viz-3)",
            4 => "var(--s-viz-4)",
            5 => "var(--s-viz-5)",
            6 => "var(--s-viz-6)",
            _ => "var(--s-viz-7)",
        },
        SeriesTone::Semantic(t) => match t {
            Tone::Default => "var(--s-ink-body)",
            Tone::Strong => "var(--s-ink-primary)",
            Tone::Muted => "var(--s-ink-muted)",
            Tone::Accent => "var(--s-tone-accent-solid)",
            Tone::Success => "var(--s-tone-success-solid)",
            Tone::Warning => "var(--s-tone-warning-solid)",
            Tone::Danger => "var(--s-tone-danger-solid)",
            Tone::Info => "var(--s-tone-info-solid)",
        },
    }
}

/// Lowers [`ChartSpec`] into an accessible `<figure class="s-chart">` with inline
/// SVG visualization, optional legend, and a screen-reader `<table class="s-table sr-only">`.
pub(crate) fn build_chart_vnode(spec: &ChartSpec, ui: &WebUiState) -> VNode {
    let mut fig = VElement::new("figure")
        .attr("class", "s-chart")
        .node_id(spec.id.as_str());

    if spec.title.is_some() || spec.subtitle.is_some() {
        let mut head = VElement::new("figcaption").attr("class", "s-chart-head");
        if let Some(title) = &spec.title {
            head = head.child(
                VElement::new("span")
                    .attr("class", "s-chart-title")
                    .text(title.clone())
                    .into_node(),
            );
        }
        if let Some(sub) = &spec.subtitle {
            head = head.child(
                VElement::new("span")
                    .attr("class", "s-chart-sub")
                    .text(sub.clone())
                    .into_node(),
            );
        }
        fig = fig.child(head.into_node());
    }

    let finite_count: usize = spec
        .series
        .iter()
        .map(|s| s.points.iter().filter(|p| p.value.is_finite()).count())
        .sum();
    if finite_count == 0 {
        let empty = spec.empty_label.as_deref().unwrap_or(&ui.strings.no_data);
        return fig
            .child(
                VElement::new("div")
                    .attr("class", "s-chart-empty")
                    .text(empty.to_string())
                    .into_node(),
            )
            .into_node();
    }

    let vb_w = 560.0_f64;
    let vb_h = match (&spec.kind, spec.height) {
        (ChartKind::Sparkline { .. }, _) => 56.0_f64,
        (_, ChartHeight::Compact) => 160.0_f64,
        (_, ChartHeight::Standard) => 220.0_f64,
        (_, ChartHeight::Tall) => 300.0_f64,
    };

    let aria_label = spec
        .title
        .clone()
        .unwrap_or_else(|| format!("Chart {}", spec.id.as_str()));
    let mut svg = VElement::svg("svg")
        .attr("class", "s-svg s-chart-svg")
        .attr("viewBox", format!("0 0 {vb_w:.0} {vb_h:.0}"))
        .attr("role", "img")
        .attr("aria-label", aria_label);

    match &spec.kind {
        ChartKind::Sparkline {
            include_zero,
            show_area,
            show_endpoint,
        } => {
            svg = render_sparkline(
                svg,
                spec,
                vb_w,
                vb_h,
                *include_zero,
                *show_area,
                *show_endpoint,
            );
        }
        ChartKind::Bar { orientation, mode } => {
            svg = render_bars(svg, spec, vb_w, vb_h, *orientation, *mode);
        }
        ChartKind::Histogram { bins } => {
            svg = render_histogram(svg, spec, vb_w, vb_h, *bins);
        }
        ChartKind::Line { curve, show_points } => {
            svg = render_line_or_area(svg, spec, vb_w, vb_h, *curve, false, *show_points);
        }
        ChartKind::Area { curve, .. } => {
            svg = render_line_or_area(svg, spec, vb_w, vb_h, *curve, true, false);
        }
    }

    fig = fig.child(svg.into_node());

    if spec.show_legend
        && !spec.series.is_empty()
        && !matches!(spec.kind, ChartKind::Sparkline { .. })
    {
        let mut legend = VElement::new("div").attr("class", "s-chart-legend");
        for s in &spec.series {
            let color = series_color_var(s.tone);
            let item = VElement::new("span")
                .attr("class", "s-chart-legend-item")
                .child(
                    VElement::new("span")
                        .attr("class", "s-segmented-swatch")
                        .attr("style", format!("background:{color}"))
                        .attr("aria-hidden", "true")
                        .into_node(),
                )
                .text(s.label.clone())
                .into_node();
            legend = legend.child(item);
        }
        fig = fig.child(legend.into_node());
    }

    fig = fig.child(build_chart_sr_table(spec));
    fig.into_node()
}

fn domain_bounds(spec: &ChartSpec, include_zero: bool) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for s in &spec.series {
        for p in &s.points {
            if p.value.is_finite() {
                lo = lo.min(p.value);
                hi = hi.max(p.value);
            }
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return (0.0, 1.0);
    }
    if include_zero {
        lo = lo.min(0.0);
        hi = hi.max(0.0);
    }
    if let Some(m) = spec.y_axis.min.filter(|v| v.is_finite()) {
        lo = m;
    }
    if let Some(m) = spec.y_axis.max.filter(|v| v.is_finite()) {
        hi = m;
    }
    if (hi - lo).abs() < f64::EPSILON {
        if hi.abs() < f64::EPSILON {
            (0.0, 1.0)
        } else {
            (lo - hi.abs() * 0.1, hi + hi.abs() * 0.1)
        }
    } else if hi < lo {
        (hi, lo)
    } else {
        (lo, hi)
    }
}

fn format_num(v: f64) -> String {
    if !v.is_finite() {
        return String::from("0");
    }
    if (v - v.round()).abs() < 1e-4 && v.abs() < 1e9 {
        format!("{:.0}", v.round())
    } else {
        format!("{v:.2}")
    }
}

fn render_sparkline(
    mut svg: VElement,
    spec: &ChartSpec,
    w: f64,
    h: f64,
    include_zero: bool,
    show_area: bool,
    show_endpoint: bool,
) -> VElement {
    let Some(series) = spec.series.first() else {
        return svg;
    };
    let vals: Vec<f64> = series
        .points
        .iter()
        .filter(|p| p.value.is_finite())
        .map(|p| p.value)
        .collect();
    if vals.is_empty() {
        return svg;
    }
    let (lo, hi) = domain_bounds(spec, include_zero);
    let span = (hi - lo).max(f64::EPSILON);
    let pad = 6.0_f64;
    let pw = (w - pad * 2.0).max(1.0);
    let ph = (h - pad * 2.0).max(1.0);
    let color = series_color_var(series.tone);

    let coords: Vec<(f64, f64)> = vals
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let x = if vals.len() <= 1 {
                pad + pw * 0.5
            } else {
                pad + pw * (i as f64 / (vals.len() - 1) as f64)
            };
            let y = pad + ph * (1.0 - ((v - lo) / span).clamp(0.0, 1.0));
            (x, y)
        })
        .collect();

    if coords.len() >= 2 {
        let mut d = String::new();
        for (i, &(x, y)) in coords.iter().enumerate() {
            let cmd = if i == 0 { 'M' } else { 'L' };
            let _ = write!(d, "{cmd}{x:.1} {y:.1} ");
        }
        if show_area {
            let mut area_d = d.clone();
            if let (Some(&(first_x, _)), Some(&(last_x, _))) = (coords.first(), coords.last()) {
                let base_y = pad + ph;
                let _ = write!(
                    area_d,
                    "L{last_x:.1} {base_y:.1} L{first_x:.1} {base_y:.1} Z"
                );
                svg = svg.child(
                    VElement::svg("path")
                        .attr("d", area_d)
                        .attr("fill", color)
                        .attr("fill-opacity", "0.18")
                        .into_node(),
                );
            }
        }
        svg = svg.child(
            VElement::svg("path")
                .attr("d", d.trim())
                .attr("fill", "none")
                .attr("stroke", color)
                .attr("stroke-width", "2")
                .attr("stroke-linecap", "round")
                .attr("stroke-linejoin", "round")
                .into_node(),
        );
    }

    if (show_endpoint || coords.len() == 1)
        && let Some(&(ex, ey)) = coords.last()
    {
        svg = svg.child(
            VElement::svg("circle")
                .attr("cx", format!("{ex:.1}"))
                .attr("cy", format!("{ey:.1}"))
                .attr("r", "3.5")
                .attr("fill", color)
                .into_node(),
        );
    }
    svg
}

fn render_bars(
    mut svg: VElement,
    spec: &ChartSpec,
    w: f64,
    h: f64,
    orientation: Axis,
    mode: BarMode,
) -> VElement {
    let pad_l = if matches!(orientation, Axis::Horizontal) {
        96.0
    } else {
        48.0
    };
    let pad_r = 16.0;
    let pad_t = 14.0;
    let pad_b = 28.0;
    let pw = (w - pad_l - pad_r).max(1.0);
    let ph = (h - pad_t - pad_b).max(1.0);

    let max_pts = spec
        .series
        .iter()
        .map(|s| s.points.len())
        .max()
        .unwrap_or(0);
    if max_pts == 0 {
        return svg;
    }

    let (lo, hi) = if matches!(mode, BarMode::Stacked) {
        let mut stack_max = 0.0_f64;
        for idx in 0..max_pts {
            let sum: f64 = spec
                .series
                .iter()
                .filter_map(|s| s.points.get(idx))
                .filter(|p| p.value.is_finite() && p.value > 0.0)
                .map(|p| p.value)
                .sum();
            stack_max = stack_max.max(sum);
        }
        (0.0, stack_max.max(1.0))
    } else {
        domain_bounds(spec, true)
    };
    let span = (hi - lo).max(f64::EPSILON);

    if spec.show_grid {
        for tick in 0..=3 {
            let frac = tick as f64 / 3.0;
            let val = lo + span * frac;
            match orientation {
                Axis::Vertical => {
                    let y = pad_t + ph * (1.0 - frac);
                    svg = svg.child(
                        VElement::svg("line")
                            .attr("class", "s-chart-grid")
                            .attr("x1", format!("{pad_l:.1}"))
                            .attr("y1", format!("{y:.1}"))
                            .attr("x2", format!("{:.1}", pad_l + pw))
                            .attr("y2", format!("{y:.1}"))
                            .into_node(),
                    );
                    svg = svg.child(
                        VElement::svg("text")
                            .attr("class", "s-chart-label")
                            .attr("x", format!("{:.1}", pad_l - 6.0))
                            .attr("y", format!("{:.1}", y + 4.0))
                            .attr("text-anchor", "end")
                            .text(format_num(val))
                            .into_node(),
                    );
                }
                Axis::Horizontal => {
                    let x = pad_l + pw * frac;
                    svg = svg.child(
                        VElement::svg("line")
                            .attr("class", "s-chart-grid")
                            .attr("x1", format!("{x:.1}"))
                            .attr("y1", format!("{pad_t:.1}"))
                            .attr("x2", format!("{x:.1}"))
                            .attr("y2", format!("{:.1}", pad_t + ph))
                            .into_node(),
                    );
                    svg = svg.child(
                        VElement::svg("text")
                            .attr("class", "s-chart-label")
                            .attr("x", format!("{x:.1}"))
                            .attr("y", format!("{:.1}", pad_t + ph + 16.0))
                            .attr("text-anchor", "middle")
                            .text(format_num(val))
                            .into_node(),
                    );
                }
            }
        }
    }

    let series_count = spec.series.len().max(1);
    let zero_frac = ((0.0 - lo) / span).clamp(0.0, 1.0);

    match orientation {
        Axis::Vertical => {
            let group_w = pw / max_pts as f64;
            let gap = (group_w * 0.2).min(12.0);
            let inner_w = (group_w - gap).max(2.0);
            let zero_y = pad_t + ph * (1.0 - zero_frac);
            for i in 0..max_pts {
                let gx = pad_l + i as f64 * group_w + gap * 0.5;
                let mut stack_acc = 0.0_f64;
                for (si, s) in spec.series.iter().enumerate() {
                    let Some(pt) = s.points.get(i) else { continue };
                    if !pt.value.is_finite() {
                        continue;
                    }
                    let color = series_color_var(s.tone);
                    let (bx, bw, by, bh) = match mode {
                        BarMode::Stacked => {
                            let val = pt.value.max(0.0);
                            let y0 = pad_t + ph * (1.0 - ((stack_acc - lo) / span).clamp(0.0, 1.0));
                            stack_acc += val;
                            let y1 = pad_t + ph * (1.0 - ((stack_acc - lo) / span).clamp(0.0, 1.0));
                            (gx, inner_w, y1.min(y0), (y0 - y1).abs().max(1.0))
                        }
                        BarMode::Single | BarMode::Grouped => {
                            let sub_w = (inner_w / series_count as f64).max(2.0);
                            let bx = gx + si as f64 * sub_w;
                            let vy = pad_t + ph * (1.0 - ((pt.value - lo) / span).clamp(0.0, 1.0));
                            (
                                bx,
                                (sub_w - 1.0).max(1.0),
                                vy.min(zero_y),
                                (zero_y - vy).abs().max(1.0),
                            )
                        }
                    };
                    let mut rect = VElement::svg("rect")
                        .attr("x", format!("{bx:.1}"))
                        .attr("y", format!("{by:.1}"))
                        .attr("width", format!("{bw:.1}"))
                        .attr("height", format!("{bh:.1}"))
                        .attr("rx", "2")
                        .attr("fill", color);
                    if let Some(pid) = &pt.id {
                        rect = rect
                            .node_id(pid.as_str())
                            .attr("data-activate", pid.as_str());
                    }
                    svg = svg.child(rect.into_node());
                }
                if let Some(label) = spec
                    .series
                    .first()
                    .and_then(|s| s.points.get(i))
                    .map(|p| &p.x_label)
                {
                    let tx = gx + inner_w * 0.5;
                    svg = svg.child(
                        VElement::svg("text")
                            .attr("class", "s-chart-label")
                            .attr("x", format!("{tx:.1}"))
                            .attr("y", format!("{:.1}", pad_t + ph + 16.0))
                            .attr("text-anchor", "middle")
                            .text(label.clone())
                            .into_node(),
                    );
                }
            }
        }
        Axis::Horizontal => {
            let group_h = ph / max_pts as f64;
            let gap = (group_h * 0.2).min(8.0);
            let inner_h = (group_h - gap).max(2.0);
            let zero_x = pad_l + pw * zero_frac;
            for i in 0..max_pts {
                let gy = pad_t + i as f64 * group_h + gap * 0.5;
                let mut stack_acc = 0.0_f64;
                for (si, s) in spec.series.iter().enumerate() {
                    let Some(pt) = s.points.get(i) else { continue };
                    if !pt.value.is_finite() {
                        continue;
                    }
                    let color = series_color_var(s.tone);
                    let (bx, bw, by, bh) = match mode {
                        BarMode::Stacked => {
                            let val = pt.value.max(0.0);
                            let x0 = pad_l + pw * ((stack_acc - lo) / span).clamp(0.0, 1.0);
                            stack_acc += val;
                            let x1 = pad_l + pw * ((stack_acc - lo) / span).clamp(0.0, 1.0);
                            (x0.min(x1), (x1 - x0).abs().max(1.0), gy, inner_h)
                        }
                        BarMode::Single | BarMode::Grouped => {
                            let sub_h = (inner_h / series_count as f64).max(2.0);
                            let by = gy + si as f64 * sub_h;
                            let vx = pad_l + pw * ((pt.value - lo) / span).clamp(0.0, 1.0);
                            (
                                vx.min(zero_x),
                                (vx - zero_x).abs().max(1.0),
                                by,
                                (sub_h - 1.0).max(1.0),
                            )
                        }
                    };
                    let mut rect = VElement::svg("rect")
                        .attr("x", format!("{bx:.1}"))
                        .attr("y", format!("{by:.1}"))
                        .attr("width", format!("{bw:.1}"))
                        .attr("height", format!("{bh:.1}"))
                        .attr("rx", "2")
                        .attr("fill", color);
                    if let Some(pid) = &pt.id {
                        rect = rect
                            .node_id(pid.as_str())
                            .attr("data-activate", pid.as_str());
                    }
                    svg = svg.child(rect.into_node());
                }
                if let Some(label) = spec
                    .series
                    .first()
                    .and_then(|s| s.points.get(i))
                    .map(|p| &p.x_label)
                {
                    let ty = gy + inner_h * 0.5 + 4.0;
                    svg = svg.child(
                        VElement::svg("text")
                            .attr("class", "s-chart-label")
                            .attr("x", format!("{:.1}", pad_l - 8.0))
                            .attr("y", format!("{ty:.1}"))
                            .attr("text-anchor", "end")
                            .text(label.clone())
                            .into_node(),
                    );
                }
            }
        }
    }
    svg
}

fn render_histogram(
    mut svg: VElement,
    spec: &ChartSpec,
    w: f64,
    h: f64,
    bins_opt: Option<usize>,
) -> VElement {
    let vals: Vec<f64> = spec
        .series
        .iter()
        .flat_map(|s| s.points.iter())
        .filter(|p| p.value.is_finite())
        .map(|p| p.value)
        .collect();
    if vals.is_empty() {
        return svg;
    }
    let min_v = vals.iter().copied().fold(f64::INFINITY, f64::min);
    let max_v = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let bin_count = bins_opt
        .unwrap_or_else(|| ((vals.len() as f64).log2().ceil() as usize + 1).clamp(1, 20))
        .max(1);
    let mut counts = vec![0usize; bin_count];
    let range = max_v - min_v;
    for v in vals {
        let idx = if range.abs() < f64::EPSILON {
            0
        } else {
            (((v - min_v) / range) * bin_count as f64).floor() as usize
        };
        counts[idx.min(bin_count - 1)] += 1;
    }
    let max_count = counts.iter().copied().max().unwrap_or(1).max(1) as f64;
    let pad_l = 44.0;
    let pad_r = 16.0;
    let pad_t = 14.0;
    let pad_b = 26.0;
    let pw = (w - pad_l - pad_r).max(1.0);
    let ph = (h - pad_t - pad_b).max(1.0);
    let bw = pw / bin_count as f64;
    let color = spec
        .series
        .first()
        .map_or("var(--s-viz-0)", |s| series_color_var(s.tone));

    for (i, &c) in counts.iter().enumerate() {
        let bh = ph * (c as f64 / max_count);
        let x = pad_l + i as f64 * bw + 1.0;
        let y = pad_t + ph - bh;
        svg = svg.child(
            VElement::svg("rect")
                .attr("x", format!("{x:.1}"))
                .attr("y", format!("{y:.1}"))
                .attr("width", format!("{:.1}", (bw - 2.0).max(1.0)))
                .attr("height", format!("{:.1}", bh.max(1.0)))
                .attr("rx", "2")
                .attr("fill", color)
                .into_node(),
        );
    }
    svg = svg.child(
        VElement::svg("line")
            .attr("class", "s-chart-axis")
            .attr("x1", format!("{pad_l:.1}"))
            .attr("y1", format!("{:.1}", pad_t + ph))
            .attr("x2", format!("{:.1}", pad_l + pw))
            .attr("y2", format!("{:.1}", pad_t + ph))
            .into_node(),
    );
    svg
}

fn render_line_or_area(
    mut svg: VElement,
    spec: &ChartSpec,
    w: f64,
    h: f64,
    curve: CurveStyle,
    fill_area: bool,
    show_points: bool,
) -> VElement {
    let pad_l = 48.0;
    let pad_r = 16.0;
    let pad_t = 14.0;
    let pad_b = 28.0;
    let pw = (w - pad_l - pad_r).max(1.0);
    let ph = (h - pad_t - pad_b).max(1.0);
    let (lo, hi) = domain_bounds(spec, fill_area);
    let span = (hi - lo).max(f64::EPSILON);

    if spec.show_grid {
        for tick in 0..=3 {
            let frac = tick as f64 / 3.0;
            let y = pad_t + ph * (1.0 - frac);
            let val = lo + span * frac;
            svg = svg.child(
                VElement::svg("line")
                    .attr("class", "s-chart-grid")
                    .attr("x1", format!("{pad_l:.1}"))
                    .attr("y1", format!("{y:.1}"))
                    .attr("x2", format!("{:.1}", pad_l + pw))
                    .attr("y2", format!("{y:.1}"))
                    .into_node(),
            );
            svg = svg.child(
                VElement::svg("text")
                    .attr("class", "s-chart-label")
                    .attr("x", format!("{:.1}", pad_l - 6.0))
                    .attr("y", format!("{:.1}", y + 4.0))
                    .attr("text-anchor", "end")
                    .text(format_num(val))
                    .into_node(),
            );
        }
    }

    for s in &spec.series {
        let color = series_color_var(s.tone);
        let finite: Vec<(usize, &surco_core::v1::ChartPoint)> = s
            .points
            .iter()
            .enumerate()
            .filter(|(_, p)| p.value.is_finite())
            .collect();
        if finite.is_empty() {
            continue;
        }
        let denom = (s.points.len().saturating_sub(1)).max(1) as f64;
        let coords: Vec<(f64, f64)> = finite
            .iter()
            .map(|&(idx, pt)| {
                let x = if s.points.len() <= 1 {
                    pad_l + pw * 0.5
                } else {
                    pad_l + pw * (idx as f64 / denom)
                };
                let y = pad_t + ph * (1.0 - ((pt.value - lo) / span).clamp(0.0, 1.0));
                (x, y)
            })
            .collect();

        if coords.len() >= 2 {
            let mut d = String::new();
            for (i, &(x, y)) in coords.iter().enumerate() {
                if i == 0 {
                    let _ = write!(d, "M{x:.1} {y:.1}");
                } else {
                    match curve {
                        CurveStyle::Step => {
                            let prev_y = coords[i - 1].1;
                            let _ = write!(d, " L{x:.1} {prev_y:.1} L{x:.1} {y:.1}");
                        }
                        CurveStyle::Smooth => {
                            let (px, py) = coords[i - 1];
                            let mid_x = (px + x) * 0.5;
                            let _ =
                                write!(d, " C{mid_x:.1} {py:.1} {mid_x:.1} {y:.1} {x:.1} {y:.1}");
                        }
                        CurveStyle::Linear => {
                            let _ = write!(d, " L{x:.1} {y:.1}");
                        }
                    }
                }
            }
            if fill_area && let (Some(&(fx, _)), Some(&(lx, _))) = (coords.first(), coords.last()) {
                let base_y = pad_t + ph;
                let area_d = format!("{d} L{lx:.1} {base_y:.1} L{fx:.1} {base_y:.1} Z");
                svg = svg.child(
                    VElement::svg("path")
                        .attr("d", area_d)
                        .attr("fill", color)
                        .attr("fill-opacity", "0.16")
                        .into_node(),
                );
            }
            svg = svg.child(
                VElement::svg("path")
                    .attr("d", d)
                    .attr("fill", "none")
                    .attr("stroke", color)
                    .attr("stroke-width", "2")
                    .attr("stroke-linecap", "round")
                    .attr("stroke-linejoin", "round")
                    .into_node(),
            );
        }

        if show_points || coords.len() == 1 {
            for ((x, y), (_, pt)) in coords.iter().zip(finite.iter()) {
                let mut dot = VElement::svg("circle")
                    .attr("cx", format!("{x:.1}"))
                    .attr("cy", format!("{y:.1}"))
                    .attr("r", "3.2")
                    .attr("fill", color);
                if let Some(pid) = &pt.id {
                    dot = dot
                        .node_id(pid.as_str())
                        .attr("data-activate", pid.as_str());
                }
                svg = svg.child(dot.into_node());
            }
        }
    }

    if let Some(first_s) = spec.series.first() {
        let len = first_s.points.len();
        if len > 0 {
            let step = (len / 6).max(1);
            let denom = (len.saturating_sub(1)).max(1) as f64;
            for (i, pt) in first_s.points.iter().enumerate() {
                if i % step != 0 && i + 1 != len {
                    continue;
                }
                let x = if len == 1 {
                    pad_l + pw * 0.5
                } else {
                    pad_l + pw * (i as f64 / denom)
                };
                svg = svg.child(
                    VElement::svg("text")
                        .attr("class", "s-chart-label")
                        .attr("x", format!("{x:.1}"))
                        .attr("y", format!("{:.1}", pad_t + ph + 16.0))
                        .attr("text-anchor", "middle")
                        .text(pt.x_label.clone())
                        .into_node(),
                );
            }
        }
    }
    svg
}

fn build_chart_sr_table(spec: &ChartSpec) -> VNode {
    let mut head_row = VElement::new("tr").child(VElement::new("th").text("Label").into_node());
    for s in &spec.series {
        head_row = head_row.child(VElement::new("th").text(s.label.clone()).into_node());
    }
    let max_pts = spec
        .series
        .iter()
        .map(|s| s.points.len())
        .max()
        .unwrap_or(0);
    let mut tbody = VElement::new("tbody");
    for i in 0..max_pts {
        let label = spec
            .series
            .iter()
            .find_map(|s| s.points.get(i))
            .map_or_else(|| format!("{i}"), |p| p.x_label.clone());
        let mut tr = VElement::new("tr").child(VElement::new("td").text(label).into_node());
        for s in &spec.series {
            let txt = s
                .points
                .get(i)
                .filter(|p| p.value.is_finite())
                .map_or_else(|| String::from("-"), |p| format_num(p.value));
            tr = tr.child(VElement::new("td").text(txt).into_node());
        }
        tbody = tbody.child(tr.into_node());
    }
    VElement::new("table")
        .attr("class", "s-table sr-only")
        .child(
            VElement::new("thead")
                .child(head_row.into_node())
                .into_node(),
        )
        .child(tbody.into_node())
        .into_node()
}

/// Lowers [`FlowSpec`] into an interactive/static `<div class="s-canvas-wrap">`
/// containing an inline `<svg role="application">` with CSP-clean `<pattern>`
/// dot-grid and per-SVG scoped arrowhead markers.
pub(crate) fn build_flow_vnode(spec: &FlowSpec, ui: &WebUiState) -> VNode {
    let metrics = DefaultProportionalMetrics::new();
    let id_str = spec.id.as_str();
    let prefix = format!("s-fl-{}", encode_dom_id(id_str));

    let horizontal = matches!(spec.direction, FlowDirection::Right | FlowDirection::Left);
    let reversed = matches!(spec.direction, FlowDirection::Left | FlowDirection::Up);

    // Deterministic layered placement for flow canvas layout.
    let mut rects: HashMap<&str, (f32, f32, f32, f32)> = HashMap::new();
    let mut cursor_x = 40.0_f32;
    let mut cursor_y = 40.0_f32;
    let mut max_x = 420.0_f32;
    let mut max_y = 240.0_f32;

    let mut ordered_indices: Vec<usize> = (0..spec.nodes.len()).collect();
    if reversed {
        ordered_indices.reverse();
    }

    for (slot, idx) in ordered_indices.into_iter().enumerate() {
        let node = &spec.nodes[idx];
        let (lw, lh) = metrics.measure_line(&node.label, TypeRole::Label, 1.0);
        let note_w = node.note.as_deref().map_or(0.0_f32, |n| {
            metrics.measure_line(n, TypeRole::Caption, 1.0).0
        });
        let mut w = lw.max(note_w).max(88.0) + 32.0;
        let mut h = if node.note.is_some() {
            lh + 32.0
        } else {
            lh + 20.0
        };
        if matches!(node.shape, FlowShape::Decision) {
            w *= 1.45;
            h *= 1.5;
        }
        let (x, y) = if let Some(&(px, py)) = spec.positions.get(&node.id)
            && px.is_finite()
            && py.is_finite()
        {
            (px, py)
        } else if horizontal {
            let x = cursor_x;
            let y = 40.0 + ((slot % 3) as f32) * 96.0;
            cursor_x += w + 56.0;
            (x, y)
        } else {
            let x = 40.0 + ((slot % 3) as f32) * 190.0;
            let y = cursor_y;
            cursor_y += h + 56.0;
            (x, y)
        };
        max_x = max_x.max(x + w + 48.0);
        max_y = max_y.max(y + h + 48.0);
        rects.insert(node.id.as_str(), (x, y, w, h));
    }

    let (pan_x, pan_y, zoom) = ui
        .canvas_transforms
        .get(id_str)
        .copied()
        .unwrap_or((0.0, 0.0, 1.0));
    let safe_zoom = if zoom.is_finite() && zoom > 0.05 {
        zoom.clamp(0.25, 4.0)
    } else {
        1.0
    };

    let selected_nodes: HashSet<&str> = spec
        .selected
        .iter()
        .filter_map(|c| match c {
            FlowChosen::Node(n) => Some(n.as_str()),
            _ => None,
        })
        .collect();
    let selected_edges: HashSet<&str> = spec
        .selected
        .iter()
        .filter_map(|c| match c {
            FlowChosen::Edge(e) => Some(e.as_str()),
            _ => None,
        })
        .collect();
    let fault_nodes: HashSet<&str> = spec
        .faults
        .iter()
        .filter_map(|(c, _)| match c {
            FlowChosen::Node(n) => Some(n.as_str()),
            _ => None,
        })
        .collect();
    let fault_edges: HashSet<&str> = spec
        .faults
        .iter()
        .filter_map(|(c, _)| match c {
            FlowChosen::Edge(e) => Some(e.as_str()),
            _ => None,
        })
        .collect();

    let marker_default = format!("{prefix}-arr-default");
    let marker_selected = format!("{prefix}-arr-selected");
    let marker_fault = format!("{prefix}-arr-fault");
    let grid_pattern_id = format!("{prefix}-grid");

    let mut defs = VElement::svg("defs");
    if spec.show_grid {
        let pat = VElement::svg("pattern")
            .attr("id", grid_pattern_id.clone())
            .attr("width", "20")
            .attr("height", "20")
            .attr("patternUnits", "userSpaceOnUse")
            .child(
                VElement::svg("circle")
                    .attr("cx", "1")
                    .attr("cy", "1")
                    .attr("r", "1")
                    .attr("fill", "var(--s-border-default)")
                    .into_node(),
            );
        defs = defs.child(pat.into_node());
    }
    for (mid, fill) in [
        (&marker_default, "var(--s-border-strong)"),
        (&marker_selected, "var(--s-ctrl-selected-border)"),
        (&marker_fault, "var(--s-tone-danger-solid)"),
    ] {
        let m = VElement::svg("marker")
            .attr("id", mid.clone())
            .attr("viewBox", "0 0 10 10")
            .attr("refX", "9")
            .attr("refY", "5")
            .attr("markerWidth", "6")
            .attr("markerHeight", "6")
            .attr("orient", "auto-start-reverse")
            .child(
                VElement::svg("path")
                    .attr("d", "M 0 1 L 10 5 L 0 9 z")
                    .attr("fill", fill)
                    .into_node(),
            );
        defs = defs.child(m.into_node());
    }

    let mut svg = VElement::svg("svg")
        .attr("class", "s-svg s-canvas-svg")
        .attr("viewBox", format!("0 0 {max_x:.0} {max_y:.0}"))
        .attr(
            "role",
            if spec.interactive {
                "application"
            } else {
                "img"
            },
        )
        .attr("aria-label", format!("Flow canvas {}", spec.id.as_str()));
    if spec.interactive {
        svg = svg.attr("tabindex", "0");
    }
    svg = svg.child(defs.into_node());

    if spec.show_grid {
        svg = svg.child(
            VElement::svg("rect")
                .attr("width", format!("{max_x:.0}"))
                .attr("height", format!("{max_y:.0}"))
                .attr("fill", format!("url(#{grid_pattern_id})"))
                .into_node(),
        );
    }

    let mut viewport = VElement::svg("g").attr(
        "transform",
        format!("translate({pan_x:.1} {pan_y:.1}) scale({safe_zoom:.3})"),
    );

    // Edges
    for edge in &spec.edges {
        let Some(&(fx, fy, fw, fh)) = rects.get(edge.from.as_str()) else {
            continue;
        };
        let Some(&(tx, ty, tw, th)) = rects.get(edge.to.as_str()) else {
            continue;
        };
        let (x1, y1, x2, y2) = if horizontal {
            (fx + fw, fy + fh * 0.5, tx, ty + th * 0.5)
        } else {
            (fx + fw * 0.5, fy + fh, tx + tw * 0.5, ty)
        };
        let d = match spec.routing {
            EdgeRouting::Bezier => {
                if horizontal {
                    let dx = ((x2 - x1).abs() * 0.45).max(24.0);
                    format!(
                        "M{x1:.1} {y1:.1} C{:.1} {y1:.1} {:.1} {y2:.1} {x2:.1} {y2:.1}",
                        x1 + dx,
                        x2 - dx
                    )
                } else {
                    let dy = ((y2 - y1).abs() * 0.45).max(24.0);
                    format!(
                        "M{x1:.1} {y1:.1} C{x1:.1} {:.1} {x2:.1} {:.1} {x2:.1} {y2:.1}",
                        y1 + dy,
                        y2 - dy
                    )
                }
            }
            EdgeRouting::SmoothStep => {
                let mx = (x1 + x2) * 0.5;
                format!("M{x1:.1} {y1:.1} L{mx:.1} {y1:.1} L{mx:.1} {y2:.1} L{x2:.1} {y2:.1}")
            }
        };
        let is_sel = selected_edges.contains(edge.id.as_str());
        let is_fault = fault_edges.contains(edge.id.as_str());
        let marker = if is_fault {
            &marker_fault
        } else if is_sel {
            &marker_selected
        } else {
            &marker_default
        };

        let mut path = VElement::svg("path")
            .attr("class", "s-canvas-edge")
            .attr("d", d.clone());
        if is_sel {
            path = path.attr("data-selected", "true");
        }
        if is_fault {
            path = path.attr("data-fault", "true");
        }
        if matches!(edge.kind, FlowEdgeKind::Dotted) {
            path = path.attr("stroke-dasharray", "4 4");
        } else if matches!(edge.kind, FlowEdgeKind::Thick) {
            path = path.attr("stroke-width", "3");
        }
        if !matches!(edge.kind, FlowEdgeKind::Open) {
            path = path.attr("marker-end", format!("url(#{marker})"));
        }
        viewport = viewport.child(path.into_node());

        if spec.interactive {
            viewport = viewport.child(
                VElement::svg("path")
                    .attr("class", "s-canvas-edge-hit")
                    .attr("d", d)
                    .attr("data-canvas-edge", edge.id.clone())
                    .into_node(),
            );
        }

        if let Some(label) = &edge.label {
            let lx = (x1 + x2) * 0.5;
            let ly = (y1 + y2) * 0.5 - 6.0;
            viewport = viewport.child(
                VElement::svg("text")
                    .attr("class", "s-chart-label")
                    .attr("x", format!("{lx:.1}"))
                    .attr("y", format!("{ly:.1}"))
                    .attr("text-anchor", "middle")
                    .text(label.clone())
                    .into_node(),
            );
        }
    }

    // Nodes
    for node in &spec.nodes {
        let Some(&(x, y, w, h)) = rects.get(node.id.as_str()) else {
            continue;
        };
        let is_sel = selected_nodes.contains(node.id.as_str());
        let is_fault = fault_nodes.contains(node.id.as_str());

        let mut g = VElement::svg("g")
            .attr("class", "s-canvas-node")
            .attr("data-canvas-node", node.id.clone());
        if is_sel {
            g = g.attr("data-selected", "true");
        }
        if is_fault {
            g = g.attr("data-fault", "true");
        }

        let shape_el = match node.shape {
            FlowShape::Decision => {
                let cx = x + w * 0.5;
                let cy = y + h * 0.5;
                VElement::svg("polygon")
                    .attr("class", "s-canvas-node-rect")
                    .attr(
                        "points",
                        format!(
                            "{cx:.1},{y:.1} {:.1},{cy:.1} {cx:.1},{:.1} {x:.1},{cy:.1}",
                            x + w,
                            y + h
                        ),
                    )
            }
            FlowShape::Round => VElement::svg("rect")
                .attr("class", "s-canvas-node-rect")
                .attr("x", format!("{x:.1}"))
                .attr("y", format!("{y:.1}"))
                .attr("width", format!("{w:.1}"))
                .attr("height", format!("{h:.1}"))
                .attr("rx", format!("{:.1}", h * 0.5)),
            FlowShape::Box => VElement::svg("rect")
                .attr("class", "s-canvas-node-rect")
                .attr("x", format!("{x:.1}"))
                .attr("y", format!("{y:.1}"))
                .attr("width", format!("{w:.1}"))
                .attr("height", format!("{h:.1}"))
                .attr("rx", "8"),
        };
        g = g.child(shape_el.into_node());

        let label_y = if node.note.is_some() {
            y + h * 0.42
        } else {
            y + h * 0.5 + 4.0
        };
        g = g.child(
            VElement::svg("text")
                .attr("class", "s-canvas-node-label")
                .attr("x", format!("{:.1}", x + w * 0.5))
                .attr("y", format!("{label_y:.1}"))
                .attr("text-anchor", "middle")
                .text(node.label.clone())
                .into_node(),
        );
        if let Some(note) = &node.note {
            g = g.child(
                VElement::svg("text")
                    .attr("class", "s-canvas-node-note")
                    .attr("x", format!("{:.1}", x + w * 0.5))
                    .attr("y", format!("{:.1}", y + h * 0.72))
                    .attr("text-anchor", "middle")
                    .text(note.clone())
                    .into_node(),
            );
        }

        if spec.interactive {
            let (px, py) = if horizontal {
                (x + w, y + h * 0.5)
            } else {
                (x + w * 0.5, y + h)
            };
            g = g.child(
                VElement::svg("circle")
                    .attr("class", "s-canvas-port")
                    .attr("cx", format!("{px:.1}"))
                    .attr("cy", format!("{py:.1}"))
                    .attr("r", "5")
                    .attr("data-canvas-port", node.id.clone())
                    .into_node(),
            );
        }
        viewport = viewport.child(g.into_node());
    }

    if let Some(&(rx1, ry1, rx2, ry2)) = ui.canvas_rubber_band.get(id_str) {
        viewport = viewport.child(
            VElement::svg("line")
                .attr("class", "s-canvas-rubber")
                .attr("x1", format!("{rx1:.1}"))
                .attr("y1", format!("{ry1:.1}"))
                .attr("x2", format!("{rx2:.1}"))
                .attr("y2", format!("{ry2:.1}"))
                .into_node(),
        );
    }

    svg = svg.child(viewport.into_node());

    let mut wrap = VElement::new("div")
        .attr("class", "s-canvas-wrap")
        .attr("data-canvas", "1")
        .node_id(id_str)
        .child(svg.into_node());

    if spec.show_controls {
        let mut bar = VElement::new("div")
            .attr("class", "s-canvas-controls")
            .attr("data-canvas-controls", "1")
            .attr("role", "toolbar")
            .attr("aria-label", "Canvas controls");
        for (action, label, icon) in [
            ("zoom-out", ui.strings.zoom_out.as_str(), IconKind::Minus),
            (
                "zoom-reset",
                ui.strings.zoom_reset.as_str(),
                IconKind::Maximize,
            ),
            ("zoom-in", ui.strings.zoom_in.as_str(), IconKind::Plus),
            (
                "auto-layout",
                ui.strings.auto_layout.as_str(),
                IconKind::Workflow,
            ),
        ] {
            let mut svg_ic = VElement::svg("svg")
                .attr("class", "s-icon s-icon-sm")
                .attr("viewBox", "0 0 16 16")
                .attr("fill", "none")
                .attr("stroke", "currentColor")
                .attr("stroke-width", "1.5")
                .attr("stroke-linecap", "round")
                .attr("stroke-linejoin", "round")
                .attr("aria-hidden", "true");
            for d in icon_paths(icon) {
                svg_ic = svg_ic.child(VElement::svg("path").attr("d", *d).into_node());
            }
            let btn = VElement::new("button")
                .attr("type", "button")
                .attr("class", "s-btn s-btn-ghost s-btn-sm")
                .attr("data-canvas-action", action)
                .attr("data-canvas-target", id_str)
                .attr("aria-label", label)
                .child(svg_ic.into_node())
                .into_node();
            bar = bar.child(btn);
        }
        wrap = wrap.child(bar.into_node());
    }

    wrap.into_node()
}
