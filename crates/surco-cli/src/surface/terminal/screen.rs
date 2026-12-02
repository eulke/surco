//! Screen chrome: trail, tally, rule, region title, edge, noted, and window title.

use super::{APART, Terminal, at_ends};
use surco_core::components::{Count, Noted, Region, Screen, Tally};
use surco_core::diagram::Stroke;
use surco_core::doc::Doc;
use surco_core::glyphs::{Glyphs, InAscii, Plow};
use surco_core::width::cell_width;
use surco_core::{Line, Tone};

const NOTHING_NEEDS_YOU: &str = "nothing needs you";

pub(super) fn noted_said(noted: &Noted, glyphs: Glyphs) -> Line {
    Line::new()
        .push(noted.mark.tone(), glyphs.mark(noted.mark).to_string())
        .plain(format!(" {}", noted.said))
}

impl Terminal {
    /// Trail from outermost place to innermost, plus status tally at the far end.
    #[must_use]
    pub fn trail(&self, trail: &[String], tally: &Tally) -> Line {
        let glyphs = self.look.glyphs;
        let cells = self.look.width.cells();
        let within = format!(" {} ", glyphs.within());
        let places = trail
            .iter()
            .enumerate()
            .fold(Line::new(), |line, (at, place)| match at {
                0 => line.push(Tone::Strong, place.as_str()),
                _ => line
                    .push(Tone::Muted, within.as_str())
                    .push(Tone::Plain, place.as_str()),
            });
        let beside =
            |tally: &Line| cell_width(&places.text()) + APART + cell_width(&tally.text()) <= cells;
        let counted_line = match tally {
            Tally::Uncounted => return places.cut(cells, glyphs),
            Tally::Counted(counts) if counts.is_empty() => {
                Line::new().push(Tone::Muted, NOTHING_NEEDS_YOU)
            }
            Tally::Counted(counts) => match counted(counts, glyphs, TallyWords::Kept) {
                whole if beside(&whole) => whole,
                _ => counted(counts, glyphs, TallyWords::GivenWay),
            },
        };
        let counted_line = counted_line.cut(cells, glyphs);
        let room = cells.saturating_sub(cell_width(&counted_line.text()) + APART);
        at_ends(places.cut(room, glyphs), Some(counted_line), cells)
    }

    /// Renders `about` spanning across a screen in at most `rows` rows without
    /// blank lines between blocks.
    #[must_use]
    pub fn across(&self, about: &Doc, rows: usize) -> Vec<Line> {
        let mut band: Vec<Line> = about
            .blocks()
            .iter()
            .flat_map(|block| self.block(block))
            .collect();
        band.truncate(rows);
        band
    }

    /// Full-width faint horizontal rule under a trail or header.
    #[must_use]
    pub fn rule(&self) -> Line {
        let stroke = self.look.glyphs.furrow(Plow::Ahead);
        Line::new().push(
            Tone::Faint,
            stroke.to_string().repeat(self.look.width.cells()),
        )
    }

    /// Vertical divider between side and main regions.
    #[must_use]
    pub fn edge(&self) -> Line {
        let upright = self
            .look
            .glyphs
            .joint(true, true, false, false, Stroke::Open);
        Line::new().push(Tone::Faint, format!(" {upright} "))
    }

    /// Region title row with optional far-end edge label.
    #[must_use]
    pub fn title(&self, region: &Region, focused: bool) -> Line {
        let glyphs = self.look.glyphs;
        let cells = self.look.width.cells();
        let first = match focused {
            true => Tone::Strong,
            false => Tone::Muted,
        };
        let Some(edge) = &region.edge else {
            return title_parts(&region.title, cells, glyphs, first);
        };
        let edge = Line::new()
            .push(Tone::Muted, edge.as_str())
            .cut(cells, glyphs);
        let room = cells.saturating_sub(cell_width(&edge.text()) + APART);
        at_ends(
            title_parts(&region.title, room, glyphs, first),
            Some(edge),
            cells,
        )
    }

    /// Single-row notice truncated to this terminal's width.
    #[must_use]
    pub fn noted(&self, noted: &Noted) -> Line {
        noted_said(noted, self.look.glyphs).cut(self.look.width.cells(), self.look.glyphs)
    }

    /// Host window title for `screen`, folded to ASCII when `look.glyphs` is `Ascii`.
    #[must_use]
    pub fn window_title(&self, screen: &Screen) -> Option<String> {
        match self.look.glyphs {
            Glyphs::Ascii => screen.title.in_ascii(),
            Glyphs::Unicode => screen.title.clone(),
        }
    }
}

#[derive(Clone, Copy)]
enum TallyWords {
    Kept,
    GivenWay,
}

fn counted(counts: &[Count], glyphs: Glyphs, words: TallyWords) -> Line {
    let sep = glyphs.spaced_sep();
    counts
        .iter()
        .enumerate()
        .fold(Line::new(), |line, (at, count)| {
            let mark = count.status.mark;
            let line = match at {
                0 => line,
                _ => line.push(Tone::Muted, sep.as_str()),
            };
            let figure = match words {
                TallyWords::Kept => count.said(),
                TallyWords::GivenWay => count.count.to_string(),
            };
            line.push(
                count.status.tone(),
                format!("{} {figure}", glyphs.mark(mark)),
            )
        })
}

pub(super) fn title_parts(parts: &[String], cells: usize, glyphs: Glyphs, first: Tone) -> Line {
    let sep = glyphs.spaced_sep();
    let mut width = 0;
    let kept = parts
        .iter()
        .enumerate()
        .take_while(|(at, part)| {
            let joint = if *at == 0 { 0 } else { cell_width(&sep) };
            width += joint + cell_width(part);
            width <= cells
        })
        .count();
    match parts.first() {
        None => Line::new(),
        Some(name) if kept == 0 => Line::new().push(first, name.as_str()).cut(cells, glyphs),
        Some(_) => {
            parts[..kept]
                .iter()
                .enumerate()
                .fold(Line::new(), |line, (at, part)| match at {
                    0 => line.push(first, part.as_str()),
                    _ => line
                        .push(Tone::Muted, sep.as_str())
                        .push(Tone::Muted, part.as_str()),
                })
        }
    }
}
