//! Scoped inline SVG renderers for static [`ChartSpec`] visualizations and
//! [`GraphSpec`] Sugiyama directed graphs.
//!
//! Every emitted `<svg>` scopes all internal `<defs>` IDs (`<marker>`,
//! `<pattern>`, `<title>`, `<desc>`) with a deterministic `s-svg-{svg_idx}-`
//! prefix so multiple charts or graphs in one HTML document — including inside
//! closed `<details>` disclosures — never suffer ID collisions, and emits zero
//! `data:` URIs.

use core::fmt::Write;

use surco_core::v1::doc::{
    Axis, BarMode, ChartHeight, ChartKind, ChartSpec, CurveStyle, SeriesTone, format_chart_number,
    nice_ticks, sanitize_value,
};
use surco_core::v1::graph::{
    DefaultProportionalMetrics, EdgeKind, EdgeRole, EdgeRouting, GraphDirection, GraphLane,
    GraphShape, GraphSpec, LayoutRect, PlacedEdge, PlacedNode, layout_graph,
};
use surco_tokens::v2::Tone;

use crate::escape::{write_escaped_html, write_svg_num};
use crate::icon::write_icon_group;

/// Renders a static [`ChartSpec`] as a standalone responsive inline `<svg>`
/// with scoped `s-svg-{svg_idx}-*` IDs, `<title>`, `<desc>`, and `role="img"`.
#[must_use]
pub fn render_chart_svg(spec: &ChartSpec, svg_idx: usize) -> String {
    let prefix = format!("s-svg-{svg_idx}-");
    let title_id = format!("{prefix}title");
    let desc_id = format!("{prefix}desc");

    let (view_w, view_h) = match spec.kind {
        ChartKind::Sparkline { .. } => (200.0_f64, 48.0_f64),
        _ => {
            let h = match spec.height {
                ChartHeight::Compact => 196.0,
                ChartHeight::Standard => 272.0,
                ChartHeight::Tall => 368.0,
            };
            (640.0_f64, h)
        }
    };

    let mut out = String::with_capacity(2048);
    let _ = write!(out, r#"<svg class="s-svg s-chart-svg" viewBox="0 0 "#);
    write_svg_num(&mut out, view_w);
    out.push(' ');
    write_svg_num(&mut out, view_h);
    let _ = write!(
        out,
        r#"" role="img" aria-labelledby="{title_id} {desc_id}">"#
    );

    // Accessible <title> and <desc>
    let _ = write!(out, r#"<title id="{title_id}">"#);
    write_escaped_html(
        &mut out,
        spec.title.as_deref().unwrap_or("Data visualization"),
    );
    out.push_str("</title>");

    let _ = write!(out, r#"<desc id="{desc_id}">"#);
    let desc = build_chart_desc(spec);
    write_escaped_html(&mut out, &desc);
    out.push_str("</desc>");

    let Some((domain_lo, domain_hi)) = spec.value_domain() else {
        render_empty_svg(
            &mut out,
            view_w,
            view_h,
            spec.empty_label.as_deref().unwrap_or("No data"),
        );
        out.push_str("</svg>");
        return out;
    };

    match spec.kind {
        ChartKind::Sparkline {
            show_area,
            show_endpoint,
            ..
        } => {
            render_sparkline(
                &mut out,
                spec,
                domain_lo,
                domain_hi,
                view_w,
                view_h,
                show_area,
                show_endpoint,
            );
        }
        ChartKind::Bar {
            orientation: Axis::Horizontal,
            mode,
        } => {
            render_horizontal_bars(&mut out, spec, domain_lo, domain_hi, view_w, view_h, mode);
        }
        ChartKind::Bar {
            orientation: Axis::Vertical,
            mode,
        } => {
            render_vertical_bars(
                &mut out, spec, domain_lo, domain_hi, view_w, view_h, mode, false,
            );
        }
        ChartKind::Histogram { .. } => {
            render_vertical_bars(
                &mut out,
                spec,
                domain_lo,
                domain_hi,
                view_w,
                view_h,
                BarMode::Single,
                true,
            );
        }
        ChartKind::Line { curve, show_points } => {
            render_line_or_area(
                &mut out,
                spec,
                domain_lo,
                domain_hi,
                view_w,
                view_h,
                curve,
                false,
                false,
                show_points,
            );
        }
        ChartKind::Area { curve, stacked } => {
            render_line_or_area(
                &mut out, spec, domain_lo, domain_hi, view_w, view_h, curve, true, stacked, false,
            );
        }
    }

    out.push_str("</svg>");
    out
}

fn build_chart_desc(spec: &ChartSpec) -> String {
    let kind_name = match spec.kind {
        ChartKind::Bar {
            orientation: Axis::Horizontal,
            ..
        } => "Horizontal bar chart",
        ChartKind::Bar {
            orientation: Axis::Vertical,
            ..
        } => "Vertical bar chart",
        ChartKind::Histogram { .. } => "Histogram",
        ChartKind::Line { .. } => "Line chart",
        ChartKind::Area { stacked: true, .. } => "Stacked area chart",
        ChartKind::Area { stacked: false, .. } => "Area chart",
        ChartKind::Sparkline { .. } => "Sparkline",
    };
    let series_count = spec.series.len();
    let max_pts = spec
        .series
        .iter()
        .map(|s| s.points.len())
        .max()
        .unwrap_or(0);
    if let Some(sub) = spec.subtitle.as_deref().filter(|s| !s.is_empty()) {
        format!("{kind_name}: {sub} ({series_count} series, {max_pts} points)")
    } else {
        format!("{kind_name} with {series_count} series and {max_pts} points")
    }
}

fn render_empty_svg(out: &mut String, w: f64, h: f64, msg: &str) {
    out.push_str(r#"<rect x="0.5" y="0.5" width=""#);
    write_svg_num(out, (w - 1.0).max(0.0));
    out.push_str(r#"" height=""#);
    write_svg_num(out, (h - 1.0).max(0.0));
    out.push_str(r#"" rx="8" fill="var(--s-surface-subtle)" stroke="var(--s-border-subtle)"/>"#);
    out.push_str(r#"<text x=""#);
    write_svg_num(out, w / 2.0);
    out.push_str(r#"" y=""#);
    write_svg_num(out, h / 2.0 + 4.0);
    out.push_str(
        r#"" text-anchor="middle" fill="var(--s-ink-muted)" font-size="13" font-family="var(--s-font-sans)">"#,
    );
    write_escaped_html(out, msg);
    out.push_str("</text>");
}

fn series_color_var(tone: SeriesTone) -> &'static str {
    match tone {
        SeriesTone::Palette(idx) => match idx % 8 {
            0 => "var(--s-dataviz-0)",
            1 => "var(--s-dataviz-1)",
            2 => "var(--s-dataviz-2)",
            3 => "var(--s-dataviz-3)",
            4 => "var(--s-dataviz-4)",
            5 => "var(--s-dataviz-5)",
            6 => "var(--s-dataviz-6)",
            _ => "var(--s-dataviz-7)",
        },
        SeriesTone::Semantic(tone) => tone_solid_var(tone),
    }
}

const fn tone_solid_var(tone: Tone) -> &'static str {
    match tone {
        Tone::Default | Tone::Strong => "var(--s-ink-primary)",
        Tone::Muted => "var(--s-ink-muted)",
        Tone::Accent => "var(--s-tone-accent-solid)",
        Tone::Success => "var(--s-tone-success-solid)",
        Tone::Warning => "var(--s-tone-warning-solid)",
        Tone::Danger => "var(--s-tone-danger-solid)",
        Tone::Info => "var(--s-tone-info-solid)",
    }
}

const fn tone_node_vars(tone: Tone) -> (&'static str, &'static str, &'static str) {
    // Returns (fill, stroke, ink)
    match tone {
        Tone::Default => (
            "var(--s-surface-raised)",
            "var(--s-border-default)",
            "var(--s-ink-primary)",
        ),
        Tone::Strong => (
            "var(--s-surface-overlay)",
            "var(--s-border-strong)",
            "var(--s-ink-primary)",
        ),
        Tone::Muted => (
            "var(--s-surface-subtle)",
            "var(--s-border-subtle)",
            "var(--s-ink-muted)",
        ),
        Tone::Accent => (
            "var(--s-tone-accent-bg)",
            "var(--s-tone-accent-border)",
            "var(--s-tone-accent-fg)",
        ),
        Tone::Success => (
            "var(--s-tone-success-bg)",
            "var(--s-tone-success-border)",
            "var(--s-tone-success-fg)",
        ),
        Tone::Warning => (
            "var(--s-tone-warning-bg)",
            "var(--s-tone-warning-border)",
            "var(--s-tone-warning-fg)",
        ),
        Tone::Danger => (
            "var(--s-tone-danger-bg)",
            "var(--s-tone-danger-border)",
            "var(--s-tone-danger-fg)",
        ),
        Tone::Info => (
            "var(--s-tone-info-bg)",
            "var(--s-tone-info-border)",
            "var(--s-tone-info-fg)",
        ),
    }
}

fn format_tick_label(value: f64, unit: Option<&str>) -> String {
    let base = format_chart_number(value);
    match unit.filter(|u| !u.is_empty()) {
        Some(u) => format!("{base}{u}"),
        None => base,
    }
}

fn render_chart_legend(out: &mut String, spec: &ChartSpec, x_start: f64, y: f64) {
    if !spec.show_legend || spec.series.len() <= 1 {
        return;
    }
    let mut x = x_start;
    for s in &spec.series {
        let color = series_color_var(s.tone);
        out.push_str(r#"<rect x=""#);
        write_svg_num(out, x);
        out.push_str(r#"" y=""#);
        write_svg_num(out, y - 9.0);
        let _ = write!(out, r#"" width="10" height="10" rx="2" fill="{color}"/>"#);
        out.push_str(r#"<text x=""#);
        write_svg_num(out, x + 14.0);
        out.push_str(r#"" y=""#);
        write_svg_num(out, y);
        out.push_str(
            r#"" fill="var(--s-ink-muted)" font-size="11" font-family="var(--s-font-sans)">"#,
        );
        write_escaped_html(out, &s.label);
        out.push_str("</text>");
        let approx_w = (s.label.chars().count() as f64 * 6.8).max(32.0);
        x += approx_w + 26.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_sparkline(
    out: &mut String,
    spec: &ChartSpec,
    lo: f64,
    hi: f64,
    w: f64,
    h: f64,
    show_area: bool,
    show_endpoint: bool,
) {
    let Some(series) = spec.series.first() else {
        return;
    };
    let pad_x = 6.0;
    let pad_y = 6.0;
    let plot_w = (w - pad_x * 2.0).max(1.0);
    let plot_h = (h - pad_y * 2.0).max(1.0);
    let span = (hi - lo).max(1e-9);
    let n = series.points.len();
    let mut pts: Vec<(f64, f64)> = Vec::with_capacity(n);
    for (i, pt) in series.points.iter().enumerate() {
        if let Some(v) = sanitize_value(pt.value) {
            let t = if n <= 1 {
                0.5
            } else {
                i as f64 / (n - 1) as f64
            };
            let x = pad_x + t * plot_w;
            let y = pad_y + (1.0 - (v - lo) / span) * plot_h;
            pts.push((x, y));
        }
    }
    if pts.is_empty() {
        return;
    }
    let color = series_color_var(series.tone);
    let line_d = build_curve_path(&pts, CurveStyle::Smooth);
    if show_area && pts.len() >= 2 {
        let base_y = pad_y + plot_h;
        let first_x = pts[0].0;
        let last_x = pts[pts.len() - 1].0;
        let mut area_d = line_d.clone();
        area_d.push_str(" L ");
        write_svg_num(&mut area_d, last_x);
        area_d.push(' ');
        write_svg_num(&mut area_d, base_y);
        area_d.push_str(" L ");
        write_svg_num(&mut area_d, first_x);
        area_d.push(' ');
        write_svg_num(&mut area_d, base_y);
        area_d.push_str(" Z");
        let _ = write!(
            out,
            r#"<path d="{area_d}" fill="{color}" fill-opacity="0.16" stroke="none"/>"#
        );
    }
    let _ = write!(
        out,
        r#"<path d="{line_d}" fill="none" stroke="{color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#
    );
    if show_endpoint && let Some(&(ex, ey)) = pts.last() {
        out.push_str(r#"<circle cx=""#);
        write_svg_num(out, ex);
        out.push_str(r#"" cy=""#);
        write_svg_num(out, ey);
        let _ = write!(
            out,
            r#"" r="3.2" fill="{color}" stroke="var(--s-surface-base)" stroke-width="1.5"/>"#
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_vertical_bars(
    out: &mut String,
    spec: &ChartSpec,
    domain_lo: f64,
    domain_hi: f64,
    w: f64,
    h: f64,
    mode: BarMode,
    is_histogram: bool,
) {
    let ticks = nice_ticks(domain_lo, domain_hi, 5);
    let lo = ticks.first().copied().unwrap_or(domain_lo).min(domain_lo);
    let hi = ticks.last().copied().unwrap_or(domain_hi).max(domain_hi);
    let span = (hi - lo).max(1e-9);

    let has_legend = spec.show_legend && spec.series.len() > 1;
    let top_pad = if has_legend { 32.0 } else { 16.0 };
    let left_pad = 58.0;
    let right_pad = 20.0;
    let bottom_pad = if spec.x_axis.label.is_some() {
        52.0
    } else {
        36.0
    };
    let plot_w = (w - left_pad - right_pad).max(1.0);
    let plot_h = (h - top_pad - bottom_pad).max(1.0);

    render_chart_legend(out, spec, left_pad, 18.0);

    let y_of = |v: f64| -> f64 { top_pad + (1.0 - (v - lo) / span) * plot_h };
    let zero_y = y_of(0.0_f64.clamp(lo, hi));

    // Horizontal gridlines & Y ticks
    for &tick in &ticks {
        let ty = y_of(tick);
        if spec.show_grid {
            out.push_str(r#"<line x1=""#);
            write_svg_num(out, left_pad);
            out.push_str(r#"" y1=""#);
            write_svg_num(out, ty);
            out.push_str(r#"" x2=""#);
            write_svg_num(out, left_pad + plot_w);
            out.push_str(r#"" y2=""#);
            write_svg_num(out, ty);
            out.push_str(r#"" stroke="var(--s-border-subtle)" stroke-dasharray="2 3"/>"#);
        }
        out.push_str(r#"<text class="s-svg-num" x=""#);
        write_svg_num(out, left_pad - 8.0);
        out.push_str(r#"" y=""#);
        write_svg_num(out, ty + 4.0);
        out.push_str(
            r#"" text-anchor="end" fill="var(--s-ink-muted)" font-size="11" font-family="var(--s-font-mono)">"#,
        );
        write_escaped_html(out, &format_tick_label(tick, spec.y_axis.unit.as_deref()));
        out.push_str("</text>");
    }

    // Baseline axis
    out.push_str(r#"<line x1=""#);
    write_svg_num(out, left_pad);
    out.push_str(r#"" y1=""#);
    write_svg_num(out, zero_y);
    out.push_str(r#"" x2=""#);
    write_svg_num(out, left_pad + plot_w);
    out.push_str(r#"" y2=""#);
    write_svg_num(out, zero_y);
    out.push_str(r#"" stroke="var(--s-border-default)"/>"#);

    let max_pts = spec
        .series
        .iter()
        .map(|s| s.points.len())
        .max()
        .unwrap_or(0);
    if max_pts == 0 {
        return;
    }
    let slot_w = plot_w / max_pts as f64;
    let slot_gap = if is_histogram {
        2.0
    } else {
        (slot_w * 0.24).clamp(4.0, 20.0)
    };
    let usable_w = (slot_w - slot_gap).max(2.0);
    let series_count = spec.series.len().max(1);

    for idx in 0..max_pts {
        let slot_x = left_pad + idx as f64 * slot_w + slot_gap * 0.5;
        let label = spec
            .series
            .iter()
            .find_map(|s| s.points.get(idx).map(|p| p.x_label.as_str()))
            .unwrap_or("");

        match mode {
            BarMode::Stacked => {
                let mut pos_acc = 0.0_f64;
                let mut neg_acc = 0.0_f64;
                for s in &spec.series {
                    let Some(pt) = s.points.get(idx) else {
                        continue;
                    };
                    let Some(v) = sanitize_value(pt.value) else {
                        continue;
                    };
                    let (start, end) = if v >= 0.0 {
                        let a = pos_acc;
                        pos_acc += v;
                        (a, pos_acc)
                    } else {
                        let a = neg_acc;
                        neg_acc += v;
                        (neg_acc, a)
                    };
                    let y_top = y_of(end);
                    let y_bot = y_of(start);
                    let bh = (y_bot - y_top).abs().max(1.0);
                    let color = series_color_var(s.tone);
                    draw_bar_rect(out, slot_x, y_top.min(y_bot), usable_w, bh, 2.0, color);
                }
            }
            BarMode::Single | BarMode::Grouped => {
                let active_series = if mode == BarMode::Single {
                    1
                } else {
                    series_count
                };
                let inner_gap = if active_series > 1 { 3.0 } else { 0.0 };
                let bar_w = ((usable_w - inner_gap * (active_series.saturating_sub(1) as f64))
                    / active_series as f64)
                    .max(2.0);
                for (si, s) in spec.series.iter().take(active_series).enumerate() {
                    let Some(pt) = s.points.get(idx) else {
                        continue;
                    };
                    let Some(v) = sanitize_value(pt.value) else {
                        continue;
                    };
                    let bx = slot_x + si as f64 * (bar_w + inner_gap);
                    let vy = y_of(v);
                    let y_top = vy.min(zero_y);
                    let bh = (zero_y - vy).abs().max(1.0);
                    let color = series_color_var(s.tone);
                    let rx = if is_histogram { 1.5 } else { 3.0 };
                    draw_bar_rect(out, bx, y_top, bar_w, bh, rx, color);

                    if let Some(base) = pt.baseline.and_then(sanitize_value) {
                        let by = y_of(base);
                        out.push_str(r#"<line x1=""#);
                        write_svg_num(out, bx - 2.0);
                        out.push_str(r#"" y1=""#);
                        write_svg_num(out, by);
                        out.push_str(r#"" x2=""#);
                        write_svg_num(out, bx + bar_w + 2.0);
                        out.push_str(r#"" y2=""#);
                        write_svg_num(out, by);
                        out.push_str(r#"" stroke="var(--s-ink-primary)" stroke-width="1.5"/>"#);
                    }
                    if spec.show_values {
                        out.push_str(r#"<text class="s-svg-num" x=""#);
                        write_svg_num(out, bx + bar_w * 0.5);
                        out.push_str(r#"" y=""#);
                        write_svg_num(out, (y_top - 4.0).max(top_pad + 10.0));
                        out.push_str(
                            r#"" text-anchor="middle" fill="var(--s-ink-body)" font-size="10.5" font-family="var(--s-font-mono)">"#,
                        );
                        write_escaped_html(out, &format_chart_number(v));
                        out.push_str("</text>");
                    }
                }
            }
        }

        // X category label
        if !label.is_empty() {
            out.push_str(r#"<text x=""#);
            write_svg_num(out, slot_x + usable_w * 0.5);
            out.push_str(r#"" y=""#);
            write_svg_num(out, top_pad + plot_h + 18.0);
            out.push_str(
                r#"" text-anchor="middle" fill="var(--s-ink-muted)" font-size="11" font-family="var(--s-font-sans)">"#,
            );
            write_escaped_html(out, label);
            out.push_str("</text>");
        }
    }

    draw_axis_labels(out, spec, left_pad, top_pad, plot_w, plot_h, h);
}

#[allow(clippy::too_many_arguments)]
fn render_horizontal_bars(
    out: &mut String,
    spec: &ChartSpec,
    domain_lo: f64,
    domain_hi: f64,
    w: f64,
    h: f64,
    mode: BarMode,
) {
    let ticks = nice_ticks(domain_lo, domain_hi, 5);
    let lo = ticks.first().copied().unwrap_or(domain_lo).min(domain_lo);
    let hi = ticks.last().copied().unwrap_or(domain_hi).max(domain_hi);
    let span = (hi - lo).max(1e-9);

    let has_legend = spec.show_legend && spec.series.len() > 1;
    let top_pad = if has_legend { 32.0 } else { 14.0 };
    let max_label_chars = spec
        .series
        .iter()
        .flat_map(|s| s.points.iter())
        .map(|p| p.x_label.chars().count())
        .max()
        .unwrap_or(4);
    let left_pad = (max_label_chars as f64 * 7.2 + 16.0).clamp(64.0, 168.0);
    let right_pad = if spec.show_values { 56.0 } else { 20.0 };
    let bottom_pad = 32.0;
    let plot_w = (w - left_pad - right_pad).max(1.0);
    let plot_h = (h - top_pad - bottom_pad).max(1.0);

    render_chart_legend(out, spec, left_pad, 18.0);

    let x_of = |v: f64| -> f64 { left_pad + ((v - lo) / span) * plot_w };
    let zero_x = x_of(0.0_f64.clamp(lo, hi));

    for &tick in &ticks {
        let tx = x_of(tick);
        if spec.show_grid {
            out.push_str(r#"<line x1=""#);
            write_svg_num(out, tx);
            out.push_str(r#"" y1=""#);
            write_svg_num(out, top_pad);
            out.push_str(r#"" x2=""#);
            write_svg_num(out, tx);
            out.push_str(r#"" y2=""#);
            write_svg_num(out, top_pad + plot_h);
            out.push_str(r#"" stroke="var(--s-border-subtle)" stroke-dasharray="2 3"/>"#);
        }
        out.push_str(r#"<text class="s-svg-num" x=""#);
        write_svg_num(out, tx);
        out.push_str(r#"" y=""#);
        write_svg_num(out, top_pad + plot_h + 18.0);
        out.push_str(
            r#"" text-anchor="middle" fill="var(--s-ink-muted)" font-size="11" font-family="var(--s-font-mono)">"#,
        );
        write_escaped_html(out, &format_tick_label(tick, spec.y_axis.unit.as_deref()));
        out.push_str("</text>");
    }

    out.push_str(r#"<line x1=""#);
    write_svg_num(out, zero_x);
    out.push_str(r#"" y1=""#);
    write_svg_num(out, top_pad);
    out.push_str(r#"" x2=""#);
    write_svg_num(out, zero_x);
    out.push_str(r#"" y2=""#);
    write_svg_num(out, top_pad + plot_h);
    out.push_str(r#"" stroke="var(--s-border-default)"/>"#);

    let max_pts = spec
        .series
        .iter()
        .map(|s| s.points.len())
        .max()
        .unwrap_or(0);
    if max_pts == 0 {
        return;
    }
    let row_h = plot_h / max_pts as f64;
    let row_gap = (row_h * 0.24).clamp(4.0, 14.0);
    let usable_h = (row_h - row_gap).max(4.0);
    let series_count = spec.series.len().max(1);

    for idx in 0..max_pts {
        let row_y = top_pad + idx as f64 * row_h + row_gap * 0.5;
        let label = spec
            .series
            .iter()
            .find_map(|s| s.points.get(idx).map(|p| p.x_label.as_str()))
            .unwrap_or("");
        out.push_str(r#"<text x=""#);
        write_svg_num(out, left_pad - 8.0);
        out.push_str(r#"" y=""#);
        write_svg_num(out, row_y + usable_h * 0.5 + 4.0);
        out.push_str(
            r#"" text-anchor="end" fill="var(--s-ink-body)" font-size="11.5" font-family="var(--s-font-sans)">"#,
        );
        write_escaped_html(out, label);
        out.push_str("</text>");

        match mode {
            BarMode::Stacked => {
                let mut pos_acc = 0.0_f64;
                let mut neg_acc = 0.0_f64;
                for s in &spec.series {
                    let Some(pt) = s.points.get(idx) else {
                        continue;
                    };
                    let Some(v) = sanitize_value(pt.value) else {
                        continue;
                    };
                    let (start, end) = if v >= 0.0 {
                        let a = pos_acc;
                        pos_acc += v;
                        (a, pos_acc)
                    } else {
                        let a = neg_acc;
                        neg_acc += v;
                        (neg_acc, a)
                    };
                    let x0 = x_of(start);
                    let x1 = x_of(end);
                    let bw = (x1 - x0).abs().max(1.0);
                    let color = series_color_var(s.tone);
                    draw_bar_rect(out, x0.min(x1), row_y, bw, usable_h, 2.0, color);
                }
            }
            BarMode::Single | BarMode::Grouped => {
                let active_series = if mode == BarMode::Single {
                    1
                } else {
                    series_count
                };
                let inner_gap = if active_series > 1 { 2.5 } else { 0.0 };
                let bar_h = ((usable_h - inner_gap * (active_series.saturating_sub(1) as f64))
                    / active_series as f64)
                    .max(3.0);
                for (si, s) in spec.series.iter().take(active_series).enumerate() {
                    let Some(pt) = s.points.get(idx) else {
                        continue;
                    };
                    let Some(v) = sanitize_value(pt.value) else {
                        continue;
                    };
                    let by = row_y + si as f64 * (bar_h + inner_gap);
                    let vx = x_of(v);
                    let x_left = vx.min(zero_x);
                    let bw = (vx - zero_x).abs().max(1.0);
                    let color = series_color_var(s.tone);
                    draw_bar_rect(out, x_left, by, bw, bar_h, 3.0, color);
                    if spec.show_values {
                        out.push_str(r#"<text class="s-svg-num" x=""#);
                        write_svg_num(out, x_left + bw + 6.0);
                        out.push_str(r#"" y=""#);
                        write_svg_num(out, by + bar_h * 0.5 + 3.5);
                        out.push_str(
                            r#"" fill="var(--s-ink-muted)" font-size="10.5" font-family="var(--s-font-mono)">"#,
                        );
                        write_escaped_html(out, &format_tick_label(v, spec.y_axis.unit.as_deref()));
                        out.push_str("</text>");
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_line_or_area(
    out: &mut String,
    spec: &ChartSpec,
    domain_lo: f64,
    domain_hi: f64,
    w: f64,
    h: f64,
    curve: CurveStyle,
    fill_area: bool,
    stacked: bool,
    show_points: bool,
) {
    let ticks = nice_ticks(domain_lo, domain_hi, 5);
    let lo = ticks.first().copied().unwrap_or(domain_lo).min(domain_lo);
    let hi = ticks.last().copied().unwrap_or(domain_hi).max(domain_hi);
    let span = (hi - lo).max(1e-9);

    let has_legend = spec.show_legend && spec.series.len() > 1;
    let top_pad = if has_legend { 32.0 } else { 16.0 };
    let left_pad = 58.0;
    let right_pad = 20.0;
    let bottom_pad = if spec.x_axis.label.is_some() {
        52.0
    } else {
        36.0
    };
    let plot_w = (w - left_pad - right_pad).max(1.0);
    let plot_h = (h - top_pad - bottom_pad).max(1.0);

    render_chart_legend(out, spec, left_pad, 18.0);

    let y_of = |v: f64| -> f64 { top_pad + (1.0 - (v - lo) / span) * plot_h };
    let base_y = y_of(0.0_f64.clamp(lo, hi));

    for &tick in &ticks {
        let ty = y_of(tick);
        if spec.show_grid {
            out.push_str(r#"<line x1=""#);
            write_svg_num(out, left_pad);
            out.push_str(r#"" y1=""#);
            write_svg_num(out, ty);
            out.push_str(r#"" x2=""#);
            write_svg_num(out, left_pad + plot_w);
            out.push_str(r#"" y2=""#);
            write_svg_num(out, ty);
            out.push_str(r#"" stroke="var(--s-border-subtle)" stroke-dasharray="2 3"/>"#);
        }
        out.push_str(r#"<text class="s-svg-num" x=""#);
        write_svg_num(out, left_pad - 8.0);
        out.push_str(r#"" y=""#);
        write_svg_num(out, ty + 4.0);
        out.push_str(
            r#"" text-anchor="end" fill="var(--s-ink-muted)" font-size="11" font-family="var(--s-font-mono)">"#,
        );
        write_escaped_html(out, &format_tick_label(tick, spec.y_axis.unit.as_deref()));
        out.push_str("</text>");
    }

    let max_pts = spec
        .series
        .iter()
        .map(|s| s.points.len())
        .max()
        .unwrap_or(0);
    if max_pts == 0 {
        return;
    }

    // X coordinate mapping: honors x_num when every point supplies finite x_num,
    // otherwise evenly spaced categorical slots.
    let x_nums: Option<(f64, f64)> = {
        let mut xlo = f64::INFINITY;
        let mut xhi = f64::NEG_INFINITY;
        let mut all_num = true;
        for s in &spec.series {
            for pt in &s.points {
                if let Some(xn) = pt.x_num.and_then(sanitize_value) {
                    xlo = xlo.min(xn);
                    xhi = xhi.max(xn);
                } else {
                    all_num = false;
                }
            }
        }
        if all_num && xlo.is_finite() && xhi.is_finite() && (xhi - xlo).abs() > 1e-12 {
            Some((xlo, xhi))
        } else {
            None
        }
    };

    let x_of = |idx: usize, x_num: Option<f64>| -> f64 {
        if let (Some((xlo, xhi)), Some(xn)) = (x_nums, x_num.and_then(sanitize_value)) {
            left_pad + ((xn - xlo) / (xhi - xlo)) * plot_w
        } else if max_pts <= 1 {
            left_pad + plot_w * 0.5
        } else {
            left_pad + (idx as f64 / (max_pts - 1) as f64) * plot_w
        }
    };

    let mut pos_acc = vec![0.0_f64; max_pts];
    let mut neg_acc = vec![0.0_f64; max_pts];
    for s in &spec.series {
        let mut top_pts: Vec<(f64, f64)> = Vec::with_capacity(s.points.len());
        let mut bot_pts: Vec<(f64, f64)> = Vec::with_capacity(s.points.len());
        for (idx, pt) in s.points.iter().enumerate() {
            let Some(v) = sanitize_value(pt.value) else {
                continue;
            };
            let px = x_of(idx, pt.x_num);
            if stacked {
                if v >= 0.0 {
                    let prev = pos_acc.get(idx).copied().unwrap_or(0.0);
                    let next = prev + v;
                    if let Some(slot) = pos_acc.get_mut(idx) {
                        *slot = next;
                    }
                    top_pts.push((px, y_of(next)));
                    bot_pts.push((px, y_of(prev)));
                } else {
                    let prev = neg_acc.get(idx).copied().unwrap_or(0.0);
                    let next = prev + v;
                    if let Some(slot) = neg_acc.get_mut(idx) {
                        *slot = next;
                    }
                    top_pts.push((px, y_of(next)));
                    bot_pts.push((px, y_of(prev)));
                }
            } else {
                top_pts.push((px, y_of(v)));
                bot_pts.push((px, base_y));
            }
        }
        if top_pts.is_empty() {
            continue;
        }
        let color = series_color_var(s.tone);
        let stroke_d = build_curve_path(&top_pts, curve);

        if fill_area && top_pts.len() >= 2 {
            let mut area_d = stroke_d.clone();
            if stacked {
                let rev_bot: Vec<(f64, f64)> = bot_pts.into_iter().rev().collect();
                for (bx, by) in rev_bot {
                    area_d.push_str(" L ");
                    write_svg_num(&mut area_d, bx);
                    area_d.push(' ');
                    write_svg_num(&mut area_d, by);
                }
            } else {
                let first_x = top_pts[0].0;
                let last_x = top_pts[top_pts.len() - 1].0;
                area_d.push_str(" L ");
                write_svg_num(&mut area_d, last_x);
                area_d.push(' ');
                write_svg_num(&mut area_d, base_y);
                area_d.push_str(" L ");
                write_svg_num(&mut area_d, first_x);
                area_d.push(' ');
                write_svg_num(&mut area_d, base_y);
            }
            area_d.push_str(" Z");
            let _ = write!(
                out,
                r#"<path d="{area_d}" fill="{color}" fill-opacity="0.18" stroke="none"/>"#
            );
        }

        let _ = write!(
            out,
            r#"<path d="{stroke_d}" fill="none" stroke="{color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#
        );

        if show_points || top_pts.len() == 1 {
            for &(px, py) in &top_pts {
                out.push_str(r#"<circle cx=""#);
                write_svg_num(out, px);
                out.push_str(r#"" cy=""#);
                write_svg_num(out, py);
                let _ = write!(
                    out,
                    r#"" r="3.5" fill="{color}" stroke="var(--s-surface-base)" stroke-width="1.5"/>"#
                );
            }
        }
    }

    // X axis labels (skip overcrowded intermediate ticks deterministically)
    let label_step = (max_pts / 8).max(1);
    for idx in (0..max_pts).step_by(label_step) {
        if let Some(pt) = spec.series.iter().find_map(|s| s.points.get(idx))
            && !pt.x_label.is_empty()
        {
            let px = x_of(idx, pt.x_num);
            out.push_str(r#"<text x=""#);
            write_svg_num(out, px);
            out.push_str(r#"" y=""#);
            write_svg_num(out, top_pad + plot_h + 18.0);
            out.push_str(
                r#"" text-anchor="middle" fill="var(--s-ink-muted)" font-size="11" font-family="var(--s-font-sans)">"#,
            );
            write_escaped_html(out, &pt.x_label);
            out.push_str("</text>");
        }
    }

    draw_axis_labels(out, spec, left_pad, top_pad, plot_w, plot_h, h);
}

fn draw_bar_rect(out: &mut String, x: f64, y: f64, w: f64, h: f64, rx: f64, fill: &str) {
    out.push_str(r#"<rect x=""#);
    write_svg_num(out, x);
    out.push_str(r#"" y=""#);
    write_svg_num(out, y);
    out.push_str(r#"" width=""#);
    write_svg_num(out, w);
    out.push_str(r#"" height=""#);
    write_svg_num(out, h);
    out.push_str(r#"" rx=""#);
    write_svg_num(out, rx.min(w * 0.5).min(h * 0.5));
    let _ = write!(out, r#"" fill="{fill}"/>"#);
}

fn draw_axis_labels(
    out: &mut String,
    spec: &ChartSpec,
    left_pad: f64,
    top_pad: f64,
    plot_w: f64,
    plot_h: f64,
    total_h: f64,
) {
    if let Some(xl) = spec.x_axis.label.as_deref().filter(|s| !s.is_empty()) {
        out.push_str(r#"<text x=""#);
        write_svg_num(out, left_pad + plot_w * 0.5);
        out.push_str(r#"" y=""#);
        write_svg_num(out, total_h - 8.0);
        out.push_str(
            r#"" text-anchor="middle" fill="var(--s-ink-muted)" font-size="11" font-family="var(--s-font-sans)">"#,
        );
        write_escaped_html(out, xl);
        out.push_str("</text>");
    }
    if let Some(yl) = spec.y_axis.label.as_deref().filter(|s| !s.is_empty()) {
        let cx = 14.0;
        let cy = top_pad + plot_h * 0.5;
        out.push_str(r#"<text x=""#);
        write_svg_num(out, cx);
        out.push_str(r#"" y=""#);
        write_svg_num(out, cy);
        out.push_str(r#"" transform="rotate(-90 "#);
        write_svg_num(out, cx);
        out.push(' ');
        write_svg_num(out, cy);
        out.push_str(
            r#")" text-anchor="middle" fill="var(--s-ink-muted)" font-size="11" font-family="var(--s-font-sans)">"#,
        );
        write_escaped_html(out, yl);
        out.push_str("</text>");
    }
}

/// Builds an SVG path string using linear, step, or Fritsch-Carlson monotone
/// cubic Hermite interpolation (guaranteed never to overshoot data bounds).
fn build_curve_path(pts: &[(f64, f64)], curve: CurveStyle) -> String {
    let mut d = String::with_capacity(pts.len() * 24);
    let Some(&(x0, y0)) = pts.first() else {
        return d;
    };
    d.push_str("M ");
    write_svg_num(&mut d, x0);
    d.push(' ');
    write_svg_num(&mut d, y0);
    if pts.len() == 1 {
        return d;
    }

    match curve {
        CurveStyle::Linear => {
            for &(x, y) in &pts[1..] {
                d.push_str(" L ");
                write_svg_num(&mut d, x);
                d.push(' ');
                write_svg_num(&mut d, y);
            }
        }
        CurveStyle::Step => {
            for i in 1..pts.len() {
                let (x, y) = pts[i];
                let prev_y = pts[i - 1].1;
                d.push_str(" L ");
                write_svg_num(&mut d, x);
                d.push(' ');
                write_svg_num(&mut d, prev_y);
                d.push_str(" L ");
                write_svg_num(&mut d, x);
                d.push(' ');
                write_svg_num(&mut d, y);
            }
        }
        CurveStyle::Smooth => {
            let n = pts.len();
            if n == 2 {
                d.push_str(" L ");
                write_svg_num(&mut d, pts[1].0);
                d.push(' ');
                write_svg_num(&mut d, pts[1].1);
                return d;
            }
            // Fritsch-Carlson monotone tangents
            let mut dx = vec![0.0_f64; n - 1];
            let mut dy = vec![0.0_f64; n - 1];
            let mut slopes = vec![0.0_f64; n - 1];
            for i in 0..(n - 1) {
                dx[i] = pts[i + 1].0 - pts[i].0;
                dy[i] = pts[i + 1].1 - pts[i].1;
                slopes[i] = if dx[i].abs() > 1e-9 {
                    dy[i] / dx[i]
                } else {
                    0.0
                };
            }
            let mut tangents = vec![0.0_f64; n];
            tangents[0] = slopes[0];
            tangents[n - 1] = slopes[n - 2];
            for i in 1..(n - 1) {
                if slopes[i - 1] * slopes[i] <= 0.0 {
                    tangents[i] = 0.0;
                } else {
                    let w1 = 2.0 * dx[i] + dx[i - 1];
                    let w2 = dx[i] + 2.0 * dx[i - 1];
                    tangents[i] = (w1 + w2) / (w1 / slopes[i - 1] + w2 / slopes[i]);
                }
            }
            // Clamp tangents for strict monotonicity
            for i in 0..(n - 1) {
                if slopes[i].abs() < 1e-12 {
                    tangents[i] = 0.0;
                    tangents[i + 1] = 0.0;
                } else {
                    let a = tangents[i] / slopes[i];
                    let b = tangents[i + 1] / slopes[i];
                    let mag = a * a + b * b;
                    if mag > 9.0 {
                        let tau = 3.0 / mag.sqrt();
                        tangents[i] = tau * a * slopes[i];
                        tangents[i + 1] = tau * b * slopes[i];
                    }
                }
            }
            for i in 0..(n - 1) {
                let (x1, y1) = pts[i];
                let (x2, y2) = pts[i + 1];
                let step = dx[i] / 3.0;
                let cx1 = x1 + step;
                let cy1 = y1 + step * tangents[i];
                let cx2 = x2 - step;
                let cy2 = y2 - step * tangents[i + 1];
                d.push_str(" C ");
                write_svg_num(&mut d, cx1);
                d.push(' ');
                write_svg_num(&mut d, cy1);
                d.push_str(", ");
                write_svg_num(&mut d, cx2);
                d.push(' ');
                write_svg_num(&mut d, cy2);
                d.push_str(", ");
                write_svg_num(&mut d, x2);
                d.push(' ');
                write_svg_num(&mut d, y2);
            }
        }
    }
    d
}

/// Renders a static [`GraphSpec`] via Sugiyama [`layout_graph`] as a standalone
/// inline `<svg>` with per-SVG scoped `<defs>` markers and optional dot-grid
/// `<pattern>` (zero `data:` URIs).
#[must_use]
pub fn render_graph_svg(spec: &GraphSpec, svg_idx: usize) -> String {
    let prefix = format!("s-svg-{svg_idx}-");
    let title_id = format!("{prefix}title");
    let desc_id = format!("{prefix}desc");

    let layout = layout_graph(spec, &DefaultProportionalMetrics::new());
    let view_w = f64::from(layout.width).max(240.0);
    let view_h = f64::from(layout.height).max(96.0);

    let mut out = String::with_capacity(4096);
    out.push_str(r#"<svg class="s-svg s-graph-svg" viewBox="0 0 "#);
    write_svg_num(&mut out, view_w);
    out.push(' ');
    write_svg_num(&mut out, view_h);
    let _ = write!(
        out,
        r#"" role="img" aria-labelledby="{title_id} {desc_id}">"#
    );

    let _ = write!(out, r#"<title id="{title_id}">"#);
    write_escaped_html(&mut out, spec.title.as_deref().unwrap_or("Directed graph"));
    out.push_str("</title>");

    let outline = spec.outline();
    let _ = write!(out, r#"<desc id="{desc_id}">"#);
    if outline.is_empty() {
        out.push_str("Empty directed graph");
    } else {
        write_escaped_html(&mut out, &outline.join("; "));
    }
    out.push_str("</desc>");

    // Strictly scoped <defs> (zero data: URIs)
    out.push_str("<defs>");
    let _ = write!(
        out,
        r#"<marker id="{prefix}arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0.5 1 L 7.5 4 L 0.5 7 z" fill="var(--s-border-strong)"/></marker>"#,
    );
    let _ = write!(
        out,
        r#"<marker id="{prefix}arrow-accent" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0.5 1 L 7.5 4 L 0.5 7 z" fill="var(--s-tone-accent-fg)"/></marker>"#,
    );
    let _ = write!(
        out,
        r#"<marker id="{prefix}arrow-thick" viewBox="0 0 9 9" refX="7.5" refY="4.5" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path d="M 0.5 1 L 8 4.5 L 0.5 8 z" fill="var(--s-ink-primary)"/></marker>"#,
    );
    let _ = write!(
        out,
        r#"<marker id="{prefix}arrow-back" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0.5 1 L 7.5 4 L 0.5 7 z" fill="var(--s-tone-warning-fg)"/></marker>"#,
    );
    let _ = write!(
        out,
        r#"<marker id="{prefix}arrow-muted" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0.5 1 L 7.5 4 L 0.5 7 z" fill="var(--s-ink-muted)"/></marker>"#,
    );
    if spec.show_grid {
        let _ = write!(
            out,
            r#"<pattern id="{prefix}grid" width="20" height="20" patternUnits="userSpaceOnUse"><circle cx="1.5" cy="1.5" r="1" fill="var(--s-border-subtle)"/></pattern>"#,
        );
    }
    out.push_str("</defs>");

    if layout.nodes.is_empty() {
        render_empty_svg(&mut out, view_w, view_h, "Empty graph");
        out.push_str("</svg>");
        return out;
    }

    // Background dot-grid pattern (pure SVG pattern, zero data: URI)
    if spec.show_grid {
        out.push_str(r#"<rect x="0" y="0" width=""#);
        write_svg_num(&mut out, view_w);
        out.push_str(r#"" height=""#);
        write_svg_num(&mut out, view_h);
        let _ = write!(out, r#"" fill="url(#{prefix}grid)"/>"#);
    }

    // 1. Group containers
    for group in &layout.groups {
        let (fill, dash) = match group.lane {
            GraphLane::Primary => ("var(--s-surface-subtle)", ""),
            GraphLane::Secondary => ("var(--s-surface-raised)", r#" stroke-dasharray="5 4""#),
        };
        out.push_str(r#"<g class="s-graph-group">"#);
        out.push_str(r#"<rect x=""#);
        write_svg_num(&mut out, f64::from(group.rect.x));
        out.push_str(r#"" y=""#);
        write_svg_num(&mut out, f64::from(group.rect.y));
        out.push_str(r#"" width=""#);
        write_svg_num(&mut out, f64::from(group.rect.width));
        out.push_str(r#"" height=""#);
        write_svg_num(&mut out, f64::from(group.rect.height));
        let _ = write!(
            out,
            r#"" rx="10" fill="{fill}" stroke="var(--s-border-default)" stroke-width="1"{dash}/>"#
        );
        out.push_str(r#"<text x=""#);
        write_svg_num(&mut out, f64::from(group.rect.x) + 12.0);
        out.push_str(r#"" y=""#);
        write_svg_num(&mut out, f64::from(group.rect.y) + 18.0);
        out.push_str(
            r#"" fill="var(--s-ink-muted)" font-size="11" font-weight="600" font-family="var(--s-font-sans)">"#,
        );
        write_escaped_html(&mut out, &group.label);
        out.push_str("</text></g>");
    }

    // 2. Routed edges (respecting EdgeRouting, EdgeKind, EdgeRole, and Through waypoints)
    for edge in &layout.edges {
        render_graph_edge(&mut out, edge, spec.direction, spec.routing, &prefix);
    }

    // 3. Nodes (Box, Round, Decision + icon + label + note)
    for node in &layout.nodes {
        render_graph_node(&mut out, node);
    }

    // 4. Collision-free edge label pills
    for edge in &layout.edges {
        if let (Some(label), Some(rect)) = (
            edge.label.as_deref().filter(|s| !s.is_empty()),
            edge.label_rect,
        ) {
            render_edge_label_pill(&mut out, label, rect);
        }
    }

    out.push_str("</svg>");
    out
}

fn render_graph_edge(
    out: &mut String,
    edge: &PlacedEdge,
    direction: GraphDirection,
    routing: EdgeRouting,
    prefix: &str,
) {
    if edge.waypoints.len() < 2 {
        return;
    }
    let pts: Vec<(f64, f64)> = edge
        .waypoints
        .iter()
        .map(|&(x, y)| (f64::from(x), f64::from(y)))
        .collect();
    let path_d = match routing {
        EdgeRouting::Bezier => build_graph_bezier_path(&pts, direction.is_horizontal()),
        EdgeRouting::SmoothStep => build_graph_smooth_step_path(&pts, direction.is_horizontal()),
    };

    let (stroke, marker_suffix) = if edge.kind == EdgeKind::Thick {
        ("var(--s-ink-primary)", "arrow-thick")
    } else if edge.back || edge.role == EdgeRole::LoopBack {
        ("var(--s-tone-warning-fg)", "arrow-back")
    } else {
        match edge.role {
            EdgeRole::Branch => ("var(--s-tone-accent-fg)", "arrow-accent"),
            EdgeRole::SideLane => ("var(--s-ink-muted)", "arrow-muted"),
            EdgeRole::Forward | EdgeRole::LoopBack => ("var(--s-border-strong)", "arrow"),
        }
    };

    let stroke_w = match edge.kind {
        EdgeKind::Thick => "2.5",
        EdgeKind::Arrow | EdgeKind::Open | EdgeKind::Dotted => "1.6",
    };
    let dash = if edge.kind == EdgeKind::Dotted {
        r#" stroke-dasharray="4 4""#
    } else if edge.back {
        r#" stroke-dasharray="6 3""#
    } else {
        ""
    };

    let _ = write!(
        out,
        r#"<path class="s-graph-edge" d="{path_d}" fill="none" stroke="{stroke}" stroke-width="{stroke_w}" stroke-linecap="round" stroke-linejoin="round"{dash}"#,
    );
    if edge.kind.points() {
        let _ = write!(out, r#" marker-end="url(#{prefix}{marker_suffix})""#);
    }
    out.push_str("/>");
}

fn build_graph_bezier_path(pts: &[(f64, f64)], horizontal: bool) -> String {
    let mut d = String::with_capacity(pts.len() * 32);
    let (x0, y0) = pts[0];
    d.push_str("M ");
    write_svg_num(&mut d, x0);
    d.push(' ');
    write_svg_num(&mut d, y0);

    for seg in pts.windows(2) {
        let (ax, ay) = seg[0];
        let (bx, by) = seg[1];
        if (bx - ax).abs() < 0.5 || (by - ay).abs() < 0.5 {
            d.push_str(" L ");
            write_svg_num(&mut d, bx);
            d.push(' ');
            write_svg_num(&mut d, by);
            continue;
        }
        let (c1x, c1y, c2x, c2y) = if horizontal {
            let offset = ((bx - ax).abs() * 0.45).max(16.0);
            let dir = if bx >= ax { 1.0 } else { -1.0 };
            (ax + dir * offset, ay, bx - dir * offset, by)
        } else {
            let offset = ((by - ay).abs() * 0.45).max(16.0);
            let dir = if by >= ay { 1.0 } else { -1.0 };
            (ax, ay + dir * offset, bx, by - dir * offset)
        };
        d.push_str(" C ");
        write_svg_num(&mut d, c1x);
        d.push(' ');
        write_svg_num(&mut d, c1y);
        d.push_str(", ");
        write_svg_num(&mut d, c2x);
        d.push(' ');
        write_svg_num(&mut d, c2y);
        d.push_str(", ");
        write_svg_num(&mut d, bx);
        d.push(' ');
        write_svg_num(&mut d, by);
    }
    d
}

fn build_graph_smooth_step_path(pts: &[(f64, f64)], horizontal: bool) -> String {
    // Expand waypoints into orthogonal Manhattan polyline with midpoint elbows
    let mut poly: Vec<(f64, f64)> = Vec::with_capacity(pts.len() * 3);
    poly.push(pts[0]);
    for seg in pts.windows(2) {
        let (ax, ay) = seg[0];
        let (bx, by) = seg[1];
        if (ax - bx).abs() < 0.5 || (ay - by).abs() < 0.5 {
            poly.push((bx, by));
        } else if horizontal {
            let mx = (ax + bx) * 0.5;
            poly.push((mx, ay));
            poly.push((mx, by));
            poly.push((bx, by));
        } else {
            let my = (ay + by) * 0.5;
            poly.push((ax, my));
            poly.push((bx, my));
            poly.push((bx, by));
        }
    }

    // Deduplicate consecutive identical points
    let mut clean: Vec<(f64, f64)> = Vec::with_capacity(poly.len());
    for p in poly {
        if let Some(&last) = clean.last()
            && (last.0 - p.0).abs() < 0.1
            && (last.1 - p.1).abs() < 0.1
        {
            continue;
        }
        clean.push(p);
    }

    let mut d = String::with_capacity(clean.len() * 24);
    let Some(&(x0, y0)) = clean.first() else {
        return d;
    };
    d.push_str("M ");
    write_svg_num(&mut d, x0);
    d.push(' ');
    write_svg_num(&mut d, y0);

    if clean.len() <= 2 {
        if let Some(&(x1, y1)) = clean.get(1) {
            d.push_str(" L ");
            write_svg_num(&mut d, x1);
            d.push(' ');
            write_svg_num(&mut d, y1);
        }
        return d;
    }

    let corner_r = 8.0_f64;
    for i in 1..(clean.len() - 1) {
        let prev = clean[i - 1];
        let curr = clean[i];
        let next = clean[i + 1];
        let d1x = curr.0 - prev.0;
        let d1y = curr.1 - prev.1;
        let len1 = d1x.hypot(d1y);
        let d2x = next.0 - curr.0;
        let d2y = next.1 - curr.1;
        let len2 = d2x.hypot(d2y);
        if len1 < 1e-3 || len2 < 1e-3 {
            continue;
        }
        let r = corner_r.min(len1 * 0.45).min(len2 * 0.45);
        let p_in = (curr.0 - (d1x / len1) * r, curr.1 - (d1y / len1) * r);
        let p_out = (curr.0 + (d2x / len2) * r, curr.1 + (d2y / len2) * r);

        d.push_str(" L ");
        write_svg_num(&mut d, p_in.0);
        d.push(' ');
        write_svg_num(&mut d, p_in.1);
        d.push_str(" Q ");
        write_svg_num(&mut d, curr.0);
        d.push(' ');
        write_svg_num(&mut d, curr.1);
        d.push(' ');
        write_svg_num(&mut d, p_out.0);
        d.push(' ');
        write_svg_num(&mut d, p_out.1);
    }

    let last = clean[clean.len() - 1];
    d.push_str(" L ");
    write_svg_num(&mut d, last.0);
    d.push(' ');
    write_svg_num(&mut d, last.1);
    d
}

fn render_graph_node(out: &mut String, node: &PlacedNode) {
    let (fill, stroke, ink) = tone_node_vars(node.tone);
    let x = f64::from(node.rect.x);
    let y = f64::from(node.rect.y);
    let w = f64::from(node.rect.width);
    let h = f64::from(node.rect.height);
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;

    out.push_str(r#"<g class="s-graph-node">"#);
    match node.shape {
        GraphShape::Box => {
            out.push_str(r#"<rect x=""#);
            write_svg_num(out, x);
            out.push_str(r#"" y=""#);
            write_svg_num(out, y);
            out.push_str(r#"" width=""#);
            write_svg_num(out, w);
            out.push_str(r#"" height=""#);
            write_svg_num(out, h);
            let _ = write!(
                out,
                r#"" rx="7" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#
            );
        }
        GraphShape::Round => {
            out.push_str(r#"<rect x=""#);
            write_svg_num(out, x);
            out.push_str(r#"" y=""#);
            write_svg_num(out, y);
            out.push_str(r#"" width=""#);
            write_svg_num(out, w);
            out.push_str(r#"" height=""#);
            write_svg_num(out, h);
            out.push_str(r#"" rx=""#);
            write_svg_num(out, h * 0.5);
            let _ = write!(
                out,
                r#"" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#
            );
        }
        GraphShape::Decision => {
            out.push_str(r#"<polygon points=""#);
            write_svg_num(out, cx);
            out.push(',');
            write_svg_num(out, y);
            out.push(' ');
            write_svg_num(out, x + w);
            out.push(',');
            write_svg_num(out, cy);
            out.push(' ');
            write_svg_num(out, cx);
            out.push(',');
            write_svg_num(out, y + h);
            out.push(' ');
            write_svg_num(out, x);
            out.push(',');
            write_svg_num(out, cy);
            let _ = write!(
                out,
                r#"" fill="{fill}" stroke="{stroke}" stroke-width="1.5" stroke-linejoin="round"/>"#
            );
        }
    }

    let has_note = node.note.as_deref().is_some_and(|n| !n.is_empty());
    let label_y = if has_note { cy - 4.0 } else { cy + 4.5 };

    if let Some(icon) = node.icon {
        let icon_size = 14.0;
        let icon_x = if node.shape == GraphShape::Decision {
            x + 26.0
        } else {
            x + 12.0
        };
        let icon_y = label_y - 11.0;
        write_icon_group(out, icon, icon_x, icon_y, icon_size, ink);
    }

    let text_x = if node.icon.is_some() { cx + 8.0 } else { cx };
    out.push_str(r#"<text x=""#);
    write_svg_num(out, text_x);
    out.push_str(r#"" y=""#);
    write_svg_num(out, label_y);
    let _ = write!(
        out,
        r#"" text-anchor="middle" fill="{ink}" font-size="12.5" font-weight="600" font-family="var(--s-font-sans)">"#,
    );
    write_escaped_html(out, &node.label);
    out.push_str("</text>");

    if let Some(note) = node.note.as_deref().filter(|n| !n.is_empty()) {
        out.push_str(r#"<text x=""#);
        write_svg_num(out, cx);
        out.push_str(r#"" y=""#);
        write_svg_num(out, cy + 13.0);
        out.push_str(
            r#"" text-anchor="middle" fill="var(--s-ink-muted)" font-size="10.5" font-family="var(--s-font-sans)">"#,
        );
        write_escaped_html(out, note);
        out.push_str("</text>");
    }

    out.push_str("</g>");
}

fn render_edge_label_pill(out: &mut String, label: &str, rect: LayoutRect) {
    let x = f64::from(rect.x);
    let y = f64::from(rect.y);
    let w = f64::from(rect.width).max(20.0);
    let h = f64::from(rect.height).max(18.0);
    out.push_str(r#"<g class="s-graph-edge-label">"#);
    out.push_str(r#"<rect x=""#);
    write_svg_num(out, x);
    out.push_str(r#"" y=""#);
    write_svg_num(out, y);
    out.push_str(r#"" width=""#);
    write_svg_num(out, w);
    out.push_str(r#"" height=""#);
    write_svg_num(out, h);
    out.push_str(
        r#"" rx="5" fill="var(--s-surface-base)" stroke="var(--s-border-subtle)" stroke-width="1"/>"#,
    );
    out.push_str(r#"<text x=""#);
    write_svg_num(out, x + w * 0.5);
    out.push_str(r#"" y=""#);
    write_svg_num(out, y + h * 0.5 + 3.5);
    out.push_str(
        r#"" text-anchor="middle" fill="var(--s-ink-muted)" font-size="11" font-family="var(--s-font-sans)">"#,
    );
    write_escaped_html(out, label);
    out.push_str("</text></g>");
}
