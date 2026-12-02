//! Native HTML/CSS rendering for all 14 [`surco_core::Element`] variants.

use surco_core::bars::{BAR_WIDTH, sparkline};
use surco_core::components::SegmentBar;
use surco_core::{Align, BarKind, Element, PanelBorder, SplitRatio, TreeNode};

use super::GLYPHS;
use super::screen;
use super::text::{self, class_of, esc, fill_class, mark, pill, words};

/// Exhaustively renders an [`Element`] tree to semantic HTML.
pub(super) fn render(element: &Element) -> String {
    match element {
        Element::Empty => String::new(),
        Element::Text { line, wrap, align } => render_text(line, *wrap, *align),
        Element::Spacer { size } => match size {
            Some(0) => String::new(),
            Some(n) => {
                format!(r#"<div class="el-spacer" style="height:{n}em" aria-hidden="true"></div>"#)
            }
            None => r#"<div class="el-spacer flex" aria-hidden="true"></div>"#.to_string(),
        },
        Element::Divider {
            label,
            tone,
            vertical,
        } => {
            let tone_class = class_of(*tone).map(|c| format!(" {c}")).unwrap_or_default();
            if *vertical {
                format!(r#"<div class="el-vdivider{tone_class}" aria-hidden="true"></div>"#)
            } else if let Some(lbl) = label.as_deref().filter(|l| !l.trim().is_empty()) {
                format!(
                    r#"<div class="el-divider{tone_class}" role="separator"><span>{}</span></div>"#,
                    words(lbl.trim())
                )
            } else {
                format!(r#"<hr class="el-divider{tone_class}">"#)
            }
        }
        Element::Badge {
            mark: badge_mark,
            tone,
            label,
        } => {
            let trimmed = label.trim();
            if badge_mark.is_none() && trimmed.is_empty() {
                return String::new();
            }
            let tone_class = class_of(*tone).map(|c| format!(" {c}")).unwrap_or_default();
            let lead = badge_mark.map(mark).unwrap_or_default();
            let sep = if badge_mark.is_some() && !trimmed.is_empty() {
                " "
            } else {
                ""
            };
            format!(
                r#"<span class="el-badge{tone_class}">{lead}{sep}{}</span>"#,
                esc(trimmed)
            )
        }
        Element::Pill { tone, label } => {
            if label.trim().is_empty() {
                String::new()
            } else {
                pill(*tone, label.trim())
            }
        }
        Element::Bar { kind, label, cells } => render_bar(kind, label.as_deref(), *cells),
        Element::Sparkline {
            values,
            tone,
            label,
            cells,
        } => render_sparkline(values, *tone, label.as_deref(), *cells),
        Element::Tree { roots } => render_tree(roots),
        Element::VStack {
            children,
            gap,
            align,
        } => render_stack("el-vstack", children, gap.saturating_mul(4), *align, true),
        Element::HStack {
            children,
            gap,
            align,
        } => render_stack("el-hstack", children, gap.saturating_mul(6), *align, false),
        Element::Grid {
            columns,
            children,
            row_gap,
            col_gap,
            align,
        } => render_grid(*columns, children, *row_gap, *col_gap, *align),
        Element::Split {
            left,
            right,
            ratio,
            gap,
            rule,
        } => render_split(left, right, *ratio, *gap, *rule),
        Element::Panel {
            title,
            subtitle,
            style,
            child,
        } => render_panel(title.as_deref(), subtitle.as_deref(), style, child),
    }
}

fn render_text(line: &surco_core::Line, wrap: bool, align: Align) -> String {
    let rendered = text::line(line);
    if rendered.is_empty() {
        return String::new();
    }
    let mut classes = vec!["el-text"];
    if !wrap {
        classes.push("nowrap");
    }
    if let Some(align_cls) = align_class(align) {
        classes.push(align_cls);
    }
    let body = rendered.replace('\n', "<br>");
    format!(r#"<div class="{}">{body}</div>"#, classes.join(" "))
}

fn align_class(align: Align) -> Option<&'static str> {
    match align {
        Align::Start => None,
        Align::Center => Some("align-center"),
        Align::End => Some("align-end"),
    }
}

fn render_bar(kind: &BarKind, label: Option<&str>, _cells: Option<usize>) -> String {
    match kind {
        BarKind::Fine { value, scale, tone } => {
            let ratio = if !value.is_finite() || !scale.is_finite() || *scale <= 0.0 {
                0.0
            } else {
                (*value / *scale).clamp(0.0, 1.0)
            };
            let pct = ratio * 100.0;
            let tone_class = class_of(*tone).map(|c| format!(" {c}")).unwrap_or_default();
            let label_clean = label.map(str::trim).filter(|l| !l.is_empty());
            let aria = match label_clean {
                Some(lbl) => format!("{pct:.0}% — {lbl}"),
                None => format!("{pct:.0}%"),
            };
            let label_html = label_clean
                .map(|lbl| format!(r#"<span class="bar-label">{}</span>"#, words(lbl)))
                .unwrap_or_default();
            format!(
                r#"<div class="el-bar" role="img" aria-label="{}"><span class="bar-track"><i class="bar-fill{tone_class}" style="width:{pct:.1}%"></i></span>{label_html}</div>"#,
                esc(&aria)
            )
        }
        BarKind::Segmented { segments, gapped } => screen::segment_bar(&SegmentBar {
            segments: segments.clone(),
            label: label.map(str::to_string),
            gapped: *gapped,
        }),
    }
}

fn render_sparkline(
    values: &[f64],
    tone: surco_core::Tone,
    label: Option<&str>,
    cells: Option<usize>,
) -> String {
    let tone_class = class_of(tone).map(|c| format!(" {c}")).unwrap_or_default();
    let spark_html = if !values.is_empty() {
        let count = cells.unwrap_or_else(|| values.len().clamp(1, BAR_WIDTH));
        let drawn = sparkline_safe(values, count);
        if drawn.is_empty() {
            String::new()
        } else {
            format!(
                r#"<code class="sparkline{tone_class}">{}</code>"#,
                esc(&drawn)
            )
        }
    } else {
        String::new()
    };
    let label_html = label
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|lbl| format!(r#"<span class="spark-label">{}</span>"#, words(lbl)))
        .unwrap_or_default();
    if spark_html.is_empty() && label_html.is_empty() {
        return String::new();
    }
    format!(r#"<div class="el-sparkline">{spark_html}{label_html}</div>"#)
}

/// Sanitizes non-finite `f64` values (`+INFINITY`, `-INFINITY`, `NaN`) inside the
/// active sparkline window before delegating to [`surco_core::bars::sparkline`].
pub(super) fn sparkline_safe(values: &[f64], cells: usize) -> String {
    if values.is_empty() || cells == 0 {
        return String::new();
    }
    let window_from = if values.len() > cells {
        let mark_w = surco_core::width::cell_width(GLYPHS.ellipsis());
        values.len().saturating_sub(cells.saturating_sub(mark_w))
    } else {
        0
    };
    let window = values.get(window_from..).unwrap_or(values);
    if window.iter().all(|v| v.is_finite()) {
        return sparkline(values, cells, GLYPHS);
    }

    let has_pos_inf = window
        .iter()
        .any(|v| v.is_infinite() && v.is_sign_positive());
    let has_neg_inf = window
        .iter()
        .any(|v| v.is_infinite() && v.is_sign_negative());
    let mut finite_iter = window.iter().copied().filter(|v| v.is_finite());
    let finite_bounds = finite_iter
        .next()
        .map(|first| finite_iter.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v))));

    let mut sanitized = vec![0.0_f64; window_from];
    sanitized.extend(window.iter().copied().map(|v| {
        if !has_pos_inf {
            if v.is_finite() { v } else { 0.0 }
        } else if v.is_infinite() && v.is_sign_positive() {
            1.0
        } else if v.is_finite() {
            match finite_bounds {
                Some((lo, hi)) if hi > lo => {
                    let norm = (v - lo) / (hi - lo);
                    if has_neg_inf {
                        0.25 + 0.5 * norm
                    } else {
                        0.5 * norm
                    }
                }
                _ => {
                    if has_neg_inf {
                        0.5
                    } else {
                        0.0
                    }
                }
            }
        } else {
            0.0
        }
    }));
    sparkline(&sanitized, cells, GLYPHS)
}

fn render_tree(roots: &[TreeNode]) -> String {
    if roots.is_empty() {
        return String::new();
    }
    let items: String = roots.iter().map(render_tree_node).collect();
    format!(r#"<ul class="el-tree">{items}</ul>"#)
}

fn render_tree_node(node: &TreeNode) -> String {
    let label_html = text::line(&node.label).replace('\n', "<br>");
    let ann_html = node
        .annotation
        .as_ref()
        .map(text::line)
        .filter(|s| !s.is_empty())
        .map(|s| {
            format!(
                r#" <span class="tree-ann">{}</span>"#,
                s.replace('\n', "<br>")
            )
        })
        .unwrap_or_default();
    let children_html = if node.children.is_empty() {
        String::new()
    } else {
        render_tree(&node.children)
    };
    format!(r#"<li><span class="tree-node">{label_html}{ann_html}</span>{children_html}</li>"#)
}

fn render_stack(
    base_class: &str,
    children: &[Element],
    gap_px: u16,
    align: Align,
    _vertical: bool,
) -> String {
    let items: Vec<String> = children
        .iter()
        .map(render)
        .filter(|s| !s.trim().is_empty())
        .collect();
    if items.is_empty() {
        return String::new();
    }
    let align_cls = align_class(align)
        .map(|c| format!(" {c}"))
        .unwrap_or_default();
    let style = if gap_px > 0 {
        format!(r#" style="gap:{gap_px}px""#)
    } else {
        String::new()
    };
    format!(
        r#"<div class="{base_class}{align_cls}"{style}>{}</div>"#,
        items.join("")
    )
}

fn render_grid(
    columns: usize,
    children: &[Element],
    row_gap: u16,
    col_gap: u16,
    align: Align,
) -> String {
    let cols = columns.max(1);
    let items: Vec<String> = children
        .iter()
        .map(render)
        .filter(|s| !s.trim().is_empty())
        .collect();
    if items.is_empty() {
        return String::new();
    }
    let align_cls = align_class(align)
        .map(|c| format!(" {c}"))
        .unwrap_or_default();
    let row_px = row_gap.saturating_mul(4);
    let col_px = col_gap.saturating_mul(6);
    format!(
        r#"<div class="el-grid{align_cls}" style="grid-template-columns:repeat({cols},minmax(0,1fr));gap:{row_px}px {col_px}px">{}</div>"#,
        items.join("")
    )
}

fn render_split(
    left: &Element,
    right: &Element,
    ratio: SplitRatio,
    gap: u16,
    rule: bool,
) -> String {
    let left_html = render(left);
    let right_html = render(right);
    if left_html.trim().is_empty() && right_html.trim().is_empty() {
        return String::new();
    }
    let tracks = match ratio {
        SplitRatio::Ratio(0, 0) => "minmax(0,1fr) minmax(0,1fr)".to_string(),
        SplitRatio::Ratio(l, r) => format!("minmax(0,{l}fr) minmax(0,{r}fr)"),
        SplitRatio::FixedLeft(w) => format!("{w}ch minmax(0,1fr)"),
        SplitRatio::FixedRight(w) => format!("minmax(0,1fr) {w}ch"),
    };
    let ruled = if rule { " ruled" } else { "" };
    let gap_px = gap.saturating_mul(6);
    format!(
        r#"<div class="el-split{ruled}" style="grid-template-columns:{tracks};gap:{gap_px}px"><div class="split-left">{left_html}</div><div class="split-right">{right_html}</div></div>"#
    )
}

fn render_panel(
    title: Option<&str>,
    subtitle: Option<&str>,
    style: &surco_core::PanelStyle,
    child: &Element,
) -> String {
    let title_html = title
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| format!(r#"<h3 class="panel-title">{}</h3>"#, words(t)))
        .unwrap_or_default();
    let subtitle_html = subtitle
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!(r#"<p class="panel-subtitle muted">{}</p>"#, words(s)))
        .unwrap_or_default();
    let body_html = render(child);
    if title_html.is_empty() && subtitle_html.is_empty() && body_html.trim().is_empty() {
        return String::new();
    }
    let mut classes = vec!["el-panel".to_string()];
    classes.push(match style.border {
        PanelBorder::None => "border-none".to_string(),
        PanelBorder::Square => "border-square".to_string(),
        PanelBorder::Rounded => "border-rounded".to_string(),
        PanelBorder::AccentEdge => "border-accent".to_string(),
    });
    if let Some(fill_cls) = style.fill.and_then(fill_class) {
        classes.push(fill_cls.to_string());
    }
    if let Some(tone_cls) = style.border_tone.and_then(class_of) {
        classes.push(format!("border-{tone_cls}"));
    }
    let pad_px = style.padding.saturating_mul(6);
    let style_attr = if pad_px > 0 {
        format!(r#" style="padding:{pad_px}px""#)
    } else {
        String::new()
    };
    format!(
        r#"<section class="{}"{style_attr}>{title_html}{subtitle_html}{body_html}</section>"#,
        classes.join(" ")
    )
}
