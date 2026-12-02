//! Interactive decision card rendering with embedded blocks, badges, and
//! rounds.

use super::{Terminal, at_ends};
use surco_core::components::{Card, CardBadge, CardBody, Choices, Laid, TypedRow};
use surco_core::width::cell_width;
use surco_core::{Fill, Glyphs, Line, Look, Mark, Tone, Width};

/// A prompt's rendered lines, cursor coordinate `(row, col)` when a text field
/// has focus, and optional scroll state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub lines: Vec<Line>,
    pub cursor: Option<(usize, usize)>,
    pub laid: Option<Laid>,
}

const EDGE: usize = 2;
const HEAD_GAP: usize = 2;
const LEAST_QUESTION: usize = 20;
const MARKED: usize = 2;
const THEN_MARGIN: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Keeping {
    Everything,
    Spare,
    OneRowEach,
    TheQuestion,
    TheRound,
    TheRoundAlone,
}

impl Keeping {
    fn headless(self) -> bool {
        matches!(self, Keeping::TheRound | Keeping::TheRoundAlone)
    }
}

pub(super) fn drawn(card: &Card, look: &Look, most: usize) -> Placed {
    let cells = look.width.cells();
    if most == 0 || cells < EDGE {
        return Placed {
            lines: Vec::new(),
            cursor: None,
            laid: None,
        };
    }
    let whole_placed = laid_out(card, look, most, Keeping::Everything);
    let short = match card.body {
        CardBody::Round(_) => [Keeping::Spare, Keeping::TheRound, Keeping::TheRoundAlone],
        _ => [Keeping::Spare, Keeping::OneRowEach, Keeping::TheQuestion],
    };
    let placed = short.into_iter().fold(whole_placed, |placed, keeping| {
        match placed.lines.len() <= most {
            true => placed,
            false => laid_out(card, look, most, keeping),
        }
    });
    let mut lines: Vec<Line> = placed
        .lines
        .into_iter()
        .map(|row| on_the_edge(row, look.glyphs, cells))
        .collect();
    lines.truncate(most);
    Placed {
        cursor: placed
            .cursor
            .filter(|&(row, cell)| row < lines.len() && cell < cells),
        lines,
        laid: None,
    }
}

pub(crate) fn whole(card: &Card, look: &Look) -> usize {
    laid_out(card, look, usize::MAX, Keeping::Everything)
        .lines
        .len()
}

pub(crate) fn least(card: &Card, look: &Look) -> usize {
    laid_out(card, look, usize::MAX, Keeping::OneRowEach)
        .lines
        .len()
}

pub(crate) fn typed_room(look: &Look) -> usize {
    look.width.cells().saturating_sub(EDGE)
}

fn laid_out(card: &Card, look: &Look, most: usize, keeping: Keeping) -> Placed {
    let room = look.width.cells().saturating_sub(EDGE);
    let spaced = keeping == Keeping::Everything;
    let head = head(card, look, room, keeping);
    let foot = foot::lines(card, look, room, keeping);
    let whole_reason = match spaced {
        true => reason(card, look, room, usize::MAX),
        false => Vec::new(),
    };
    let left =
        most.saturating_sub(head.len() + whole_reason.len() + usize::from(spaced) + foot.len());
    let (middle, cursor) = middle(card, look, room, left, keeping);
    let reason_lines = match (spaced, keeping.headless()) {
        (true, _) => whole_reason,
        (false, true) => Vec::new(),
        (false, false) => {
            let rows = most.saturating_sub(head.len() + middle.len() + foot.len());
            reason(card, look, room, rows)
        }
    };
    let parted = spaced && !(middle.is_empty() && foot.is_empty());
    let over = head.len() + reason_lines.len() + usize::from(parted);
    Placed {
        cursor: cursor.map(|(row, cell)| (over + row, EDGE + cell)),
        lines: head
            .into_iter()
            .chain(reason_lines)
            .chain(parted.then(Line::new))
            .chain(middle)
            .chain(foot)
            .collect(),
        laid: None,
    }
}

fn middle(
    card: &Card,
    look: &Look,
    room: usize,
    left: usize,
    keeping: Keeping,
) -> (Vec<Line>, Option<(usize, usize)>) {
    match &card.body {
        CardBody::Choosing { choices, then } => {
            let route = then
                .as_deref()
                .filter(|then| keeping == Keeping::Everything && !then.is_empty())
                .filter(|_| !card.legend.is_empty())
                .map(|then| then_lines(then, room));
            let route_rows = route.as_ref().map_or(0, |route| route.len() + 1);
            let one_row_each = matches!(keeping, Keeping::OneRowEach | Keeping::TheQuestion);
            let mut mid = match one_row_each {
                true => options::choices_fitted(
                    choices,
                    look,
                    room,
                    left.saturating_sub(route_rows),
                    Said::Cut,
                ),
                false => options::choices_lines(choices, look, room, usize::MAX, Said::Wrapped),
            };
            if let Some(route) = route {
                mid.push(Line::new());
                mid.extend(route);
            }
            (mid, None)
        }
        CardBody::Saying {
            choices,
            asks,
            typed,
            refused,
        } => {
            let words = Words {
                asks,
                typed,
                refused: refused.as_deref(),
            };
            saying(choices, &words, (left, keeping), look, room)
        }
        CardBody::Round(rows) => round::lines(rows, look, room, left, !keeping.headless()),
    }
}

fn head(card: &Card, look: &Look, room: usize, keeping: Keeping) -> Vec<Line> {
    let question = Line::new().push(Tone::Strong, card.question.as_str());
    if keeping.headless() {
        return Vec::new();
    }
    if keeping != Keeping::Everything {
        return vec![question_row(card, question, room, look.glyphs)];
    }
    let mut lines = marked(Mark::NeedsYou, question, room, look.glyphs);
    if let Some(edge) = &card.edge {
        place_edge(&mut lines, edge, room, look.glyphs);
    }
    lines
}

fn question_row(card: &Card, question: Line, room: usize, glyphs: Glyphs) -> Line {
    let opened = |cells: usize| {
        Line::new()
            .push(
                Mark::NeedsYou.tone(),
                glyphs.mark(Mark::NeedsYou).to_string(),
            )
            .plain(" ")
            .then(question.cut(cells, glyphs))
    };
    let needs = cell_width(&question.text());
    let beside = card
        .edge
        .as_deref()
        .map(|edge| {
            (
                edge,
                room.saturating_sub(MARKED + HEAD_GAP + cell_width(edge)),
            )
        })
        .filter(|(_, cells)| *cells >= LEAST_QUESTION.min(needs).max(1));
    match beside {
        Some((edge, cells)) => at_ends(
            opened(cells),
            Some(Line::new().push(Tone::Muted, edge)),
            room,
        ),
        None => opened(room.saturating_sub(MARKED)),
    }
}

fn reason(card: &Card, look: &Look, room: usize, rows: usize) -> Vec<Line> {
    let glyphs = look.glyphs;
    let mut wrapped: Vec<Line> = card
        .about
        .iter()
        .filter(|about| !about.is_empty())
        .flat_map(|about| Line::new().plain(about.as_str()).wrap(room))
        .collect();

    if !card.blocks.is_empty() {
        let inner = Terminal::on(Look {
            width: Width::exact(room),
            ..*look
        });
        let embedded = inner.in_rhythm(&card.blocks);
        if !wrapped.is_empty() && !embedded.is_empty() {
            wrapped.push(Line::new());
        }
        wrapped.extend(embedded);
    }

    if let Some(badge) = &card.badge {
        if !wrapped.is_empty() {
            wrapped.push(Line::new());
        }
        wrapped.push(badge_line(badge, room, glyphs));
    }

    if wrapped.len() <= rows {
        return wrapped;
    }
    let Some(last) = rows.checked_sub(1) else {
        return Vec::new();
    };
    let rest: Vec<String> = wrapped.drain(last..).map(|line| line.text()).collect();
    wrapped.push(Line::new().plain(rest.join(" ")).cut(room, glyphs));
    wrapped
}

fn badge_line(badge: &CardBadge, room: usize, glyphs: Glyphs) -> Line {
    let tone = badge.mark.tone();
    let mut line = Line::new()
        .push(tone, glyphs.mark(badge.mark).to_string())
        .plain(" ")
        .push(tone, badge.label.as_str());
    if let Some(detail) = badge.detail.as_deref().filter(|d| !d.trim().is_empty()) {
        line = line.push(Tone::Muted, format!(" ({detail})"));
    }
    line.cut(room, glyphs)
}

fn place_edge(head: &mut Vec<Line>, edge: &str, room: usize, glyphs: Glyphs) {
    let first = cell_width(&head[0].text());
    let edge_cells = cell_width(edge);
    match first + HEAD_GAP + edge_cells <= room {
        true => {
            let gap = " ".repeat(room - first - edge_cells);
            let row = std::mem::take(&mut head[0])
                .plain(gap)
                .push(Tone::Muted, edge);
            head[0] = row;
        }
        false => head.push(Line::new().push(Tone::Muted, cut_to(edge, room, glyphs))),
    }
}

struct Words<'c> {
    asks: &'c str,
    typed: &'c TypedRow,
    refused: Option<&'c str>,
}

fn saying(
    choices: &Choices,
    words: &Words<'_>,
    (left, keeping): (usize, Keeping),
    look: &Look,
    room: usize,
) -> (Vec<Line>, Option<(usize, usize)>) {
    let boxed = super::typed::drawn(words.typed, typed_room(look), look.glyphs, Some(words.asks));
    let refusal = words
        .refused
        .map(|refused| marked(Mark::Failed, Line::new().plain(refused), room, look.glyphs))
        .unwrap_or_default();
    let mut lines = match keeping {
        Keeping::OneRowEach | Keeping::TheQuestion => {
            let under = boxed.lines.len() + refusal.len();
            options::choices_fitted(choices, look, room, left.saturating_sub(under), Said::Cut)
        }
        Keeping::Everything | Keeping::Spare | Keeping::TheRound | Keeping::TheRoundAlone => {
            options::choices_lines(choices, look, room, usize::MAX, Said::Wrapped)
        }
    };
    let field_at = lines.len();
    let cursor = boxed.cursor.map(|(row, cell)| (field_at + row, cell));
    lines.extend(boxed.lines);
    lines.extend(refusal);
    (lines, cursor)
}

pub(super) fn marked(mark: Mark, text: Line, room: usize, glyphs: Glyphs) -> Vec<Line> {
    text.wrap(room.saturating_sub(MARKED))
        .into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => Line::new()
                .push(mark.tone(), glyphs.mark(mark).to_string())
                .plain(" ")
                .then(part),
            _ => part.under(surco_core::width::INDENT),
        })
        .collect()
}

fn then_lines(then: &str, room: usize) -> Vec<Line> {
    Line::new()
        .plain(then)
        .wrap(room.saturating_sub(THEN_MARGIN))
        .into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => Line::new().push(Tone::Muted, "then").plain("  ").then(part),
            _ => part.under(&" ".repeat(THEN_MARGIN)),
        })
        .collect()
}

fn on_the_edge(row: Line, glyphs: Glyphs, cells: usize) -> Line {
    let fill = row.fill().unwrap_or(Fill::Tint);
    let edge = Line::new().push(Tone::NeedsYou, glyphs.decision_edge().to_string());
    let drawn = match row.text().is_empty() {
        true => edge,
        false => edge.plain(" ").then(row),
    };
    drawn.cut(cells, glyphs).filled(fill)
}

mod foot;
pub(super) mod options;
use options::{Said, cut_to};

mod round;
pub use round::said_whole;
