//! Styled rich-text line painting and grapheme-aligned word wrapping onto [`CellGrid`].

use surco_core::{DiffMark, Link, RichText, TextFill, TextRun, WrapMode};
use surco_tokens::Tone;
use unicode_segmentation::UnicodeSegmentation;

use crate::color::{CellBg, CellStyle};
use crate::glyph::{GlyphSet, display_width, grapheme_width, sanitize_inline_text};
use crate::grid::{CellGrid, Rect};

fn text_fill_to_cell_bg(fill: TextFill) -> CellBg {
    match fill {
        TextFill::Selected => CellBg::ControlSelected,
        TextFill::Subtle => CellBg::SurfaceSubtle,
        TextFill::Tone(t) => CellBg::ToneBg(t),
        TextFill::DiffAdded => CellBg::DiffAddedEmphasis,
        TextFill::DiffRemoved => CellBg::DiffRemovedEmphasis,
    }
}

fn run_cell_style(run: &TextRun, base_style: CellStyle) -> CellStyle {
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

/// Paints [`RichText`] honoring [`WrapMode`], preserving run styling on single
/// lines and matching word-boundary wrapping with `wrap_graphemes`.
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
    link: Option<Link>,
}

fn paint_wrapped_rich(grid: &mut CellGrid, rect: Rect, content: &RichText, base_style: CellStyle) {
    let max_cols = usize::from(rect.width);
    if max_cols == 0 {
        return;
    }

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
