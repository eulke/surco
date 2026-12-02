//! Terminal rendering for [`SegmentBar`] and [`Gist`].

use surco_core::bars;
use surco_core::components::{Gist, Segment, SegmentBar, StatusMark};
use surco_core::glyphs::Plow;
use surco_core::width::{INDENT, cell_width, truncate, wrap_unbroken};
use surco_core::{Line, Look, Tone};

const LABEL_GAP: usize = 2;

pub(super) fn segment_bar_lines(bar: &SegmentBar, look: &Look) -> Vec<Line> {
    let width = look.width.cells();
    if bar.segments.is_empty() && bar.label.is_none() {
        let stroke = look.glyphs.furrow(Plow::Ahead);
        return vec![Line::new().push(Tone::Faint, stroke.to_string().repeat(width))];
    }
    vec![render_segment_bar(bar, width, look)]
}

pub(super) fn render_segment_bar(bar: &SegmentBar, room: usize, look: &Look) -> Line {
    let glyphs = look.glyphs;
    let label = bar.label.as_deref().filter(|l| !l.trim().is_empty());
    let bar_room = match label {
        Some(lbl) => room.saturating_sub(cell_width(lbl) + LABEL_GAP),
        None => room,
    };

    let mut line = if bar.segments.is_empty() {
        if bar_room > 0 {
            let stroke = glyphs.furrow(Plow::Ahead);
            Line::new().push(Tone::Faint, stroke.to_string().repeat(bar_room))
        } else {
            Line::new()
        }
    } else {
        draw_segments(&bar.segments, bar_room, bar.gapped, look)
    };

    if let Some(lbl) = label {
        if bar_room > 0 {
            line = line.plain("  ");
        }
        line = line.push(Tone::Plain, lbl);
    }

    if cell_width(&line.text()) > room {
        line.cut(room, glyphs)
    } else {
        line
    }
}

pub(super) fn draw_statuses(
    statuses: &[StatusMark],
    room: usize,
    gapped: bool,
    look: &Look,
) -> Line {
    let segments: Vec<Segment> = statuses
        .iter()
        .cloned()
        .map(|status| Segment::new(status, 1))
        .collect();
    draw_segments(&segments, room, gapped, look)
}

fn draw_segments(segments: &[Segment], room: usize, gapped: bool, look: &Look) -> Line {
    if segments.is_empty() || room == 0 {
        return Line::new();
    }
    let count = segments.len();
    let glyphs = look.glyphs;

    if count > room {
        let mut line = Line::new();
        for cell in 0..room {
            let start = cell * count / room;
            let end = (cell + 1) * count / room;
            if let Some(most) = segments
                .get(start..end)
                .unwrap_or_default()
                .iter()
                .max_by_key(|seg| seg.status.urgency)
            {
                line = line.push(
                    most.status.tone(),
                    glyphs.furrow(most.status.plow).to_string(),
                );
            }
        }
        return line;
    }

    let gap_cells = if gapped && count > 1 && room >= count.saturating_mul(2).saturating_sub(1) {
        count - 1
    } else {
        0
    };
    let track_w = room.saturating_sub(gap_cells);
    let weights: Vec<f64> = segments.iter().map(|s| f64::from(s.weight)).collect();
    let counts = bars::parts(&weights, track_w);

    let mut line = Line::new();
    for (idx, (seg, takes)) in segments.iter().zip(counts).enumerate() {
        if idx > 0 && gap_cells > 0 {
            line = line.plain(" ");
        }
        if takes > 0 {
            let ch = glyphs.furrow(seg.status.plow);
            line = line.push(seg.status.tone(), ch.to_string().repeat(takes));
        }
    }
    line
}

pub(super) fn gist_lines(gist: &Gist, look: &Look) -> Vec<Line> {
    let room = look.width.cells().saturating_sub(cell_width(INDENT));
    if gist.on_one_row {
        let row = Line::new().plain(INDENT).plain(gist.said.as_str());
        return vec![row.cut(look.width.cells(), look.glyphs)];
    }
    wrap_unbroken(&gist.said, room)
        .into_iter()
        .flat_map(|part| parted_after_a_slash(part, room))
        .map(|part| Line::new().plain(INDENT).plain(part))
        .collect()
}

fn parted_after_a_slash(mut row: String, room: usize) -> Vec<String> {
    let mut parts = Vec::new();
    while cell_width(&row) > room {
        let within = row
            .char_indices()
            .rev()
            .find(|(at, slash)| *slash == '/' && cell_width(&row[..=*at]) <= room)
            .map(|(at, _)| at);
        let Some(at) = within.filter(|at| at + 1 < row.len()) else {
            break;
        };
        let rest = row.split_off(at + 1);
        parts.push(std::mem::replace(&mut row, rest));
    }
    parts.push(row);
    parts
}

/// Truncates `text` only when it exceeds `room`, otherwise returns it unchanged.
#[allow(dead_code)]
pub(super) fn fit_if_wider(text: &str, room: usize, look: &Look) -> String {
    if cell_width(text) > room {
        truncate(text, room, look.glyphs)
    } else {
        text.to_string()
    }
}
