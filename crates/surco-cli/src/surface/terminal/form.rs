//! Multi-row configuration form rendering and responsive folding.

use super::Terminal;
use super::asked::{Columns, listed};
use super::card::{Placed, marked};
use surco_core::components::{Form, FormFoot, FormRow, FormValue, StatusMark};
use surco_core::width::{INDENT, cell_width, wrap};
use surco_core::{Glyphs, Hidden, Line, Mark, Tone};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Kept {
    opening: bool,
    blanks: Blanks,
    under: bool,
    hint: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Blanks {
    Every,
    AroundLists,
    None,
}

const WHOLE: Kept = Kept {
    opening: false,
    blanks: Blanks::Every,
    under: true,
    hint: true,
};

const GIVING_WAY: [Kept; 6] = [
    Kept {
        opening: true,
        ..WHOLE
    },
    WHOLE,
    Kept {
        blanks: Blanks::AroundLists,
        ..WHOLE
    },
    Kept {
        blanks: Blanks::AroundLists,
        under: false,
        ..WHOLE
    },
    Kept {
        blanks: Blanks::None,
        under: false,
        ..WHOLE
    },
    Kept {
        blanks: Blanks::None,
        under: false,
        hint: false,
        ..WHOLE
    },
];

struct Drawn {
    lines: Vec<Line>,
    cursor: Option<(usize, usize)>,
    apart: bool,
}

impl Terminal {
    pub(super) fn form(&self, form: &Form) -> Vec<Line> {
        let rows: Vec<Drawn> = (0..form.rows.len())
            .map(|at| self.form_row(form, at, usize::MAX))
            .collect();
        self.form_kept(form, &rows, None, WHOLE).lines
    }

    pub(super) fn form_held(&self, form: &Form, rows: usize) -> Placed {
        self.form_held_with(form, Vec::new(), rows)
    }

    pub(super) fn form_held_with(&self, form: &Form, stead: Vec<Line>, rows: usize) -> Placed {
        let mut drawn: Vec<Drawn> = (0..form.rows.len())
            .map(|at| self.form_row(form, at, usize::MAX))
            .collect();
        let stead = (!stead.is_empty()).then_some(Drawn {
            lines: stead,
            cursor: None,
            apart: true,
        });
        let fitting = GIVING_WAY
            .into_iter()
            .map(|kept| self.form_kept(form, &drawn, stead.as_ref(), kept))
            .find(|placed| placed.lines.len() <= rows);
        match fitting {
            Some(placed) => placed,
            None => {
                drawn.extend(stead);
                self.form_windowed(form, drawn, rows)
            }
        }
    }

    fn form_kept(&self, form: &Form, drawn: &[Drawn], stead: Option<&Drawn>, kept: Kept) -> Placed {
        let cells = self.look.width.cells();
        if cells == 0 {
            return Placed {
                lines: Vec::new(),
                cursor: None,
                laid: None,
            };
        }
        let glyphs = self.look.glyphs;
        let mut lines: Vec<Line> = Vec::new();
        let mut cursor = None;
        if kept.opening {
            lines.push(Line::new());
        }
        lines.extend(form.asked.iter().map(|asked| asked.cut(cells, glyphs)));
        for (at, row) in drawn.iter().enumerate() {
            let apart = match (at, kept.blanks) {
                (0, _) | (_, Blanks::None) => false,
                (_, Blanks::Every) => true,
                (_, Blanks::AroundLists) => row.apart || drawn[at - 1].apart,
            };
            if apart {
                lines.push(Line::new());
            }
            if let Some((row_at, cell)) = row.cursor {
                cursor = Some((lines.len() + row_at, cell));
            }
            lines.extend(row.lines.iter().cloned());
            if at == 0 && kept.hint {
                lines.extend(muted_wrapped(form.hint.as_deref(), cells, glyphs));
            }
        }
        if let Some(foot) = form.foot.as_ref().filter(|_| kept.under) {
            if kept.blanks != Blanks::None {
                lines.push(Line::new());
            }
            lines.extend(self.form_foot(foot));
        }
        if let Some(stead) = stead {
            if kept.blanks != Blanks::None {
                lines.push(Line::new());
            }
            lines.extend(stead.lines.iter().cloned());
        }
        Placed {
            cursor: cursor.filter(|&(row, cell)| row < lines.len() && cell < cells),
            lines,
            laid: None,
        }
    }

    fn form_windowed(&self, form: &Form, mut drawn: Vec<Drawn>, rows: usize) -> Placed {
        let count = drawn.len();
        let cells = self.look.width.cells();
        if cells == 0 || rows == 0 {
            return Placed {
                lines: Vec::new(),
                cursor: None,
                laid: None,
            };
        }
        if count == 0 {
            let mut placed = self.form_kept(form, &drawn, None, GIVING_WAY[GIVING_WAY.len() - 1]);
            placed.lines.truncate(rows);
            placed.cursor = placed
                .cursor
                .filter(|&(row, cell)| row < placed.lines.len() && cell < cells);
            return placed;
        }
        let focus = form.focus.unwrap_or(0).min(count - 1);
        let room = rows.saturating_sub(Window::counts((focus, focus + 1), count));
        if drawn[focus].lines.len() > room {
            drawn[focus] = self.form_row(form, focus, room);
        }
        let heights: Vec<usize> = drawn.iter().map(|row| row.lines.len()).collect();
        let window = Window::keeping(&heights, focus, rows);
        let glyphs = self.look.glyphs;
        let asked = form
            .asked
            .as_ref()
            .filter(|_| window.leaves_a_row_over(&heights, rows));
        let mut lines: Vec<Line> = asked
            .map(|asked| asked.cut(cells, glyphs))
            .into_iter()
            .collect();
        lines.extend(
            Line::hidden(window.start, Hidden::Above, glyphs).map(|line| line.cut(cells, glyphs)),
        );
        let mut cursor = None;
        for row in &drawn[window.start..window.end] {
            if let Some((row_at, cell)) = row.cursor {
                cursor = Some((lines.len() + row_at, cell));
            }
            lines.extend(row.lines.iter().cloned());
        }
        lines.extend(
            Line::hidden(count - window.end, Hidden::Under, glyphs)
                .map(|line| line.cut(cells, glyphs)),
        );
        lines.truncate(rows);
        Placed {
            cursor: cursor.filter(|&(row, cell)| row < lines.len() && cell < cells),
            lines,
            laid: None,
        }
    }

    fn form_foot(&self, foot: &FormFoot) -> Vec<Line> {
        let cells = self.look.width.cells();
        if cells == 0 {
            return Vec::new();
        }
        let inside = cells.saturating_sub(cell_width(INDENT));
        let statuses: Vec<StatusMark> = foot
            .strokes
            .iter()
            .map(|step| step.status.clone())
            .collect();
        let strokes = (!statuses.is_empty() && inside > 0).then(|| {
            let room = inside.min(statuses.len() * 2);
            let gapped = room >= statuses.len() * 2;
            super::page::draw_statuses(&statuses, room, gapped, &self.look)
        });
        let said = foot.said.iter().flat_map(|line| line.rows_within(inside));
        let stepped_in = strokes
            .into_iter()
            .chain(said)
            .map(|line| line.under(INDENT).cut(cells, self.look.glyphs));
        std::iter::once(foot.heading.cut(cells, self.look.glyphs))
            .chain(stepped_in)
            .collect()
    }

    fn form_row(&self, form: &Form, at: usize, most: usize) -> Drawn {
        let cells = self.look.width.cells();
        if cells == 0 {
            return Drawn {
                lines: Vec::new(),
                cursor: None,
                apart: false,
            };
        }
        let glyphs = self.look.glyphs;
        let FormRow {
            label,
            value,
            description,
            refusal,
        } = &form.rows[at];
        let mut lines: Vec<Line> = label.iter().map(|label| label.cut(cells, glyphs)).collect();
        let mut described = muted_wrapped(description.as_deref(), cells, glyphs);
        described.extend(refusal.iter().flat_map(|refusal| {
            marked(
                Mark::Failed,
                Line::new().plain(refusal.as_str()),
                cells,
                glyphs,
            )
            .into_iter()
            .map(|line| line.cut(cells, glyphs))
        }));
        let mut cursor = None;
        let apart = matches!(value, FormValue::Listed(_));
        match value {
            FormValue::Typed { typed, placeholder } => {
                let boxed = super::typed::drawn(typed, cells, glyphs, placeholder.as_deref());
                cursor = boxed
                    .cursor
                    .filter(|_| form.focus == Some(at))
                    .map(|(row, cell)| (lines.len() + row, cell));
                lines.extend(boxed.lines);
            }
            FormValue::Listed(choices) => {
                let budget = most.saturating_sub(lines.len() + described.len());
                let room = (cells, Columns::over(self));
                lines.extend(listed(Some(choices), &self.look, room, budget));
            }
            FormValue::Words(choice) => lines.extend(self.word_choice(choice)),
        }
        lines.extend(described);
        Drawn {
            lines,
            cursor,
            apart,
        }
    }
}

fn muted_wrapped(text: Option<&str>, cells: usize, glyphs: Glyphs) -> Vec<Line> {
    if cells == 0 {
        return Vec::new();
    }
    text.into_iter()
        .flat_map(|text| wrap(text, cells))
        .map(|part| Line::new().push(Tone::Muted, part).cut(cells, glyphs))
        .collect()
}

struct Window {
    start: usize,
    end: usize,
}

impl Window {
    fn keeping(heights: &[usize], focus: usize, rows: usize) -> Window {
        let count = heights.len();
        let used = |start: usize, end: usize| heights[start..end].iter().sum::<usize>();
        let fits = |start: usize, end: usize| {
            used(start, end) + Window::counts((start, end), count) <= rows
        };
        let start = (0..=focus)
            .find(|&start| fits(start, focus + 1))
            .unwrap_or(focus);
        let end = (focus + 1..=count)
            .take_while(|&end| fits(start, end))
            .last()
            .unwrap_or(focus + 1);
        Window { start, end }
    }

    fn counts((start, end): (usize, usize), count: usize) -> usize {
        usize::from(start > 0) + usize::from(end < count)
    }

    fn leaves_a_row_over(&self, heights: &[usize], rows: usize) -> bool {
        let used: usize = heights[self.start..self.end].iter().sum();
        self.start == 0 && 1 + used + Window::counts((self.start, self.end), heights.len()) <= rows
    }
}
