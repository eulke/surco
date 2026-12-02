//! Terminal stream and pane surface over [`surco_core`].

use crate::paint::PaintExt;
use surco_core::components::{
    Attention, Card, ChoiceList, Desk, Fold, Horizon, Lead, Legend, Meter, Section, SegmentBar,
    StatusMark, TypedAnswer, Wordmark,
};
use surco_core::diagram::split::{Part, parts};
use surco_core::doc::{Block, Doc};
use surco_core::width::{INDENT, cell_width, wrap_unbroken};
use surco_core::{Fill, Line, Look, Surface, Theme, Tone, Width};

mod asked;
mod attention;
mod boxed;
pub use boxed::BoxSize;
mod card;
pub use card::{Placed, said_whole};
mod checklist;
mod concern;
mod decision;
mod desk;
mod diagram;
mod diffstat;
mod document;
mod evidence;
mod feed;
mod fields;
mod finding_list;
mod form;
mod headline;
mod horizon;
mod key_list;
mod legend;
pub(in crate::surface) mod markdown;
mod meter;
mod next;
pub(in crate::surface) use next::OR;
mod page;
mod pane;
pub use pane::Paned;
mod problem;
mod screen;
mod scrolled;
mod survey;
mod table;
mod typed;
mod word_choice;
mod wordmark;

const APART: usize = 2;
const WIDE_FROM: usize = 98;

fn at_ends(left: Line, right: Option<Line>, cells: usize) -> Line {
    let Some(right) = right else {
        return left;
    };
    let gap = cells.saturating_sub(cell_width(&left.text()) + cell_width(&right.text()));
    left.plain(" ".repeat(gap)).then(right)
}

/// A terminal stream configured by [`Look`] (glyphs, paint policy, width, and
/// motion).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terminal {
    pub look: Look,
    values: Values,
    theme: Option<Theme>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::surface) enum Values {
    Wrapped,
    OnTheirRow,
}

impl Terminal {
    /// Creates a [`Terminal`] stream using `look`.
    #[must_use]
    pub fn on(look: Look) -> Self {
        Terminal {
            look,
            values: Values::Wrapped,
            theme: None,
        }
    }

    /// Binds an explicit [`Theme`] used when [`Terminal::draw`] paints lines.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = Some(theme);
        self
    }

    pub(in crate::surface) fn values_on_their_row(&self) -> Terminal {
        Terminal {
            values: Values::OnTheirRow,
            ..*self
        }
    }

    pub(in crate::surface) fn at_width(&self, width: Width) -> Terminal {
        Terminal {
            look: Look { width, ..self.look },
            ..*self
        }
    }

    pub(super) fn wide(&self) -> bool {
        self.look.width.cells() >= WIDE_FROM
    }

    /// Renders a [`SegmentBar`] within `room` cells.
    #[must_use]
    pub fn segment_bar(&self, bar: &SegmentBar, room: usize) -> Line {
        page::render_segment_bar(bar, room, &self.look)
    }

    /// Renders a discrete sequence of [`StatusMark`] strokes within `room`
    /// cells (up to 2 cells per step, gapped when space allows).
    #[must_use]
    pub fn statuses(&self, statuses: &[StatusMark], room: usize) -> Line {
        let cells = room.min(statuses.len() * 2);
        let gapped = cells >= statuses.len() * 2;
        page::draw_statuses(statuses, cells, gapped, &self.look)
    }

    /// Renders `doc` into logical [`Line`]s in document rhythm (blank line
    /// between blocks except `SegmentBar`/`Gist` hanging under `Headline` and
    /// blocks hanging under `Heading`).
    #[must_use]
    pub fn lines(&self, doc: &Doc) -> Vec<Line> {
        self.in_rhythm(doc.blocks())
    }

    fn in_rhythm(&self, blocks: &[Block]) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        let mut headed = false;
        for block in blocks {
            let mut drawn = self.block(block);
            if headed && drawn.first().is_some_and(|line| line.text().is_empty()) {
                drawn.remove(0);
            }
            let Some(first) = drawn.first() else {
                continue;
            };
            let hangs = headed || matches!(block, Block::SegmentBar(_) | Block::Gist(_));
            let spaced =
                first.text().is_empty() || lines.last().is_none_or(|line| line.text().is_empty());
            if !hangs && !spaced {
                lines.push(Line::new());
            }
            lines.extend(drawn);
            headed = matches!(block, Block::Heading(_));
        }
        let opens = lines
            .iter()
            .position(|line| !line.text().is_empty())
            .unwrap_or(lines.len());
        lines.drain(..opens);
        lines
    }

    /// Renders every block in `blocks` sequentially without inter-block rhythm
    /// spacing.
    #[must_use]
    pub fn blocks(&self, blocks: &[Block]) -> Vec<Line> {
        blocks.iter().flat_map(|block| self.block(block)).collect()
    }

    /// Renders a single [`Block`] at this terminal's width.
    #[must_use]
    pub fn block(&self, block: &Block) -> Vec<Line> {
        let drawn = self.laid(block);
        let width = self.look.width;
        let folds = width.cuts() && !matches!(block, Block::SameAtAShell(_));
        match folds {
            true => drawn
                .into_iter()
                .flat_map(|line| line.rows_within(width.cells()))
                .collect(),
            false => drawn,
        }
    }

    /// Renders an interactive `block` held inline on a terminal `columns` wide
    /// and `rows` high, keeping the last row free for the prompt cursor.
    #[must_use]
    pub fn held(&self, block: &Block, columns: usize, rows: usize) -> Placed {
        let said_above = usize::from(matches!(block, Block::ChoiceList(_)));
        self.held_in(block, columns, rows.saturating_sub(1 + said_above))
    }

    /// Renders `block` constrained to `columns` by `rows` (no reserved tail
    /// row).
    #[must_use]
    pub fn held_in(&self, block: &Block, columns: usize, rows: usize) -> Placed {
        match block {
            Block::Card(card) => card::drawn(card, &self.look, rows),
            Block::Desk(desk) => {
                let whole = Look {
                    width: Width::exact(columns),
                    ..self.look
                };
                desk::drawn(desk, &whole, rows)
            }
            Block::TypedAnswer(asked) => asked::typed_answer_drawn(asked, &self.look),
            Block::ChoiceList(list) => asked::choice_list_drawn(list, &self.look, rows),
            Block::Form(form) => self.form_held(form, rows),
            Block::Survey(survey) => {
                let held = self.survey_held(Vec::new(), survey, Vec::new(), rows);
                Placed {
                    lines: held.lines,
                    cursor: held.cursor,
                    laid: None,
                }
            }
            _ => Placed {
                lines: self.block(block),
                cursor: None,
                laid: None,
            },
        }
    }

    /// Renders a [`Card`] within `rows` rows.
    #[must_use]
    pub fn draw_card(&self, card: &Card, rows: usize) -> Placed {
        card::drawn(card, &self.look, rows)
    }

    /// Minimum row height kept for `card` before surrounding blocks give way.
    #[must_use]
    pub fn card_least(&self, card: &Card) -> usize {
        card::least(card, &self.look)
    }

    /// Full height of `card` when nothing has given way.
    #[must_use]
    pub fn card_whole(&self, card: &Card) -> usize {
        card::whole(card, &self.look)
    }

    /// Renders a [`ChoiceList`] within `rows` rows.
    #[must_use]
    pub fn draw_choice_list(&self, list: &ChoiceList, rows: usize) -> Placed {
        asked::choice_list_drawn(list, &self.look, rows)
    }

    /// Renders a [`TypedAnswer`] prompt.
    #[must_use]
    pub fn draw_typed_answer(&self, answer: &TypedAnswer) -> Placed {
        asked::typed_answer_drawn(answer, &self.look)
    }

    /// Renders a [`Desk`] within `rows` rows.
    #[must_use]
    pub fn draw_desk(&self, desk: &Desk, rows: usize) -> Placed {
        desk::drawn(desk, &self.look, rows)
    }

    /// Renders a [`Wordmark`] at this terminal's width and glyphs.
    #[must_use]
    pub fn wordmark(&self, wordmark: &Wordmark) -> Vec<Line> {
        wordmark::lines(wordmark, &self.look)
    }

    /// Renders a [`Horizon`] field across `rows` rows.
    #[must_use]
    pub fn horizon(&self, horizon: &Horizon, rows: usize) -> Vec<Line> {
        horizon::draw(horizon, rows, &self.look)
    }

    /// Renders a [`Meter`] fitted to this terminal's width.
    #[must_use]
    pub fn meter(&self, meter: &Meter) -> Line {
        meter::meter_line(meter, &self.look)
    }

    /// Renders a [`Meter`] in figures alone (bars omitted).
    #[must_use]
    pub fn meter_figures(&self, meter: &Meter) -> Line {
        meter::meter_figures(meter, &self.look)
    }

    /// Renders an [`Attention`] banner tinted across the row.
    #[must_use]
    pub fn attention(&self, attention: &Attention) -> Line {
        attention::lines(attention, &self.look)
            .into_iter()
            .next()
            .unwrap_or_default()
            .filled(Fill::Tint)
    }

    /// Renders a screen's [`Legend`] row with optional far-right `anywhere`
    /// bindings on wide screens.
    #[must_use]
    pub fn legend(&self, legend: &Legend, anywhere: &Legend) -> Line {
        legend::screen_legend(legend, anywhere, self.wide(), &self.look)
    }

    /// Renders a [`Legend`] row when text input is active on screen.
    #[must_use]
    pub fn typed_legend(&self, legend: &Legend) -> Line {
        legend::typed_legend(legend, &self.look)
    }

    fn laid(&self, block: &Block) -> Vec<Line> {
        let look = &self.look;
        match block {
            Block::Headline(block) => headline::lines(block, look),
            Block::SegmentBar(block) => page::segment_bar_lines(block, look),
            Block::Gist(block) => page::gist_lines(block, look),
            Block::Fields(block) => fields::lines(block, look, self.values),
            Block::Labelled(block) => self.rows(&block.laid(look.width.cells(), look.glyphs)),
            Block::Table(block) => table::lines(block, look),
            Block::Evidence(block) => evidence::lines(block, look),
            Block::Said(block) => document::said_lines(block, look),
            Block::Paths(block) => document::paths_lines(block, look),
            Block::Diffstat(block) => diffstat::lines(block, look),
            Block::Decision(block) => decision::lines(block, look),
            Block::Card(block) => card::drawn(block, look, usize::MAX).lines,
            Block::Desk(block) => desk::drawn_whole(block, look),
            Block::WordChoice(block) => self.word_choice(block).into_iter().collect(),
            Block::TypedAnswer(_) | Block::ChoiceList(_) | Block::Form(_) | Block::Survey(_) => {
                self.asked_whole(block)
            }
            Block::Checklist(block) => checklist::lines(block, look, self.values),
            Block::Findings(block) => finding_list::lines(block, look),
            Block::Problem(block) => problem::lines(block, look),
            Block::Refusal(block) => problem::refusal_lines(block, look),
            Block::Next(block) => next::next_lines(block, look),
            Block::SameAtAShell(block) => next::same_at_a_shell_lines(block, look),
            Block::Legend(block) => legend::lines(block, look),
            Block::KeyList(block) => key_list::lines(block, look),
            Block::Attention(block) => attention::lines(block, look),
            Block::Noted(block) => vec![self.noted(block)],
            Block::Heading(title) => self.heading(title),
            Block::Title(title) => document::title_lines(title, look),
            Block::Section(section) | Block::Fold(Fold(section)) => self.section(section),
            Block::Prose(block) => document::prose_lines(block, look),
            Block::Note(block) => document::note_lines(block, look),
            Block::Markdown(text) => self.markdown(text),
            Block::Marked(block) => document::marked_lines(block, look),
            Block::Concern(block) => concern::lines(block, look),
            Block::Diagram(block) => diagram::lines(block, look),
            Block::Code(block) => document::code_lines(block, look),
            Block::Lines(lines) => lines.clone(),
            Block::Rows(rows) => self.rows(rows),
            Block::Feed(block) => feed::lines(block, look),
            Block::Meter(block) => vec![self.meter(block)],
            Block::Wordmark(wordmark) => self.wordmark(wordmark),
            Block::Horizon(block) => horizon::draw(block, horizon::LEAST, look),
            Block::Element(element) => element.to_lines(look, look.width),
        }
    }

    fn asked_whole(&self, block: &Block) -> Vec<Line> {
        let look = &self.look;
        match block {
            Block::TypedAnswer(asked) => asked::typed_answer_drawn(asked, look).lines,
            Block::ChoiceList(list) => asked::choice_list_drawn(list, look, usize::MAX).lines,
            Block::Form(form) => self.form(form),
            Block::Survey(survey) => self.survey(survey),
            _ => Vec::new(),
        }
    }

    fn rows(&self, rows: &[Line]) -> Vec<Line> {
        rows.iter()
            .map(|row| row.cut(self.look.width.cells(), self.look.glyphs))
            .collect()
    }

    fn heading(&self, title: &str) -> Vec<Line> {
        std::iter::once(Line::new())
            .chain(
                wrap_unbroken(title, self.look.width.cells())
                    .into_iter()
                    .map(|part| Line::new().push(Tone::Muted, part)),
            )
            .collect()
    }

    fn markdown(&self, text: &str) -> Vec<Line> {
        let look = &self.look;
        parts(text)
            .into_iter()
            .enumerate()
            .flat_map(|(at, part)| {
                let mut lines = match at {
                    0 => Vec::new(),
                    _ => vec![Line::new()],
                };
                lines.extend(match part {
                    Part::Text(text) => markdown::markdown(&text, INDENT, look),
                    Part::Diagram(diagram) => diagram::lines(&diagram, look),
                });
                lines
            })
            .collect()
    }

    fn section(&self, section: &Section) -> Vec<Line> {
        let inner = self.one_step_under();
        let mut lines = self.section_title(section);
        let mut after_section = false;
        for block in &section.blocks {
            let drawn = inner.block(block);
            let Some(first) = drawn.first() else {
                continue;
            };
            if after_section && !first.text().is_empty() {
                lines.push(Line::new());
            }
            lines.extend(drawn.into_iter().map(|line| match line.text().is_empty() {
                true => line,
                false => line.under(INDENT),
            }));
            after_section = matches!(block, Block::Section(_) | Block::Fold(_));
        }
        lines
    }

    fn one_step_under(&self) -> Terminal {
        let width = self.look.width;
        self.at_width(width.within(width.cells().saturating_sub(cell_width(INDENT))))
    }

    fn section_title(&self, section: &Section) -> Vec<Line> {
        let inner = self.one_step_under();
        let lead = match section.lead {
            Some(Lead::Mark(mark)) => Line::new()
                .push(mark.tone(), self.look.glyphs.mark(mark).to_string())
                .plain(" "),
            Some(Lead::Ordinal(at)) => Line::new().push(Tone::Strong, format!("{at}  ")),
            Some(Lead::Pointer { on: true }) => Line::new()
                .push(Tone::Strong, self.look.glyphs.pointer().to_string())
                .plain(" "),
            Some(Lead::Pointer { on: false }) => Line::new().plain("  "),
            None => Line::new(),
        };
        let hang = " ".repeat(cell_width(&lead.text()));
        let room = inner.look.width.cells().saturating_sub(cell_width(&hang));
        let mut lines = vec![Line::new()];
        for (at, part) in section.title.wrap(room).into_iter().enumerate() {
            let part = match at {
                0 => lead.clone().then(part),
                _ => part.under(&hang),
            };
            lines.push(part.under(INDENT));
        }
        lines
    }
}

impl Surface for Terminal {
    type Output = String;

    fn draw(&self, doc: &Doc) -> String {
        let paint = self.look.paint;
        self.lines(doc)
            .iter()
            .map(|line| {
                let rendered = match &self.theme {
                    Some(theme) => paint.line_with_theme(theme, line),
                    None => paint.line(line),
                };
                format!("{rendered}\n")
            })
            .collect()
    }
}
