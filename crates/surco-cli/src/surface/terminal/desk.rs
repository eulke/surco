//! Multi-pane workspace desk layout with rail, scrollable pane, and foot.

use super::card::Placed;
use super::pane::Spacing;
use super::screen::title_parts;
use super::{APART, Terminal, at_ends};
use surco_core::components::{Desk, Laid, Pane};
use surco_core::width::cell_width;
use surco_core::{Glyphs, Line, Look, Tone, Width};

const MARGIN: usize = 1;
const RULE: usize = 3;
const WIDE: usize = 90;
const RAIL_TENTHS: usize = 3;
const RAIL_LEAST: usize = 28;
const RAIL_MOST: usize = 44;
const PANE_MOST: usize = 120;
const ROOM_TO_READ: usize = 10;
const LEAST_TO_READ: usize = 5;
const LEAST_TITLE: usize = 20;
const PANE_HEAD: usize = 2;

struct Measures {
    rail: Option<usize>,
    pane: usize,
    whole: usize,
}

impl Measures {
    fn of(columns: usize) -> Self {
        let inner = columns.saturating_sub(2 * MARGIN);
        let rail =
            (columns >= WIDE).then(|| (columns * RAIL_TENTHS / 10).clamp(RAIL_LEAST, RAIL_MOST));
        let beside = rail.map_or(0, |rail| rail + RULE);
        let pane = inner.saturating_sub(beside).min(PANE_MOST);
        Measures {
            rail,
            pane,
            whole: beside + pane,
        }
    }
}

#[allow(dead_code)]
pub(crate) fn pane_cells(look: &Look) -> usize {
    Measures::of(look.width.cells()).pane
}

pub(crate) fn drawn_whole(desk: &Desk, look: &Look) -> Vec<Line> {
    drawn(desk, look, whole_rows(desk, look)).lines
}

fn whole_rows(desk: &Desk, look: &Look) -> usize {
    let measures = Measures::of(look.width.cells());
    let head = 2 + usize::from(desk.gist.is_some()) + usize::from(desk.asked.is_some());
    let foot = foot::foot_lines(desk, look, measures.whole).0.len();
    let pane = PANE_HEAD + pane_lines(&desk.pane, look, measures.pane).len();
    let rail = measures
        .rail
        .map_or(0, |cells| rail::rail_length(&desk.rail, look, cells));
    head + pane.max(rail).max(ROOM_TO_READ) + foot
}

pub(crate) fn drawn(desk: &Desk, look: &Look, most: usize) -> Placed {
    spaced(desk, look, most, Spacing::Aired)
}

pub(super) fn drawn_close(desk: &Desk, look: &Look, most: usize) -> Placed {
    let across = Look {
        width: Width::exact(look.width.cells()),
        ..*look
    };
    spaced(desk, &across, most, Spacing::Close)
}

fn spaced(desk: &Desk, look: &Look, most: usize, spacing: Spacing) -> Placed {
    let measures = Measures::of(look.width.cells());
    let glyphs = look.glyphs;
    let (mut foot_rows, mut cursor) = foot::foot_lines(desk, look, measures.whole);
    let mut head = head_lines(desk, glyphs, measures.whole, most, foot_rows.len());
    let spacing = match most.saturating_sub(head.len() + foot_rows.len()) < LEAST_TO_READ {
        true => Spacing::Close,
        false => spacing,
    };
    if spacing == Spacing::Close {
        head.pop();
        if !foot_rows.is_empty() {
            foot_rows.remove(0);
        }
        cursor = cursor.map(|(row, cell)| (row.saturating_sub(1), cell));
    }
    let height = most.saturating_sub(head.len() + foot_rows.len());
    let (middle, laid) = middle(desk, look, &measures, (height, spacing));
    let above = head.len() + middle.len();
    let margin = " ".repeat(MARGIN);
    let mut lines: Vec<Line> = head
        .into_iter()
        .chain(middle)
        .chain(foot_rows)
        .map(|line| match line.text().is_empty() {
            true => line,
            false => line.under(&margin),
        })
        .collect();
    lines.truncate(most);
    Placed {
        lines,
        cursor: cursor
            .map(|(row, cell)| (above + row, MARGIN + cell))
            .filter(|(row, _)| *row < most),
        laid: Some(laid),
    }
}

fn middle(
    desk: &Desk,
    look: &Look,
    measures: &Measures,
    (height, spacing): (usize, Spacing),
) -> (Vec<Line>, Laid) {
    let glyphs = look.glyphs;
    let has_rail = measures.rail.is_some();
    let at = PaneAt {
        cells: measures.pane,
        height,
        has_rail,
        spacing,
    };
    let (pane, laid) = pane_rows(&desk.pane, look, at);
    let lines = match measures.rail {
        Some(cells) => {
            let rule = format!(" {} ", glyphs.gutter());
            let rail = rail::rail_rows(&desk.rail, look, cells, height);
            rail.into_iter()
                .zip(pane)
                .map(|(rail, row)| {
                    Line::new()
                        .then(rail)
                        .push(Tone::Faint, rule.as_str())
                        .then(row)
                })
                .collect()
        }
        None => pane,
    };
    (lines, laid)
}

fn head_lines(desk: &Desk, glyphs: Glyphs, measure: usize, most: usize, foot: usize) -> Vec<Line> {
    let mut gist = desk
        .gist
        .as_deref()
        .map(|gist| Line::new().push(Tone::Plain, gist).cut(measure, glyphs));
    let mut asked = desk.asked.as_deref().map(|asked| {
        let line = Line::new().push(Tone::Muted, "you asked").plain("  ");
        line.push(Tone::Plain, asked).cut(measure, glyphs)
    });
    let left = |gist: &Option<Line>, asked: &Option<Line>| {
        let shown = 2 + foot + usize::from(gist.is_some()) + usize::from(asked.is_some());
        most.saturating_sub(shown)
    };
    if left(&gist, &asked) < ROOM_TO_READ {
        asked = None;
    }
    if left(&gist, &asked) < ROOM_TO_READ {
        gist = None;
    }
    let mut head = vec![title_row(desk, glyphs, measure)];
    head.extend(gist);
    head.extend(asked);
    head.push(Line::new());
    head
}

fn title_row(desk: &Desk, glyphs: Glyphs, measure: usize) -> Line {
    let title = title_parts(&desk.title, measure, glyphs, Tone::Strong);
    let Some(edge) = desk.edge.as_deref() else {
        return title;
    };
    let whole = desk.title.join(&glyphs.spaced_sep());
    match cell_width(&whole) + APART + cell_width(edge) <= measure {
        true => at_ends(title, Some(Line::new().push(Tone::Muted, edge)), measure),
        false => title,
    }
}

fn pane_title_row(pane: &Pane, glyphs: Glyphs, cells: usize, has_rail: bool) -> Line {
    let sep = glyphs.spaced_sep();
    let place = if has_rail {
        None
    } else {
        pane.place.as_deref()
    };
    let parts: Vec<&str> = place.into_iter().chain(pane.edge.as_deref()).collect();
    let title = Line::new().push(Tone::Strong, pane.title.as_str());
    if parts.is_empty() {
        return title.cut(cells, glyphs);
    }
    let end = Line::new().push(Tone::Muted, parts.join(sep.as_str()));
    let room = cells.saturating_sub(cell_width(&end.text()) + APART);
    if room >= LEAST_TITLE || cell_width(&title.text()) <= room {
        at_ends(title.cut(room, glyphs), Some(end), cells)
    } else {
        title.cut(cells, glyphs)
    }
}

struct PaneAt {
    cells: usize,
    height: usize,
    has_rail: bool,
    spacing: Spacing,
}

fn pane_rows(pane: &Pane, look: &Look, at: PaneAt) -> (Vec<Line>, Laid) {
    let PaneAt {
        cells,
        height,
        has_rail,
        spacing,
    } = at;
    let mut rows = vec![pane_title_row(pane, look.glyphs, cells, has_rail)];
    if spacing == Spacing::Aired {
        rows.push(Line::new());
    }
    let page = height.saturating_sub(rows.len());
    let (body, laid) = Terminal::on(measure(look, cells)).scrolled(&pane.doc, pane.sight, page);
    rows.extend(body);
    rows.truncate(height);
    rows.resize(height, Line::new());
    (rows, laid)
}

fn pane_lines(pane: &Pane, look: &Look, cells: usize) -> Vec<Line> {
    Terminal::on(measure(look, cells)).lines(&pane.doc)
}

fn measure(look: &Look, cells: usize) -> Look {
    Look {
        width: Width::row(cells, None),
        ..*look
    }
}

mod foot;
mod rail;
