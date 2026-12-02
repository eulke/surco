//! Windowed event feed rendering.

use std::ops::Range;

use surco_core::components::{Feed, FeedRow, Laid, Sight};
use surco_core::width::cell_width;
use surco_core::{Glyphs, Hidden, Line, Look, Tone};

const APART: usize = 2;

pub(super) fn lines(feed: &Feed, look: &Look) -> Vec<Line> {
    said(feed, look.glyphs)
        .iter()
        .map(|row| row.cut(look.width.cells(), look.glyphs))
        .collect()
}

pub(super) fn said(feed: &Feed, glyphs: Glyphs) -> Vec<Line> {
    Line::hidden(feed.before, Hidden::Above, glyphs)
        .into_iter()
        .chain(subjected(feed, 0..feed.rows.len()))
        .chain(Line::hidden(feed.after, Hidden::Under, glyphs))
        .collect()
}

pub(super) fn whole(feed: &Feed) -> usize {
    feed.before + feed.rows.len() + feed.after
}

pub(super) fn windowed(feed: &Feed, look: &Look, sight: Sight, rows: usize) -> (Vec<Line>, Laid) {
    if rows == 0 {
        return (Vec::new(), Laid::default());
    }
    let total = whole(feed);
    let (first, last, most) = in_sight(total, sight.top, rows);
    let held_end = feed.before + feed.rows.len();
    let first = first.clamp(feed.before, held_end);
    let last = last.clamp(first, held_end);
    let (cells, glyphs) = (look.width.cells(), look.glyphs);
    let shown = subjected(feed, first - feed.before..last - feed.before)
        .into_iter()
        .map(|row| row.cut(cells, glyphs));
    let mut above = Line::hidden(first, Hidden::Above, glyphs);
    let mut under = Line::hidden(total - last, Hidden::Under, glyphs);
    let counted = usize::from(above.is_some()) + usize::from(under.is_some());
    if (last - first) + counted > rows {
        under = None;
    }
    if (last - first) + usize::from(above.is_some()) > rows {
        above = None;
    }
    let out = above
        .into_iter()
        .map(|a| a.cut(cells, glyphs))
        .chain(shown)
        .chain(under.map(|u| u.cut(cells, glyphs)))
        .collect();
    let laid = Laid {
        top: first,
        page: rows.saturating_sub(1),
        most,
    };
    (out, laid)
}

fn subjected(feed: &Feed, held: Range<usize>) -> Vec<Line> {
    let rows = &feed.rows[held];
    if feed.rows.iter().all(|row| row.subject.is_none()) {
        return rows.iter().map(|row| row.line.clone()).collect();
    }
    let widest = rows.iter().map(|row| cell_width(subject(row))).max();
    let column = widest.unwrap_or(0) + APART;
    rows.iter()
        .map(|row| {
            let tone = row
                .line
                .spans()
                .first()
                .map_or(Tone::Plain, |span| span.tone);
            let pad = column.saturating_sub(cell_width(subject(row)));
            let opening = format!("{}{}", subject(row), " ".repeat(pad));
            Line::new().push(tone, opening).then(row.line.clone())
        })
        .collect()
}

fn subject(row: &FeedRow) -> &str {
    row.subject.as_deref().unwrap_or_default()
}

fn in_sight(whole: usize, top: usize, rows: usize) -> (usize, usize, usize) {
    if whole <= rows {
        return (0, whole, 0);
    }
    let most = whole - rows.saturating_sub(1).max(1);
    let top = top.min(most);
    if top == most {
        return (top, whole, most);
    }
    let counts = usize::from(top > 0) + 1;
    let in_sight = rows.saturating_sub(counts).max(1);
    (top, top + in_sight, most)
}
