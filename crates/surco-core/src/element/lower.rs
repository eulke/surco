//! Pure width-bounded lowering from [`Element`] trees into [`Line`]s.

use surco_tokens::{Fill, Tone};

use super::{Align, BarKind, Element, PanelBorder, PanelStyle, SplitRatio, TreeNode};
use crate::bars::{self, FineBar};
use crate::glyphs::{Glyphs, Shape, Stroke};
use crate::line::Line;
use crate::look::{Look, Width};
use crate::width::{cell_width, clusters};

/// Lowers `element` into display [`Line`]s bounded to `width` under `look`.
pub(super) fn to_lines(element: &Element, look: &Look, width: Width) -> Vec<Line> {
    if width.cells() == 0 {
        return Vec::new();
    }
    let room = width.cells();
    let lines = lower_element(element, look, width);
    lines
        .into_iter()
        .map(|l| fit_line_to_width(&l, room, look.glyphs))
        .collect()
}

fn lower_element(element: &Element, look: &Look, width: Width) -> Vec<Line> {
    let room = width.cells();
    if room == 0 {
        return Vec::new();
    }
    let glyphs = look.glyphs;

    match element {
        Element::Empty => Vec::new(),
        Element::Text { line, wrap, align } => lower_text(line, *wrap, *align, width, glyphs),
        Element::Spacer { size } => {
            let count = size.unwrap_or(1);
            vec![Line::new(); count]
        }
        Element::Divider {
            label,
            tone,
            vertical,
        } => lower_divider(label.as_deref(), *tone, *vertical, room, glyphs),
        Element::Badge { mark, tone, label } => lower_badge(*mark, *tone, label, room, glyphs),
        Element::Pill { tone, label } => lower_pill(*tone, label, room, glyphs),
        Element::Bar { kind, label, cells } => {
            lower_bar(kind, label.as_deref(), *cells, room, glyphs)
        }
        Element::Sparkline {
            values,
            tone,
            label,
            cells,
        } => lower_sparkline(values, *tone, label.as_deref(), *cells, room, glyphs),
        Element::Tree { roots } => lower_tree(roots, room, glyphs),
        Element::VStack {
            children,
            gap,
            align,
        } => lower_vstack(children, *gap, *align, look, width),
        Element::HStack {
            children,
            gap,
            align,
        } => lower_hstack(children, *gap, *align, look, room),
        Element::Grid {
            columns,
            children,
            row_gap,
            col_gap,
            align,
        } => lower_grid(*columns, children, *row_gap, *col_gap, *align, look, room),
        Element::Split {
            left,
            right,
            ratio,
            gap,
            rule,
        } => lower_split(left, right, *ratio, *gap, *rule, look, room),
        Element::Panel {
            title,
            subtitle,
            style,
            child,
        } => lower_panel(
            title.as_deref(),
            subtitle.as_deref(),
            *style,
            child,
            look,
            width,
        ),
    }
}

fn lower_text(line: &Line, wrap: bool, align: Align, width: Width, glyphs: Glyphs) -> Vec<Line> {
    let room = width.cells();
    let mut wrapped = Vec::new();
    for logical in split_line_breaks(line) {
        if !wrap {
            wrapped.push(fit_line_to_width(&logical, room, glyphs));
        } else if cell_width(&logical.text()) <= room {
            wrapped.push(logical);
        } else if width.cuts() {
            wrapped.extend(logical.rows_within(room));
        } else {
            for row in logical.wrap(room) {
                if cell_width(&row.text()) <= room {
                    wrapped.push(row);
                } else {
                    wrapped.extend(row.rows_within(room));
                }
            }
        }
    }

    wrapped
        .into_iter()
        .map(|row| align_line(&row, room, align, glyphs))
        .collect()
}

/// Splits `line` on embedded `'\n'` (stripping an optional preceding `'\r'`),
/// preserving line-level fill and per-span tone, link, and fill on each logical row.
fn split_line_breaks(line: &Line) -> Vec<Line> {
    let text = line.text();
    if !text.contains('\n') {
        return vec![line.clone()];
    }
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            let end = if i > start && bytes[i - 1] == b'\r' {
                i - 1
            } else {
                i
            };
            out.push(line.slice(start..end));
            start = i + 1;
        }
    }
    out.push(line.slice(start..bytes.len()));
    out
}

fn lower_divider(
    label: Option<&str>,
    tone: Tone,
    vertical: bool,
    room: usize,
    glyphs: Glyphs,
) -> Vec<Line> {
    if vertical {
        return vec![Line::new().push(tone, glyphs.gutter().to_string())];
    }
    let rule = glyphs.joint(false, false, true, true, Stroke::Open);
    let label = label.filter(|s| !s.is_empty());
    let Some(lbl) = label else {
        return vec![Line::new().push(tone, rule.to_string().repeat(room))];
    };
    if room < 4 {
        return vec![Line::new().push(tone, rule.to_string().repeat(room))];
    }
    let left_n = 2;
    let max_lbl = room.saturating_sub(5).max(1);
    let lbl_tone = if tone == Tone::Faint {
        Tone::Muted
    } else {
        tone
    };
    let lbl_line = fit_line_to_width(&Line::new().push(lbl_tone, lbl), max_lbl, glyphs);
    let lbl_w = cell_width(&lbl_line.text());
    let right_n = room.saturating_sub(left_n + 2 + lbl_w);
    let out = Line::new()
        .push(tone, format!("{} ", rule.to_string().repeat(left_n)))
        .then(lbl_line)
        .push(tone, format!(" {}", rule.to_string().repeat(right_n)));
    vec![fit_line_to_width(&out, room, glyphs)]
}

fn lower_badge(
    mark: Option<crate::glyphs::Mark>,
    tone: Tone,
    label: &str,
    room: usize,
    glyphs: Glyphs,
) -> Vec<Line> {
    if label.is_empty() && mark.is_none() {
        return Vec::new();
    }
    let line = match mark {
        Some(m) => {
            let glyph = glyphs.mark(m);
            if label.is_empty() {
                Line::new().push(m.tone(), glyph.to_string())
            } else {
                Line::new()
                    .push(m.tone(), format!("{glyph} "))
                    .push(tone, label)
            }
        }
        None => Line::new().push(tone, format!("[{label}]")),
    };
    vec![fit_line_to_width(&line, room, glyphs)]
}

fn lower_pill(tone: Tone, label: &str, room: usize, glyphs: Glyphs) -> Vec<Line> {
    if label.is_empty() {
        return Vec::new();
    }
    let line = match glyphs {
        Glyphs::Ascii => Line::new().push(tone, format!("[{label}]")),
        Glyphs::Unicode => {
            let pill_tone = match tone {
                Tone::Plain | Tone::Command => Tone::Strong,
                other => other,
            };
            Line::new().push_filled(pill_tone, Fill::Pill, format!(" {label} "))
        }
    };
    vec![fit_line_to_width(&line, room, glyphs)]
}

fn lower_bar(
    kind: &BarKind,
    label: Option<&str>,
    cells: Option<usize>,
    room: usize,
    glyphs: Glyphs,
) -> Vec<Line> {
    let label = label.filter(|s| !s.is_empty());
    let bar_w = match (cells, label) {
        (Some(c), _) => c.min(room),
        (None, Some(lbl)) => {
            let taken = cell_width(lbl).saturating_add(2);
            let auto = bars::bar_cells(room, taken);
            if auto > 0 {
                auto
            } else {
                room.saturating_sub(taken).min(bars::BAR_WIDTH)
            }
        }
        (None, None) => bars::BAR_WIDTH.min(room),
    };

    let mut line = Line::new();
    if bar_w > 0 {
        match kind {
            BarKind::Fine { value, scale, tone } => {
                match bars::fine_bar(*value, *scale, bar_w, glyphs) {
                    FineBar::Measured(drawn) => {
                        let clipped = fit_str_to_width(&drawn, bar_w);
                        let drawn_w = cell_width(&clipped);
                        line = line.push(*tone, clipped);
                        let rem = bar_w.saturating_sub(drawn_w);
                        if rem > 0 {
                            line =
                                line.push(Tone::Faint, glyphs.bar_empty().to_string().repeat(rem));
                        }
                    }
                    FineBar::Cut { before, cut, after } => {
                        let cut_w = cell_width(cut);
                        if bar_w < cut_w {
                            let clipped_cut: String = cut.chars().take(bar_w).collect();
                            line = line.push(*tone, clipped_cut);
                        } else {
                            line = line
                                .push(Tone::Faint, before)
                                .push(*tone, cut)
                                .push(Tone::Faint, after);
                        }
                    }
                }
            }
            BarKind::Segmented { segments, gapped } => {
                if segments.is_empty() {
                    line = line.push(Tone::Faint, glyphs.bar_empty().to_string().repeat(bar_w));
                } else {
                    let gap_cells = if *gapped
                        && segments.len() > 1
                        && bar_w >= segments.len().saturating_mul(2).saturating_sub(1)
                    {
                        segments.len() - 1
                    } else {
                        0
                    };
                    let track_w = bar_w.saturating_sub(gap_cells);
                    let weights: Vec<f64> = segments.iter().map(|s| f64::from(s.weight)).collect();
                    let counts = bars::parts(&weights, track_w);
                    let mut drawn = 0;
                    for (idx, (seg, count)) in segments.iter().zip(counts).enumerate() {
                        if idx > 0 && gap_cells > 0 {
                            line = line.plain(" ");
                            drawn += 1;
                        }
                        if count > 0 {
                            let ch = glyphs.furrow(seg.status.plow);
                            line = line.push(seg.status.tone(), ch.to_string().repeat(count));
                            drawn += count;
                        }
                    }
                    if drawn < bar_w {
                        line = line.push(
                            Tone::Faint,
                            glyphs.bar_empty().to_string().repeat(bar_w - drawn),
                        );
                    }
                }
            }
        }
    }

    if let Some(lbl) = label {
        if bar_w > 0 {
            line = line.plain("  ");
        }
        line = line.plain(lbl);
    }

    if line.spans().is_empty() {
        Vec::new()
    } else {
        vec![fit_line_to_width(&line, room, glyphs)]
    }
}

fn lower_sparkline(
    values: &[f64],
    tone: Tone,
    label: Option<&str>,
    cells: Option<usize>,
    room: usize,
    glyphs: Glyphs,
) -> Vec<Line> {
    let label = label.filter(|s| !s.is_empty());
    if values.is_empty() && label.is_none() {
        return Vec::new();
    }
    let spark_w = match (cells, label) {
        (Some(c), _) => c.min(room),
        (None, Some(lbl)) => room
            .saturating_sub(cell_width(lbl).saturating_add(2))
            .min(bars::BAR_WIDTH),
        (None, None) => bars::BAR_WIDTH.min(room),
    };

    let mut line = Line::new();
    if spark_w > 0 && !values.is_empty() {
        let raw = bars::sparkline(values, spark_w, glyphs);
        let clipped = fit_str_to_width(&raw, spark_w);
        line = line.push(tone, clipped);
    }
    if let Some(lbl) = label {
        if !line.spans().is_empty() {
            line = line.plain("  ");
        }
        line = line.push(Tone::Muted, lbl);
    }

    if line.spans().is_empty() {
        Vec::new()
    } else {
        vec![fit_line_to_width(&line, room, glyphs)]
    }
}

fn lower_tree(roots: &[TreeNode], room: usize, glyphs: Glyphs) -> Vec<Line> {
    let mut out = Vec::new();
    for root in roots {
        let mut row = Line::new().then(root.label.clone());
        if let Some(ann) = &root.annotation {
            row = row.plain(" ").then(ann.clone());
        }
        out.push(fit_line_to_width(&row, room, glyphs));
        let mut prefix_parts: Vec<String> = Vec::new();
        lower_tree_children(&root.children, &mut prefix_parts, room, glyphs, &mut out);
    }
    out
}

fn lower_tree_children(
    children: &[TreeNode],
    prefix_parts: &mut Vec<String>,
    room: usize,
    glyphs: Glyphs,
    out: &mut Vec<Line>,
) {
    let len = children.len();
    for (idx, child) in children.iter().enumerate() {
        let is_last = idx + 1 == len;
        let mut row = Line::new();
        for part in prefix_parts.iter() {
            row = row.push(Tone::Faint, part.as_str());
        }
        row = row
            .push(Tone::Faint, format!("{} ", glyphs.branch(is_last)))
            .then(child.label.clone());
        if let Some(ann) = &child.annotation {
            row = row.plain(" ").then(ann.clone());
        }
        out.push(fit_line_to_width(&row, room, glyphs));

        if !child.children.is_empty() {
            let cont = if is_last {
                "   ".to_string()
            } else {
                format!("{}  ", glyphs.gutter())
            };
            prefix_parts.push(cont);
            lower_tree_children(&child.children, prefix_parts, room, glyphs, out);
            prefix_parts.pop();
        }
    }
}

fn lower_vstack(
    children: &[Element],
    gap: u16,
    align: Align,
    look: &Look,
    width: Width,
) -> Vec<Line> {
    let room = width.cells();
    let mut rendered_groups: Vec<Vec<Line>> = Vec::new();
    for child in children {
        let lines = lower_element(child, look, width);
        if !lines.is_empty() {
            rendered_groups.push(lines);
        }
    }
    if rendered_groups.is_empty() {
        return Vec::new();
    }

    let gap_rows = gap as usize;
    let mut out = Vec::new();
    for (idx, group) in rendered_groups.into_iter().enumerate() {
        if idx > 0 {
            for _ in 0..gap_rows {
                out.push(Line::new());
            }
        }
        for line in group {
            if line.spans().is_empty() && line.fill().is_none() {
                out.push(line);
            } else {
                out.push(align_line(&line, room, align, look.glyphs));
            }
        }
    }
    out
}

enum HSlot {
    Flex,
    FixedSpacer(usize),
    Content { nat_w: usize, index: usize },
}

fn lower_hstack(
    children: &[Element],
    gap: u16,
    align: Align,
    look: &Look,
    room: usize,
) -> Vec<Line> {
    let mut slots: Vec<HSlot> = Vec::new();
    let mut active_indices: Vec<usize> = Vec::new();

    for (idx, child) in children.iter().enumerate() {
        match child {
            Element::Empty => {}
            Element::Spacer { size: Some(0) } => {}
            Element::Spacer { size: None } => slots.push(HSlot::Flex),
            Element::Spacer { size: Some(s) } => slots.push(HSlot::FixedSpacer(*s)),
            _ => {
                let probe = lower_element(child, look, Width::exact(room));
                if probe.is_empty() {
                    continue;
                }
                let nat_w = probe
                    .iter()
                    .map(|l| cell_width(&l.text()))
                    .max()
                    .unwrap_or(0);
                active_indices.push(idx);
                slots.push(HSlot::Content { nat_w, index: idx });
            }
        }
    }

    if slots.is_empty() {
        return Vec::new();
    }

    let n = slots.len();
    let gap_w = gap as usize;
    let total_gap = n.saturating_sub(1).saturating_mul(gap_w);
    let usable = room.saturating_sub(total_gap);

    let mut widths = vec![0usize; n];
    let mut flex_indices = Vec::new();
    let mut non_flex_wants = vec![0usize; n];

    for (i, slot) in slots.iter().enumerate() {
        match *slot {
            HSlot::Flex => flex_indices.push(i),
            HSlot::FixedSpacer(s) => non_flex_wants[i] = s.min(usable),
            HSlot::Content { nat_w, .. } => non_flex_wants[i] = nat_w,
        }
    }

    let non_flex_total: usize = non_flex_wants.iter().sum();
    if non_flex_total <= usable {
        widths.copy_from_slice(&non_flex_wants);
        if !flex_indices.is_empty() {
            let extra = usable - non_flex_total;
            let each = extra / flex_indices.len();
            let rem = extra % flex_indices.len();
            for (k, &slot_idx) in flex_indices.iter().enumerate() {
                widths[slot_idx] = each + usize::from(k < rem);
            }
        }
    } else {
        // Water-fill allocation preserves small badges/labels when shrinking wide siblings.
        let mut remaining = usable;
        while remaining > 0 {
            let needy: Vec<usize> = (0..n).filter(|&i| widths[i] < non_flex_wants[i]).collect();
            if needy.is_empty() {
                break;
            }
            let step = (remaining / needy.len()).max(1);
            let mut progressed = false;
            for i in needy {
                if remaining == 0 {
                    break;
                }
                let grant = (non_flex_wants[i] - widths[i]).min(step).min(remaining);
                if grant > 0 {
                    widths[i] += grant;
                    remaining -= grant;
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
        }
    }

    let mut columns: Vec<(usize, Vec<Line>)> = Vec::with_capacity(n);
    for (i, slot) in slots.iter().enumerate() {
        let col_w = widths[i];
        let col_lines = match *slot {
            HSlot::Flex | HSlot::FixedSpacer(_) => Vec::new(),
            HSlot::Content { index, .. } => {
                if col_w == 0 {
                    Vec::new()
                } else if let Some(child) = children.get(index) {
                    lower_element(child, look, Width::exact(col_w))
                } else {
                    Vec::new()
                }
            }
        };
        columns.push((col_w, col_lines));
    }

    join_columns(&columns, gap_w, align, None, room, look.glyphs)
}

fn lower_grid(
    columns: usize,
    children: &[Element],
    row_gap: u16,
    col_gap: u16,
    align: Align,
    look: &Look,
    room: usize,
) -> Vec<Line> {
    if children.is_empty() {
        return Vec::new();
    }
    let cols = columns.max(1);
    let cgap = col_gap as usize;
    let total_gap = cols.saturating_sub(1).saturating_mul(cgap);
    let usable = room.saturating_sub(total_gap);
    let base = usable / cols;
    let rem = usable % cols;
    let col_widths: Vec<usize> = (0..cols).map(|c| base + usize::from(c < rem)).collect();

    let rgap = row_gap as usize;
    let mut out = Vec::new();
    for (row_idx, chunk) in children.chunks(cols).enumerate() {
        if row_idx > 0 {
            for _ in 0..rgap {
                out.push(Line::new());
            }
        }
        let mut row_cols: Vec<(usize, Vec<Line>)> = Vec::with_capacity(chunk.len());
        for (c, child) in chunk.iter().enumerate() {
            let cw = col_widths.get(c).copied().unwrap_or(0);
            let lines = if cw == 0 {
                Vec::new()
            } else {
                lower_element(child, look, Width::exact(cw))
            };
            row_cols.push((cw, lines));
        }
        out.extend(join_columns(
            &row_cols,
            cgap,
            align,
            None,
            room,
            look.glyphs,
        ));
    }
    out
}

fn lower_split(
    left: &Element,
    right: &Element,
    ratio: SplitRatio,
    gap: u16,
    rule: bool,
    look: &Look,
    room: usize,
) -> Vec<Line> {
    let gap_w = gap as usize;
    let sep = if rule {
        let raw = format!(
            "{}{}{}",
            " ".repeat(gap_w),
            look.glyphs.gutter(),
            " ".repeat(gap_w)
        );
        if cell_width(&raw) <= room {
            Line::new().push(Tone::Faint, raw)
        } else {
            Line::new().push(Tone::Faint, look.glyphs.gutter().to_string())
        }
    } else {
        Line::new().plain(" ".repeat(gap_w.min(room)))
    };

    let sep_w = cell_width(&sep.text());
    let usable = room.saturating_sub(sep_w);
    let (left_w, right_w) = match ratio {
        SplitRatio::Ratio(l, r) => {
            let total = u32::from(l) + u32::from(r);
            if total == 0 {
                let lw = usable / 2;
                (lw, usable - lw)
            } else {
                let lw = ((usable as u64 * u64::from(l)) / u64::from(total)) as usize;
                (lw, usable - lw)
            }
        }
        SplitRatio::FixedLeft(w) => {
            let lw = w.min(usable);
            (lw, usable - lw)
        }
        SplitRatio::FixedRight(w) => {
            let rw = w.min(usable);
            (usable - rw, rw)
        }
    };

    let left_lines = if left_w == 0 {
        Vec::new()
    } else {
        lower_element(left, look, Width::exact(left_w))
    };
    let right_lines = if right_w == 0 {
        Vec::new()
    } else {
        lower_element(right, look, Width::exact(right_w))
    };

    let columns = [(left_w, left_lines), (right_w, right_lines)];
    join_columns(&columns, sep_w, Align::Start, Some(&sep), room, look.glyphs)
}

fn lower_panel(
    title: Option<&str>,
    subtitle: Option<&str>,
    style: PanelStyle,
    child: &Element,
    look: &Look,
    width: Width,
) -> Vec<Line> {
    let room = width.cells();
    let glyphs = look.glyphs;
    let title = title.filter(|s| !s.is_empty());
    let subtitle = subtitle.filter(|s| !s.is_empty());

    match style.border {
        PanelBorder::None => {
            let pad_x = (style.padding as usize).min(room.saturating_sub(1) / 2);
            let inner_w = room.saturating_sub(pad_x * 2);
            let mut inner_lines = Vec::new();
            if let Some(t) = title {
                inner_lines.push(Line::new().push(Tone::Strong, t));
            }
            if let Some(s) = subtitle {
                inner_lines.push(Line::new().push(Tone::Muted, s));
            }
            if inner_w > 0 {
                inner_lines.extend(lower_element(child, look, Width::exact(inner_w)));
            }
            inner_lines
                .into_iter()
                .map(|l| {
                    let fitted = fit_line_to_width(&l, inner_w, glyphs);
                    let w = cell_width(&fitted.text());
                    let effective_fill = fitted.fill().or(style.fill);
                    let mut row = Line::new();
                    if pad_x > 0 {
                        row = push_spaces_with_fill(row, pad_x, style.fill);
                    }
                    row = row.then(materialize_with_fill(&fitted, effective_fill));
                    if style.fill.is_some() {
                        let right_pad = inner_w.saturating_sub(w) + pad_x;
                        if right_pad > 0 {
                            row = push_spaces_with_fill(row, right_pad, style.fill);
                        }
                    }
                    fit_line_to_width(&row, room, glyphs)
                })
                .collect()
        }
        PanelBorder::Square | PanelBorder::Rounded => {
            if room < 4 {
                return lower_element(child, look, width);
            }
            let corners = match (glyphs, style.border) {
                (Glyphs::Unicode, PanelBorder::Rounded) => glyphs.corners(Shape::Round),
                _ => glyphs.corners(Shape::Box),
            };
            let [tl, tr, bl, br] = corners;
            let h = glyphs.joint(false, false, true, true, Stroke::Open);
            let v = glyphs.gutter();
            let b_tone = style.border_tone.unwrap_or(Tone::Muted);
            let pad_x = (style.padding as usize).min(room.saturating_sub(3) / 2);
            let inner_w = room - 2 - pad_x * 2;

            let mut out = Vec::new();
            let top = if let Some(t) = title.filter(|_| room >= 6) {
                let max_t = room.saturating_sub(5).max(1);
                let t_line = fit_line_to_width(&Line::new().push(Tone::Strong, t), max_t, glyphs);
                let tw = cell_width(&t_line.text());
                let right_h = room.saturating_sub(5 + tw);
                Line::new()
                    .push(b_tone, format!("{tl}{h} "))
                    .then(t_line)
                    .push(b_tone, format!(" {}{tr}", h.to_string().repeat(right_h)))
            } else {
                Line::new().push(
                    b_tone,
                    format!("{tl}{}{tr}", h.to_string().repeat(room - 2)),
                )
            };
            out.push(fit_line_to_width(&top, room, glyphs));

            let mut inner_lines = Vec::new();
            if room < 6
                && let Some(t) = title
            {
                inner_lines.push(Line::new().push(Tone::Strong, t));
            }
            if let Some(s) = subtitle {
                inner_lines.push(Line::new().push(Tone::Muted, s));
            }
            inner_lines.extend(lower_element(child, look, Width::exact(inner_w)));

            for l in inner_lines {
                let fitted = fit_line_to_width(&l, inner_w, glyphs);
                let w = cell_width(&fitted.text());
                let effective_fill = fitted.fill().or(style.fill);
                let mut row = Line::new().push(b_tone, v.to_string());
                if pad_x > 0 {
                    row = push_spaces_with_fill(row, pad_x, style.fill);
                }
                row = row.then(materialize_with_fill(&fitted, effective_fill));
                let right_pad = inner_w.saturating_sub(w) + pad_x;
                if right_pad > 0 {
                    row = push_spaces_with_fill(row, right_pad, style.fill);
                }
                row = row.push(b_tone, v.to_string());
                out.push(fit_line_to_width(&row, room, glyphs));
            }

            let bottom = Line::new().push(
                b_tone,
                format!("{bl}{}{br}", h.to_string().repeat(room - 2)),
            );
            out.push(fit_line_to_width(&bottom, room, glyphs));
            out
        }
        PanelBorder::AccentEdge => {
            if room < 2 {
                return lower_element(child, look, width);
            }
            let edge = glyphs.decision_edge();
            let edge_tone = style.border_tone.unwrap_or(Tone::NeedsYou);
            let pad_x = (style.padding as usize).min(room.saturating_sub(2));
            let prefix_w = 1 + pad_x;
            let inner_w = room.saturating_sub(prefix_w);

            let mut inner_lines = Vec::new();
            if let Some(t) = title {
                inner_lines.push(Line::new().push(Tone::Strong, t));
            }
            if let Some(s) = subtitle {
                inner_lines.push(Line::new().push(Tone::Muted, s));
            }
            if inner_w > 0 {
                inner_lines.extend(lower_element(child, look, Width::exact(inner_w)));
            }

            inner_lines
                .into_iter()
                .map(|l| {
                    let fitted = fit_line_to_width(&l, inner_w, glyphs);
                    let w = cell_width(&fitted.text());
                    let effective_fill = fitted.fill().or(style.fill);
                    let mut row = Line::new().push(edge_tone, edge.to_string());
                    row = push_spaces_with_fill(row, pad_x, style.fill);
                    row = row.then(materialize_with_fill(&fitted, effective_fill));
                    let right_pad = inner_w.saturating_sub(w);
                    if right_pad > 0 && style.fill.is_some() {
                        row = push_spaces_with_fill(row, right_pad, style.fill);
                    }
                    fit_line_to_width(&row, room, glyphs)
                })
                .collect()
        }
    }
}

/// Joins columns side-by-side without leaking any column's `Line::fill` into gaps or neighbors.
fn join_columns(
    columns: &[(usize, Vec<Line>)],
    gap_w: usize,
    align: Align,
    custom_sep: Option<&Line>,
    room: usize,
    glyphs: Glyphs,
) -> Vec<Line> {
    let max_rows = columns
        .iter()
        .map(|(_, lines)| lines.len())
        .max()
        .unwrap_or(0);
    if max_rows == 0 {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(max_rows);
    for r in 0..max_rows {
        let mut row_line = Line::new();
        for (col_idx, (col_w, col_lines)) in columns.iter().enumerate() {
            if col_idx > 0 && gap_w > 0 {
                if let Some(sep) = custom_sep {
                    row_line = row_line.then(sep.clone());
                } else {
                    row_line = row_line.plain(" ".repeat(gap_w));
                }
            }
            let h = col_lines.len();
            let top_pad = match align {
                Align::Start => 0,
                Align::Center => max_rows.saturating_sub(h) / 2,
                Align::End => max_rows.saturating_sub(h),
            };
            let cell_line = if r >= top_pad && r - top_pad < h {
                col_lines.get(r - top_pad).cloned().unwrap_or_default()
            } else {
                Line::new()
            };
            let padded = materialize_and_pad(&cell_line, *col_w, glyphs);
            row_line = row_line.then(padded);
        }
        out.push(fit_line_to_width(&row_line, room, glyphs));
    }
    out
}

/// Fits `line` to at most `max_cells` display width, never exceeding `max_cells` even for tiny
/// widths (`1` or `2` cells in ASCII where `ellipsis` is `"..."`).
fn fit_line_to_width(line: &Line, max_cells: usize, glyphs: Glyphs) -> Line {
    if max_cells == 0 {
        return Line::new();
    }
    let text = line.text();
    if cell_width(&text) <= max_cells {
        return line.clone();
    }
    if max_cells >= cell_width(glyphs.ellipsis()) {
        let cut = line.cut(max_cells, glyphs);
        if cell_width(&cut.text()) <= max_cells {
            return cut;
        }
    }
    // Slice cluster-by-cluster across the plain text when `max_cells` is smaller than the ellipsis
    // or when a trailing wide glyph could overflow.
    let mut keep_bytes = 0usize;
    let mut used = 0usize;
    for cluster in clusters(&text) {
        let cw = cell_width(cluster);
        if used + cw > max_cells {
            break;
        }
        used += cw;
        keep_bytes += cluster.len();
    }
    line.slice(0..keep_bytes)
}

fn fit_str_to_width(text: &str, max_cells: usize) -> String {
    if max_cells == 0 {
        return String::new();
    }
    if cell_width(text) <= max_cells {
        return text.to_string();
    }
    let mut out = String::new();
    let mut used = 0usize;
    for cluster in clusters(text) {
        let cw = cell_width(cluster);
        if used + cw > max_cells {
            break;
        }
        used += cw;
        out.push_str(cluster);
    }
    out
}

/// Materializes `line`'s `fill` (if any) onto its spans and pads with spaces up to `target_width`,
/// returning a `Line` whose own `fill()` is `None` so `Line::then` never leaks fills.
fn materialize_and_pad(line: &Line, target_width: usize, glyphs: Glyphs) -> Line {
    let fitted = fit_line_to_width(line, target_width, glyphs);
    let line_fill = fitted.fill();
    let mut out = Line::new().then(fitted);
    let cur = cell_width(&out.text());
    if cur < target_width {
        out = push_spaces_with_fill(out, target_width - cur, line_fill);
    }
    out
}

fn materialize_with_fill(line: &Line, fill: Option<Fill>) -> Line {
    let mut base = line.clone();
    if let Some(f) = fill
        && base.fill().is_none()
    {
        base = base.filled(f);
    }
    Line::new().then(base)
}

fn push_spaces_with_fill(line: Line, count: usize, fill: Option<Fill>) -> Line {
    if count == 0 {
        return line;
    }
    let spaces = " ".repeat(count);
    match fill {
        Some(f) => line.push_filled(Tone::Plain, f, spaces),
        None => line.plain(spaces),
    }
}

fn align_line(line: &Line, room: usize, align: Align, glyphs: Glyphs) -> Line {
    let fitted = fit_line_to_width(line, room, glyphs);
    let w = cell_width(&fitted.text());
    if w >= room || align == Align::Start {
        return fitted;
    }
    let pad = match align {
        Align::Start => 0,
        Align::Center => (room - w) / 2,
        Align::End => room - w,
    };
    if pad == 0 {
        return fitted;
    }
    let prefix = match fitted.fill() {
        Some(f) => Line::new()
            .push_filled(Tone::Plain, f, " ".repeat(pad))
            .filled(f),
        None => Line::new().plain(" ".repeat(pad)),
    };
    prefix.then(fitted)
}
