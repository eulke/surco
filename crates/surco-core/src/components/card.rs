//! Interactive decision card holding choices, typed follow-ups, embedded
//! context documents, caller-supplied badges, and multi-step question rounds.

use surco_tokens::{Fill, Space, Tone, TypeRole};

use crate::boxes::{BoxSight, Boxes, Element, PanelFrame};
use crate::cells::{Cells, Width};
use crate::components::choice_list::{
    SaidMode, choices_fitted, choices_lines, filter_cursor, filter_row, listed,
};
use crate::components::legend::Legend;
use crate::components::status::StatusMark;
use crate::components::typed_answer::draw_typed_box;
use crate::doc::Doc;
use crate::glyphs::{Glyphs, Mark};
use crate::line::{Hidden, Line};
use crate::markup::{self, Markup};
use crate::piece::{LaysRegion, Paned, Piece, Within, find_caret};
use crate::prompt::{Selection, TextField};
use crate::width::INDENT;
use crate::words;

const EDGE: usize = 2;
const HEAD_GAP: usize = 2;
const LEAST_QUESTION: usize = 20;
const MARKED: usize = 2;
const THEN_MARGIN: usize = 6;
const ROUND_UNDER: usize = 4;
const ROUND_BESIDE: usize = 2;
const WIDE_FROM: usize = 98;

/// Verification or status badge attached to a [`Card`]; label is always supplied by the caller.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CardBadge {
    pub mark: Mark,
    pub label: String,
    pub detail: Option<String>,
}

impl CardBadge {
    #[must_use]
    pub fn new(mark: Mark, label: impl Into<String>) -> Self {
        Self {
            mark,
            label: label.into(),
            detail: None,
        }
    }

    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// Interactive decision card prompting for a choice, typed follow-up, or round of questions.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub question: String,
    pub edge: Option<String>,
    pub about: Vec<String>,
    /// Embedded context document (e.g. `Problem`, `Code`, `Diffstat`).
    pub context: Doc,
    /// When true, a long context change is unfolded in full instead of cut.
    pub unfolded: bool,
    pub badge: Option<CardBadge>,
    pub body: CardBody,
    pub legend: Legend,
}

impl Card {
    #[must_use]
    pub fn new(question: impl Into<String>, body: CardBody) -> Self {
        Self {
            question: question.into(),
            edge: None,
            about: Vec::new(),
            context: Doc::new(),
            unfolded: false,
            badge: None,
            body,
            legend: Legend::new(),
        }
    }

    #[must_use]
    pub fn decide(question: impl Into<String>) -> Self {
        Self::new(
            question,
            CardBody::Choosing {
                choices: Choices::default(),
                then: None,
            },
        )
    }

    #[must_use]
    pub fn edge(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    #[must_use]
    pub fn about_line(mut self, line: impl Into<String>) -> Self {
        self.about.push(line.into());
        self
    }

    #[must_use]
    pub fn with<P: Piece + PartialEq>(mut self, piece: P) -> Self {
        self.context = self.context.with(piece);
        self
    }

    #[must_use]
    pub fn with_context(mut self, doc: Doc) -> Self {
        self.context.extend(doc);
        self
    }

    /// Toggles whether a cut context change inside this card is shown unfolded.
    #[must_use]
    pub fn unfolded(mut self, unfolded: bool) -> Self {
        self.unfolded = unfolded;
        self
    }

    #[must_use]
    pub fn badge(mut self, badge: CardBadge) -> Self {
        self.badge = Some(badge);
        self
    }

    #[must_use]
    pub fn choice(self, name: impl Into<String>, said: impl Into<String>) -> Self {
        self.choice_row(ChoiceRow::new(name).said(said))
    }

    #[must_use]
    pub fn choice_row(mut self, row: ChoiceRow) -> Self {
        match &mut self.body {
            CardBody::Choosing { choices, .. } | CardBody::Saying { choices, .. } => {
                choices.rows.push(row);
            }
            CardBody::Round(_) => {}
        }
        self
    }

    #[must_use]
    pub fn then(mut self, then: impl Into<String>) -> Self {
        if let CardBody::Choosing { then: slot, .. } = &mut self.body {
            *slot = Some(then.into());
        }
        self
    }

    #[must_use]
    pub fn legend(mut self, legend: Legend) -> Self {
        self.legend = legend;
        self
    }

    /// Renders this card within at most `most` terminal rows, embedding any caret via [`Line::with_caret`].
    #[must_use]
    pub fn drawn(&self, to: &Cells, most: usize) -> Vec<Line> {
        let cells = to.width.cells();
        if most == 0 || cells < EDGE {
            return Vec::new();
        }
        let whole_placed = laid_out(self, to, most, Keeping::Everything);
        let short = match self.body {
            CardBody::Round(_) => [Keeping::Spare, Keeping::TheRound, Keeping::TheRoundAlone],
            _ => [Keeping::Spare, Keeping::OneRowEach, Keeping::TheQuestion],
        };
        let placed = short.into_iter().fold(whole_placed, |placed, keeping| {
            if placed.len() <= most {
                placed
            } else {
                laid_out(self, to, most, keeping)
            }
        });
        let mut lines: Vec<Line> = placed
            .into_iter()
            .map(|row| on_the_edge(row, to, cells))
            .collect();
        lines.truncate(most);
        lines
    }

    #[must_use]
    pub fn whole_height(&self, to: &Cells) -> usize {
        laid_out(self, to, usize::MAX, Keeping::Everything).len()
    }

    #[must_use]
    pub fn least_height(&self, to: &Cells) -> usize {
        laid_out(self, to, usize::MAX, Keeping::OneRowEach).len()
    }
}

/// Content area of a [`Card`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CardBody {
    Choosing {
        choices: Choices,
        then: Option<String>,
    },
    Saying {
        choices: Choices,
        asks: String,
        typed: TypedRow,
        refused: Option<String>,
    },
    Round(Vec<RoundRow>),
}

/// Selectable rows with a highlighted cursor index.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Choices {
    pub rows: Vec<ChoiceRow>,
    pub at: usize,
}

impl Choices {
    #[must_use]
    pub fn new(rows: impl IntoIterator<Item = ChoiceRow>) -> Self {
        Self {
            rows: rows.into_iter().collect(),
            at: 0,
        }
    }

    #[must_use]
    pub fn at(mut self, at: usize) -> Self {
        self.at = at;
        self
    }

    #[must_use]
    pub fn keyed(&self) -> bool {
        self.rows.iter().any(|row| row.key.is_some())
    }

    #[must_use]
    pub fn selected(&self) -> Option<&ChoiceRow> {
        self.rows.get(self.at)
    }
}

/// One selectable option in [`Choices`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChoiceRow {
    pub name: String,
    pub said: Option<String>,
    pub cost: Option<String>,
    pub key: Option<String>,
}

impl ChoiceRow {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            said: None,
            cost: None,
            key: None,
        }
    }

    #[must_use]
    pub fn said(mut self, said: impl Into<String>) -> Self {
        self.said = Some(said.into());
        self
    }

    #[must_use]
    pub fn cost(mut self, cost: impl Into<String>) -> Self {
        self.cost = Some(cost.into());
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }
}

/// Single-line text buffer split around the cursor position.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct TypedRow {
    pub prompt: String,
    pub before: String,
    pub after: String,
    pub selection: Option<Selection>,
}

impl TypedRow {
    #[must_use]
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            before: String::new(),
            after: String::new(),
            selection: None,
        }
    }

    #[must_use]
    pub fn from_field(prompt: impl Into<String>, field: &TextField) -> Self {
        let (before, after) = field.split();
        Self {
            prompt: prompt.into(),
            before: before.to_string(),
            after: after.to_string(),
            selection: Some(field.selection()),
        }
    }

    #[must_use]
    pub fn before(mut self, before: impl Into<String>) -> Self {
        self.before = before.into();
        self
    }

    #[must_use]
    pub fn after(mut self, after: impl Into<String>) -> Self {
        self.after = after.into();
        self
    }

    #[must_use]
    pub fn selection(&self) -> Selection {
        let len = self.before.len() + self.after.len();
        self.selection
            .unwrap_or_else(|| Selection::collapsed(self.before.len().min(len)))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.before.is_empty() && self.after.is_empty()
    }

    #[must_use]
    pub fn text(&self) -> String {
        format!("{}{}", self.before, self.after)
    }
}

/// One question in a [`CardBody::Round`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RoundRow {
    pub asked: String,
    pub note: Option<String>,
    pub status: Option<StatusMark>,
    pub state: RoundState,
}

/// State of one question in a [`CardBody::Round`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RoundState {
    Answered(String),
    Typing {
        typed: TypedRow,
        refused: Vec<String>,
    },
    Picking {
        choices: Option<Choices>,
        filter: Option<String>,
        refused: Vec<String>,
    },
    Ahead,
}

impl RoundRow {
    #[must_use]
    pub fn answered(asked: impl Into<String>, answer: impl Into<String>) -> Self {
        Self {
            asked: asked.into(),
            note: None,
            status: None,
            state: RoundState::Answered(answer.into()),
        }
    }

    #[must_use]
    pub fn typing(asked: impl Into<String>, typed: TypedRow) -> Self {
        Self {
            asked: asked.into(),
            note: None,
            status: None,
            state: RoundState::Typing {
                typed,
                refused: Vec::new(),
            },
        }
    }

    #[must_use]
    pub fn picking(asked: impl Into<String>, choices: Option<Choices>) -> Self {
        Self {
            asked: asked.into(),
            note: None,
            status: None,
            state: RoundState::Picking {
                choices,
                filter: None,
                refused: Vec::new(),
            },
        }
    }

    #[must_use]
    pub fn ahead(asked: impl Into<String>) -> Self {
        Self {
            asked: asked.into(),
            note: None,
            status: None,
            state: RoundState::Ahead,
        }
    }

    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    #[must_use]
    pub fn with_status(mut self, status: StatusMark) -> Self {
        self.status = Some(status);
        self
    }

    #[must_use]
    pub fn resolved_status(&self) -> StatusMark {
        if let Some(status) = &self.status {
            return status.clone();
        }
        match &self.state {
            RoundState::Answered(_) => StatusMark::new(Mark::Done, words::ANSWERED),
            RoundState::Typing { .. } | RoundState::Picking { .. } => {
                StatusMark::new(Mark::NeedsYou, words::NEEDS_YOU)
            }
            RoundState::Ahead => StatusMark::new(Mark::Absent, words::AHEAD),
        }
    }
}

impl Piece for Card {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        self.drawn(to, usize::MAX)
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let mut parts = Vec::new();
        let mut head = format!(
            "{} **{}**",
            glyphs.mark(Mark::NeedsYou),
            markup::plain_text(&self.question)
        );
        if let Some(edge) = &self.edge {
            head.push_str(&format!(
                "{}{}",
                glyphs.spaced_sep(),
                markup::plain_text(edge)
            ));
        }
        parts.push(head);
        for line in &self.about {
            if !line.trim().is_empty() {
                parts.push(markup::plain_text(line));
            }
        }
        let ctx_md = self.context.markup(&to.following());
        if !ctx_md.trim().is_empty() {
            parts.push(ctx_md);
        }
        if let Some(badge) = &self.badge {
            let mut b = format!(
                "{} {}",
                glyphs.mark(badge.mark),
                markup::plain_text(&badge.label)
            );
            if let Some(detail) = &badge.detail {
                b.push_str(&format!(" ({})", markup::plain_text(detail)));
            }
            parts.push(b);
        }
        match &self.body {
            CardBody::Choosing { choices, then } => {
                let items = choices
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, row)| {
                        let ptr = if i == choices.at {
                            format!("{} ", glyphs.pointer())
                        } else {
                            String::new()
                        };
                        let mut s = format!("- {ptr}**{}**", markup::plain_text(&row.name));
                        if let Some(said) = &row.said {
                            s.push_str(&format!(" — {}", markup::plain_text(said)));
                        }
                        s
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                if !items.is_empty() {
                    parts.push(items);
                }
                if let Some(then) = then {
                    parts.push(format!("_then:_ {}", markup::plain_text(then)));
                }
            }
            CardBody::Saying {
                asks,
                typed,
                refused,
                ..
            } => {
                parts.push(format!(
                    "{}: {}",
                    markup::plain_text(asks),
                    markup::code_span(&typed.text())
                ));
                if let Some(r) = refused {
                    parts.push(format!(
                        "**{}** {}",
                        words::ERROR_COLON,
                        markup::plain_text(r)
                    ));
                }
            }
            CardBody::Round(rows) => {
                let items = rows
                    .iter()
                    .map(|r| {
                        let st = r.resolved_status();
                        let val = match &r.state {
                            RoundState::Answered(ans) => format!(" — {}", markup::plain_text(ans)),
                            RoundState::Typing { typed, .. } => {
                                format!(" — {}", markup::code_span(&typed.text()))
                            }
                            RoundState::Picking { .. } | RoundState::Ahead => String::new(),
                        };
                        format!(
                            "- {} **{}**{val}",
                            glyphs.mark(st.mark),
                            markup::plain_text(&r.asked)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                if !items.is_empty() {
                    parts.push(items);
                }
            }
        }
        if !self.legend.is_empty() {
            parts.push(self.legend.markup(to));
        }
        parts.join("\n\n")
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let mut children = Vec::new();
        let mut head_line = Line::new()
            .push(
                Tone::NeedsYou,
                format!("{} ", Glyphs::Unicode.mark(Mark::NeedsYou)),
            )
            .push(Tone::Strong, self.question.as_str());
        if let Some(edge) = &self.edge {
            head_line = head_line.plain("  ").push(Tone::Muted, edge.as_str());
        }
        children.push(Element::Text {
            role: TypeRole::Title3,
            lines: vec![head_line],
            wrap: true,
        });
        for about in &self.about {
            children.push(Element::Text {
                role: TypeRole::Body,
                lines: vec![Line::new().plain(about.as_str())],
                wrap: true,
            });
        }
        if !self.context.is_empty() {
            children.push(self.context.boxes(&to.within("context")));
        }
        if let Some(badge) = &self.badge {
            let label = match &badge.detail {
                Some(d) => format!("{} ({d})", badge.label),
                None => badge.label.clone(),
            };
            children.push(Element::Status {
                mark: badge.mark,
                label,
            });
        }
        match &self.body {
            CardBody::Choosing { choices, then } => {
                let items = choices
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, r)| {
                        let mut line = Line::new().push(Tone::Strong, r.name.as_str());
                        if let Some(s) = &r.said {
                            line = line.plain("  ").plain(s.as_str());
                        }
                        Element::Pick {
                            part: to.part(&format!("opt-{i}")),
                            label: r.name.clone(),
                            selected: i == choices.at,
                            content: Box::new(Element::Text {
                                role: TypeRole::Body,
                                lines: vec![line],
                                wrap: true,
                            }),
                        }
                    })
                    .collect();
                children.push(Element::List {
                    part: to.part("choices"),
                    label: self.question.clone(),
                    sight: BoxSight::Pointer(choices.at),
                    items,
                });
                if let Some(then) = then {
                    children.push(Element::Text {
                        role: TypeRole::Caption,
                        lines: vec![Line::new().push(Tone::Muted, then.as_str())],
                        wrap: true,
                    });
                }
            }
            CardBody::Saying {
                asks,
                typed,
                refused,
                ..
            } => {
                let val = typed.text();
                children.push(Element::Field {
                    part: to.part("say"),
                    label: asks.clone(),
                    value: val.clone(),
                    selection: typed.selection(),
                    hint: asks.clone(),
                    multiline: false,
                });
                if let Some(r) = refused {
                    children.push(Element::Text {
                        role: TypeRole::Caption,
                        lines: vec![Line::new().push(Tone::Failed, r.as_str())],
                        wrap: true,
                    });
                }
            }
            CardBody::Round(rows) => {
                for (i, r) in rows.iter().enumerate() {
                    let st = r.resolved_status();
                    children.push(Element::Status {
                        mark: st.mark,
                        label: r.asked.clone(),
                    });
                    if let RoundState::Typing { typed, .. } = &r.state {
                        let val = typed.text();
                        children.push(Element::Field {
                            part: to.part(&format!("round-{i}")),
                            label: r.asked.clone(),
                            value: val.clone(),
                            selection: typed.selection(),
                            hint: String::new(),
                            multiline: false,
                        });
                    }
                }
            }
        }
        if !self.legend.is_empty() {
            children.push(self.legend.boxes(&to.within("legend")));
        }
        Element::Panel {
            title: None,
            frame: PanelFrame::Accent(Tone::NeedsYou),
            padding: Space::Md,
            child: Box::new(Element::column(Space::Sm, children)),
        }
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        Some(self)
    }
}

impl LaysRegion for Card {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned {
        let above = if within.above.is_empty() {
            Vec::new()
        } else {
            within.above.cells_with_rhythm(to, within.close)
        };
        let card_min = self.least_height(to).min(within.rows);
        let max_above = within.rows.saturating_sub(card_min);
        let kept_above: Vec<Line> = if above.len() <= max_above {
            above
        } else {
            above.into_iter().take(max_above).collect()
        };
        let sep = usize::from(!kept_above.is_empty() && !within.close);
        let card_budget = within.rows.saturating_sub(kept_above.len() + sep);
        let card_lines = self.drawn(to, card_budget);
        let mut lines = Vec::with_capacity(within.rows);
        lines.extend(kept_above);
        if sep > 0 && !card_lines.is_empty() {
            lines.push(Line::new());
        }
        lines.extend(card_lines);
        let caret = find_caret(&lines);
        Paned {
            lines,
            caret,
            laid: Default::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keeping {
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

fn laid_out(card: &Card, to: &Cells, most: usize, keeping: Keeping) -> Vec<Line> {
    let room = to.width.cells().saturating_sub(EDGE);
    let spaced = keeping == Keeping::Everything;
    let head = head_lines(card, to, room, keeping);
    let foot = foot_lines(card, to, room, keeping);
    let whole_reason = if spaced {
        reason_lines(card, to, room, usize::MAX)
    } else {
        Vec::new()
    };
    let left =
        most.saturating_sub(head.len() + whole_reason.len() + usize::from(spaced) + foot.len());
    let middle = middle_lines(card, to, room, left, keeping);
    let reason = match (spaced, keeping.headless()) {
        (true, _) => whole_reason,
        (false, true) => Vec::new(),
        (false, false) => {
            let rows = most.saturating_sub(head.len() + middle.len() + foot.len());
            reason_lines(card, to, room, rows)
        }
    };
    let parted = spaced && !(middle.is_empty() && foot.is_empty());
    head.into_iter()
        .chain(reason)
        .chain(parted.then(Line::new))
        .chain(middle)
        .chain(foot)
        .collect()
}

fn head_lines(card: &Card, to: &Cells, room: usize, keeping: Keeping) -> Vec<Line> {
    let question = Line::new().push(Tone::Strong, to.text(&card.question).into_owned());
    if keeping.headless() {
        return Vec::new();
    }
    if keeping != Keeping::Everything {
        return vec![question_row(card, question, room, to)];
    }
    let mut lines = marked_lines(Mark::NeedsYou, question, room, to);
    if let Some(edge) = &card.edge {
        place_edge(&mut lines, &to.text(edge), room, to);
    }
    lines
}

fn foot_lines(card: &Card, to: &Cells, room: usize, keeping: Keeping) -> Vec<Line> {
    let gave_way = matches!(keeping, Keeping::TheQuestion | Keeping::TheRoundAlone);
    if card.legend.is_empty() || gave_way {
        return Vec::new();
    }
    (keeping == Keeping::Everything)
        .then(Line::new)
        .into_iter()
        .chain(card.legend.folded(to, room))
        .collect()
}

fn middle_lines(card: &Card, to: &Cells, room: usize, left: usize, keeping: Keeping) -> Vec<Line> {
    match &card.body {
        CardBody::Choosing { choices, then } => {
            let route = then
                .as_deref()
                .filter(|then| keeping == Keeping::Everything && !then.is_empty())
                .filter(|_| !card.legend.is_empty())
                .map(|then| then_lines(then, room, to));
            let route_rows = route.as_ref().map_or(0, |r| r.len() + 1);
            let one_row_each = matches!(keeping, Keeping::OneRowEach | Keeping::TheQuestion);
            let mut mid = if one_row_each {
                choices_fitted(
                    choices,
                    to,
                    room,
                    left.saturating_sub(route_rows),
                    SaidMode::Cut,
                )
            } else {
                choices_lines(choices, to, room, usize::MAX, SaidMode::Wrapped)
            };
            if let Some(route) = route {
                mid.push(Line::new());
                mid.extend(route);
            }
            mid
        }
        CardBody::Saying {
            choices,
            asks,
            typed,
            refused,
        } => {
            let boxed = draw_typed_box(typed, room, to, Some(asks));
            let refusal = refused
                .as_deref()
                .map(|r| {
                    marked_lines(
                        Mark::Failed,
                        Line::new().plain(to.text(r).into_owned()),
                        room,
                        to,
                    )
                })
                .unwrap_or_default();
            let mut lines = match keeping {
                Keeping::OneRowEach | Keeping::TheQuestion => {
                    let under = boxed.len() + refusal.len();
                    choices_fitted(choices, to, room, left.saturating_sub(under), SaidMode::Cut)
                }
                _ => choices_lines(choices, to, room, usize::MAX, SaidMode::Wrapped),
            };
            lines.extend(boxed);
            lines.extend(refusal);
            lines
        }
        CardBody::Round(rows) => round_lines(rows, to, room, left),
    }
}

fn round_lines(rows: &[RoundRow], to: &Cells, room: usize, _most: usize) -> Vec<Line> {
    let mut out = Vec::new();
    let wide = to.width.cells() >= WIDE_FROM;
    for row in rows {
        let status = row.resolved_status();
        let mark = to.glyphs.mark(status.mark);
        match &row.state {
            RoundState::Answered(ans) => {
                let line = Line::new()
                    .push(status.tone(), format!("{mark} "))
                    .plain(to.text(&row.asked).into_owned())
                    .plain(" ".repeat(ROUND_BESIDE))
                    .push(Tone::Strong, to.text(ans).into_owned());
                out.push(to.cut_to(&line, room));
            }
            RoundState::Ahead => {
                let line = Line::new()
                    .push(status.tone(), format!("{mark} "))
                    .push(Tone::Muted, to.text(&row.asked).into_owned());
                out.push(to.cut_to(&line, room));
            }
            RoundState::Typing { typed, refused } => {
                let line = Line::new()
                    .push(status.tone(), format!("{mark} "))
                    .push(Tone::Strong, to.text(&row.asked).into_owned());
                out.push(to.cut_to(&line, room));
                let box_w = room.saturating_sub(ROUND_UNDER);
                for b in draw_typed_box(typed, box_w, to, None) {
                    out.push(b.under(&" ".repeat(ROUND_UNDER)));
                }
                for r in refused {
                    out.push(
                        to.cut_to(
                            &Line::new()
                                .plain(" ".repeat(ROUND_UNDER))
                                .push(Tone::Failed, to.text(r).into_owned()),
                            room,
                        ),
                    );
                }
            }
            RoundState::Picking {
                choices,
                filter,
                refused,
            } => {
                let line = Line::new()
                    .push(status.tone(), format!("{mark} "))
                    .push(Tone::Strong, to.text(&row.asked).into_owned());
                out.push(to.cut_to(&line, room));
                let inner_w = room.saturating_sub(ROUND_UNDER);
                let mut f_row = filter_row(filter.as_deref(), to, inner_w);
                if inner_w > 0 {
                    let c = filter_cursor(filter.as_deref(), to, inner_w);
                    f_row = f_row.with_caret(c);
                }
                out.push(f_row.under(&" ".repeat(ROUND_UNDER)));
                for opt in listed(choices.as_ref(), to, (inner_w, wide), usize::MAX) {
                    out.push(opt.under(&" ".repeat(ROUND_UNDER)));
                }
                for r in refused {
                    out.push(
                        to.cut_to(
                            &Line::new()
                                .plain(" ".repeat(ROUND_UNDER))
                                .push(Tone::Failed, to.text(r).into_owned()),
                            room,
                        ),
                    );
                }
            }
        }
    }
    out
}

fn question_row(card: &Card, question: Line, room: usize, to: &Cells) -> Line {
    let glyphs = to.glyphs;
    let opened = |cells: usize| {
        Line::new()
            .push(
                Mark::NeedsYou.tone(),
                glyphs.mark(Mark::NeedsYou).to_string(),
            )
            .plain(" ")
            .then(to.cut_to(&question, cells))
    };
    let needs = to.measure(&question.text());
    let beside = card
        .edge
        .as_deref()
        .map(|edge| {
            let e = to.text(edge);
            let w = to.measure(&e);
            (e, room.saturating_sub(MARKED + HEAD_GAP + w))
        })
        .filter(|(_, cells)| *cells >= LEAST_QUESTION.min(needs).max(1));
    match beside {
        Some((edge, cells)) => {
            let left = opened(cells);
            let right = Line::new().push(Tone::Muted, edge.into_owned());
            let gap = room.saturating_sub(to.measure(&left.text()) + to.measure(&right.text()));
            left.plain(" ".repeat(gap)).then(right)
        }
        None => opened(room.saturating_sub(MARKED)),
    }
}

fn reason_lines(card: &Card, to: &Cells, room: usize, rows: usize) -> Vec<Line> {
    let mut wrapped: Vec<Line> = card
        .about
        .iter()
        .filter(|about| !about.is_empty())
        .flat_map(|about| Line::new().plain(to.text(about).into_owned()).wrap(room))
        .collect();

    if !card.context.is_empty() {
        let inner = to.with_width(Width::exact(room));
        let embedded = card.context.cells(&inner);
        if !wrapped.is_empty() && !embedded.is_empty() {
            wrapped.push(Line::new());
        }
        wrapped.extend(embedded);
    }

    if let Some(badge) = &card.badge {
        if !wrapped.is_empty() {
            wrapped.push(Line::new());
        }
        wrapped.push(badge_line(badge, room, to));
    }

    if card.unfolded || wrapped.len() <= rows {
        return wrapped;
    }
    let Some(last) = rows.checked_sub(1) else {
        return Vec::new();
    };
    let rest: Vec<String> = wrapped.drain(last..).map(|line| line.text()).collect();
    wrapped.push(to.cut_to(&Line::new().plain(rest.join(" ")), room));
    wrapped
}

fn badge_line(badge: &CardBadge, room: usize, to: &Cells) -> Line {
    let tone = badge.mark.tone();
    let mut line = Line::new()
        .push(tone, to.glyphs.mark(badge.mark).to_string())
        .plain(" ")
        .push(tone, to.text(&badge.label).into_owned());
    if let Some(detail) = badge.detail.as_deref().filter(|d| !d.trim().is_empty()) {
        line = line.push(Tone::Muted, format!(" ({})", to.text(detail)));
    }
    to.cut_to(&line, room)
}

fn place_edge(head: &mut Vec<Line>, edge: &str, room: usize, to: &Cells) {
    let first = to.measure(&head[0].text());
    let edge_cells = to.measure(edge);
    if first + HEAD_GAP + edge_cells <= room {
        let gap = " ".repeat(room - first - edge_cells);
        let row = std::mem::take(&mut head[0])
            .plain(gap)
            .push(Tone::Muted, edge);
        head[0] = row;
    } else {
        let cut = if edge_cells > room {
            to.middle_cut(edge, room)
        } else {
            edge.to_string()
        };
        head.push(Line::new().push(Tone::Muted, cut));
    }
}

pub(crate) fn marked_lines(mark: Mark, text: Line, room: usize, to: &Cells) -> Vec<Line> {
    text.wrap(room.saturating_sub(MARKED))
        .into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => Line::new()
                .push(mark.tone(), to.glyphs.mark(mark).to_string())
                .plain(" ")
                .then(part),
            _ => part.under(INDENT),
        })
        .collect()
}

fn then_lines(then: &str, room: usize, to: &Cells) -> Vec<Line> {
    Line::new()
        .plain(to.text(then).into_owned())
        .wrap(room.saturating_sub(THEN_MARGIN))
        .into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => Line::new().push(Tone::Muted, "then").plain("  ").then(part),
            _ => part.under(&" ".repeat(THEN_MARGIN)),
        })
        .collect()
}

fn on_the_edge(row: Line, to: &Cells, cells: usize) -> Line {
    let fill = row.fill().unwrap_or(Fill::Tint);
    let caret = row.caret().map(|c| c + EDGE);
    let edge = Line::new().push(Tone::NeedsYou, to.glyphs.decision_edge().to_string());
    let drawn = if row.text().is_empty() {
        edge
    } else {
        edge.plain(" ").then(row)
    };
    let mut out = to.cut_to(&drawn, cells).filled(fill);
    if let Some(c) = caret.filter(|&c| c < cells) {
        out = out.with_caret(c);
    }
    out
}

#[allow(dead_code)]
fn _keep_hidden(_: Hidden) {}
