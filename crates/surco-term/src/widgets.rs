//! Terminal widget measurement and painting for leaf, control, and data
//! [`Node`](surco_core::v1::Node) variants.

use surco_core::v1::{
    BadgeVariant, ButtonVariant, ChartHeight, ChartKind, ChartSpec, CheckState, CodeLine,
    CodeLineRole, ColumnAlign, DiffMark, FlowChosen, FlowSpec, IconKind, InputKind, ListItem,
    MenuEntry, Node, NodeId, ProgressKind, RichText, SelectMode, SelectOption, SkeletonShape,
    SortDirection, TableColumn, TableRow, TextFill, TextSelection, ToggleKind, TreeNode,
    VirtualWindow, WrapMode,
};
use surco_tokens::v2::Tone;
use unicode_segmentation::UnicodeSegmentation;

use crate::color::{CellBg, CellStyle};
use crate::glyph::{
    GlyphSet, display_width, grapheme_width, icon_glyph, sanitize_inline_text, truncate_graphemes,
    wrap_graphemes,
};
use crate::grid::{CellGrid, Rect};
use crate::layout::{CaretState, PaintCtx};

/// Resolves `(total_rows, local_skip, global_offset)` for a materialized slice
/// backed by an optional [`VirtualWindow`].
pub(crate) fn resolve_virtual_window(
    vw: Option<VirtualWindow>,
    slice_len: usize,
    visible: usize,
    requested_scroll: usize,
) -> (usize, usize, usize) {
    let base = vw.map_or(0, |w| w.offset);
    let total = vw.map_or(slice_len, |w| {
        w.total_rows.max(base.saturating_add(slice_len))
    });
    let local_skip = requested_scroll
        .saturating_sub(base)
        .min(slice_len.saturating_sub(visible));
    let global_offset = base.saturating_add(local_skip);
    (total, local_skip, global_offset)
}

/// Extracts a compact single-line plain preview from an arbitrary [`Node`]
/// (used for `DataTable` rich cells, `Button` labels, `Card` titles, and `Tabs`).
pub(crate) fn flatten_node_inline(node: &Node, glyphs: GlyphSet) -> String {
    match node {
        Node::Empty | Node::Spacer => String::new(),
        Node::Text { content, .. } => sanitize_inline_text(&content.plain_text()),
        Node::Heading {
            title, subtitle, ..
        } => {
            let t = flatten_node_inline(title, glyphs);
            match subtitle {
                Some(sub) => {
                    let s = flatten_node_inline(sub, glyphs);
                    if s.is_empty() {
                        t
                    } else {
                        format!("{t} {} {s}", glyphs.em_dash())
                    }
                }
                None => t,
            }
        }
        Node::Icon { icon, label, .. } => {
            let g = icon_glyph(*icon, glyphs);
            match label {
                Some(l) if !l.is_empty() => format!("{g} {}", sanitize_inline_text(l)),
                _ => g.to_string(),
            }
        }
        Node::Badge {
            icon, dot, label, ..
        } => {
            let mut parts = Vec::new();
            if *dot {
                parts.push(glyphs.bullet().to_string());
            }
            if let Some(ic) = icon {
                parts.push(icon_glyph(*ic, glyphs).to_string());
            }
            let clean = sanitize_inline_text(label);
            if !clean.is_empty() {
                parts.push(clean);
            }
            format!("[{}]", parts.join(" "))
        }
        Node::Button {
            label,
            icon,
            loading,
            ..
        } => {
            let mut out = String::new();
            if *loading {
                out.push_str(glyphs.ellipsis());
                out.push(' ');
            } else if let Some(ic) = icon {
                out.push_str(icon_glyph(*ic, glyphs));
                out.push(' ');
            }
            out.push_str(&flatten_node_inline(label, glyphs));
            out
        }
        Node::Toggle {
            kind, state, label, ..
        } => {
            let mark = match kind {
                ToggleKind::Checkbox => glyphs.checkbox(match state {
                    CheckState::Checked => Some(true),
                    CheckState::Unchecked => Some(false),
                    CheckState::Indeterminate => None,
                }),
                ToggleKind::Switch => glyphs.switch(state.is_checked()),
            };
            format!("{mark} {}", flatten_node_inline(label, glyphs))
        }
        Node::Progress { kind } => match kind {
            ProgressKind::Bar { value, label, .. } => match value {
                Some(v) if v.is_finite() => {
                    let pct = (v.clamp(0.0, 1.0) * 100.0).round() as u32;
                    if label.is_empty() {
                        format!("{pct}%")
                    } else {
                        format!("{} {pct}%", sanitize_inline_text(label))
                    }
                }
                _ => {
                    if label.is_empty() {
                        glyphs.ellipsis().to_string()
                    } else {
                        sanitize_inline_text(label)
                    }
                }
            },
            ProgressKind::Segmented {
                label,
                denominator,
                segments,
                ..
            } => {
                let sum: u64 = segments
                    .iter()
                    .fold(0u64, |acc, s| acc.saturating_add(s.count));
                format!("{} {sum}/{denominator}", sanitize_inline_text(label))
            }
            ProgressKind::Spinner { label, .. } => {
                format!("{} {}", glyphs.ellipsis(), sanitize_inline_text(label))
            }
            ProgressKind::Skeleton { .. } => String::from("---"),
        },
        Node::Stack { children, .. } => children
            .iter()
            .map(|c| flatten_node_inline(&c.node, glyphs))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        Node::Frame { child, .. }
        | Node::ScrollArea { child, .. }
        | Node::AtDepth { child, .. } => flatten_node_inline(child, glyphs),
        Node::Memo { child, .. } => flatten_node_inline(child, glyphs),
        Node::Card { header, body, .. } => header
            .as_deref()
            .map(|h| flatten_node_inline(h, glyphs))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| flatten_node_inline(body, glyphs)),
        Node::TextInput {
            kind,
            value,
            placeholder,
            ..
        } => {
            if value.is_empty() {
                sanitize_inline_text(placeholder)
            } else if matches!(kind, InputKind::Password) {
                mask_password(value, glyphs)
            } else {
                sanitize_inline_text(value)
            }
        }
        Node::Select {
            options,
            selected,
            placeholder,
            ..
        } => selected_display_text(options, selected, placeholder.as_deref()),
        Node::Divider { label, .. } => label
            .as_deref()
            .map(|l| flatten_node_inline(l, glyphs))
            .unwrap_or_default(),
        Node::Disclosure { summary, .. } => flatten_node_inline(summary, glyphs),
        Node::Tabs { active, .. } => sanitize_inline_text(active),
        Node::Callout { title, body, .. } => title
            .as_deref()
            .map(|t| flatten_node_inline(t, glyphs))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| flatten_node_inline(body, glyphs)),
        Node::Grid { items, .. } => items
            .iter()
            .map(|i| flatten_node_inline(&i.node, glyphs))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        Node::Split { primary, .. } => flatten_node_inline(primary, glyphs),
        Node::Menu { label, .. }
        | Node::DataTable { label, .. }
        | Node::List { label, .. }
        | Node::Tree { label, .. } => sanitize_inline_text(label),
        Node::CodeBlock { title, lines, .. } => title
            .as_deref()
            .map(sanitize_inline_text)
            .unwrap_or_else(|| format!("{} lines", lines.len())),
        Node::Chart(spec) => spec
            .title
            .as_deref()
            .map(sanitize_inline_text)
            .unwrap_or_else(|| String::from("Chart")),
        Node::FlowCanvas(spec) => format!("Flow ({} nodes)", spec.nodes.len()),
    }
}

pub(crate) fn mask_password(value: &str, glyphs: GlyphSet) -> String {
    let count = value.graphemes(true).count();
    glyphs.password_dot().repeat(count)
}

fn selected_display_text(
    options: &[SelectOption],
    selected: &[String],
    placeholder: Option<&str>,
) -> String {
    if selected.is_empty() {
        return placeholder.map(sanitize_inline_text).unwrap_or_default();
    }
    let labels: Vec<String> = selected
        .iter()
        .map(|val| {
            options.iter().find(|o| o.value == *val).map_or_else(
                || sanitize_inline_text(val),
                |o| sanitize_inline_text(&o.label),
            )
        })
        .collect();
    labels.join(", ")
}

fn run_cell_style(run: &surco_core::v1::TextRun, base_style: CellStyle) -> CellStyle {
    let mut style = base_style;
    if run.tone != Tone::Default || style.tone.is_none() {
        style.tone = Some(run.tone);
    }
    if let Some(syn) = run.syntax {
        style.syntax = Some(syn);
    }
    if let Some(bg) = run.bg {
        style.bg = Some(text_fill_to_cell_bg(bg));
    } else if let Some(dm) = run.diff_mark {
        style.bg = Some(match dm {
            DiffMark::Added => CellBg::DiffAddedEmphasis,
            DiffMark::Removed => CellBg::DiffRemovedEmphasis,
        });
    }
    if run.strong {
        style.bold = true;
    }
    if run.emphasis {
        style.italic = true;
    }
    if run.link.is_some() {
        style.underline = true;
    }
    if run.strikethrough {
        style.strikethrough = true;
    }
    style
}

/// Paints a [`RichText`] single line clipped to `max_cols`, returning columns painted.
///
/// Stops immediately if a run clips early (e.g. a wide grapheme cannot fit in
/// 1 remaining column) so later runs are never spliced after a dropped grapheme.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_rich_line(
    grid: &mut CellGrid,
    x: u16,
    y: u16,
    max_cols: u16,
    content: &RichText,
    base_style: CellStyle,
    truncate: bool,
    glyphs: GlyphSet,
) -> u16 {
    if max_cols == 0 || y >= grid.height() || x >= grid.width() {
        return 0;
    }
    let total_w: usize = content.runs.iter().map(|r| display_width(&r.text)).sum();
    let max_u = usize::from(max_cols);
    let ellipsis = glyphs.ellipsis();
    let ellipsis_w = display_width(ellipsis);
    let need_ellipsis = truncate && total_w > max_u && max_u > ellipsis_w;
    let budget = if need_ellipsis {
        max_cols.saturating_sub(ellipsis_w as u16)
    } else {
        max_cols
    };

    let mut col = x;
    let limit = x.saturating_add(budget);
    for run in &content.runs {
        if col >= limit {
            break;
        }
        let style = run_cell_style(run, base_style);
        let run_w = display_width(&run.text);
        let rem = limit.saturating_sub(col);
        let written = grid.write_str(col, y, rem, &run.text, style, run.link.as_ref());
        col = col.saturating_add(written);
        if usize::from(written) < run_w {
            break;
        }
    }
    if need_ellipsis && col < x.saturating_add(max_cols) {
        let rem = x.saturating_add(max_cols).saturating_sub(col);
        let written = grid.write_str(col, y, rem, ellipsis, base_style, None);
        col = col.saturating_add(written);
    }
    col.saturating_sub(x)
}

fn text_fill_to_cell_bg(fill: TextFill) -> CellBg {
    match fill {
        TextFill::Selected => CellBg::ControlSelected,
        TextFill::Subtle => CellBg::SurfaceSubtle,
        TextFill::Tone(t) => CellBg::ToneBg(t),
        TextFill::DiffAdded => CellBg::DiffAddedEmphasis,
        TextFill::DiffRemoved => CellBg::DiffRemovedEmphasis,
    }
}

/// Paints a [`Node::Text`] honoring [`WrapMode`], preserving run styling on single
/// lines and matching word-boundary wrapping with [`wrap_graphemes`].
pub(crate) fn paint_text_node(
    grid: &mut CellGrid,
    rect: Rect,
    content: &RichText,
    wrap: WrapMode,
    base_style: CellStyle,
    glyphs: GlyphSet,
) {
    if rect.is_empty() {
        return;
    }
    match wrap {
        WrapMode::NoWrap => {
            let _ = paint_rich_line(
                grid, rect.x, rect.y, rect.width, content, base_style, false, glyphs,
            );
        }
        WrapMode::Truncate => {
            let _ = paint_rich_line(
                grid, rect.x, rect.y, rect.width, content, base_style, true, glyphs,
            );
        }
        WrapMode::Wrap => {
            let plain = content.plain_text();
            if display_width(&plain) <= usize::from(rect.width) && !plain.contains('\n') {
                let _ = paint_rich_line(
                    grid, rect.x, rect.y, rect.width, content, base_style, false, glyphs,
                );
                return;
            }
            paint_wrapped_rich(grid, rect, content, base_style);
        }
    }
}

struct StyledAtom {
    glyph: String,
    width: usize,
    style: CellStyle,
    link: Option<surco_core::v1::Link>,
}

/// Word-boundary styled wrapping aligned strictly with [`wrap_graphemes`].
fn paint_wrapped_rich(grid: &mut CellGrid, rect: Rect, content: &RichText, base_style: CellStyle) {
    let max_cols = usize::from(rect.width);
    if max_cols == 0 {
        return;
    }

    // Build paragraph list (split on explicit `\n`), expanding `\t` into 2 space atoms.
    let mut paragraphs: Vec<Vec<StyledAtom>> = vec![Vec::new()];
    for run in &content.runs {
        let style = run_cell_style(run, base_style);
        for (seg_idx, seg) in run.text.split('\n').enumerate() {
            if seg_idx > 0 {
                paragraphs.push(Vec::new());
            }
            let clean = sanitize_inline_text(seg);
            if let Some(para) = paragraphs.last_mut() {
                for g in clean.graphemes(true) {
                    let w = grapheme_width(g);
                    if w == 0 {
                        continue;
                    }
                    para.push(StyledAtom {
                        glyph: g.to_string(),
                        width: w,
                        style,
                        link: run.link.clone(),
                    });
                }
            }
        }
    }

    let mut row = rect.y;
    for para in &paragraphs {
        if row >= rect.bottom() {
            return;
        }
        if para.is_empty() {
            row = row.saturating_add(1);
            continue;
        }

        // Split paragraph atoms on single space atoms, keeping each space atom's
        // original style & link so wrapped rich text preserves bg/link continuity.
        let mut words: Vec<(Option<&StyledAtom>, &[StyledAtom])> = Vec::new();
        let mut start = 0usize;
        let mut pending_space: Option<&StyledAtom> = None;
        for (idx, atom) in para.iter().enumerate() {
            if atom.glyph == " " {
                words.push((pending_space.take(), &para[start..idx]));
                pending_space = Some(atom);
                start = idx + 1;
            }
        }
        words.push((pending_space, &para[start..]));

        let mut cur_w = 0usize;
        for (lead_space, word) in words {
            if row >= rect.bottom() {
                return;
            }
            if word.is_empty() {
                if cur_w > 0 && cur_w < max_cols {
                    let (sp_style, sp_link) =
                        lead_space.map_or((base_style, None), |s| (s.style, s.link.clone()));
                    let _ = grid.put_grapheme(
                        rect.x
                            .saturating_add(cur_w.min(usize::from(u16::MAX)) as u16),
                        row,
                        " ",
                        sp_style,
                        sp_link,
                    );
                    cur_w += 1;
                }
                continue;
            }
            let word_w: usize = word.iter().map(|a| a.width).sum();
            if cur_w == 0 {
                if word_w <= max_cols {
                    write_atoms(grid, rect.x, row, word);
                    cur_w = word_w;
                } else {
                    hard_wrap_atoms(grid, rect, &mut row, &mut cur_w, word);
                }
            } else if cur_w + 1 + word_w <= max_cols {
                let (sp_style, sp_link) =
                    lead_space.map_or((base_style, None), |s| (s.style, s.link.clone()));
                let _ = grid.put_grapheme(
                    rect.x
                        .saturating_add(cur_w.min(usize::from(u16::MAX)) as u16),
                    row,
                    " ",
                    sp_style,
                    sp_link,
                );
                cur_w += 1;
                write_atoms(
                    grid,
                    rect.x
                        .saturating_add(cur_w.min(usize::from(u16::MAX)) as u16),
                    row,
                    word,
                );
                cur_w += word_w;
            } else {
                row = row.saturating_add(1);
                cur_w = 0;
                if row >= rect.bottom() {
                    return;
                }
                if word_w <= max_cols {
                    write_atoms(grid, rect.x, row, word);
                    cur_w = word_w;
                } else {
                    hard_wrap_atoms(grid, rect, &mut row, &mut cur_w, word);
                }
            }
        }
        row = row.saturating_add(1);
    }
}

fn write_atoms(grid: &mut CellGrid, start_x: u16, row: u16, atoms: &[StyledAtom]) {
    let mut x = start_x;
    for atom in atoms {
        let used = grid.put_grapheme(x, row, &atom.glyph, atom.style, atom.link.clone());
        x = x.saturating_add(used);
    }
}

fn hard_wrap_atoms(
    grid: &mut CellGrid,
    rect: Rect,
    row: &mut u16,
    cur_w: &mut usize,
    atoms: &[StyledAtom],
) {
    let max_cols = usize::from(rect.width);
    for atom in atoms {
        if atom.width > max_cols {
            continue;
        }
        if *cur_w + atom.width > max_cols && *cur_w > 0 {
            *row = row.saturating_add(1);
            *cur_w = 0;
            if *row >= rect.bottom() {
                return;
            }
        }
        let used = grid.put_grapheme(
            rect.x
                .saturating_add((*cur_w).min(usize::from(u16::MAX)) as u16),
            *row,
            &atom.glyph,
            atom.style,
            atom.link.clone(),
        );
        *cur_w += usize::from(used);
    }
}

/// Paints a [`Node::Button`] with variant, tone, icon, optional shortcut, and focus cues.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_button(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    id: &NodeId,
    variant: ButtonVariant,
    tone: Tone,
    label: &Node,
    icon: Option<IconKind>,
    shortcut: Option<surco_core::v1::Shortcut>,
    disabled: bool,
    loading: bool,
) {
    if rect.is_empty() {
        return;
    }
    let focused = ctx.is_focused(id);
    if !disabled {
        ctx.register_focusable(id.clone());
    }

    let mut style = CellStyle::plain();
    if disabled {
        style = style.tone(Tone::Muted).dim();
    } else {
        match variant {
            ButtonVariant::Solid => {
                style = style.bg(CellBg::ToneSolid(tone)).inverse_ink().bold();
            }
            ButtonVariant::Soft => {
                style = style.bg(CellBg::ToneBg(tone)).tone(tone).bold();
            }
            ButtonVariant::Outline => {
                style = style.tone(if tone == Tone::Default {
                    Tone::Strong
                } else {
                    tone
                });
            }
            ButtonVariant::Ghost => {
                style = style.tone(tone);
            }
        }
        if focused {
            style = style.focus_border().bold().reverse();
        }
    }

    let mut text = String::new();
    let (l_br, r_br) = if focused {
        ("[ ", " ]")
    } else {
        match variant {
            ButtonVariant::Solid | ButtonVariant::Soft => (" ", " "),
            ButtonVariant::Outline => ("[", "]"),
            ButtonVariant::Ghost => ("", ""),
        }
    };
    text.push_str(l_br);
    if loading {
        text.push_str(ctx.glyphs.ellipsis());
        text.push(' ');
    } else if let Some(ic) = icon {
        text.push_str(icon_glyph(ic, ctx.glyphs));
        text.push(' ');
    }
    text.push_str(&flatten_node_inline(label, ctx.glyphs));
    if let Some(sc) = shortcut {
        text.push(' ');
        text.push('(');
        text.push_str(&sc.format_label(ctx.key_style));
        text.push(')');
    }
    text.push_str(r_br);

    let fitted = truncate_graphemes(&text, usize::from(rect.width), ctx.glyphs.ellipsis());
    let written = ctx
        .grid
        .write_str(rect.x, rect.y, rect.width, &fitted, style, None);
    ctx.register_hit(id.clone(), Rect::new(rect.x, rect.y, written.max(1), 1));
}

struct InputAtom {
    glyph: String,
    width: usize,
    col_start: usize,
    selected: bool,
}

fn build_input_line_atoms(
    line: &str,
    line_byte_offset: usize,
    is_password: bool,
    mask_glyph: &str,
    sel_start: usize,
    sel_end: usize,
    caret_byte_in_line: Option<usize>,
) -> (Vec<InputAtom>, usize) {
    let mut atoms = Vec::new();
    let mut total_cols = 0usize;
    let mut caret_col = 0usize;
    let mut caret_found = caret_byte_in_line.is_none();

    for (rel_idx, raw_g) in line.grapheme_indices(true) {
        if let Some(target_rel) = caret_byte_in_line
            && !caret_found
            && rel_idx >= target_rel
        {
            caret_col = total_cols;
            caret_found = true;
        }
        let abs_start = line_byte_offset + rel_idx;
        let abs_end = abs_start + raw_g.len();
        let is_selected = sel_start < sel_end && abs_start < sel_end && abs_end > sel_start;

        if is_password {
            let w = grapheme_width(mask_glyph).max(1);
            atoms.push(InputAtom {
                glyph: mask_glyph.to_string(),
                width: w,
                col_start: total_cols,
                selected: is_selected,
            });
            total_cols += w;
        } else if raw_g == "\t" {
            // Expand tab into two independent 1-col space cells (never a width-2 `"  "` cell).
            for _ in 0..2 {
                atoms.push(InputAtom {
                    glyph: String::from(" "),
                    width: 1,
                    col_start: total_cols,
                    selected: is_selected,
                });
                total_cols += 1;
            }
        } else {
            let clean = sanitize_inline_text(raw_g);
            for sub_g in clean.graphemes(true) {
                let w = grapheme_width(sub_g);
                if w == 0 {
                    continue;
                }
                atoms.push(InputAtom {
                    glyph: sub_g.to_string(),
                    width: w,
                    col_start: total_cols,
                    selected: is_selected,
                });
                total_cols += w;
            }
        }
    }
    if !caret_found {
        caret_col = total_cols;
    }
    (atoms, caret_col)
}

/// Paints a [`Node::TextInput`] (single-line or [`InputKind::Multiline`]) with
/// password masking, horizontal/vertical viewport scrolling around
/// `selection.head`, visible selection highlight, and exact hardware
/// [`CaretState`] computation when focused and enabled.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_text_input(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    id: &NodeId,
    kind: InputKind,
    value: &str,
    selection: TextSelection,
    placeholder: &str,
    disabled: bool,
    invalid: bool,
) {
    if rect.is_empty() {
        return;
    }
    let focused = ctx.is_focused(id);
    if !disabled {
        ctx.register_focusable(id.clone());
    }
    let is_multiline = matches!(kind, InputKind::Multiline) && rect.height >= 2;
    let field_h = if is_multiline { rect.height } else { 1 };
    let field_rect = Rect::new(rect.x, rect.y, rect.width, field_h);
    ctx.register_hit(id.clone(), field_rect);

    let border_style = if invalid {
        CellStyle::plain().tone(Tone::Danger)
    } else if focused && !disabled {
        CellStyle::plain().focus_border().bold()
    } else if disabled {
        CellStyle::plain().tone(Tone::Muted).dim()
    } else {
        CellStyle::plain().tone(Tone::Muted)
    };
    let field_bg = if disabled {
        CellStyle::plain().tone(Tone::Muted).dim()
    } else {
        CellStyle::plain().bg(CellBg::SurfaceSubtle)
    };

    ctx.grid.fill_rect(field_rect, field_bg);

    let (inner_x, inner_w) = if rect.width >= 4 {
        for dy in 0..field_h {
            let (l, r) = if is_multiline {
                (ctx.glyphs.v_line(), ctx.glyphs.v_line())
            } else {
                ("[", "]")
            };
            let _ = ctx
                .grid
                .put_grapheme(rect.x, rect.y + dy, l, border_style, None);
            let _ = ctx
                .grid
                .put_grapheme(rect.right() - 1, rect.y + dy, r, border_style, None);
        }
        (rect.x + 1, rect.width - 2)
    } else {
        (rect.x, rect.width)
    };

    if value.is_empty() {
        if !placeholder.is_empty() {
            let ph_style = field_bg.tone(Tone::Muted).dim();
            let fitted =
                truncate_graphemes(placeholder, usize::from(inner_w), ctx.glyphs.ellipsis());
            let _ = ctx
                .grid
                .write_str(inner_x, rect.y, inner_w, &fitted, ph_style, None);
        }
        if focused && !disabled && inner_w > 0 {
            ctx.set_caret(CaretState {
                col: inner_x,
                row: rect.y,
                bar: true,
            });
        }
        return;
    }

    let is_password = matches!(kind, InputKind::Password);
    let mask_glyph = ctx.glyphs.password_dot();
    let (sel_start, sel_end) = selection.ordered();
    let clamped_head = clamp_char_boundary(value, selection.head);
    let visible_w = usize::from(inner_w);

    if is_multiline {
        // Split preserving exact line byte offsets so selection & caret row/col stay exact.
        let mut lines: Vec<(usize, &str)> = Vec::new();
        let mut offset = 0usize;
        for part in value.split('\n') {
            lines.push((offset, part));
            offset += part.len() + 1;
        }
        let mut caret_line_idx = lines.len().saturating_sub(1);
        for (li, &(start, text)) in lines.iter().enumerate() {
            if clamped_head >= start && clamped_head <= start + text.len() {
                caret_line_idx = li;
                break;
            }
        }
        let visible_h = usize::from(field_h);
        let scroll_y = if caret_line_idx >= visible_h {
            caret_line_idx - visible_h + 1
        } else {
            0
        };

        for (vis_dy, (li, &(line_start, line_str))) in lines
            .iter()
            .enumerate()
            .skip(scroll_y)
            .take(visible_h)
            .enumerate()
        {
            let is_caret_line = li == caret_line_idx;
            let caret_rel = is_caret_line.then(|| clamped_head.saturating_sub(line_start));
            let (atoms, caret_col) = build_input_line_atoms(
                line_str, line_start, false, mask_glyph, sel_start, sel_end, caret_rel,
            );
            let scroll_x = if is_caret_line && visible_w > 0 && caret_col >= visible_w {
                caret_col - visible_w + 1
            } else {
                0
            };
            let dst_y = rect.y + vis_dy as u16;
            paint_input_atoms(
                ctx.grid,
                inner_x,
                dst_y,
                visible_w,
                scroll_x,
                &atoms,
                field_bg,
                focused && !disabled,
            );
            if is_caret_line && focused && !disabled && visible_w > 0 {
                let rel_caret = caret_col
                    .saturating_sub(scroll_x)
                    .min(visible_w.saturating_sub(1));
                ctx.set_caret(CaretState {
                    col: inner_x.saturating_add(rel_caret as u16),
                    row: dst_y,
                    bar: true,
                });
            }
        }
        return;
    }

    // Single-line input path.
    let (atoms, caret_col) = build_input_line_atoms(
        value,
        0,
        is_password,
        mask_glyph,
        sel_start,
        sel_end,
        Some(clamped_head),
    );
    let scroll_cols = if visible_w > 0 && caret_col >= visible_w {
        caret_col - visible_w + 1
    } else {
        0
    };
    paint_input_atoms(
        ctx.grid,
        inner_x,
        rect.y,
        visible_w,
        scroll_cols,
        &atoms,
        field_bg,
        focused && !disabled,
    );

    if focused && !disabled && visible_w > 0 {
        let rel_caret = caret_col
            .saturating_sub(scroll_cols)
            .min(visible_w.saturating_sub(1));
        ctx.set_caret(CaretState {
            col: inner_x.saturating_add(rel_caret as u16),
            row: rect.y,
            bar: true,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_input_atoms(
    grid: &mut CellGrid,
    inner_x: u16,
    y: u16,
    visible_w: usize,
    scroll_cols: usize,
    atoms: &[InputAtom],
    field_bg: CellStyle,
    highlight_selection: bool,
) {
    for atom in atoms {
        let atom_end = atom.col_start + atom.width;
        if atom_end <= scroll_cols || atom.col_start < scroll_cols {
            continue;
        }
        let rel = atom.col_start - scroll_cols;
        if rel + atom.width > visible_w {
            break;
        }
        let mut cell_style = field_bg.tone(Tone::Strong);
        if atom.selected && highlight_selection {
            cell_style = cell_style.bg(CellBg::ControlSelected).bold();
        }
        let _ = grid.put_grapheme(
            inner_x.saturating_add(rel as u16),
            y,
            &atom.glyph,
            cell_style,
            None,
        );
    }
}

fn clamp_char_boundary(s: &str, idx: usize) -> usize {
    let mut pos = idx.min(s.len());
    while pos > 0 && !s.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

/// Paints a [`Node::Select`] in `Compact`, `Inline`, `List`, or `Searchable` mode.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_select(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    id: &NodeId,
    mode: SelectMode,
    options: &[SelectOption],
    selected: &[String],
    placeholder: Option<&str>,
    filter: Option<&str>,
    disabled: bool,
    invalid: bool,
) {
    if rect.is_empty() {
        return;
    }
    let focused = ctx.is_focused(id);
    if !disabled {
        ctx.register_focusable(id.clone());
    }
    let hit_h = match mode {
        SelectMode::Compact | SelectMode::Inline => 1,
        SelectMode::List => (options.len().clamp(1, usize::from(u16::MAX)) as u16).min(rect.height),
        SelectMode::Searchable => {
            (options.len().saturating_add(1).min(usize::from(u16::MAX)) as u16).min(rect.height)
        }
    };
    ctx.register_hit(id.clone(), Rect::new(rect.x, rect.y, rect.width, hit_h));

    let base = if disabled {
        CellStyle::plain().tone(Tone::Muted).dim()
    } else if invalid {
        CellStyle::plain().tone(Tone::Danger)
    } else if focused {
        CellStyle::plain().focus_border().bold()
    } else {
        CellStyle::plain().tone(Tone::Default)
    };

    match mode {
        SelectMode::Compact => {
            let text = selected_display_text(options, selected, placeholder);
            let arrow = ctx.glyphs.disclosure_open();
            let trigger = format!("[ {text} {arrow} ]");
            let fitted =
                truncate_graphemes(&trigger, usize::from(rect.width), ctx.glyphs.ellipsis());
            let style = if focused && !disabled {
                base.bg(CellBg::ControlHighlight)
            } else {
                base.bg(CellBg::SurfaceSubtle)
            };
            let _ = ctx
                .grid
                .write_str(rect.x, rect.y, rect.width, &fitted, style, None);
        }
        SelectMode::Inline => {
            let mut col = rect.x;
            for opt in options {
                if col >= rect.right() {
                    break;
                }
                let is_sel = selected.iter().any(|v| v == &opt.value);
                let chip = format!(
                    "{}{}{}",
                    if is_sel { "[" } else { " " },
                    sanitize_inline_text(&opt.label),
                    if is_sel { "]" } else { " " }
                );
                let style = if is_sel {
                    CellStyle::plain()
                        .bg(CellBg::ControlSelected)
                        .tone(Tone::Strong)
                        .bold()
                } else {
                    base.tone(Tone::Muted)
                };
                let rem = rect.right().saturating_sub(col);
                let w = ctx.grid.write_str(col, rect.y, rem, &chip, style, None);
                col = col.saturating_add(w).saturating_add(1);
            }
        }
        SelectMode::List | SelectMode::Searchable => {
            let mut row = rect.y;
            if matches!(mode, SelectMode::Searchable) && row < rect.bottom() {
                let q = filter.map(sanitize_inline_text).unwrap_or_default();
                let line = format!("/ {q}");
                let _ = ctx.grid.write_str(
                    rect.x,
                    row,
                    rect.width,
                    &line,
                    base.bg(CellBg::SurfaceSubtle),
                    None,
                );
                row = row.saturating_add(1);
            }
            for opt in options {
                if row >= rect.bottom() {
                    break;
                }
                let is_sel = selected.iter().any(|v| v == &opt.value);
                let mark = ctx.glyphs.checkbox(Some(is_sel));
                let line = format!("{mark} {}", sanitize_inline_text(&opt.label));
                let style = if is_sel {
                    CellStyle::plain()
                        .bg(CellBg::ControlSelected)
                        .tone(Tone::Strong)
                        .bold()
                } else if opt.disabled || disabled {
                    CellStyle::plain().tone(Tone::Muted).dim()
                } else {
                    CellStyle::plain().tone(Tone::Default)
                };
                let fitted =
                    truncate_graphemes(&line, usize::from(rect.width), ctx.glyphs.ellipsis());
                let _ = ctx
                    .grid
                    .write_str(rect.x, row, rect.width, &fitted, style, None);
                row = row.saturating_add(1);
            }
        }
    }
}

/// Paints a [`Node::Toggle`] (Switch or tri-state Checkbox).
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_toggle(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    id: &NodeId,
    kind: ToggleKind,
    state: CheckState,
    label: &Node,
    description: Option<&Node>,
    disabled: bool,
    invalid: bool,
) {
    if rect.is_empty() {
        return;
    }
    let focused = ctx.is_focused(id);
    if !disabled {
        ctx.register_focusable(id.clone());
    }
    let hit_h = 1 + u16::from(description.is_some() && rect.height > 1);
    ctx.register_hit(id.clone(), Rect::new(rect.x, rect.y, rect.width, hit_h));

    let mark = match kind {
        ToggleKind::Checkbox => ctx.glyphs.checkbox(match state {
            CheckState::Checked => Some(true),
            CheckState::Unchecked => Some(false),
            CheckState::Indeterminate => None,
        }),
        ToggleKind::Switch => ctx.glyphs.switch(state.is_checked()),
    };
    let mark_style = if disabled {
        CellStyle::plain().tone(Tone::Muted).dim()
    } else if invalid {
        CellStyle::plain().tone(Tone::Danger).bold()
    } else if focused {
        CellStyle::plain().focus_border().bold().reverse()
    } else if state.is_checked() {
        CellStyle::plain().tone(Tone::Accent).bold()
    } else {
        CellStyle::plain().tone(Tone::Muted)
    };

    let mw = ctx
        .grid
        .write_str(rect.x, rect.y, rect.width, mark, mark_style, None);
    let label_x = rect.x.saturating_add(mw).saturating_add(1);
    if label_x < rect.right() {
        let lbl = flatten_node_inline(label, ctx.glyphs);
        let fitted = truncate_graphemes(
            &lbl,
            usize::from(rect.right().saturating_sub(label_x)),
            ctx.glyphs.ellipsis(),
        );
        let lbl_style = if disabled {
            CellStyle::plain().tone(Tone::Muted).dim()
        } else {
            CellStyle::plain().tone(Tone::Default)
        };
        let _ = ctx.grid.write_str(
            label_x,
            rect.y,
            rect.right().saturating_sub(label_x),
            &fitted,
            lbl_style,
            None,
        );
    }

    if let Some(desc) = description
        && rect.height > 1
        && label_x < rect.right()
    {
        let text = flatten_node_inline(desc, ctx.glyphs);
        let rem = rect.right().saturating_sub(label_x);
        let fitted = truncate_graphemes(&text, usize::from(rem), ctx.glyphs.ellipsis());
        let _ = ctx.grid.write_str(
            label_x,
            rect.y + 1,
            rem,
            &fitted,
            CellStyle::plain().tone(Tone::Muted),
            None,
        );
    }
}

/// Paints a [`Node::Menu`] registering the container and every non-disabled item.
pub(crate) fn paint_menu(ctx: &mut PaintCtx<'_>, rect: Rect, id: &NodeId, entries: &[MenuEntry]) {
    if rect.is_empty() {
        return;
    }
    ctx.register_hit(id.clone(), rect);
    let mut row = rect.y;
    paint_menu_entries(ctx, rect, entries, &mut row, 0);
}

fn paint_menu_entries(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    entries: &[MenuEntry],
    row: &mut u16,
    indent: u16,
) {
    for entry in entries {
        if *row >= rect.bottom() {
            return;
        }
        match entry {
            MenuEntry::Separator => {
                let rule = ctx.glyphs.h_line().repeat(usize::from(rect.width));
                let _ = ctx.grid.write_str(
                    rect.x,
                    *row,
                    rect.width,
                    &rule,
                    CellStyle::plain().tone(Tone::Muted).dim(),
                    None,
                );
                *row = row.saturating_add(1);
            }
            MenuEntry::Group { label, entries } => {
                let hdr = truncate_graphemes(
                    label,
                    usize::from(rect.width.saturating_sub(indent)),
                    ctx.glyphs.ellipsis(),
                );
                let _ = ctx.grid.write_str(
                    rect.x.saturating_add(indent),
                    *row,
                    rect.width.saturating_sub(indent),
                    &hdr,
                    CellStyle::plain().tone(Tone::Muted).bold(),
                    None,
                );
                *row = row.saturating_add(1);
                paint_menu_entries(ctx, rect, entries, row, indent.saturating_add(2));
            }
            MenuEntry::Item {
                id,
                label,
                icon,
                shortcut,
                tone,
                disabled,
                checked,
            } => {
                let item_rect = Rect::new(rect.x, *row, rect.width, 1);
                let focused = ctx.is_focused(id);
                if !disabled {
                    ctx.register_focusable(id.clone());
                }
                ctx.register_hit(id.clone(), item_rect);

                let style = if *disabled {
                    CellStyle::plain().tone(Tone::Muted).dim()
                } else if focused {
                    CellStyle::plain()
                        .bg(CellBg::ControlSelected)
                        .tone(Tone::Strong)
                        .bold()
                } else {
                    CellStyle::plain().tone(*tone)
                };
                if focused && !disabled {
                    ctx.grid.fill_rect(item_rect, style);
                }

                let mut prefix = String::new();
                if let Some(ch) = checked {
                    prefix.push_str(if *ch {
                        icon_glyph(IconKind::Check, ctx.glyphs)
                    } else {
                        " "
                    });
                    prefix.push(' ');
                }
                if let Some(ic) = icon {
                    prefix.push_str(icon_glyph(*ic, ctx.glyphs));
                    prefix.push(' ');
                }
                let sc_str = shortcut
                    .map(|s| s.format_label(ctx.key_style))
                    .unwrap_or_default();
                let sc_w = display_width(&sc_str);
                let start_x = rect.x.saturating_add(indent);
                let avail = rect.right().saturating_sub(start_x);
                let label_budget = if sc_w > 0 && usize::from(avail) > sc_w + 2 {
                    usize::from(avail) - sc_w - 1
                } else {
                    usize::from(avail)
                };
                let full_label = format!("{prefix}{}", sanitize_inline_text(label));
                let fitted = truncate_graphemes(&full_label, label_budget, ctx.glyphs.ellipsis());
                let _ = ctx
                    .grid
                    .write_str(start_x, *row, avail, &fitted, style, None);

                if sc_w > 0 && usize::from(avail) > sc_w + 2 {
                    let sc_x = rect.right().saturating_sub(sc_w as u16);
                    let _ = ctx.grid.write_str(
                        sc_x,
                        *row,
                        sc_w as u16,
                        &sc_str,
                        style.tone(Tone::Muted),
                        None,
                    );
                }
                *row = row.saturating_add(1);
            }
        }
    }
}

/// Paints a [`Node::Badge`] with focus cue when `remove_id` is focused.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_badge(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    variant: BadgeVariant,
    tone: Tone,
    icon: Option<IconKind>,
    dot: bool,
    label: &str,
    remove_id: Option<&NodeId>,
) {
    if rect.is_empty() {
        return;
    }
    let mut parts = Vec::new();
    if dot {
        parts.push(ctx.glyphs.bullet().to_string());
    }
    if let Some(ic) = icon {
        parts.push(icon_glyph(ic, ctx.glyphs).to_string());
    }
    let clean = sanitize_inline_text(label);
    if !clean.is_empty() {
        parts.push(clean);
    }
    if remove_id.is_some() {
        parts.push(icon_glyph(IconKind::Close, ctx.glyphs).to_string());
    }
    let text = format!("[{}]", parts.join(" "));
    let focused = remove_id.is_some_and(|rid| ctx.is_focused(rid));
    let mut style = match variant {
        BadgeVariant::Solid => CellStyle::plain()
            .bg(CellBg::ToneSolid(tone))
            .inverse_ink()
            .bold(),
        BadgeVariant::Soft => CellStyle::plain().bg(CellBg::ToneBg(tone)).tone(tone),
        BadgeVariant::Outline => CellStyle::plain().tone(tone),
    };
    if focused {
        style = style.focus_border().bold().reverse();
    }
    let fitted = truncate_graphemes(&text, usize::from(rect.width), ctx.glyphs.ellipsis());
    let w = ctx
        .grid
        .write_str(rect.x, rect.y, rect.width, &fitted, style, None);
    if let Some(rid) = remove_id {
        let hit_rect = Rect::new(rect.x, rect.y, w.max(1), 1);
        ctx.register_focusable(rid.clone());
        ctx.register_hit(rid.clone(), hit_rect);
    }
}

/// Narrow-width threshold below which multi-column [`Node::DataTable`] degrades
/// gracefully into stacked key-value cards.
pub(crate) const TABLE_CARD_COLLAPSE_WIDTH: u16 = 48;

/// Paints a [`Node::DataTable`] with column alignment, rich single-line cell
/// flattening, sort indicators, [`VirtualWindow`] scroll offsets, strict
/// rect clipping, scrollbar rail, and automatic compact card collapse below
/// [`TABLE_CARD_COLLAPSE_WIDTH`].
pub(crate) fn paint_data_table(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    id: &NodeId,
    columns: &[TableColumn],
    rows: &[TableRow],
    virtual_window: Option<VirtualWindow>,
    empty: Option<&Node>,
) {
    if rect.is_empty() {
        return;
    }
    ctx.register_hit(id.clone(), rect);

    if rows.is_empty() {
        if let Some(empty_node) = empty {
            ctx.paint_child(empty_node, rect);
        } else {
            let _ = ctx.grid.write_str(
                rect.x,
                rect.y,
                rect.width,
                "No data",
                CellStyle::plain().tone(Tone::Muted),
                None,
            );
        }
        return;
    }

    // Graceful narrow-terminal collapse into compact key-value cards.
    if columns.len() > 2 && rect.width < TABLE_CARD_COLLAPSE_WIDTH {
        paint_table_as_cards(ctx, rect, id, columns, rows, virtual_window);
        return;
    }

    let col_count = columns.len();
    if col_count == 0 {
        return;
    }
    let body_capacity = usize::from(rect.height.saturating_sub(2));
    let (total_rows, local_skip, global_offset) = resolve_virtual_window(
        virtual_window,
        rows.len(),
        body_capacity,
        ctx.scroll_offset(id),
    );
    let needs_rail = total_rows > body_capacity && rect.width >= 6 && body_capacity > 0;
    let content_w = if needs_rail {
        rect.width.saturating_sub(1)
    } else {
        rect.width
    };
    let content_right = rect.x.saturating_add(content_w);
    let col_widths = distribute_table_columns(columns, rows, content_w, ctx.glyphs);

    // Header row (row 0), strictly bounded to `content_right`.
    let mut x = rect.x;
    for (ci, col) in columns.iter().enumerate() {
        if x >= content_right {
            break;
        }
        let cw = col_widths[ci].min(content_right.saturating_sub(x));
        if cw == 0 {
            continue;
        }
        let mut title = sanitize_inline_text(&col.title);
        if let Some(dir) = col.sort {
            let arrow = match dir {
                SortDirection::Ascending => icon_glyph(IconKind::SortAsc, ctx.glyphs),
                SortDirection::Descending => icon_glyph(IconKind::SortDesc, ctx.glyphs),
            };
            title.push(' ');
            title.push_str(arrow);
        }
        let fitted = align_cell_text(&title, usize::from(cw), col.align, ctx.glyphs.ellipsis());
        let hdr_style = CellStyle::plain()
            .bg(CellBg::SurfaceSubtle)
            .tone(Tone::Strong)
            .bold();
        let _ = ctx.grid.write_str(x, rect.y, cw, &fitted, hdr_style, None);
        if col.sortable {
            let hdr_id = id.child(format!("sort/{}", col.id));
            ctx.register_focusable(hdr_id.clone());
            ctx.register_hit(hdr_id, Rect::new(x, rect.y, cw, 1));
        }
        x = x.saturating_add(cw).saturating_add(1);
    }

    // Header separator rule (row 1).
    if rect.height >= 2 {
        let rule = ctx.glyphs.h_line().repeat(usize::from(content_w));
        let _ = ctx.grid.write_str(
            rect.x,
            rect.y + 1,
            content_w,
            &rule,
            CellStyle::plain().tone(Tone::Muted).dim(),
            None,
        );
    }

    if body_capacity == 0 {
        return;
    }

    for (vis_idx, row_data) in rows.iter().skip(local_skip).take(body_capacity).enumerate() {
        let y = rect.y + 2 + vis_idx as u16;
        let row_rect = Rect::new(rect.x, y, content_w, 1);
        let row_focused = row_data.id.as_ref().is_some_and(|rid| ctx.is_focused(rid));
        if let Some(rid) = &row_data.id {
            if !row_data.disabled {
                ctx.register_focusable(rid.clone());
            }
            ctx.register_hit(rid.clone(), row_rect);
        }
        let row_style = if row_data.disabled {
            CellStyle::plain().tone(Tone::Muted).dim()
        } else if row_data.selected || row_focused {
            CellStyle::plain()
                .bg(CellBg::ControlSelected)
                .tone(Tone::Strong)
                .bold()
        } else {
            CellStyle::plain().tone(Tone::Default)
        };
        if row_data.selected || row_focused {
            ctx.grid.fill_rect(row_rect, row_style);
        }

        let mut cx = rect.x;
        for (ci, col) in columns.iter().enumerate() {
            if cx >= content_right {
                break;
            }
            let cw = col_widths[ci].min(content_right.saturating_sub(cx));
            if cw == 0 {
                continue;
            }
            let cell_str = row_data
                .cells
                .get(ci)
                .map(|c| flatten_node_inline(c, ctx.glyphs))
                .unwrap_or_default();
            let fitted =
                align_cell_text(&cell_str, usize::from(cw), col.align, ctx.glyphs.ellipsis());
            let _ = ctx.grid.write_str(cx, y, cw, &fitted, row_style, None);
            cx = cx.saturating_add(cw).saturating_add(1);
        }
    }

    if needs_rail {
        let rail_rect = Rect::new(rect.right() - 1, rect.y + 2, 1, body_capacity as u16);
        ctx.paint_scrollbar(
            id.clone(),
            rail_rect,
            total_rows,
            body_capacity,
            global_offset,
        );
    }
}

fn paint_table_as_cards(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    id: &NodeId,
    columns: &[TableColumn],
    rows: &[TableRow],
    virtual_window: Option<VirtualWindow>,
) {
    let per_card = columns.len().saturating_add(1).max(1);
    let visible_cards = (usize::from(rect.height) / per_card).max(1);
    let (total_rows, local_skip, global_offset) = resolve_virtual_window(
        virtual_window,
        rows.len(),
        visible_cards,
        ctx.scroll_offset(id),
    );
    let needs_rail = total_rows > visible_cards && rect.width >= 6;
    let content_w = if needs_rail {
        rect.width.saturating_sub(1)
    } else {
        rect.width
    };

    let mut y = rect.y;
    for row_data in rows.iter().skip(local_skip) {
        if y >= rect.bottom() {
            break;
        }
        let card_start_y = y;
        let row_focused = row_data.id.as_ref().is_some_and(|rid| ctx.is_focused(rid));
        let style = if row_data.disabled {
            CellStyle::plain().tone(Tone::Muted).dim()
        } else if row_data.selected || row_focused {
            CellStyle::plain()
                .bg(CellBg::ControlSelected)
                .tone(Tone::Strong)
                .bold()
        } else {
            CellStyle::plain().tone(Tone::Default)
        };
        for (ci, col) in columns.iter().enumerate() {
            if y >= rect.bottom() {
                break;
            }
            let val = row_data
                .cells
                .get(ci)
                .map(|c| flatten_node_inline(c, ctx.glyphs))
                .unwrap_or_default();
            let line = format!("{}: {val}", sanitize_inline_text(&col.title));
            let fitted = truncate_graphemes(&line, usize::from(content_w), ctx.glyphs.ellipsis());
            let _ = ctx
                .grid
                .write_str(rect.x, y, content_w, &fitted, style, None);
            y = y.saturating_add(1);
        }
        if let Some(rid) = &row_data.id {
            let h = y.saturating_sub(card_start_y).max(1);
            if !row_data.disabled {
                ctx.register_focusable(rid.clone());
            }
            ctx.register_hit(rid.clone(), Rect::new(rect.x, card_start_y, content_w, h));
        }
        if y < rect.bottom() {
            let rule = ctx.glyphs.h_line().repeat(usize::from(content_w));
            let _ = ctx.grid.write_str(
                rect.x,
                y,
                content_w,
                &rule,
                CellStyle::plain().tone(Tone::Muted).dim(),
                None,
            );
            y = y.saturating_add(1);
        }
    }

    if needs_rail {
        let rail_rect = Rect::new(rect.right() - 1, rect.y, 1, rect.height);
        ctx.paint_scrollbar(
            id.clone(),
            rail_rect,
            total_rows,
            visible_cards,
            global_offset,
        );
    }
}

fn distribute_table_columns(
    columns: &[TableColumn],
    rows: &[TableRow],
    total_width: u16,
    glyphs: GlyphSet,
) -> Vec<u16> {
    let n = columns.len();
    if n == 0 || total_width == 0 {
        return vec![0; n];
    }
    let avail_u = usize::from(total_width);
    // At most `(total_width + 1) / 2` separated columns can fit with 1-col width + 1-col gap.
    let max_fit_cols = avail_u.div_ceil(2);
    let active_n = n.min(max_fit_cols);
    let gaps = active_n.saturating_sub(1);
    let avail = avail_u.saturating_sub(gaps);

    let mut desired: Vec<usize> = columns
        .iter()
        .take(active_n)
        .enumerate()
        .map(|(ci, col)| {
            let mut max_w = display_width(&col.title) + usize::from(col.sort.is_some()) * 2;
            for r in rows.iter().take(64) {
                if let Some(cell) = r.cells.get(ci) {
                    max_w = max_w.max(display_width(&flatten_node_inline(cell, glyphs)));
                }
            }
            max_w.max(3)
        })
        .collect();

    let mut widths = vec![0u16; n];
    let sum: usize = desired.iter().sum();
    if sum <= avail {
        if let Some(first) = desired.first_mut() {
            *first += avail - sum;
        }
        for (i, w) in desired.into_iter().enumerate() {
            widths[i] = w.min(usize::from(u16::MAX)) as u16;
        }
        return widths;
    }

    let mut assigned = 0usize;
    let sum_u128 = (sum.max(1)) as u128;
    for (i, &w) in desired.iter().enumerate() {
        let share = (((w as u128) * (avail as u128)) / sum_u128) as usize;
        let clamped = share.max(1);
        widths[i] = clamped.min(usize::from(u16::MAX)) as u16;
        assigned += usize::from(widths[i]);
    }
    while assigned > avail {
        let Some((idx, _)) = widths[..active_n]
            .iter()
            .enumerate()
            .max_by_key(|&(_, w)| *w)
        else {
            break;
        };
        if widths[idx] <= 1 {
            break;
        }
        widths[idx] -= 1;
        assigned -= 1;
    }
    while assigned < avail && active_n > 0 {
        let idx = assigned % active_n;
        widths[idx] = widths[idx].saturating_add(1);
        assigned += 1;
    }
    widths
}

fn align_cell_text(text: &str, width: usize, align: ColumnAlign, ellipsis: &str) -> String {
    let fitted = truncate_graphemes(text, width, ellipsis);
    let w = display_width(&fitted);
    if w >= width {
        return fitted;
    }
    let pad = width - w;
    match align {
        ColumnAlign::Left => format!("{fitted}{}", " ".repeat(pad)),
        ColumnAlign::Right => format!("{}{fitted}", " ".repeat(pad)),
        ColumnAlign::Center => {
            let left = pad / 2;
            let right = pad - left;
            format!("{}{fitted}{}", " ".repeat(left), " ".repeat(right))
        }
    }
}

/// Paints a [`Node::List`] honoring [`VirtualWindow`], selection highlight,
/// focus ring, scrolling, and scrollbar rail.
pub(crate) fn paint_list(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    id: &NodeId,
    items: &[ListItem],
    virtual_window: Option<VirtualWindow>,
    empty: Option<&Node>,
) {
    if rect.is_empty() {
        return;
    }
    ctx.register_hit(id.clone(), rect);

    if items.is_empty() {
        if let Some(empty_node) = empty {
            ctx.paint_child(empty_node, rect);
        } else {
            let _ = ctx.grid.write_str(
                rect.x,
                rect.y,
                rect.width,
                "No items",
                CellStyle::plain().tone(Tone::Muted),
                None,
            );
        }
        return;
    }

    let visible = usize::from(rect.height);
    let (total_rows, local_skip, global_offset) =
        resolve_virtual_window(virtual_window, items.len(), visible, ctx.scroll_offset(id));
    let needs_rail = total_rows > visible && rect.width >= 4;
    let content_w = if needs_rail {
        rect.width.saturating_sub(1)
    } else {
        rect.width
    };

    for (vis_idx, item) in items.iter().skip(local_skip).take(visible).enumerate() {
        let y = rect.y + vis_idx as u16;
        let row_rect = Rect::new(rect.x, y, content_w, 1);
        let focused = ctx.is_focused(&item.id);
        if !item.disabled {
            ctx.register_focusable(item.id.clone());
        }
        ctx.register_hit(item.id.clone(), row_rect);

        let style = if item.disabled {
            CellStyle::plain().tone(Tone::Muted).dim()
        } else if item.selected || focused {
            CellStyle::plain()
                .bg(CellBg::ControlSelected)
                .tone(Tone::Strong)
                .bold()
        } else {
            CellStyle::plain().tone(Tone::Default)
        };
        if item.selected || focused {
            ctx.grid.fill_rect(row_rect, style);
        }

        let marker = if item.selected || focused {
            ctx.glyphs.disclosure_closed()
        } else {
            " "
        };
        let mw = ctx
            .grid
            .write_str(rect.x, y, content_w, marker, style, None);
        let text_x = rect.x.saturating_add(mw).saturating_add(1);
        if text_x < rect.x.saturating_add(content_w) {
            let rem = rect.x.saturating_add(content_w).saturating_sub(text_x);
            let txt = flatten_node_inline(&item.content, ctx.glyphs);
            let fitted = truncate_graphemes(&txt, usize::from(rem), ctx.glyphs.ellipsis());
            let _ = ctx.grid.write_str(text_x, y, rem, &fitted, style, None);
        }
    }

    if needs_rail {
        let rail_rect = Rect::new(rect.right() - 1, rect.y, 1, rect.height);
        ctx.paint_scrollbar(id.clone(), rail_rect, total_rows, visible, global_offset);
    }
}

/// Counts total visible rows of a [`Node::Tree`] respecting `expanded`.
pub(crate) fn count_tree_rows(nodes: &[TreeNode]) -> usize {
    let mut total = 0usize;
    for node in nodes {
        total += 1;
        if node.expanded {
            total += count_tree_rows(&node.children);
        }
    }
    total
}

/// Paints a [`Node::Tree`] with Unicode/ASCII branch connectors.
pub(crate) fn paint_tree(ctx: &mut PaintCtx<'_>, rect: Rect, id: &NodeId, nodes: &[TreeNode]) {
    if rect.is_empty() {
        return;
    }
    ctx.register_hit(id.clone(), rect);
    let mut row = rect.y;
    let mut prefix = String::new();
    paint_tree_level(ctx, rect, nodes, &mut row, &mut prefix);
}

fn paint_tree_level(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    nodes: &[TreeNode],
    row: &mut u16,
    prefix: &mut String,
) {
    let last_idx = nodes.len().saturating_sub(1);
    for (idx, node) in nodes.iter().enumerate() {
        if *row >= rect.bottom() {
            return;
        }
        let is_last = idx == last_idx;
        let row_rect = Rect::new(rect.x, *row, rect.width, 1);
        let focused = ctx.is_focused(&node.id);
        ctx.register_focusable(node.id.clone());
        ctx.register_hit(node.id.clone(), row_rect);

        let style = if node.selected || focused {
            CellStyle::plain()
                .bg(CellBg::ControlSelected)
                .tone(Tone::Strong)
                .bold()
        } else {
            CellStyle::plain().tone(Tone::Default)
        };
        if node.selected || focused {
            ctx.grid.fill_rect(row_rect, style);
        }

        let branch = if prefix.is_empty() {
            ""
        } else if is_last {
            ctx.glyphs.tree_last()
        } else {
            ctx.glyphs.tree_branch()
        };
        let expand_glyph = if node.children.is_empty() {
            " "
        } else if node.expanded {
            ctx.glyphs.disclosure_open()
        } else {
            ctx.glyphs.disclosure_closed()
        };
        let ic = node
            .icon
            .map(|i| format!("{} ", icon_glyph(i, ctx.glyphs)))
            .unwrap_or_default();
        let line = format!(
            "{prefix}{branch}{expand_glyph} {ic}{}",
            flatten_node_inline(&node.label, ctx.glyphs)
        );
        let fitted = truncate_graphemes(&line, usize::from(rect.width), ctx.glyphs.ellipsis());
        let _ = ctx
            .grid
            .write_str(rect.x, *row, rect.width, &fitted, style, None);
        *row = row.saturating_add(1);

        if node.expanded && !node.children.is_empty() {
            let prev_len = prefix.len();
            if prev_len > 0 {
                if is_last {
                    prefix.push_str("   ");
                } else {
                    prefix.push_str(ctx.glyphs.tree_pipe());
                }
            } else {
                prefix.push(' ');
            }
            paint_tree_level(ctx, rect, &node.children, row, prefix);
            prefix.truncate(prev_len);
        }
    }
}

/// Paints a [`Node::CodeBlock`] honoring [`VirtualWindow`], optional header,
/// dynamic dual diff line numbers, marked line cues, inline `under` notes,
/// strict rect clipping, and scrollbar rail.
pub(crate) fn paint_code_block(
    ctx: &mut PaintCtx<'_>,
    rect: Rect,
    id: &NodeId,
    title: Option<&str>,
    language: Option<&str>,
    lines: &[CodeLine],
    virtual_window: Option<VirtualWindow>,
) {
    if rect.is_empty() {
        return;
    }
    ctx.register_hit(id.clone(), rect);

    let mut y = rect.y;
    if title.is_some() || language.is_some() {
        let mut hdr = String::new();
        if let Some(t) = title {
            hdr.push_str(&sanitize_inline_text(t));
        }
        if let Some(lang) = language {
            if !hdr.is_empty() {
                hdr.push_str("  ");
            }
            hdr.push('[');
            hdr.push_str(&sanitize_inline_text(lang));
            hdr.push(']');
        }
        let fitted = truncate_graphemes(&hdr, usize::from(rect.width), ctx.glyphs.ellipsis());
        ctx.grid.fill_rect(
            Rect::new(rect.x, y, rect.width, 1),
            CellStyle::plain().bg(CellBg::SurfaceRaised),
        );
        let _ = ctx.grid.write_str(
            rect.x,
            y,
            rect.width,
            &fitted,
            CellStyle::plain()
                .bg(CellBg::SurfaceRaised)
                .tone(Tone::Muted)
                .bold(),
            None,
        );
        y = y.saturating_add(1);
    }

    let body_h = usize::from(rect.bottom().saturating_sub(y));
    if body_h == 0 {
        return;
    }
    let has_numbers = lines
        .iter()
        .any(|l| l.number.is_some() || l.base.is_some() || l.head.is_some());
    let wide_dual = lines
        .iter()
        .any(|l| l.base.is_some_and(|b| b >= 100) || l.head.is_some_and(|h| h >= 100));
    let num_col_w: u16 = if !has_numbers {
        0
    } else if wide_dual {
        8
    } else {
        6
    };
    let has_diff = lines.iter().any(|l| l.role != CodeLineRole::Context);
    let gutter_w: u16 = num_col_w + if has_diff { 2 } else { 0 };
    let (total_rows, local_skip, global_offset) =
        resolve_virtual_window(virtual_window, lines.len(), body_h, ctx.scroll_offset(id));
    let needs_rail = total_rows > body_h && rect.width > gutter_w + 4;
    let content_w = if needs_rail {
        rect.width.saturating_sub(1)
    } else {
        rect.width
    };
    let content_right = rect.x.saturating_add(content_w);

    for line in lines.iter().skip(local_skip) {
        if y >= rect.bottom() {
            break;
        }
        let line_focused = line.id.as_ref().is_some_and(|lid| ctx.is_focused(lid));
        let bg = if line.marked || line_focused {
            CellBg::ControlSelected
        } else {
            match line.role {
                CodeLineRole::Added => CellBg::DiffAdded,
                CodeLineRole::Removed => CellBg::DiffRemoved,
                CodeLineRole::Folded | CodeLineRole::Context => CellBg::SurfaceSubtle,
            }
        };
        let row_style = CellStyle::plain().bg(bg);
        let row_rect = Rect::new(rect.x, y, content_w, 1);
        ctx.grid.fill_rect(row_rect, row_style);
        if let Some(lid) = &line.id {
            ctx.register_focusable(lid.clone());
            ctx.register_hit(lid.clone(), row_rect);
        }

        let mut x = rect.x;
        if num_col_w > 0 && content_w >= num_col_w {
            let num_str = if wide_dual {
                match (line.number, line.base, line.head) {
                    (Some(n), _, _) => format!("{n:>7} "),
                    (None, Some(b), Some(h)) => format!("{b:>3}/{h:<3} "),
                    (None, Some(b), None) => format!("{b:>3}/    "),
                    (None, None, Some(h)) => format!("   /{h:<3} "),
                    (None, None, None) => String::from("        "),
                }
            } else {
                match (line.number, line.base, line.head) {
                    (Some(n), _, _) => format!("{n:>4}  "),
                    (None, Some(b), Some(h)) => format!("{b:>2}/{h:<2} "),
                    (None, Some(b), None) => format!("{b:>4}  "),
                    (None, None, Some(h)) => format!("{h:>4}  "),
                    (None, None, None) => String::from("      "),
                }
            };
            let rem = content_right.saturating_sub(x).min(num_col_w);
            let num_style = if line.marked {
                row_style.tone(Tone::Accent).bold()
            } else {
                row_style.tone(Tone::Muted).dim()
            };
            let _ = ctx.grid.write_str(x, y, rem, &num_str, num_style, None);
            x = x.saturating_add(rem);
        }
        if has_diff && x < content_right {
            let (sym, tone) = match line.role {
                CodeLineRole::Added => ("+ ", Tone::Success),
                CodeLineRole::Removed => ("- ", Tone::Danger),
                CodeLineRole::Folded => ("~ ", Tone::Muted),
                CodeLineRole::Context => ("  ", Tone::Muted),
            };
            let rem = content_right.saturating_sub(x).min(2);
            let _ = ctx
                .grid
                .write_str(x, y, rem, sym, row_style.tone(tone), None);
            x = x.saturating_add(rem);
        }
        let rem = content_right.saturating_sub(x);
        if rem > 0 {
            let _ = paint_rich_line(ctx.grid, x, y, rem, &line.line, row_style, true, ctx.glyphs);
        }
        y = y.saturating_add(1);

        if let Some(under) = &line.under
            && y < rect.bottom()
        {
            let under_x = rect.x.saturating_add(gutter_w.min(content_w));
            let under_w = content_right.saturating_sub(under_x);
            if under_w > 0 {
                let under_h = crate::layout::measure_node_height(under, under_w)
                    .min(rect.bottom().saturating_sub(y));
                ctx.paint_child(under, Rect::new(under_x, y, under_w, under_h));
                y = y.saturating_add(under_h);
            }
        }
    }

    if needs_rail {
        let rail_rect = Rect::new(
            rect.right() - 1,
            rect.bottom() - body_h as u16,
            1,
            body_h as u16,
        );
        ctx.paint_scrollbar(id.clone(), rail_rect, total_rows, body_h, global_offset);
    }
}

/// Paints a [`Node::Progress`].
pub(crate) fn paint_progress(ctx: &mut PaintCtx<'_>, rect: Rect, kind: &ProgressKind) {
    if rect.is_empty() {
        return;
    }
    match kind {
        ProgressKind::Bar { value, label, tone } => {
            let clean = sanitize_inline_text(label);
            let pct_str = match value {
                Some(v) if v.is_finite() => {
                    format!(" {:>3}%", (v.clamp(0.0, 1.0) * 100.0).round() as u32)
                }
                _ => format!(" {}", ctx.glyphs.ellipsis()),
            };
            let label_w = display_width(&clean) + usize::from(!clean.is_empty());
            let pct_w = display_width(&pct_str);
            let bar_w = usize::from(rect.width).saturating_sub(label_w + pct_w);
            let mut x = rect.x;
            if !clean.is_empty() {
                let w = ctx.grid.write_str(
                    x,
                    rect.y,
                    rect.width,
                    &clean,
                    CellStyle::plain().tone(Tone::Default),
                    None,
                );
                x = x.saturating_add(w).saturating_add(1);
            }
            if bar_w >= 2 && x < rect.right() {
                let filled = match value {
                    Some(v) if v.is_finite() => {
                        ((v.clamp(0.0, 1.0)) * bar_w as f32).round() as usize
                    }
                    _ => bar_w / 3,
                };
                let filled_s = ctx.glyphs.bar_filled().repeat(filled.min(bar_w));
                let empty_s = ctx.glyphs.bar_empty().repeat(bar_w.saturating_sub(filled));
                let rem_bar = rect.right().saturating_sub(x).min(bar_w as u16);
                let w1 = ctx.grid.write_str(
                    x,
                    rect.y,
                    rem_bar,
                    &filled_s,
                    CellStyle::plain().tone(*tone),
                    None,
                );
                let _ = ctx.grid.write_str(
                    x.saturating_add(w1),
                    rect.y,
                    rem_bar.saturating_sub(w1),
                    &empty_s,
                    CellStyle::plain().tone(Tone::Muted).dim(),
                    None,
                );
                x = x.saturating_add(rem_bar);
            }
            if x < rect.right() {
                let _ = ctx.grid.write_str(
                    x,
                    rect.y,
                    rect.right().saturating_sub(x),
                    &pct_str,
                    CellStyle::plain().tone(Tone::Muted),
                    None,
                );
            }
        }
        ProgressKind::Segmented {
            id,
            label,
            denominator,
            segments,
            show_legend,
        } => {
            ctx.register_hit(id.clone(), rect);
            let denom = (*denominator).max(1);
            let bar_w = usize::from(rect.width);
            let mut x = rect.x;
            for seg in segments {
                let cells = ((u128::from(seg.count) * bar_w as u128) / u128::from(denom)) as usize;
                let cells = if seg.count > 0 { cells.max(1) } else { 0 };
                let rem = usize::from(rect.right().saturating_sub(x));
                let take = cells.min(rem);
                if take > 0 {
                    let s = ctx.glyphs.bar_filled().repeat(take);
                    let focused = seg.id.as_ref().is_some_and(|sid| ctx.is_focused(sid));
                    let mut st = CellStyle::plain().tone(seg.tone);
                    if seg.selected {
                        st = st.bold().underline();
                    }
                    if focused {
                        st = st.focus_border().reverse();
                    }
                    let w = ctx.grid.write_str(x, rect.y, take as u16, &s, st, None);
                    if let Some(sid) = &seg.id {
                        ctx.register_focusable(sid.clone());
                        ctx.register_hit(sid.clone(), Rect::new(x, rect.y, w.max(1), 1));
                    }
                    x = x.saturating_add(w);
                }
            }
            if x < rect.right() {
                let rem = rect.right().saturating_sub(x);
                let empty = ctx.glyphs.bar_empty().repeat(usize::from(rem));
                let _ = ctx.grid.write_str(
                    x,
                    rect.y,
                    rem,
                    &empty,
                    CellStyle::plain().tone(Tone::Muted).dim(),
                    None,
                );
            }
            if *show_legend && rect.height > 1 {
                let legend: Vec<String> = segments
                    .iter()
                    .map(|s| {
                        format!(
                            "{} {} ({})",
                            ctx.glyphs.bullet(),
                            sanitize_inline_text(&s.label),
                            s.count
                        )
                    })
                    .collect();
                let line = if label.is_empty() {
                    legend.join("  ")
                } else {
                    format!("{}: {}", sanitize_inline_text(label), legend.join("  "))
                };
                let fitted =
                    truncate_graphemes(&line, usize::from(rect.width), ctx.glyphs.ellipsis());
                let _ = ctx.grid.write_str(
                    rect.x,
                    rect.y + 1,
                    rect.width,
                    &fitted,
                    CellStyle::plain().tone(Tone::Muted),
                    None,
                );
            }
        }
        ProgressKind::Spinner { label, .. } => {
            let text = format!("{} {}", ctx.glyphs.ellipsis(), sanitize_inline_text(label));
            let fitted = truncate_graphemes(&text, usize::from(rect.width), ctx.glyphs.ellipsis());
            let _ = ctx.grid.write_str(
                rect.x,
                rect.y,
                rect.width,
                &fitted,
                CellStyle::plain().tone(Tone::Accent),
                None,
            );
        }
        ProgressKind::Skeleton { shape } => {
            let fill = match shape {
                SkeletonShape::Circle => ctx.glyphs.bullet().to_string(),
                SkeletonShape::TextLine | SkeletonShape::Block => ctx
                    .glyphs
                    .bar_empty()
                    .repeat(usize::from(rect.width).min(24)),
            };
            let _ = ctx.grid.write_str(
                rect.x,
                rect.y,
                rect.width,
                &fill,
                CellStyle::plain().tone(Tone::Muted).dim(),
                None,
            );
        }
    }
}

/// Measures a [`Node::Chart`] height in terminal rows.
pub(crate) fn measure_chart_height(spec: &ChartSpec) -> u16 {
    let title_h = u16::from(spec.title.is_some());
    let body_h = match (&spec.kind, spec.height) {
        (ChartKind::Sparkline { .. }, _) => 1,
        (_, ChartHeight::Compact) => 3,
        (_, ChartHeight::Standard) => 6,
        (_, ChartHeight::Tall) => 10,
    };
    title_h.saturating_add(body_h)
}

/// Paints a crisp Unicode/ASCII terminal summary of [`ChartSpec`], honoring
/// `empty_label`, non-finite point markers, and strict rect bounds.
pub(crate) fn paint_chart(ctx: &mut PaintCtx<'_>, rect: Rect, spec: &ChartSpec) {
    if rect.is_empty() {
        return;
    }
    ctx.register_hit(spec.id.clone(), rect);
    let mut y = rect.y;
    if let Some(title) = &spec.title {
        let fitted = truncate_graphemes(title, usize::from(rect.width), ctx.glyphs.ellipsis());
        let _ = ctx.grid.write_str(
            rect.x,
            y,
            rect.width,
            &fitted,
            CellStyle::plain().tone(Tone::Strong).bold(),
            None,
        );
        y = y.saturating_add(1);
    }
    if y >= rect.bottom() {
        return;
    }

    let empty_text = spec.empty_label.as_deref().unwrap_or("No chart data");
    let Some(first) = spec.series.first() else {
        let fitted = truncate_graphemes(empty_text, usize::from(rect.width), ctx.glyphs.ellipsis());
        let _ = ctx.grid.write_str(
            rect.x,
            y,
            rect.width,
            &fitted,
            CellStyle::plain().tone(Tone::Muted),
            None,
        );
        return;
    };

    let finite_vals: Vec<f64> = first
        .points
        .iter()
        .map(|p| p.value)
        .filter(|v| v.is_finite())
        .collect();
    if finite_vals.is_empty() {
        let fitted = truncate_graphemes(empty_text, usize::from(rect.width), ctx.glyphs.ellipsis());
        let _ = ctx.grid.write_str(
            rect.x,
            y,
            rect.width,
            &fitted,
            CellStyle::plain().tone(Tone::Muted),
            None,
        );
        return;
    }

    if matches!(spec.kind, ChartKind::Sparkline { .. }) {
        const SPARKS_UNI: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
        const SPARKS_ASC: [&str; 8] = [".", "_", "-", "=", "+", "*", "#", "@"];
        let glyphs = match ctx.glyphs {
            GlyphSet::Unicode => &SPARKS_UNI,
            GlyphSet::Ascii => &SPARKS_ASC,
        };
        let min = finite_vals.iter().copied().fold(f64::INFINITY, f64::min);
        let max = finite_vals
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        let span = (max - min).abs();
        let mut s = String::new();
        for &v in finite_vals.iter().take(usize::from(rect.width)) {
            let idx = if span < 1e-12 {
                3
            } else {
                (((v - min) / span).clamp(0.0, 1.0) * 7.0).round() as usize
            };
            s.push_str(glyphs[idx.min(7)]);
        }
        let _ = ctx.grid.write_str(
            rect.x,
            y,
            rect.width,
            &s,
            CellStyle::plain().tone(Tone::Accent),
            None,
        );
        return;
    }

    // Horizontal proportional bars bounded strictly inside `rect`.
    let max_val = finite_vals
        .iter()
        .copied()
        .map(f64::abs)
        .fold(0.0_f64, f64::max)
        .max(1e-9);
    let label_col = (rect.width / 3).min(14).max(4.min(rect.width));
    for pt in &first.points {
        if y >= rect.bottom() {
            break;
        }
        let lbl = truncate_graphemes(&pt.x_label, usize::from(label_col), ctx.glyphs.ellipsis());
        let _ = ctx.grid.write_str(
            rect.x,
            y,
            label_col,
            &lbl,
            CellStyle::plain().tone(Tone::Muted),
            None,
        );
        let bar_x = rect.x.saturating_add(label_col).saturating_add(1);
        if bar_x >= rect.right() {
            y = y.saturating_add(1);
            continue;
        }
        let avail_after_label = rect.right().saturating_sub(bar_x);
        if !pt.value.is_finite() {
            let na = truncate_graphemes(
                ctx.glyphs.em_dash(),
                usize::from(avail_after_label),
                ctx.glyphs.ellipsis(),
            );
            let _ = ctx.grid.write_str(
                bar_x,
                y,
                avail_after_label,
                &na,
                CellStyle::plain().tone(Tone::Muted).dim(),
                None,
            );
            y = y.saturating_add(1);
            continue;
        }
        let val_s = format!(" {:.1}", pt.value);
        let val_w =
            (display_width(&val_s).min(usize::from(u16::MAX)) as u16).min(avail_after_label);
        let bar_max = avail_after_label.saturating_sub(val_w);
        let bar_written = if bar_max > 0 {
            let filled =
                ((pt.value.abs() / max_val).clamp(0.0, 1.0) * f64::from(bar_max)).round() as usize;
            let bar = ctx.glyphs.bar_filled().repeat(
                filled
                    .max(usize::from(pt.value != 0.0))
                    .min(usize::from(bar_max)),
            );
            ctx.grid.write_str(
                bar_x,
                y,
                bar_max,
                &bar,
                CellStyle::plain().tone(if pt.value < 0.0 {
                    Tone::Danger
                } else {
                    Tone::Accent
                }),
                None,
            )
        } else {
            0
        };
        let val_x = bar_x.saturating_add(bar_written);
        if val_x < rect.right() {
            let rem = rect.right().saturating_sub(val_x);
            let _ = ctx.grid.write_str(
                val_x,
                y,
                rem,
                &val_s,
                CellStyle::plain().tone(Tone::Default),
                None,
            );
        }
        y = y.saturating_add(1);
    }
}

/// Measures a [`Node::FlowCanvas`] summary height in terminal rows.
pub(crate) fn measure_flow_height(spec: &FlowSpec) -> u16 {
    let rows = 1usize + spec.nodes.len().clamp(1, 8) + spec.edges.len().min(6);
    rows.min(16) as u16
}

/// Paints a structured terminal projection of [`FlowSpec`] preserving nodes,
/// directional edges, selection, and fault cues.
pub(crate) fn paint_flow(ctx: &mut PaintCtx<'_>, rect: Rect, spec: &FlowSpec) {
    if rect.is_empty() {
        return;
    }
    ctx.register_hit(spec.id.clone(), rect);
    let mut y = rect.y;
    let hdr = if spec.faults.is_empty() {
        format!(
            "Flow ({} nodes, {} edges)",
            spec.nodes.len(),
            spec.edges.len()
        )
    } else {
        format!(
            "Flow ({} nodes, {} edges, {} faults)",
            spec.nodes.len(),
            spec.edges.len(),
            spec.faults.len()
        )
    };
    let fitted_hdr = truncate_graphemes(&hdr, usize::from(rect.width), ctx.glyphs.ellipsis());
    let _ = ctx.grid.write_str(
        rect.x,
        y,
        rect.width,
        &fitted_hdr,
        CellStyle::plain()
            .tone(if spec.faults.is_empty() {
                Tone::Strong
            } else {
                Tone::Danger
            })
            .bold(),
        None,
    );
    y = y.saturating_add(1);

    let arrow = icon_glyph(IconKind::ArrowRight, ctx.glyphs);
    let warn_icon = icon_glyph(IconKind::Danger, ctx.glyphs);

    for node in &spec.nodes {
        if y >= rect.bottom() {
            break;
        }
        let is_sel = spec
            .selected
            .iter()
            .any(|c| matches!(c, FlowChosen::Node(nid) if nid == &node.id));
        let fault = spec.faults.iter().find_map(|(chosen, msg)| {
            matches!(chosen, FlowChosen::Node(nid) if nid == &node.id).then_some(msg.as_str())
        });
        let tone = if fault.is_some() {
            Tone::Danger
        } else {
            node.tone
        };
        let style = if is_sel {
            CellStyle::plain()
                .bg(CellBg::ControlSelected)
                .tone(tone)
                .bold()
        } else if fault.is_some() {
            CellStyle::plain().tone(Tone::Danger).bold()
        } else {
            CellStyle::plain().tone(tone)
        };
        let mut line = match &node.note {
            Some(note) => format!(
                "[{}] {} {} {}",
                sanitize_inline_text(&node.id),
                sanitize_inline_text(&node.label),
                ctx.glyphs.em_dash(),
                sanitize_inline_text(note)
            ),
            None => format!(
                "[{}] {}",
                sanitize_inline_text(&node.id),
                sanitize_inline_text(&node.label)
            ),
        };
        if let Some(msg) = fault {
            line.push_str(&format!(" {warn_icon} {}", sanitize_inline_text(msg)));
        }
        let fitted = truncate_graphemes(&line, usize::from(rect.width), ctx.glyphs.ellipsis());
        let _ = ctx
            .grid
            .write_str(rect.x, y, rect.width, &fitted, style, None);
        y = y.saturating_add(1);
    }

    for edge in &spec.edges {
        if y >= rect.bottom() {
            break;
        }
        let fault = spec.faults.iter().find_map(|(chosen, msg)| {
            matches!(chosen, FlowChosen::Edge(eid) if eid == &edge.id).then_some(msg.as_str())
        });
        let mut line = match &edge.label {
            Some(lbl) => format!(
                "  {} {arrow} {} ({})",
                sanitize_inline_text(&edge.from),
                sanitize_inline_text(&edge.to),
                sanitize_inline_text(lbl)
            ),
            None => format!(
                "  {} {arrow} {}",
                sanitize_inline_text(&edge.from),
                sanitize_inline_text(&edge.to)
            ),
        };
        if let Some(msg) = fault {
            line.push_str(&format!(" {warn_icon} {}", sanitize_inline_text(msg)));
        }
        let style = if fault.is_some() {
            CellStyle::plain().tone(Tone::Danger).bold()
        } else {
            CellStyle::plain().tone(Tone::Muted)
        };
        let fitted = truncate_graphemes(&line, usize::from(rect.width), ctx.glyphs.ellipsis());
        let _ = ctx
            .grid
            .write_str(rect.x, y, rect.width, &fitted, style, None);
        y = y.saturating_add(1);
    }
}

/// Measures wrapped text line count at `width`.
pub(crate) fn measure_text_height(content: &RichText, wrap: WrapMode, width: u16) -> u16 {
    if width == 0 {
        return 1;
    }
    match wrap {
        WrapMode::NoWrap | WrapMode::Truncate => 1,
        WrapMode::Wrap => wrap_graphemes(&content.plain_text(), usize::from(width))
            .len()
            .clamp(1, usize::from(u16::MAX)) as u16,
    }
}

/// Measures [`Node::Menu`] height in rows.
pub(crate) fn measure_menu_height(entries: &[MenuEntry]) -> u16 {
    let mut rows = 0usize;
    for e in entries {
        match e {
            MenuEntry::Separator | MenuEntry::Item { .. } => rows += 1,
            MenuEntry::Group { entries, .. } => {
                rows += 1 + usize::from(measure_menu_height(entries));
            }
        }
    }
    rows.clamp(1, 32) as u16
}
