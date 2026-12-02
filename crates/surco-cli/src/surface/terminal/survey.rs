//! Multi-section interactive survey rendering.

use super::Terminal;
use super::card::Placed;
use super::pane::Paned;
use surco_core::components::{Laid, Survey, SurveyRow, SurveyValue, TypedInPlace};
use surco_core::width::{INDENT, cell_width, wrap};
use surco_core::{Glyphs, Hidden, Line, Tone, Width};

const GAP: usize = 2;
const CHOSEN_LEAD: usize = 3;
const MARK: usize = 2;

struct Unit {
    lines: Vec<Line>,
    counted: bool,
    blank: bool,
    pointed: bool,
    cursor: Option<(usize, usize)>,
}

impl Unit {
    fn blank() -> Unit {
        Unit {
            lines: vec![Line::new()],
            counted: false,
            blank: true,
            pointed: false,
            cursor: None,
        }
    }

    fn said(lines: Vec<Line>) -> Unit {
        Unit {
            lines,
            counted: false,
            blank: false,
            pointed: false,
            cursor: None,
        }
    }
}

impl Terminal {
    pub(super) fn survey(&self, survey: &Survey) -> Vec<Line> {
        if self.look.width.cells() == 0 {
            return Vec::new();
        }
        let mut lines = flat(&self.survey_units(survey, true)).0;
        lines.push(self.survey_foot(survey));
        lines
    }

    pub(super) fn survey_held(
        &self,
        above: Vec<Line>,
        survey: &Survey,
        below: Vec<Line>,
        rows: usize,
    ) -> Paned {
        let cells = self.look.width.cells();
        if cells == 0 || rows == 0 {
            return Paned {
                lines: Vec::new(),
                cursor: None,
                laid: Laid::default(),
            };
        }
        let foot = self.survey_foot(survey);
        let room = rows.saturating_sub(below.len() + 1);
        for (aired, kept_above) in [(true, true), (false, true), (false, false)] {
            let (lines, cursor) = flat(&self.survey_units(survey, aired));
            let over = match kept_above {
                true => above.len(),
                false => 0,
            };
            if over + lines.len() <= room {
                let mut drawn: Vec<Line> = match kept_above {
                    true => above.clone(),
                    false => Vec::new(),
                };
                drawn.extend(lines);
                let mut paned = held(
                    drawn,
                    foot,
                    below,
                    cursor.map(|(row, cell)| (row + over, cell)),
                );
                paned.lines.truncate(rows);
                paned.cursor = paned
                    .cursor
                    .filter(|&(row, cell)| row < paned.lines.len() && cell < cells);
                return paned;
            }
        }
        let units = self.survey_units(survey, false);
        let (lines, cursor) = windowed(&units, room, cells, self.look.glyphs);
        let mut paned = held(lines, foot, below, cursor);
        paned.lines.truncate(rows);
        paned.cursor = paned
            .cursor
            .filter(|&(row, cell)| row < paned.lines.len() && cell < cells);
        paned
    }

    fn survey_units(&self, survey: &Survey, aired: bool) -> Vec<Unit> {
        let across = self.look.width.across();
        let mut units: Vec<Unit> = Vec::new();
        if let Some(said) = &survey.said {
            units.push(Unit::said(said.rows_within(across)));
            if aired {
                units.push(Unit::blank());
            }
        }
        let labels = survey.lists.iter().flat_map(|list| &list.rows);
        let column = labels.map(|row| cell_width(&row.label)).max();
        let value_at = cell_width(INDENT) + MARK + column.unwrap_or_default() + GAP;
        for (at, list) in survey.lists.iter().enumerate() {
            if at > 0 {
                units.push(Unit::blank());
            }
            let heading = self.heading(&list.heading);
            let cells = self.look.width.cells();
            let heading = heading
                .into_iter()
                .filter(|line| !line.text().is_empty())
                .map(|line| match self.look.width.cuts() {
                    true => line.cut(cells, self.look.glyphs),
                    false => line,
                });
            units.push(Unit::said(heading.collect()));
            units.extend(list.rows.iter().map(|row| self.survey_row(row, value_at)));
        }
        units.push(Unit::blank());
        units
    }

    fn survey_foot(&self, survey: &Survey) -> Line {
        survey.foot.cut(self.look.width.cells(), self.look.glyphs)
    }

    fn survey_row(&self, row: &SurveyRow, value_at: usize) -> Unit {
        let glyphs = self.look.glyphs;
        let margin = Line::read_along(row.pointed, glyphs);
        let head = margin
            .push(row.mark.tone(), glyphs.mark(row.mark).to_string())
            .plain(" ")
            .push(Tone::Strong, row.label.as_str());
        let mut lines = self.valued(head, &row.value, value_at);
        let mut cursor = None;
        if let Some(typed) = &row.typed {
            let placed = self.typed_in_place(typed, value_at);
            let opens = lines.len();
            cursor = placed.cursor.map(|(line, cell)| (opens + line, cell));
            lines.extend(placed.lines);
        }
        Unit {
            lines,
            counted: true,
            blank: false,
            pointed: row.pointed,
            cursor,
        }
    }

    fn valued(&self, head: Line, value: &SurveyValue, value_at: usize) -> Vec<Line> {
        let (glyphs, cells) = (self.look.glyphs, self.look.width.cells());
        let taken = cell_width(&head.text());
        let pad = |to: usize| " ".repeat(to.saturating_sub(taken));
        match value {
            SurveyValue::Found(found) => {
                let mut parts = wrap(found, cells.saturating_sub(value_at)).into_iter();
                let first = head
                    .plain(pad(value_at))
                    .plain(parts.next().unwrap_or_default())
                    .cut(cells, glyphs);
                let hang = " ".repeat(value_at);
                std::iter::once(first)
                    .chain(parts.map(|part| {
                        Line::new()
                            .plain(hang.as_str())
                            .plain(part)
                            .cut(cells, glyphs)
                    }))
                    .collect()
            }
            SurveyValue::Composed(composed) => {
                let line = head.plain(pad(value_at)).then(composed.clone());
                vec![line.cut(cells, glyphs)]
            }
            SurveyValue::Chosen(choice) => {
                let start = value_at.saturating_sub(CHOSEN_LEAD).max(taken);
                let on = self.at_width(Width::exact(cells.saturating_sub(start)));
                let words = on.word_choice(choice).unwrap_or_default();
                vec![head.plain(pad(start)).then(words).cut(cells, glyphs)]
            }
        }
    }

    fn typed_in_place(&self, typed: &TypedInPlace, at: usize) -> Placed {
        let cells = self.look.width.cells();
        let room = cells.saturating_sub(at);
        if room == 0 {
            return Placed {
                lines: Vec::new(),
                cursor: None,
                laid: None,
            };
        }
        let boxed = super::typed::drawn_titled(
            &typed.typed,
            &typed.label,
            typed.cells.min(room),
            self.look.glyphs,
        );
        let margin = " ".repeat(at);
        let mut lines: Vec<Line> = boxed
            .lines
            .into_iter()
            .map(|line| Line::new().plain(margin.as_str()).then(line))
            .collect();
        let hint = typed.hint.iter().flat_map(|hint| wrap(hint, room));
        lines.extend(hint.map(|part| {
            Line::new()
                .plain(margin.as_str())
                .push(Tone::Muted, part)
                .cut(cells, self.look.glyphs)
        }));
        let cursor = boxed
            .cursor
            .filter(|_| typed.focused)
            .map(|(line, cell)| (line, cell + at))
            .filter(|&(line, cell)| line < lines.len() && cell < cells);
        Placed {
            lines,
            cursor,
            laid: None,
        }
    }
}

fn flat(units: &[Unit]) -> (Vec<Line>, Option<(usize, usize)>) {
    let mut lines = Vec::new();
    let mut cursor = None;
    for unit in units {
        if let Some((line, cell)) = unit.cursor {
            cursor = Some((lines.len() + line, cell));
        }
        lines.extend(unit.lines.iter().cloned());
    }
    (lines, cursor)
}

fn held(
    mut lines: Vec<Line>,
    foot: Line,
    below: Vec<Line>,
    cursor: Option<(usize, usize)>,
) -> Paned {
    lines.push(foot);
    lines.extend(below);
    Paned {
        lines,
        cursor,
        laid: Laid::default(),
    }
}

fn windowed(
    units: &[Unit],
    rows: usize,
    cells: usize,
    glyphs: Glyphs,
) -> (Vec<Line>, Option<(usize, usize)>) {
    if rows == 0 {
        return (Vec::new(), None);
    }
    let Window {
        first,
        end,
        pointed,
    } = Window::over(units, rows);
    let counted = |range: std::ops::Range<usize>| -> usize {
        units[range].iter().filter(|unit| unit.counted).count()
    };
    let mut shown: Vec<Line> = Vec::new();
    let mut cursor = None;
    for (at, unit) in units.iter().enumerate().take(end).skip(first) {
        let keeps = match pointed {
            Some((pointed, keeps)) if pointed == at => keeps,
            _ => unit.lines.len(),
        };
        if let Some((line, cell)) = unit.cursor.filter(|(line, _)| *line < keeps) {
            cursor = Some((shown.len() + line, cell));
        }
        shown.extend(unit.lines.iter().take(keeps).cloned());
    }
    let mut spare = rows.saturating_sub(shown.len());
    let above = Line::hidden(counted(0..first), Hidden::Above, glyphs)
        .filter(|_| spare > 0)
        .map(|line| line.cut(cells, glyphs));
    spare -= usize::from(above.is_some());
    let under = Line::hidden(counted(end..units.len()), Hidden::Under, glyphs)
        .filter(|_| end < units.len() && spare > 0)
        .map(|line| line.cut(cells, glyphs));
    let opens = usize::from(above.is_some());
    let mut lines: Vec<Line> = above.into_iter().collect();
    lines.extend(shown);
    lines.extend(under);
    (lines, cursor.map(|(row, cell)| (row + opens, cell)))
}

struct Window {
    first: usize,
    end: usize,
    pointed: Option<(usize, usize)>,
}

impl Window {
    fn over(units: &[Unit], rows: usize) -> Window {
        let pointed = units.iter().position(|unit| unit.pointed);
        let height = |range: std::ops::Range<usize>| -> usize {
            units[range].iter().map(|unit| unit.lines.len()).sum()
        };
        let last = units.len();
        let mut first = last;
        while first > 0 && height(first - 1..last) < rows {
            first -= 1;
        }
        let (mut first, end, pointed) = match pointed {
            Some(at) if at < first => {
                let counts = 1 + usize::from(units[..at].iter().any(|unit| unit.counted));
                let keeps = units[at]
                    .lines
                    .len()
                    .min(rows.saturating_sub(counts).max(1));
                let mut end = at + 1;
                while end < last && keeps + height(at + 1..end + 1) + counts <= rows {
                    end += 1;
                }
                (at, end, Some((at, keeps)))
            }
            _ => (first, last, None),
        };
        while first < end && units[first].blank {
            first += 1;
        }
        Window {
            first,
            end,
            pointed,
        }
    }
}
