//! Two-row product wordmark with optional version, tagline, and centering.

use surco_core::components::Wordmark;
use surco_core::width::cell_width;
use surco_core::{Line, Look, Tone};

const META_GAP: usize = 2;

pub(super) fn lines(wordmark: &Wordmark, look: &Look) -> Vec<Line> {
    let cells = look.width.cells();
    if cells == 0 {
        return Vec::new();
    }
    let [r0, r1] = wordmark.lines_for(look.glyphs);
    let version = wordmark.version.as_deref().filter(|v| !v.trim().is_empty());
    let tagline = wordmark.tagline.as_deref().filter(|t| !t.trim().is_empty());

    if version.is_none() && tagline.is_none() {
        if cell_width(r0) > cells || cell_width(r1) > cells {
            return Vec::new();
        }
        return [r0, r1]
            .into_iter()
            .map(|row| {
                place_row(
                    Line::new().push(Tone::Strong, row),
                    wordmark.centered,
                    cells,
                )
            })
            .collect();
    }

    let art_w = cell_width(r0).max(cell_width(r1));
    let row0_need = art_w + version.map_or(0, |v| META_GAP + cell_width(v));
    let use_art = art_w > 0 && row0_need <= cells;

    let (top_art, bot_art, col_w) = if use_art {
        (r0, r1, art_w)
    } else if !wordmark.ascii.is_empty() && cell_width(&wordmark.ascii) <= cells {
        (wordmark.ascii.as_str(), "", cell_width(&wordmark.ascii))
    } else {
        return Vec::new();
    };

    let mut row0 = Line::new().push(Tone::Strong, top_art);
    if let Some(v) = version {
        let pad = col_w.saturating_sub(cell_width(top_art));
        let candidate = row0
            .clone()
            .plain(" ".repeat(pad + META_GAP))
            .push(Tone::Muted, v);
        if cell_width(&candidate.text()) <= cells {
            row0 = candidate;
        } else if !use_art {
            row0 = Line::new()
                .push(Tone::Strong, top_art)
                .cut(cells, look.glyphs);
        }
    }

    let mut out = vec![place_row(row0, wordmark.centered, cells)];

    if !bot_art.is_empty() || tagline.is_some() {
        let mut row1 = if !bot_art.is_empty() {
            Line::new().push(Tone::Strong, bot_art)
        } else {
            Line::new()
        };
        if let Some(t) = tagline {
            if !bot_art.is_empty() {
                let pad = col_w.saturating_sub(cell_width(bot_art));
                if col_w + META_GAP < cells {
                    row1 = row1
                        .plain(" ".repeat(pad + META_GAP))
                        .push(Tone::Muted, t)
                        .cut(cells, look.glyphs);
                }
            } else {
                row1 = Line::new().push(Tone::Muted, t).cut(cells, look.glyphs);
            }
        }
        out.push(place_row(row1, wordmark.centered, cells));
    } else {
        out.push(Line::new());
    }

    out
}

fn place_row(line: Line, centered: bool, cells: usize) -> Line {
    if !centered || line.text().is_empty() {
        return line;
    }
    let w = cell_width(&line.text());
    let before = cells.saturating_sub(w).div_ceil(2);
    line.under(&" ".repeat(before))
}
