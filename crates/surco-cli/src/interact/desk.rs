//! Full-pane scrollable workspace desk ([`DeskPrompt`]) and card-to-desk
//! switcher ([`DecidingPrompt`]) with narrow-terminal fallback.

use surco_core::components::{
    ChoiceRow, Desk, DeskFoot, FootRow, Laid, Legend, Noted, Pane, RailGroup, RailRow, Sight,
    TypedRow,
};
use surco_core::{Answerable, Block, Doc, Edit, Look, Mark, Press, Stroke, TypedLine};

use super::card::{CardAction, CardOutcome, CardPrompt};
use super::host::PromptHost;
use super::session::hold;
use super::{Answered, EscapeAction, NoAnswer, emit_noted};

/// Minimum terminal columns required to open [`DeskPrompt`] on the alternate
/// screen.
pub const DESK_COLUMNS: usize = 40;

/// Minimum terminal rows required to open [`DeskPrompt`] on the alternate
/// screen.
pub const DESK_ROWS: usize = 12;

/// Viewport scroll state paired with surface layout feedback [`Laid`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScrollState {
    sight: Sight,
    laid: Laid,
}

impl ScrollState {
    /// Creates a scroll state starting at the top with pointer tracking off.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            sight: Sight::from_line(0),
            laid: Laid {
                top: 0,
                page: 0,
                most: 0,
            },
        }
    }

    /// Returns the requested [`Sight`].
    #[must_use]
    pub const fn sight(self) -> Sight {
        self.sight
    }

    /// Updates scroll bounds from the surface's [`Laid`] feedback.
    pub fn laid(&mut self, laid: Laid) {
        self.laid = laid;
        self.sight.top = laid.top.min(laid.most);
    }

    /// Scrolls up by one line.
    pub fn up(&mut self) {
        self.sight.top = self.sight.top.saturating_sub(1);
    }

    /// Scrolls down by one line.
    pub fn down(&mut self) {
        self.sight.top = self.sight.top.saturating_add(1).min(self.laid.most);
    }

    /// Scrolls up by one page.
    pub fn page_up(&mut self) {
        let step = self.laid.page.saturating_sub(1).max(1);
        self.sight.top = self.sight.top.saturating_sub(step);
    }

    /// Scrolls down by one page.
    pub fn page_down(&mut self) {
        let step = self.laid.page.saturating_sub(1).max(1);
        self.sight.top = self.sight.top.saturating_add(step).min(self.laid.most);
    }

    /// Scrolls to the very top.
    pub fn home(&mut self) {
        self.sight.top = 0;
    }

    /// Scrolls to the very bottom.
    pub fn end(&mut self) {
        self.sight.top = self.laid.most;
    }

    /// Applies navigation strokes (`Up`, `Down`, `PageUp`, `PageDown`, `Home`,
    /// `End`), returning `true` when `stroke` was handled as a scroll action.
    pub fn apply(&mut self, stroke: Stroke) -> bool {
        match stroke {
            Stroke::Up => self.up(),
            Stroke::Down => self.down(),
            Stroke::PageUp => self.page_up(),
            Stroke::PageDown => self.page_down(),
            Stroke::Home => self.home(),
            Stroke::End => self.end(),
            _ => return false,
        }
        true
    }
}

/// One navigable document stop inside a [`DeskPrompt`]'s rail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskStop {
    /// Leading step label in the rail (for example `"1"`).
    pub lead: String,
    /// Stop display title.
    pub title: String,
    /// Primary document displayed in the pane.
    pub doc: Doc,
    /// Optional supplemental proof/evidence document toggled with `p`.
    pub proof: Option<Doc>,
    /// Optional location label shown when the rail is hidden.
    pub place: Option<String>,
}

impl DeskStop {
    /// Creates a desk stop with `lead`, `title`, and `doc`.
    #[must_use]
    pub fn new(lead: impl Into<String>, title: impl Into<String>, doc: Doc) -> Self {
        Self {
            lead: lead.into(),
            title: title.into(),
            doc,
            proof: None,
            place: None,
        }
    }

    /// Attaches a supplemental proof document toggled with `p`.
    #[must_use]
    pub fn proof(mut self, proof: Doc) -> Self {
        self.proof = Some(proof);
        self
    }

    /// Sets the narrow-screen location fallback label.
    #[must_use]
    pub fn place(mut self, place: impl Into<String>) -> Self {
        self.place = Some(place.into());
        self
    }
}

/// Outcome returned when leaving [`DeskPrompt`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeskExit<T> {
    /// User backed out to the summary card (`Esc` or `q`).
    Back,
    /// User confirmed a decision inside the desk footer.
    Chosen(CardOutcome<T>),
}

#[derive(Debug, Clone)]
enum DeskAnswering {
    Open,
    Confirming(usize),
    Saying {
        idx: usize,
        asks: String,
        line: TypedLine,
        refused: Option<String>,
    },
}

/// Interactive multi-pane workspace prompt over [`Desk`], supporting rail stop
/// switching, scrolling, two-step digit confirmation, and optional `asks`
/// typed follow-up.
#[derive(Debug, Clone)]
pub struct DeskPrompt<T> {
    title: Vec<String>,
    edge: Option<String>,
    gist: Option<String>,
    asked: Option<String>,
    stops: Vec<DeskStop>,
    stop_at: usize,
    showing_proof: bool,
    decisions_doc: Option<Doc>,
    showing_decisions: bool,
    tallies: Vec<(String, usize, Option<char>)>,
    weighs: Vec<String>,
    question: String,
    actions: Vec<CardAction<T>>,
    scroll: ScrollState,
    answering: DeskAnswering,
    escape: EscapeAction,
}

impl<T> DeskPrompt<T> {
    /// Creates a workspace desk prompt with header `title`, `question`, `stops`,
    /// and footer `actions`.
    #[must_use]
    pub fn new<S: Into<String>>(
        title: impl IntoIterator<Item = S>,
        question: impl Into<String>,
        stops: impl IntoIterator<Item = DeskStop>,
        actions: impl IntoIterator<Item = CardAction<T>>,
    ) -> Self {
        Self {
            title: title.into_iter().map(Into::into).collect(),
            edge: None,
            gist: None,
            asked: None,
            stops: stops.into_iter().collect(),
            stop_at: 0,
            showing_proof: false,
            decisions_doc: None,
            showing_decisions: false,
            tallies: Vec::new(),
            weighs: Vec::new(),
            question: question.into(),
            actions: actions.into_iter().collect(),
            scroll: ScrollState::new(),
            answering: DeskAnswering::Open,
            escape: EscapeAction::GoesBack,
        }
    }

    /// Sets the far-edge header label.
    #[must_use]
    pub fn edge(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    /// Sets the one-line desk summary gist.
    #[must_use]
    pub fn gist(mut self, gist: impl Into<String>) -> Self {
        self.gist = Some(gist.into());
        self
    }

    /// Sets the asked summary line.
    #[must_use]
    pub fn asked(mut self, asked: impl Into<String>) -> Self {
        self.asked = Some(asked.into());
        self
    }

    /// Attaches a decisions document toggled with `d`.
    #[must_use]
    pub fn decisions_doc(mut self, doc: Doc) -> Self {
        self.decisions_doc = Some(doc);
        self
    }

    /// Adds a summary tally row to the navigation rail.
    #[must_use]
    pub fn tally(mut self, what: impl Into<String>, count: usize, key: Option<char>) -> Self {
        self.tallies.push((what.into(), count, key));
        self
    }

    /// Adds a contextual factor note to the navigation rail.
    #[must_use]
    pub fn weighs(mut self, note: impl Into<String>) -> Self {
        self.weighs.push(note.into());
        self
    }

    /// Sets the escape key legend meaning.
    #[must_use]
    pub const fn escape(mut self, escape: EscapeAction) -> Self {
        self.escape = escape;
        self
    }

    /// Resets transient confirmation/input state when re-entering the desk.
    pub fn reset_view(&mut self) {
        self.answering = DeskAnswering::Open;
    }

    fn foot_legend(&self) -> Legend {
        match &self.answering {
            DeskAnswering::Open => {
                let mut legend = Legend::new().arrows("scroll");
                if self.stops.len() > 1 {
                    legend = legend.key("tab", "next stop");
                }
                if self
                    .stops
                    .get(self.stop_at)
                    .is_some_and(|s| s.proof.is_some())
                {
                    legend = legend.key("p", "proof");
                }
                if self.decisions_doc.is_some() {
                    legend = legend.key("d", "decisions");
                }
                legend.key("esc", self.escape.label())
            }
            DeskAnswering::Confirming(_) => {
                Legend::new().key("enter", "confirm").key("esc", "back")
            }
            DeskAnswering::Saying { .. } => Legend::new().key("enter", "submit").key("esc", "back"),
        }
    }

    fn active_pane(&self) -> Pane {
        if self.showing_decisions
            && let Some(doc) = &self.decisions_doc
        {
            return Pane::new("decisions", doc.clone())
                .edge("decisions")
                .in_sight(self.scroll.sight());
        }
        let Some(stop) = self.stops.get(self.stop_at) else {
            return Pane::new("empty", Doc::new()).in_sight(self.scroll.sight());
        };
        let (title, doc) = if self.showing_proof
            && let Some(proof) = &stop.proof
        {
            (format!("{} — proof", stop.title), proof.clone())
        } else {
            (stop.title.clone(), stop.doc.clone())
        };
        let mut pane = Pane::new(title, doc)
            .edge(format!("{} of {}", self.stop_at + 1, self.stops.len()))
            .in_sight(self.scroll.sight());
        if let Some(place) = &stop.place {
            pane = pane.place(place.as_str());
        }
        pane
    }

    fn action_to_choice_row(action: &CardAction<T>) -> ChoiceRow {
        let mut row = ChoiceRow::new(action.name.as_str());
        if let Some(said) = &action.said {
            row = row.said(said.as_str());
        }
        if let Some(cost) = &action.cost {
            row = row.cost(cost.as_str());
        }
        if let Some(key) = action.shortcut {
            row = row.key(key.to_string());
        }
        row
    }
}

impl<T: Clone> Answerable for DeskPrompt<T> {
    type Answer = DeskExit<T>;

    fn press(&mut self, stroke: Stroke) -> Press<Self::Answer> {
        if let DeskAnswering::Saying {
            idx,
            asks,
            line,
            refused,
        } = &mut self.answering
        {
            if stroke.types() || matches!(stroke, Stroke::Backspace | Stroke::Delete) {
                *refused = None;
            }
            return match line.apply(stroke) {
                Edit::Editing => Press::Stay,
                Edit::Declined => {
                    self.answering = DeskAnswering::Open;
                    Press::Stay
                }
                Edit::Interrupted => Press::Interrupt,
                Edit::Answered(typed) => {
                    if typed.value.is_empty() {
                        *refused = Some(format!("please enter {asks}"));
                        return Press::Stay;
                    }
                    let chosen = *idx;
                    let Some(action) = self.actions.get(chosen) else {
                        self.answering = DeskAnswering::Open;
                        return Press::Stay;
                    };
                    Press::Answer(DeskExit::Chosen(CardOutcome {
                        value: action.value.clone(),
                        action_name: action.name.clone(),
                        words: Some(typed.value),
                        folded: typed.folded,
                    }))
                }
            };
        }

        if let DeskAnswering::Confirming(idx) = self.answering {
            return match stroke {
                Stroke::Enter => {
                    let Some(action) = self.actions.get(idx) else {
                        self.answering = DeskAnswering::Open;
                        return Press::Stay;
                    };
                    if let Some(asks) = &action.asks {
                        self.answering = DeskAnswering::Saying {
                            idx,
                            asks: asks.clone(),
                            line: TypedLine::default(),
                            refused: None,
                        };
                        return Press::Stay;
                    }
                    Press::Answer(DeskExit::Chosen(CardOutcome {
                        value: action.value.clone(),
                        action_name: action.name.clone(),
                        words: None,
                        folded: false,
                    }))
                }
                Stroke::Decline | Stroke::Insert('q' | 'Q') => {
                    self.answering = DeskAnswering::Open;
                    Press::Stay
                }
                Stroke::Interrupt => Press::Interrupt,
                _ => {
                    let _ = self.scroll.apply(stroke);
                    Press::Stay
                }
            };
        }

        if self.scroll.apply(stroke) {
            return Press::Stay;
        }

        match stroke {
            Stroke::Tab | Stroke::Insert('j' | 'J') => {
                if !self.stops.is_empty() {
                    self.stop_at = (self.stop_at + 1) % self.stops.len();
                    self.showing_proof = false;
                    self.showing_decisions = false;
                    self.scroll.home();
                }
                Press::Stay
            }
            Stroke::BackTab | Stroke::Insert('k' | 'K') => {
                if !self.stops.is_empty() {
                    self.stop_at = if self.stop_at == 0 {
                        self.stops.len() - 1
                    } else {
                        self.stop_at - 1
                    };
                    self.showing_proof = false;
                    self.showing_decisions = false;
                    self.scroll.home();
                }
                Press::Stay
            }
            Stroke::Insert('p' | 'P') => {
                if self
                    .stops
                    .get(self.stop_at)
                    .is_some_and(|s| s.proof.is_some())
                {
                    self.showing_decisions = false;
                    self.showing_proof = !self.showing_proof;
                    self.scroll.home();
                }
                Press::Stay
            }
            Stroke::Insert('d' | 'D') => {
                if self.decisions_doc.is_some() {
                    self.showing_decisions = !self.showing_decisions;
                    self.scroll.home();
                }
                Press::Stay
            }
            Stroke::Insert(digit @ '1'..='9') => {
                let idx = (digit as usize) - ('1' as usize);
                if idx < self.actions.len() {
                    self.answering = DeskAnswering::Confirming(idx);
                }
                Press::Stay
            }
            Stroke::Decline | Stroke::Insert('q' | 'Q') => Press::Answer(DeskExit::Back),
            Stroke::Interrupt => Press::Interrupt,
            _ => Press::Stay,
        }
    }

    fn typing(&self) -> bool {
        matches!(self.answering, DeskAnswering::Saying { .. })
    }

    fn block(&self, _look: &Look) -> Block {
        let foot_row = match &self.answering {
            DeskAnswering::Open => {
                let shown = self.actions.len().min(3);
                FootRow::Options {
                    named: self
                        .actions
                        .iter()
                        .take(shown)
                        .map(|a| a.name.clone())
                        .collect(),
                    more: self.actions.len().saturating_sub(shown),
                }
            }
            DeskAnswering::Confirming(idx) => {
                let row = self
                    .actions
                    .get(*idx)
                    .map(Self::action_to_choice_row)
                    .unwrap_or_else(|| ChoiceRow::new(""));
                FootRow::Confirming(row)
            }
            DeskAnswering::Saying {
                idx,
                asks,
                line,
                refused,
            } => {
                let row = self
                    .actions
                    .get(*idx)
                    .map(Self::action_to_choice_row)
                    .unwrap_or_else(|| ChoiceRow::new(""));
                FootRow::Saying {
                    chosen: row,
                    asks: asks.clone(),
                    typed: TypedRow::from_line("", line),
                    refused: refused.clone(),
                }
            }
        };

        let foot = DeskFoot::new(self.question.as_str(), foot_row).legend(self.foot_legend());
        let mut desk =
            Desk::new(self.active_pane(), foot).title(self.title.iter().map(String::as_str));
        if let Some(edge) = &self.edge {
            desk = desk.edge(edge.as_str());
        }
        if let Some(gist) = &self.gist {
            desk = desk.gist(gist.as_str());
        }
        if let Some(asked) = &self.asked {
            desk = desk.asked(asked.as_str());
        }
        if !self.stops.is_empty() {
            let mut group = RailGroup::new(self.stops.iter().enumerate().map(|(idx, stop)| {
                RailRow::stop(stop.lead.as_str(), stop.title.as_str(), idx == self.stop_at)
            }));
            group = group.title("stops");
            desk = desk.rail_group(group);
        }
        if !self.tallies.is_empty() {
            let group = RailGroup::new(
                self.tallies
                    .iter()
                    .map(|(what, count, key)| RailRow::tally(what.as_str(), *count, *key)),
            );
            desk = desk.rail_group(group);
        }
        if !self.weighs.is_empty() {
            let group = RailGroup::new(self.weighs.iter().map(|w| RailRow::weighs(w.as_str())));
            desk = desk.rail_group(group);
        }
        Block::Desk(Box::new(desk))
    }

    fn laid(&mut self, laid: Laid) {
        self.scroll.laid(laid);
    }
}

/// Runs `desk` synchronously on `host` inside the alternate screen.
pub fn prompt_desk<H: PromptHost + ?Sized, T: Clone>(
    host: &mut H,
    desk: &mut DeskPrompt<T>,
) -> Answered<DeskExit<T>> {
    if !host.is_attended() {
        return Err(NoAnswer::Unreadable(std::io::Error::new(
            std::io::ErrorKind::NotConnected,
            "not an interactive terminal",
        )));
    }
    host.enter_alt_screen()?;
    let res = hold(host, desk);
    let leave = host.leave_alt_screen();
    let exit = res?;
    leave?;
    Ok(exit)
}

#[derive(Debug, Clone)]
enum CardOrDesk<T> {
    Pick(T),
    OpenDesk,
}

/// Coordinates switching between a compact inline [`CardPrompt`] and an
/// optional full-pane [`DeskPrompt`] on the alternate screen (with automatic
/// fallback when the terminal is narrower than [`DESK_COLUMNS`] x [`DESK_ROWS`]).
///
/// Drive via [`prompt_deciding`] so alternate-screen transitions and
/// narrow-terminal size checks are always enforced.
#[derive(Debug, Clone)]
pub struct DecidingPrompt<T> {
    card: CardPrompt<CardOrDesk<T>>,
    desk: Option<DeskPrompt<T>>,
    in_desk: bool,
    read_shortcut: char,
    emit_noted: bool,
}

impl<T: Clone> DecidingPrompt<T> {
    /// Creates a deciding session pairing `card` with an optional `desk`.
    ///
    /// When `desk` is `Some`, a `"read"` action bound to `r` is appended to the
    /// card so the user can open the full-pane desk view.
    #[must_use]
    pub fn new(
        question: impl Into<String>,
        actions: impl IntoIterator<Item = CardAction<T>>,
        desk: Option<DeskPrompt<T>>,
    ) -> Self {
        let mut wrapped_actions: Vec<CardAction<CardOrDesk<T>>> = actions
            .into_iter()
            .map(|a| CardAction {
                name: a.name,
                said: a.said,
                cost: a.cost,
                shortcut: a.shortcut,
                asks: a.asks,
                value: CardOrDesk::Pick(a.value),
            })
            .collect();
        if desk.is_some() {
            wrapped_actions.push(
                CardAction::new("read", CardOrDesk::OpenDesk)
                    .said("open full workspace desk")
                    .shortcut('r'),
            );
        }
        let card = CardPrompt::new(question, wrapped_actions).emit_noted(false);
        Self {
            card,
            desk,
            in_desk: false,
            read_shortcut: 'r',
            emit_noted: true,
        }
    }

    /// Sets the far-edge label on the summary card.
    #[must_use]
    pub fn card_edge(mut self, edge: impl Into<String>) -> Self {
        self.card = self.card.edge(edge);
        self
    }

    /// Appends a context line to the summary card.
    #[must_use]
    pub fn card_about_line(mut self, line: impl Into<String>) -> Self {
        self.card = self.card.about_line(line);
        self
    }

    /// Embeds a context [`Block`] inside the summary card.
    #[must_use]
    pub fn card_with_block(mut self, block: impl Into<Block>) -> Self {
        self.card = self.card.with_block(block);
        self
    }

    /// Sets the escape key legend meaning on the summary card.
    #[must_use]
    pub fn card_escape(mut self, escape: EscapeAction) -> Self {
        self.card = self.card.escape(escape);
        self
    }

    /// Allows pressing `n` to attach an optional note on the summary card.
    #[must_use]
    pub fn card_allow_note(mut self, allow: bool) -> Self {
        self.card = self.card.allow_note(allow);
        self
    }

    /// Controls whether [`prompt_deciding`] emits a [`Noted`] scrollback line.
    #[must_use]
    pub const fn emit_noted(mut self, emit: bool) -> Self {
        self.emit_noted = emit;
        self
    }

    /// Returns `true` when the desk view is currently active.
    #[must_use]
    pub const fn in_desk(&self) -> bool {
        self.in_desk
    }

    /// Returns the shortcut character opening the desk (default `'r'`).
    #[must_use]
    pub const fn read_shortcut(&self) -> char {
        self.read_shortcut
    }
}

/// Runs `deciding` synchronously on `host`, switching to the alternate screen
/// when opening the desk (falling back to the card if the terminal is smaller
/// than [`DESK_COLUMNS`] x [`DESK_ROWS`]).
pub fn prompt_deciding<H: PromptHost + ?Sized, T: Clone>(
    host: &mut H,
    mut deciding: DecidingPrompt<T>,
) -> Answered<CardOutcome<T>> {
    let outcome = loop {
        let reply = hold(host, &mut deciding.card)?;
        match reply.value {
            CardOrDesk::Pick(value) => {
                break CardOutcome {
                    value,
                    action_name: reply.action_name,
                    words: reply.words,
                    folded: reply.folded,
                };
            }
            CardOrDesk::OpenDesk => {
                let (columns, rows) = host.size()?;
                if columns < DESK_COLUMNS || rows < DESK_ROWS {
                    let look = host.look(columns);
                    emit_noted(
                        host,
                        &Noted::new(
                            Mark::Caution,
                            format!(
                                "terminal too small for desk ({columns}x{rows}; need {DESK_COLUMNS}x{DESK_ROWS}); staying on card"
                            ),
                        ),
                        &look,
                    )?;
                    continue;
                }
                let Some(desk) = deciding.desk.as_mut() else {
                    continue;
                };
                desk.reset_view();
                deciding.in_desk = true;
                let desk_res = prompt_desk(host, desk);
                deciding.in_desk = false;
                match desk_res? {
                    DeskExit::Back => continue,
                    DeskExit::Chosen(outcome) => break outcome,
                }
            }
        }
    };

    if deciding.emit_noted {
        let (columns, _) = host.size()?;
        let look = host.look(columns);
        let msg = match &outcome.words {
            Some(words) => format!("{}: {words}", outcome.action_name),
            None => outcome.action_name.clone(),
        };
        emit_noted(host, &Noted::new(Mark::Done, msg), &look)?;
    }
    Ok(outcome)
}
