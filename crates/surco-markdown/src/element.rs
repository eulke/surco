//! Native GitHub-Flavored Markdown rendering for [`surco_core::Element`] trees.
//!
//! Unlike terminal lowering (`Element::to_lines`), this renderer emits pure
//! semantic GFM (unwrapped prose, `---` dividers, nested bullet trees, tables,
//! and blockquotes for panels) so viewers wrap naturally at any width.

use surco_core::bars::{BAR_WIDTH, fine_bar, sparkline};
use surco_core::components::SegmentBar;
use surco_core::{BarKind, Element, Line, PanelBorder, TreeNode};

use super::text::{code_span, item, line, normalize_newlines, plain_text};
use super::{GLYPHS, Page, screen};

/// Renders an [`Element`] tree into clean GFM Markdown.
pub(super) fn render(element: &Element, _depth: usize, page: Page) -> String {
    match element {
        Element::Empty | Element::Spacer { .. } => String::new(),
        Element::Text {
            line: text_line, ..
        } => render_text(text_line),
        Element::Divider {
            label, vertical, ..
        } => {
            if *vertical {
                String::new()
            } else if let Some(lbl) = label.as_deref().filter(|l| !l.trim().is_empty()) {
                format!("--- **{}** ---", plain_text(lbl.trim()))
            } else {
                "---".to_string()
            }
        }
        Element::Badge { mark, label, .. } => {
            let text = plain_text(label);
            match mark {
                Some(m) => format!("{} {text}", GLYPHS.mark(*m)),
                None => format!("[{text}]"),
            }
        }
        Element::Pill { label, .. } => {
            if label.trim().is_empty() {
                String::new()
            } else {
                format!("**{}**", plain_text(label.trim()))
            }
        }
        Element::Bar { kind, label, cells } => render_bar(kind, label.as_deref(), *cells),
        Element::Sparkline {
            values,
            label,
            cells,
            ..
        } => render_sparkline(values, label.as_deref(), *cells),
        Element::Tree { roots } => render_tree(roots, 0),
        Element::VStack { children, .. } => render_vstack(children, page),
        Element::HStack { children, .. } => render_hstack(children, page),
        Element::Grid {
            columns, children, ..
        } => render_grid(*columns, children, page),
        Element::Split { left, right, .. } => {
            let parts: Vec<String> = [render(left, 0, page), render(right, 0, page)]
                .into_iter()
                .filter(|s| !s.trim().is_empty())
                .collect();
            parts.join("\n\n")
        }
        Element::Panel {
            title,
            subtitle,
            style,
            child,
        } => render_panel(
            title.as_deref(),
            subtitle.as_deref(),
            style.border,
            child,
            page,
        ),
    }
}

fn render_text(text_line: &Line) -> String {
    let rendered = line(text_line);
    if rendered.is_empty() {
        return String::new();
    }
    let normalized = normalize_newlines(&rendered);
    normalized.split('\n').collect::<Vec<_>>().join("  \n")
}

fn render_bar(kind: &BarKind, label: Option<&str>, cells: Option<usize>) -> String {
    match kind {
        BarKind::Fine { value, scale, .. } => {
            let width = cells.unwrap_or(BAR_WIDTH);
            let drawn = fine_bar(*value, *scale, width, GLYPHS).drawn();
            let mut parts = Vec::new();
            if !drawn.is_empty() {
                parts.push(code_span(&drawn));
            }
            if let Some(lbl) = label.filter(|l| !l.trim().is_empty()) {
                parts.push(plain_text(lbl.trim()));
            }
            parts.join(" ")
        }
        BarKind::Segmented { segments, gapped } => screen::segment_bar(&SegmentBar {
            segments: segments.clone(),
            label: label.map(str::to_string),
            gapped: *gapped,
        }),
    }
}

fn render_sparkline(values: &[f64], label: Option<&str>, cells: Option<usize>) -> String {
    let mut parts = Vec::new();
    if !values.is_empty() {
        let count = cells.unwrap_or_else(|| values.len().clamp(1, BAR_WIDTH));
        let drawn = sparkline_safe(values, count);
        if !drawn.is_empty() {
            parts.push(code_span(&drawn));
        }
    }
    if let Some(lbl) = label.filter(|l| !l.trim().is_empty()) {
        parts.push(plain_text(lbl.trim()));
    }
    parts.join(" ")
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

fn render_tree(roots: &[TreeNode], indent: usize) -> String {
    let mut lines = Vec::new();
    let pad = "  ".repeat(indent);
    let first = format!("{pad}- ");
    let rest = format!("{pad}  ");
    for node in roots {
        let label_text = line(&node.label);
        let ann_text = node.annotation.as_ref().map(line).filter(|s| !s.is_empty());
        let entry = match (label_text.is_empty(), ann_text) {
            (false, Some(ann)) => format!("{label_text} {ann}"),
            (false, None) => label_text,
            (true, Some(ann)) => ann,
            (true, None) => String::new(),
        };
        lines.push(item(&first, &rest, &entry));
        if !node.children.is_empty() {
            lines.push(render_tree(&node.children, indent + 1));
        }
    }
    lines.join("\n")
}

fn render_vstack(children: &[Element], page: Page) -> String {
    children
        .iter()
        .map(|child| render(child, 0, page))
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn render_hstack(children: &[Element], page: Page) -> String {
    let rendered: Vec<String> = children
        .iter()
        .map(|child| render(child, 0, page))
        .filter(|s| !s.trim().is_empty())
        .collect();
    if rendered.is_empty() {
        return String::new();
    }
    let all_single_line = rendered.iter().all(|s| !s.contains('\n'));
    if all_single_line {
        rendered.join(" ")
    } else {
        rendered.join("\n\n")
    }
}

fn render_grid(columns: usize, children: &[Element], page: Page) -> String {
    let cols = columns.max(1);
    let rendered: Vec<String> = children
        .iter()
        .map(|child| render(child, 0, page))
        .filter(|s| !s.trim().is_empty())
        .collect();
    if rendered.is_empty() {
        return String::new();
    }
    rendered
        .chunks(cols)
        .map(|chunk| {
            let all_single_line = chunk.iter().all(|s| !s.contains('\n'));
            if all_single_line {
                chunk.join(&GLYPHS.spaced_sep())
            } else {
                chunk.join("\n\n")
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn render_panel(
    title: Option<&str>,
    subtitle: Option<&str>,
    border: PanelBorder,
    child: &Element,
    page: Page,
) -> String {
    let mut parts = Vec::new();
    if let Some(t) = title.filter(|t| !t.trim().is_empty()) {
        parts.push(format!("**{}**", plain_text(t.trim())));
    }
    if let Some(s) = subtitle.filter(|s| !s.trim().is_empty()) {
        parts.push(format!("_{}_", plain_text(s.trim())));
    }
    let body = render(child, 0, page);
    if !body.trim().is_empty() {
        parts.push(body);
    }
    if parts.is_empty() {
        return String::new();
    }
    let joined = parts.join("\n\n");
    match border {
        PanelBorder::None => joined,
        PanelBorder::Square | PanelBorder::Rounded | PanelBorder::AccentEdge => {
            item("> ", "> ", &joined)
        }
    }
}
