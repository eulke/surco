//! Multi-step question round rendering inside a [`Card`].

use super::super::Terminal;
use super::super::asked::{Columns, filter_cursor, filter_row, listed};
use surco_core::components::{Choices, RoundRow, RoundState, TypedRow};
use surco_core::width::cell_width;
use surco_core::{Glyphs, Hidden, Line, Look, Mark, Tone};

const MARK: usize = 2;
const UNDER: usize = 4;
const BESIDE: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fold {
    Nothing,
    Above,
    AboveAndUnder,
    AskedOnOneRow,
    NoFilterRow,
    Windowed,
}

const FOLDS: [Fold; 5] = [
    Fold::Above,
    Fold::AboveAndUnder,
    Fold::AskedOnOneRow,
    Fold::NoFilterRow,
    Fold::Windowed,
];

struct Open<'a> {
    at: usize,
    choices: Option<&'a Choices>,
    filter: Option<&'a str>,
}

struct Drawn<'a> {
    lines: Vec<Line>,
    cursor: Option<(usize, usize)>,
    list: Option<Open<'a>>,
}

impl<'a> Drawn<'a> {
    fn at_rest(lines: Vec<Line>) -> Self {
        Drawn {
            lines,
            cursor: None,
            list: None,
        }
    }
}

pub(crate) fn typed_room_in_round(look: &Look) -> usize {
    super::typed_room(look).saturating_sub(UNDER)
}

/// Formats a completed round question with its answer wrapped under the done
/// mark.
#[must_use]
pub fn said_whole(asked: &str, said: &str, look: &Look) -> Vec<Line> {
    let text = Line::new()
        .push(Tone::Plain, asked)
        .plain(" ".repeat(BESIDE))
        .push(Tone::Strong, said);
    opened(
        Mark::Done,
        Tone::Done,
        text,
        look.width.cells(),
        look.glyphs,
    )
}

pub(super) fn lines(
    rows: &[RoundRow],
    look: &Look,
    room: usize,
    most: usize,
    headed: bool,
) -> (Vec<Line>, Option<(usize, usize)>) {
    let deepest = match headed {
        true => Fold::AboveAndUnder,
        false => Fold::Windowed,
    };
    let mut drawn = laid_out(rows, look, room, Fold::Nothing, most);
    for fold in FOLDS.into_iter().take_while(|fold| *fold <= deepest) {
        if drawn.0.len() > most {
            drawn = laid_out(rows, look, room, fold, most);
        }
    }
    drawn
}

fn laid_out(
    rows: &[RoundRow],
    look: &Look,
    room: usize,
    fold: Fold,
    most: usize,
) -> (Vec<Line>, Option<(usize, usize)>) {
    let drawn = rows_drawn(rows, look, room, fold);
    let fixed: usize = drawn.iter().map(|row| row.lines.len()).sum();
    let left = most.saturating_sub(fixed);
    let mut lines: Vec<Line> = Vec::new();
    let mut cursor = None;
    for row in drawn {
        let start = lines.len();
        if let Some((at, cell)) = row.cursor {
            cursor = Some((start + at, cell));
        }
        let mut own = row.lines;
        if let Some(open) = row.list {
            let room = room.saturating_sub(UNDER);
            if narrowed_on(&open, fold) && room > 0 {
                let lands = filter_cursor(open.filter, look.glyphs, room);
                cursor = Some((start + open.at, UNDER + lands));
            }
            let shown = list(&open, look, room, fold, left);
            own.splice(open.at..open.at, shown.into_iter().map(indented));
        }
        lines.extend(own);
    }
    (lines, cursor)
}

fn list(open: &Open, look: &Look, room: usize, fold: Fold, left: usize) -> Vec<Line> {
    let narrowed = narrowed_on(open, fold).then(|| filter_row(open.filter, look.glyphs, room));
    let budget = match fold {
        Fold::Windowed => left.saturating_sub(usize::from(narrowed.is_some())),
        _ => usize::MAX,
    };
    narrowed
        .into_iter()
        .chain(listed(
            open.choices,
            look,
            (room, Columns::over(&Terminal::on(*look))),
            budget,
        ))
        .collect()
}

fn narrowed_on(open: &Open, fold: Fold) -> bool {
    fold < Fold::NoFilterRow || open.filter.is_some()
}

fn rows_drawn<'a>(rows: &'a [RoundRow], look: &Look, room: usize, fold: Fold) -> Vec<Drawn<'a>> {
    let at = rows
        .iter()
        .position(|row| {
            matches!(
                row.state,
                RoundState::Typing { .. } | RoundState::Picking { .. }
            )
        })
        .unwrap_or(rows.len());
    let (above, rest) = rows.split_at(at);
    let (turn, under) = match rest.split_first() {
        Some((turn, under)) => (Some(turn), under),
        None => (None, rest),
    };
    let side = |part: &'a [RoundRow], hidden: Hidden, folds: bool| -> Vec<Drawn<'a>> {
        match folds {
            true => Line::hidden(part.len(), hidden, look.glyphs)
                .map(|count| Drawn::at_rest(vec![count.cut(room, look.glyphs)]))
                .into_iter()
                .collect(),
            false => part
                .iter()
                .map(|row| whole(row, look, room, fold))
                .collect(),
        }
    };
    let mut drawn = side(above, Hidden::Above, fold >= Fold::Above);
    drawn.extend(turn.map(|row| whole(row, look, room, fold)));
    drawn.extend(side(under, Hidden::Under, fold >= Fold::AboveAndUnder));
    drawn
}

fn whole<'a>(row: &'a RoundRow, look: &Look, room: usize, fold: Fold) -> Drawn<'a> {
    let glyphs = look.glyphs;
    let note = row.note.as_deref();
    match &row.state {
        RoundState::Answered(said) => {
            let status = row.resolved_status();
            Drawn::at_rest(vec![answer(
                &row.asked,
                said,
                room,
                glyphs,
                status.mark,
                status.tone(),
            )])
        }
        RoundState::Ahead => {
            let status = row.resolved_status();
            let question = asking(&row.asked, Tone::Muted, note, room.saturating_sub(MARK));
            Drawn::at_rest(marked(status.mark, status.tone(), question, glyphs))
        }
        RoundState::Typing { typed, refused } => typing(row, typed, refused, look, room, fold),
        RoundState::Picking {
            choices,
            filter,
            refused,
        } => picking(row, choices, filter, refused, look, room, fold),
    }
}

fn answer(asked: &str, said: &str, room: usize, glyphs: Glyphs, mark: Mark, tone: Tone) -> Line {
    let free = room.saturating_sub(MARK + BESIDE);
    let answer_cells = cell_width(said).min(free.saturating_sub(cell_width(asked).min(free / 2)));
    let asked_cells = free - answer_cells;
    Line::new()
        .push(tone, glyphs.mark(mark).to_string())
        .plain(" ")
        .then(
            Line::new()
                .push(Tone::Plain, asked)
                .cut(asked_cells, glyphs),
        )
        .plain(" ".repeat(BESIDE))
        .then(
            Line::new()
                .push(Tone::Strong, said)
                .cut(answer_cells, glyphs),
        )
        .cut(room, glyphs)
}

fn asking(asked: &str, tone: Tone, note: Option<&str>, cells: usize) -> Vec<Line> {
    let mut lines = Line::new().push(tone, asked).wrap(cells);
    let Some(note) = note else {
        return lines;
    };
    let last = lines.pop().unwrap_or_default();
    let room = cells.saturating_sub(cell_width(&last.text()) + BESIDE);
    let words: Vec<&str> = note.split_whitespace().collect();
    let mut used = 0;
    let beside = words
        .iter()
        .take_while(|word| {
            used += cell_width(word) + usize::from(used > 0);
            used <= room
        })
        .count();
    let rest = Line::new().push(Tone::Muted, words[beside..].join(" "));
    match beside {
        0 => lines.push(last),
        _ => lines.push(
            last.plain(" ".repeat(BESIDE))
                .push(Tone::Muted, words[..beside].join(" ")),
        ),
    }
    lines.extend(
        (beside < words.len())
            .then(|| rest.wrap(cells))
            .into_iter()
            .flatten(),
    );
    lines
}

fn asking_on_one_row(
    asked: &str,
    tone: Tone,
    note: Option<&str>,
    cells: usize,
    glyphs: Glyphs,
) -> Line {
    let question = Line::new().push(tone, asked);
    let line = match note {
        Some(note) => question.plain(" ".repeat(BESIDE)).push(Tone::Muted, note),
        None => question,
    };
    line.cut(cells, glyphs)
}

fn opened(mark: Mark, tone: Tone, text: Line, room: usize, glyphs: Glyphs) -> Vec<Line> {
    marked(mark, tone, text.wrap(room.saturating_sub(MARK)), glyphs)
}

fn marked(mark: Mark, tone: Tone, parts: Vec<Line>, glyphs: Glyphs) -> Vec<Line> {
    parts
        .into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => mark_opening(mark, tone, glyphs).then(part),
            _ => part.under(&" ".repeat(MARK)),
        })
        .collect()
}

fn mark_opening(mark: Mark, tone: Tone, glyphs: Glyphs) -> Line {
    Line::new()
        .push(tone, glyphs.mark(mark).to_string())
        .plain(" ")
}

fn being_answered(row: &RoundRow, look: &Look, room: usize, fold: Fold) -> Vec<Line> {
    let (asked, note, cells) = (&row.asked, row.note.as_deref(), room.saturating_sub(MARK));
    let question = match fold >= Fold::AskedOnOneRow {
        true => vec![asking_on_one_row(
            asked,
            Tone::Strong,
            note,
            cells,
            look.glyphs,
        )],
        false => asking(asked, Tone::Strong, note, cells),
    };
    let status = row.resolved_status();
    marked(status.mark, status.tone(), question, look.glyphs)
}

fn typing<'a>(
    row: &RoundRow,
    typed: &TypedRow,
    refused: &[String],
    look: &Look,
    room: usize,
    fold: Fold,
) -> Drawn<'a> {
    let mut lines = being_answered(row, look, room, fold);
    let field_at = lines.len();
    let boxed = super::super::typed::drawn(typed, typed_room_in_round(look), look.glyphs, None);
    let cursor = boxed
        .cursor
        .map(|(row, cell)| (field_at + row, UNDER + cell));
    lines.extend(boxed.lines.into_iter().map(indented));
    lines.extend(refusals(refused, room, look.glyphs));
    Drawn {
        lines,
        cursor,
        list: None,
    }
}

fn picking<'a>(
    row: &'a RoundRow,
    choices: &'a Option<Choices>,
    filter: &'a Option<String>,
    refused: &[String],
    look: &Look,
    room: usize,
    fold: Fold,
) -> Drawn<'a> {
    let mut lines = being_answered(row, look, room, fold);
    let at = lines.len();
    lines.extend(refusals(refused, room, look.glyphs));
    Drawn {
        lines,
        cursor: None,
        list: Some(Open {
            at,
            choices: choices.as_ref(),
            filter: filter.as_deref(),
        }),
    }
}

fn refusals(refused: &[String], room: usize, glyphs: Glyphs) -> Vec<Line> {
    refused
        .iter()
        .flat_map(|said| {
            let text = Line::new().plain(said.as_str());
            opened(
                Mark::Failed,
                Tone::Failed,
                text,
                room.saturating_sub(UNDER),
                glyphs,
            )
        })
        .map(indented)
        .collect()
}

fn indented(line: Line) -> Line {
    line.under(&" ".repeat(UNDER))
}
