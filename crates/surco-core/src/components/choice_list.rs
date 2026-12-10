//! Filterable list of selectable choices (`ChoiceList`) and shared option-row helpers.

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{BoxSight, Boxes, Element};
use crate::cells::Cells;
use crate::components::card::{ChoiceRow, Choices};
use crate::components::legend::Legend;
use crate::glyphs::{Glyphs, Mark};
use crate::line::{Hidden, Line};
use crate::markup::{self, Markup};
use crate::piece::{LaysRegion, Paned, Piece, Within, find_caret};
use crate::prompt::Selection;
use crate::text::counted;
use crate::width::NAME_GAP;
use crate::words;

const FILTER_IN: usize = 1;
const DOES: usize = 40;
const KEY: usize = 6;
const WIDE_FROM: usize = 98;
const POINTER: usize = 2;
const OPTION_GAP: usize = 2;
const LEAST_TEXT: usize = 12;

/// A filterable choice list with optional matching rows, active filter query,
/// optional refusal message, and key [`Legend`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ChoiceList {
    pub choices: Option<Choices>,
    pub filter: Option<String>,
    pub refusal: Option<String>,
    pub legend: Legend,
}

impl ChoiceList {
    #[must_use]
    pub fn new(choices: Choices) -> Self {
        Self {
            choices: Some(choices),
            filter: None,
            refusal: None,
            legend: Legend::new(),
        }
    }

    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn filter(mut self, filter: impl Into<String>) -> Self {
        self.filter = Some(filter.into());
        self
    }

    #[must_use]
    pub fn refusal(mut self, refusal: impl Into<String>) -> Self {
        self.refusal = Some(refusal.into());
        self
    }

    #[must_use]
    pub fn legend(mut self, legend: Legend) -> Self {
        self.legend = legend;
        self
    }

    /// Renders this choice list within `rows` terminal rows, embedding the filter caret on row 0.
    #[must_use]
    pub fn drawn(&self, to: &Cells, rows: usize) -> Vec<Line> {
        if rows == 0 {
            return Vec::new();
        }
        let cells = to.width.cells();
        let wide = cells >= WIDE_FROM;
        let mut lines = if let Some(msg) = &self.refusal {
            if rows == 1 {
                vec![filter_row(self.filter.as_deref(), to, cells)]
            } else {
                let mut l = draw_core(self, to, rows - 1, wide);
                l.push(
                    to.cut(
                        &Line::new()
                            .push(Tone::Failed, to.glyphs.mark(Mark::Failed).to_string())
                            .plain(" ")
                            .push(Tone::Failed, to.text(msg).into_owned()),
                    ),
                );
                l
            }
        } else {
            draw_core(self, to, rows, wide)
        };
        if cells > 0
            && let Some(first) = lines.first_mut()
        {
            let caret = filter_cursor(self.filter.as_deref(), to, cells);
            *first = first.clone().with_caret(caret);
        }
        lines
    }
}

fn draw_core(list: &ChoiceList, to: &Cells, rows: usize, wide: bool) -> Vec<Line> {
    if rows == 0 {
        return Vec::new();
    }
    let cells = to.width.cells();
    let keys = list.legend.folded(to, cells);
    let filter = filter_row(list.filter.as_deref(), to, cells);
    let choices = list.choices.as_ref();
    let whole = listed(choices, to, (cells, wide), usize::MAX);
    if 2 + whole.len() + keys.len() <= rows {
        std::iter::once(filter)
            .chain(std::iter::once(Line::new()))
            .chain(whole)
            .chain(keys)
            .collect()
    } else {
        let window = listed(
            choices,
            to,
            (cells, wide),
            rows.saturating_sub(1 + keys.len()),
        );
        if 1 + window.len() + keys.len() <= rows {
            std::iter::once(filter).chain(window).chain(keys).collect()
        } else {
            std::iter::once(filter)
                .chain(listed(choices, to, (cells, wide), rows.saturating_sub(1)))
                .take(rows)
                .collect()
        }
    }
}

impl Piece for ChoiceList {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        self.drawn(to, usize::MAX)
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let mut parts = Vec::new();
        if let Some(filter) = &self.filter {
            parts.push(format!("Filter: {}", markup::code_span(filter)));
        }
        if let Some(choices) = &self.choices {
            let items = choices
                .rows
                .iter()
                .enumerate()
                .map(|(at, row)| {
                    let ptr = if at == choices.at {
                        format!("{} ", glyphs.pointer())
                    } else {
                        String::new()
                    };
                    let mut line = format!("- {ptr}**{}**", markup::plain_text(&row.name));
                    if let Some(said) = &row.said {
                        line.push_str(&format!(" — {}", markup::plain_text(said)));
                    }
                    line
                })
                .collect::<Vec<_>>()
                .join("\n");
            if !items.is_empty() {
                parts.push(items);
            }
        } else {
            parts.push(format!("_{}_", words::NO_MATCHES));
        }
        if !self.legend.is_empty() {
            parts.push(self.legend.markup(to));
        }
        parts.join("\n\n")
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let mut children = Vec::new();
        if let Some(filter) = &self.filter {
            children.push(Element::Field {
                part: to.part("filter"),
                label: words::FILTER_HINT.to_string(),
                value: filter.clone(),
                selection: Selection::collapsed(filter.len()),
                hint: words::FILTER_HINT.to_string(),
                multiline: false,
            });
        }
        if let Some(choices) = &self.choices {
            let items = choices
                .rows
                .iter()
                .enumerate()
                .map(|(idx, row)| {
                    let mut line = Line::new().push(Tone::Strong, row.name.as_str());
                    if let Some(said) = &row.said {
                        line = line.plain("  ").plain(said.as_str());
                    }
                    Element::Pick {
                        part: to.part(&format!("c{idx}")),
                        label: row.name.clone(),
                        selected: idx == choices.at,
                        content: Box::new(Element::Text {
                            role: TypeRole::Body,
                            lines: vec![line],
                            wrap: false,
                        }),
                    }
                })
                .collect();
            children.push(Element::List {
                part: to.part("choices"),
                label: words::CHOOSE.to_string(),
                sight: BoxSight::Pointer(choices.at),
                items,
            });
        } else {
            children.push(Element::Text {
                role: TypeRole::Caption,
                lines: vec![Line::new().push(Tone::Muted, words::NO_MATCHES)],
                wrap: true,
            });
        }
        if !self.legend.is_empty() {
            children.push(self.legend.boxes(&to.within("legend")));
        }
        Element::column(Space::Sm, children)
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        Some(self)
    }
}

impl LaysRegion for ChoiceList {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned {
        let lines = self.drawn(to, within.rows);
        let caret = find_caret(&lines);
        Paned {
            lines,
            caret,
            laid: Default::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaidMode {
    Wrapped,
    Cut,
}

pub(crate) fn filter_row(filter: Option<&str>, to: &Cells, room: usize) -> Line {
    let opening = filter_opening(to.glyphs);
    let line = match filter {
        Some(typed) => opening.push(Tone::Strong, to.text(typed).into_owned()),
        None => opening.push(Tone::Faint, words::FILTER_HINT),
    };
    to.cut_to(&line, room)
}

pub(crate) fn filter_cursor(filter: Option<&str>, to: &Cells, room: usize) -> usize {
    let lands = to.measure(&filter_opening(to.glyphs).text()) + filter.map_or(0, |f| to.measure(f));
    lands.min(room.saturating_sub(1))
}

fn filter_opening(glyphs: Glyphs) -> Line {
    Line::new()
        .plain(" ".repeat(FILTER_IN))
        .push(Tone::Muted, glyphs.pointer().to_string())
        .plain(" ")
}

pub(crate) fn listed(
    choices: Option<&Choices>,
    to: &Cells,
    (room, wide): (usize, bool),
    budget: usize,
) -> Vec<Line> {
    let glyphs = to.glyphs;
    let names_column = Line::pointed(false, glyphs).text();
    let Some(choices) = choices else {
        return vec![
            to.cut_to(
                &Line::new()
                    .push(Tone::Muted, "nothing matches")
                    .under(&names_column),
                room,
            ),
        ];
    };
    let name = to.id_column(choices.rows.iter().map(|row| row.name.as_str())) + NAME_GAP;
    let keyed = choices.keyed();
    let len = choices.rows.len();
    let (start, end) = choice_window(len, choices.at.min(len.saturating_sub(1)), budget);
    let mut above = Line::hidden(start, Hidden::Above, glyphs);
    let mut under = Line::hidden(len - end, Hidden::Under, glyphs);
    let shown = end - start;
    if shown + usize::from(above.is_some()) + usize::from(under.is_some()) > budget {
        above = None;
    }
    if shown + usize::from(under.is_some()) > budget {
        under = None;
    }
    let rows = choices.rows[start..end]
        .iter()
        .enumerate()
        .flat_map(|(offset, row)| {
            let pointed = start + offset == choices.at;
            if keyed {
                vec![keyed_row(row, pointed, (room, wide), to)]
            } else {
                choice_row_lines(row, pointed, name, room, to, SaidMode::Cut)
            }
        });
    above
        .map(|count| to.cut_to(&count.under(&names_column), room))
        .into_iter()
        .chain(rows)
        .chain(under.map(|count| to.cut_to(&count.under(&names_column), room)))
        .collect()
}

pub(crate) fn choices_lines(
    choices: &Choices,
    to: &Cells,
    room: usize,
    most: usize,
    said: SaidMode,
) -> Vec<Line> {
    let glyphs = to.glyphs;
    let name = to.id_column(choices.rows.iter().map(|row| row.name.as_str())) + OPTION_GAP;
    let len = choices.rows.len();
    let most = most.max(1);
    let (start, end) = if len <= most {
        (0, len)
    } else {
        let start = (choices.at + 1).saturating_sub(most).min(len - most);
        (start, start + most)
    };
    let mut lines: Vec<Line> = choices.rows[start..end]
        .iter()
        .enumerate()
        .flat_map(|(offset, row)| {
            choice_row_lines(row, start + offset == choices.at, name, room, to, said)
        })
        .collect();
    let left = len - (end - start);
    if left > 0 {
        let more = format!("{} {}", glyphs.ellipsis(), counted(left, "more option"));
        lines.push(to.cut_to(&Line::new().push(Tone::Muted, more), room));
    }
    lines
}

pub(crate) fn choices_fitted(
    choices: &Choices,
    to: &Cells,
    room: usize,
    budget: usize,
    said: SaidMode,
) -> Vec<Line> {
    let mut most = choices.rows.len();
    let mut lines = choices_lines(choices, to, room, most, said);
    while lines.len() > budget && most > 1 {
        most -= 1;
        lines = choices_lines(choices, to, room, most, said);
    }
    lines
}

pub(crate) fn choice_row_lines(
    row: &ChoiceRow,
    pointed: bool,
    name: usize,
    room: usize,
    to: &Cells,
    said: SaidMode,
) -> Vec<Line> {
    let glyphs = to.glyphs;
    let width = room.saturating_sub(POINTER);
    let name_tone = if pointed { Tone::Strong } else { Tone::Plain };
    let opening = Line::pointed(pointed, glyphs);
    let fill = opening.fill();
    let text = choice_row_text(row, to);
    let beside = width.saturating_sub(name);
    let mut lines: Vec<Line> = Vec::new();
    if text.text().is_empty() || beside < LEAST_TEXT {
        let alone = Line::new().push(name_tone, to.text(&row.name).into_owned());
        lines.push(to.cut_to(&opening.then(to.cut_to(&alone, width)), room));
        if !text.text().is_empty() && said == SaidMode::Wrapped {
            let margin = " ".repeat(POINTER);
            lines.extend(text.wrap(width).into_iter().map(|part| part.under(&margin)));
        }
    } else if said == SaidMode::Cut {
        let column = to.middle_cut(&row.name, name);
        lines.push(
            to.cut_to(
                &opening
                    .push(name_tone, column)
                    .then(to.cut_to(&text, beside)),
                room,
            ),
        );
    } else {
        let column = to.middle_cut(&row.name, name);
        let margin = " ".repeat(POINTER + name);
        for (at, part) in text.wrap(beside).into_iter().enumerate() {
            lines.push(match at {
                0 => opening.clone().push(name_tone, column.clone()).then(part),
                _ => part.under(&margin),
            });
        }
    }
    match fill {
        Some(fill) => lines.into_iter().map(|line| line.filled(fill)).collect(),
        None => lines,
    }
}

fn choice_row_text(row: &ChoiceRow, to: &Cells) -> Line {
    let mut text = Line::new().push(
        Tone::Plain,
        row.said
            .as_deref()
            .map(|s| to.text(s).into_owned())
            .unwrap_or_default(),
    );
    if row.said.is_some() && row.cost.is_some() {
        text = text.plain(": ");
    }
    text.push(
        Tone::Muted,
        row.cost
            .as_deref()
            .map(|c| to.text(c).into_owned())
            .unwrap_or_default(),
    )
}

fn keyed_row(row: &ChoiceRow, pointed: bool, (room, wide): (usize, bool), to: &Cells) -> Line {
    let does = if pointed { Tone::Strong } else { Tone::Plain };
    let opening = Line::pointed(pointed, to.glyphs);
    let line = if wide {
        let key = match &row.key {
            Some(key) => Line::new().push(Tone::Strong, format!("{} ", to.truncate(key, KEY - 1))),
            None => Line::new().plain(" ".repeat(KEY)),
        };
        opening
            .push(does, format!("{} ", to.truncate(&row.name, DOES - 1)))
            .then(key)
            .push(
                Tone::Muted,
                row.said
                    .as_deref()
                    .map(|s| to.text(s).into_owned())
                    .unwrap_or_default(),
            )
    } else {
        opening.push(does, to.text(&row.name).into_owned())
    };
    to.cut_to(&line, room)
}

fn choice_window(len: usize, at: usize, budget: usize) -> (usize, usize) {
    if len <= budget {
        return (0, len);
    }
    let show = budget.saturating_sub(2).max(1);
    let start = (at + 1).saturating_sub(show).min(len.saturating_sub(show));
    (start, (start + show).min(len))
}
