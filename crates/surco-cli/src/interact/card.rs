//! Decision card prompts (`CardPrompt`) and interactive word-diff review
//! cards (`DiffReviewer`, matching `fix -i`).

use surco_core::components::{
    Card, CardBadge, CardBody, ChoiceRow, Choices, Code, Headline, Legend, Noted, TypedRow,
};
use surco_core::width::{cell_width, id_column, middle_cut};
use surco_core::{
    Answerable, Block, Edit, Fill, Glyphs, Line, Look, Mark, Press, Stroke, Tone, TypedLine,
};

use super::host::PromptHost;
use super::session::hold;
use super::{Answered, EscapeAction, emit_noted};
use crate::Terminal;
use crate::surface::diff::lines as diff_lines;

/// One selectable action on a [`CardPrompt`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardAction<T> {
    /// Short identifier shown in the action list.
    pub name: String,
    /// Optional description shown beside the action name.
    pub said: Option<String>,
    /// Optional tradeoff or cost note.
    pub cost: Option<String>,
    /// Optional single-character shortcut key (case-insensitive).
    pub shortcut: Option<char>,
    /// Optional follow-up prompt opened in an inline text box before confirming.
    pub asks: Option<String>,
    /// Typed value yielded when this action is confirmed.
    pub value: T,
}

impl<T> CardAction<T> {
    /// Creates a card action with `name` and `value`.
    #[must_use]
    pub fn new(name: impl Into<String>, value: T) -> Self {
        Self {
            name: name.into(),
            said: None,
            cost: None,
            shortcut: None,
            asks: None,
            value,
        }
    }

    /// Sets what this action does.
    #[must_use]
    pub fn said(mut self, said: impl Into<String>) -> Self {
        self.said = Some(said.into());
        self
    }

    /// Sets a cost or tradeoff note for this action.
    #[must_use]
    pub fn cost(mut self, cost: impl Into<String>) -> Self {
        self.cost = Some(cost.into());
        self
    }

    /// Binds a single-character keyboard shortcut.
    #[must_use]
    pub const fn shortcut(mut self, key: char) -> Self {
        self.shortcut = Some(key);
        self
    }

    /// Requires typed follow-up input with prompt `asks` before submitting.
    #[must_use]
    pub fn asks(mut self, asks: impl Into<String>) -> Self {
        self.asks = Some(asks.into());
        self
    }

    fn to_choice_row(&self) -> ChoiceRow {
        let mut row = ChoiceRow::new(self.name.as_str());
        if let Some(said) = &self.said {
            row = row.said(said.as_str());
        }
        if let Some(cost) = &self.cost {
            row = row.cost(cost.as_str());
        }
        if let Some(key) = self.shortcut {
            row = row.key(key.to_string());
        }
        row
    }
}

/// Confirmed decision from a [`CardPrompt`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardOutcome<T> {
    /// Value associated with the chosen [`CardAction`].
    pub value: T,
    /// Name of the chosen [`CardAction`].
    pub action_name: String,
    /// Optional follow-up text or note entered by the user.
    pub words: Option<String>,
    /// Whether pasted newlines were folded into spaces inside `words`.
    pub folded: bool,
}

#[derive(Debug, Clone)]
struct SayingState {
    action_idx: usize,
    asks: String,
    required: bool,
    field: TypedLine,
    refused: Option<String>,
}

/// Interactive decision card supporting cursor movement, `1..=9` jumps,
/// single-key shortcuts, optional inline follow-up text (`asks`), and optional
/// `n` note entry.
#[derive(Debug, Clone)]
pub struct CardPrompt<T> {
    question: String,
    edge: Option<String>,
    about: Vec<String>,
    blocks: Vec<Block>,
    badge: Option<CardBadge>,
    actions: Vec<CardAction<T>>,
    at: usize,
    then: Option<String>,
    saying: Option<SayingState>,
    escape: EscapeAction,
    allow_note: bool,
    note_asks: String,
    emit_noted: bool,
}

impl<T> CardPrompt<T> {
    /// Creates a decision card asking `question` with selectable `actions`.
    #[must_use]
    pub fn new(
        question: impl Into<String>,
        actions: impl IntoIterator<Item = CardAction<T>>,
    ) -> Self {
        Self {
            question: question.into(),
            edge: None,
            about: Vec::new(),
            blocks: Vec::new(),
            badge: None,
            actions: actions.into_iter().collect(),
            at: 0,
            then: None,
            saying: None,
            escape: EscapeAction::Cancel,
            allow_note: false,
            note_asks: "note".to_string(),
            emit_noted: true,
        }
    }

    /// Sets the far-edge label (for example `"1 of 3"`).
    #[must_use]
    pub fn edge(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    /// Appends a context line under the card question.
    #[must_use]
    pub fn about_line(mut self, line: impl Into<String>) -> Self {
        self.about.push(line.into());
        self
    }

    /// Embeds a context [`Block`] inside the card.
    #[must_use]
    pub fn with_block(mut self, block: impl Into<Block>) -> Self {
        self.blocks.push(block.into());
        self
    }

    /// Attaches a [`CardBadge`] inside the card.
    #[must_use]
    pub fn badge(mut self, badge: CardBadge) -> Self {
        self.badge = Some(badge);
        self
    }

    /// Sets follow-up text displayed beneath the choices.
    #[must_use]
    pub fn then(mut self, then: impl Into<String>) -> Self {
        self.then = Some(then.into());
        self
    }

    /// Sets the escape key legend meaning.
    #[must_use]
    pub const fn escape(mut self, escape: EscapeAction) -> Self {
        self.escape = escape;
        self
    }

    /// Allows pressing `n` to attach an optional note to the highlighted action.
    #[must_use]
    pub fn allow_note(mut self, allow: bool) -> Self {
        self.allow_note = allow;
        self
    }

    /// Sets the prompt label shown when `n` opens the note box.
    #[must_use]
    pub fn note_asks(mut self, asks: impl Into<String>) -> Self {
        self.note_asks = asks.into();
        self
    }

    /// Controls whether [`prompt_card`] emits a [`Noted`] scrollback line.
    #[must_use]
    pub const fn emit_noted(mut self, emit: bool) -> Self {
        self.emit_noted = emit;
        self
    }

    /// Moves the pointer to `index` (clamped).
    #[must_use]
    pub fn pointing_at(mut self, index: usize) -> Self {
        self.at = index.min(self.actions.len().saturating_sub(1));
        self
    }

    /// Returns the currently highlighted action.
    #[must_use]
    pub fn selected(&self) -> Option<&CardAction<T>> {
        self.actions.get(self.at)
    }

    /// Returns a reference to all actions on this card.
    #[must_use]
    pub fn actions(&self) -> &[CardAction<T>] {
        &self.actions
    }

    fn legend(&self) -> Legend {
        if self.saying.is_some() {
            return Legend::new()
                .key("enter", "confirm")
                .key("esc", "back to choices");
        }
        let mut legend = Legend::new().arrows("choose").key("enter", "confirm");
        for action in &self.actions {
            if let Some(key) = action.shortcut {
                legend = legend.key(key.to_string(), action.name.as_str());
            }
        }
        if self.allow_note {
            legend = legend.key("n", "note");
        }
        legend.key("esc", self.escape.label())
    }
}

impl<T: Clone> CardPrompt<T> {
    fn activate_index(&mut self, idx: usize) -> Press<CardOutcome<T>> {
        let Some(action) = self.actions.get(idx) else {
            return Press::Stay;
        };
        self.at = idx;
        if let Some(asks) = &action.asks {
            self.saying = Some(SayingState {
                action_idx: idx,
                asks: asks.clone(),
                required: true,
                field: TypedLine::default(),
                refused: None,
            });
            return Press::Stay;
        }
        Press::Answer(CardOutcome {
            value: action.value.clone(),
            action_name: action.name.clone(),
            words: None,
            folded: false,
        })
    }
}

impl<T: Clone> Answerable for CardPrompt<T> {
    type Answer = CardOutcome<T>;

    fn press(&mut self, stroke: Stroke) -> Press<Self::Answer> {
        if let Some(saying) = &mut self.saying {
            if stroke.types() || matches!(stroke, Stroke::Backspace | Stroke::Delete) {
                saying.refused = None;
            }
            return match saying.field.apply(stroke) {
                Edit::Editing => Press::Stay,
                Edit::Declined => {
                    self.saying = None;
                    Press::Stay
                }
                Edit::Interrupted => Press::Interrupt,
                Edit::Answered(typed) => {
                    if saying.required && typed.value.is_empty() {
                        saying.refused = Some("please enter a note".to_string());
                        return Press::Stay;
                    }
                    let idx = saying.action_idx;
                    let words = (!typed.value.is_empty()).then_some(typed.value);
                    let folded = typed.folded;
                    let Some(action) = self.actions.get(idx) else {
                        self.saying = None;
                        return Press::Stay;
                    };
                    Press::Answer(CardOutcome {
                        value: action.value.clone(),
                        action_name: action.name.clone(),
                        words,
                        folded,
                    })
                }
            };
        }

        let len = self.actions.len();
        match stroke {
            Stroke::Up | Stroke::BackTab | Stroke::Insert('k' | 'K') => {
                if len > 0 {
                    self.at = if self.at == 0 { len - 1 } else { self.at - 1 };
                }
                Press::Stay
            }
            Stroke::Down | Stroke::Tab | Stroke::Insert('j' | 'J') => {
                if len > 0 {
                    self.at = (self.at + 1) % len;
                }
                Press::Stay
            }
            Stroke::Insert(digit @ '1'..='9') => {
                let idx = (digit as usize) - ('1' as usize);
                if idx < len {
                    self.at = idx;
                }
                Press::Stay
            }
            Stroke::Insert('n' | 'N') if self.allow_note => {
                if !self.actions.is_empty() {
                    self.saying = Some(SayingState {
                        action_idx: self.at,
                        asks: self.note_asks.clone(),
                        required: false,
                        field: TypedLine::default(),
                        refused: None,
                    });
                }
                Press::Stay
            }
            Stroke::Insert(ch) => {
                let lower = ch.to_ascii_lowercase();
                if let Some(idx) = self
                    .actions
                    .iter()
                    .position(|a| a.shortcut.is_some_and(|k| k.to_ascii_lowercase() == lower))
                {
                    return self.activate_index(idx);
                }
                Press::Stay
            }
            Stroke::Enter => self.activate_index(self.at),
            Stroke::Decline => Press::Decline,
            Stroke::Interrupt => Press::Interrupt,
            _ => Press::Stay,
        }
    }

    fn typing(&self) -> bool {
        self.saying.is_some()
    }

    fn block(&self, _look: &Look) -> Block {
        let choices = Choices::new(self.actions.iter().map(CardAction::to_choice_row)).at(self.at);
        let body = match &self.saying {
            Some(saying) => CardBody::Saying {
                choices,
                asks: saying.asks.clone(),
                typed: TypedRow::from_line("", &saying.field),
                refused: saying.refused.clone(),
            },
            None => CardBody::Choosing {
                choices,
                then: self.then.clone(),
            },
        };
        let mut card = Card::new(self.question.as_str(), body).legend(self.legend());
        if let Some(edge) = &self.edge {
            card = card.edge(edge.as_str());
        }
        for about in &self.about {
            card = card.about_line(about.as_str());
        }
        for block in &self.blocks {
            card = card.with_block(block.clone());
        }
        if let Some(badge) = &self.badge {
            card = card.badge(badge.clone());
        }
        Block::Card(card)
    }
}

/// Runs `prompt` synchronously on `host`, emitting a [`Noted`] scrollback line
/// on completion when enabled.
pub fn prompt_card<H: PromptHost + ?Sized, T: Clone>(
    host: &mut H,
    mut prompt: CardPrompt<T>,
) -> Answered<CardOutcome<T>> {
    let emit = prompt.emit_noted;
    let outcome = hold(host, &mut prompt)?;
    if emit {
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

/// A proposed code edit presented for interactive review in [`DiffReviewer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffFix {
    /// Short summary title of the fix.
    pub title: String,
    /// File path affected by the fix.
    pub path: String,
    /// Optional 1-based line number inside `path`.
    pub line: Option<usize>,
    /// Optional concise rationale shown beside the file location.
    pub reason: Option<String>,
    /// Optional previous code text used to compute inline word-diff marks.
    pub existing: Option<String>,
    /// Proposed code text after applying the fix.
    pub proposed: String,
    /// 1-based starting line number of the displayed code hunk.
    pub start_line: usize,
    /// Optional syntax verification detail (for example `"tree-sitter-typescript: 0 errors"`).
    pub verification_detail: Option<String>,
    /// Whether this fix is classified as safe for batch application.
    pub safe: bool,
    /// 1-based index of this fix in a review session.
    pub index: usize,
    /// Total number of fixes in the review session.
    pub total: usize,
    /// Optional header subject shown above the card (for example `"kndo fix"`).
    pub header: Option<String>,
}

impl DiffFix {
    /// Creates a proposed fix for `path` with `title` and `proposed` hunk text.
    #[must_use]
    pub fn new(
        title: impl Into<String>,
        path: impl Into<String>,
        proposed: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            path: path.into(),
            line: None,
            reason: None,
            existing: None,
            proposed: proposed.into(),
            start_line: 1,
            verification_detail: None,
            safe: true,
            index: 1,
            total: 1,
            header: None,
        }
    }

    /// Sets the 1-based target line number in `path`.
    #[must_use]
    pub const fn line(mut self, line: usize) -> Self {
        self.line = Some(line);
        self
    }

    /// Sets the parenthetical rationale shown next to `path:line`.
    #[must_use]
    pub fn reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// Sets the pre-fix hunk text so inline word-diff highlights are rendered.
    #[must_use]
    pub fn existing(mut self, existing: impl Into<String>) -> Self {
        self.existing = Some(existing.into());
        self
    }

    /// Sets the 1-based starting line number of the displayed code hunk.
    #[must_use]
    pub const fn start_line(mut self, start_line: usize) -> Self {
        self.start_line = start_line;
        self
    }

    /// Attaches a `✓ syntax verified (<detail>)` badge.
    #[must_use]
    pub fn verified(mut self, detail: impl Into<String>) -> Self {
        self.verification_detail = Some(detail.into());
        self
    }

    /// Marks whether this fix is safe for `apply all`.
    #[must_use]
    pub const fn safe(mut self, safe: bool) -> Self {
        self.safe = safe;
        self
    }

    /// Sets `fix <index> of <total>` progress counters.
    #[must_use]
    pub const fn progress(mut self, index: usize, total: usize) -> Self {
        self.index = index;
        self.total = total;
        self
    }

    /// Sets the subject rendered in the `Headline` above the card.
    #[must_use]
    pub fn header(mut self, header: impl Into<String>) -> Self {
        self.header = Some(header.into());
        self
    }
}

/// User action chosen on a [`DiffReviewer`] card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiffAction {
    /// Apply this fix.
    Apply,
    /// Skip this fix and continue to the next one.
    Skip,
    /// Apply this fix and all remaining safe fixes in the batch.
    ApplyAllSafe,
    /// Stop reviewing without modifying remaining files.
    Quit,
}

/// Outcome of reviewing a single [`DiffFix`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffDecision {
    /// Chosen action.
    pub action: DiffAction,
    /// Optional note attached by the reviewer.
    pub note: Option<String>,
}

struct DiffRowSpec {
    name: &'static str,
    description: String,
    action: DiffAction,
}

/// Interactive diff review card rendering a `needs you` headline, a `▎`-edged
/// tinted card, line-numbered word-diff code, a syntax verification badge,
/// selectable `apply`/`skip`/`apply all`/`quit` actions, and a key legend.
#[derive(Debug, Clone)]
pub struct DiffReviewer {
    fix: DiffFix,
    at: usize,
    allow_apply_all: bool,
    emit_noted: bool,
}

impl DiffReviewer {
    /// Creates an interactive review card for `fix`.
    #[must_use]
    pub const fn new(fix: DiffFix) -> Self {
        let allow_apply_all = fix.safe && fix.index < fix.total;
        Self {
            fix,
            at: 0,
            allow_apply_all,
            emit_noted: true,
        }
    }

    /// Explicitly enables or disables the `apply all` option.
    #[must_use]
    pub const fn allow_apply_all(mut self, allow: bool) -> Self {
        self.allow_apply_all = allow;
        self
    }

    /// Controls whether [`prompt_diff_review`] emits a [`Noted`] scrollback line.
    #[must_use]
    pub const fn emit_noted(mut self, emit: bool) -> Self {
        self.emit_noted = emit;
        self
    }

    /// Returns the underlying [`DiffFix`].
    #[must_use]
    pub const fn fix(&self) -> &DiffFix {
        &self.fix
    }

    fn action_specs(&self) -> Vec<DiffRowSpec> {
        let mut specs = Vec::with_capacity(4);
        specs.push(DiffRowSpec {
            name: "apply",
            description: format!("write edit to {}", self.fix.path),
            action: DiffAction::Apply,
        });
        let skip_desc = if self.fix.index < self.fix.total {
            format!(
                "leave untouched and move to fix {} of {}",
                self.fix.index + 1,
                self.fix.total
            )
        } else {
            "leave untouched".to_string()
        };
        specs.push(DiffRowSpec {
            name: "skip",
            description: skip_desc,
            action: DiffAction::Skip,
        });
        if self.allow_apply_all {
            let remaining = self.fix.total.saturating_sub(self.fix.index);
            specs.push(DiffRowSpec {
                name: "apply all",
                description: format!("apply this and all remaining safe fixes ({remaining})"),
                action: DiffAction::ApplyAllSafe,
            });
        }
        specs.push(DiffRowSpec {
            name: "quit",
            description: "stop without changing remaining files".to_string(),
            action: DiffAction::Quit,
        });
        specs
    }

    fn legend(&self) -> Legend {
        let mut legend = Legend::new()
            .arrows("choose")
            .key("enter", "confirm")
            .key("y", "apply")
            .key("n", "skip");
        if self.allow_apply_all {
            legend = legend.key("a", "all safe");
        }
        legend.key("q", "quit")
    }

    fn render_lines(&self, look: &Look) -> Vec<Line> {
        let glyphs = look.glyphs;
        let cells = look.width.cells();
        let room = cells.saturating_sub(2);
        let mut out = Vec::new();

        if let Some(subject) = &self.fix.header {
            let safety = if self.fix.safe { "safe" } else { "unsafe" };
            let headline = Headline::new(Mark::NeedsYou, subject.as_str(), "needs you")
                .fact(format!(
                    "fix {} of {}",
                    self.fix.index.max(1),
                    self.fix.total.max(1)
                ))
                .fact(safety);
            out.extend(Terminal::on(*look).block(&Block::Headline(headline)));
            out.push(Line::new());
        }

        let mut inner: Vec<Line> = Vec::new();
        inner.extend(
            Line::new()
                .push(Tone::Strong, self.fix.title.as_str())
                .wrap(room),
        );

        let location = match self.fix.line {
            Some(line) => format!("{}:{line}", self.fix.path),
            None => self.fix.path.clone(),
        };
        let mut loc_line =
            Line::new().push(Tone::Muted, format!("{} {location}", glyphs.points_at()));
        if let Some(reason) = &self.fix.reason {
            loc_line = loc_line.push(Tone::Muted, format!("  ({reason})"));
        }
        inner.extend(loc_line.wrap(room));
        inner.push(Line::new());

        inner.extend(render_code_hunk(&self.fix, glyphs, room));

        if let Some(detail) = &self.fix.verification_detail {
            inner.push(Line::new());
            let badge = CardBadge::verified(detail.as_str());
            let mut badge_line = Line::new()
                .push(badge.mark.tone(), glyphs.mark(badge.mark).to_string())
                .plain(" ")
                .push(badge.mark.tone(), badge.label.as_str());
            if let Some(detail_text) = badge.detail.as_deref().filter(|d| !d.trim().is_empty()) {
                badge_line = badge_line.push(Tone::Muted, format!(" ({detail_text})"));
            }
            inner.push(badge_line.cut(room, glyphs));
        }

        inner.push(Line::new());

        let specs = self.action_specs();
        let name_col = id_column(specs.iter().map(|s| s.name)) + 4;
        let clamped_at = self.at.min(specs.len().saturating_sub(1));
        for (idx, spec) in specs.iter().enumerate() {
            let pointed = idx == clamped_at;
            let opening = Line::pointed(pointed, glyphs);
            let name_tone = if pointed { Tone::Strong } else { Tone::Plain };
            let name_text = middle_cut(spec.name, name_col, glyphs);
            let desc_room = room.saturating_sub(2 + name_col);
            let mut row = opening.push(name_tone, name_text);
            if desc_room >= 8 {
                row = row.then(
                    Line::new()
                        .push(Tone::Muted, spec.description.as_str())
                        .cut(desc_room, glyphs),
                );
            }
            if pointed {
                row = row.filled(Fill::Selection);
            }
            inner.push(row.cut(room, glyphs));
        }

        inner.push(Line::new());
        let legend_line = render_legend_line(&self.legend(), room, glyphs);
        inner.push(legend_line);

        for row in inner {
            out.push(on_decision_edge(row, glyphs, cells));
        }
        out
    }
}

impl Answerable for DiffReviewer {
    type Answer = DiffDecision;

    fn press(&mut self, stroke: Stroke) -> Press<Self::Answer> {
        let specs = self.action_specs();
        let len = specs.len();
        match stroke {
            Stroke::Up | Stroke::BackTab | Stroke::Insert('k' | 'K') => {
                if len > 0 {
                    self.at = if self.at == 0 { len - 1 } else { self.at - 1 };
                }
                Press::Stay
            }
            Stroke::Down | Stroke::Tab | Stroke::Insert('j' | 'J') => {
                if len > 0 {
                    self.at = (self.at + 1) % len;
                }
                Press::Stay
            }
            Stroke::Insert(digit @ '1'..='4') => {
                let idx = (digit as usize) - ('1' as usize);
                if idx < len {
                    self.at = idx;
                }
                Press::Stay
            }
            Stroke::Insert('y' | 'Y') => Press::Answer(DiffDecision {
                action: DiffAction::Apply,
                note: None,
            }),
            Stroke::Insert('n' | 'N') => Press::Answer(DiffDecision {
                action: DiffAction::Skip,
                note: None,
            }),
            Stroke::Insert('a' | 'A') if self.allow_apply_all => Press::Answer(DiffDecision {
                action: DiffAction::ApplyAllSafe,
                note: None,
            }),
            Stroke::Insert('q' | 'Q') => Press::Answer(DiffDecision {
                action: DiffAction::Quit,
                note: None,
            }),
            Stroke::Enter => {
                let action = specs
                    .get(self.at.min(len.saturating_sub(1)))
                    .map_or(DiffAction::Skip, |s| s.action);
                Press::Answer(DiffDecision { action, note: None })
            }
            Stroke::Decline => Press::Decline,
            Stroke::Interrupt => Press::Interrupt,
            _ => Press::Stay,
        }
    }

    fn typing(&self) -> bool {
        false
    }

    fn block(&self, look: &Look) -> Block {
        Block::Lines(self.render_lines(look))
    }
}

/// Runs interactive diff review over `fixes`, emitting a [`Noted`] scrollback
/// summary after each decision and returning collected `(index, decision)` pairs.
///
/// Stops early when the user picks [`DiffAction::ApplyAllSafe`] or
/// [`DiffAction::Quit`], or returns [`NoAnswer`](super::NoAnswer) on `Esc`/`Ctrl-C`.
pub fn prompt_diff_review<H: PromptHost + ?Sized>(
    host: &mut H,
    fixes: &[DiffFix],
) -> Answered<Vec<(usize, DiffDecision)>> {
    let mut decisions = Vec::new();
    for (idx, fix) in fixes.iter().enumerate() {
        let mut reviewer = DiffReviewer::new(fix.clone());
        let decision = hold(host, &mut reviewer)?;
        if reviewer.emit_noted {
            let (columns, _) = host.size()?;
            let look = host.look(columns);
            let noted = match decision.action {
                DiffAction::Apply => Noted::new(Mark::Done, format!("applied {}", fix.path)),
                DiffAction::Skip => Noted::new(Mark::Skipped, format!("skipped {}", fix.path)),
                DiffAction::ApplyAllSafe => Noted::new(
                    Mark::Done,
                    format!("applied {} and remaining safe fixes", fix.path),
                ),
                DiffAction::Quit => Noted::new(Mark::Caution, "stopped interactive review"),
            };
            emit_noted(host, &noted, &look)?;
        }
        let action = decision.action;
        decisions.push((idx, decision));
        if matches!(action, DiffAction::ApplyAllSafe | DiffAction::Quit) {
            break;
        }
    }
    Ok(decisions)
}

fn render_code_hunk(fix: &DiffFix, glyphs: Glyphs, room: usize) -> Vec<Line> {
    if fix.proposed.trim_end().is_empty()
        && let Some(existing) = fix.existing.as_deref().filter(|s| !s.trim_end().is_empty())
    {
        let removed_lines: Vec<&str> = existing.trim_end().lines().collect();
        let max_line = fix
            .start_line
            .saturating_add(removed_lines.len().saturating_sub(1));
        let num_w = cell_width(&max_line.to_string());
        let gutter = glyphs.gutter();
        let [open, close] = glyphs.removed();

        return removed_lines
            .into_iter()
            .enumerate()
            .map(|(offset, raw_line)| {
                let line_no = fix.start_line + offset;
                let prefix = format!(" {line_no:>num_w$} ");
                let bar = format!("{gutter} ");
                Line::new()
                    .push(Tone::Muted, prefix)
                    .push(Tone::Faint, bar)
                    .then(
                        Line::new()
                            .push(Tone::Removed, format!("{open}{raw_line}{close}"))
                            .fill_tone(Tone::Removed, Fill::Removed),
                    )
                    .cut(room, glyphs)
            })
            .collect();
    }

    let code = Code::whole(&fix.path, None, &fix.proposed)
        .start_line(fix.start_line)
        .against(fix.existing.as_deref());
    let highlighted = diff_lines(&code, glyphs);
    let max_line = fix
        .start_line
        .saturating_add(code.lines.len().saturating_sub(1));
    let num_w = cell_width(&max_line.to_string());
    let gutter = glyphs.gutter();

    highlighted
        .into_iter()
        .enumerate()
        .map(|(offset, code_line)| {
            let line_no = fix.start_line + offset;
            let prefix = format!(" {line_no:>num_w$} ");
            let bar = format!("{gutter} ");
            Line::new()
                .push(Tone::Muted, prefix)
                .push(Tone::Faint, bar)
                .then(
                    code_line
                        .fill_tone(Tone::Added, Fill::Added)
                        .fill_tone(Tone::Removed, Fill::Removed),
                )
                .cut(room, glyphs)
        })
        .collect()
}

fn render_legend_line(legend: &Legend, room: usize, glyphs: Glyphs) -> Line {
    let sep = glyphs.spaced_sep();
    let mut line = Line::new();
    for (idx, binding) in legend.0.iter().enumerate() {
        if idx > 0 {
            line = line.push(Tone::Muted, sep.as_str());
        }
        line = line
            .push(Tone::Strong, binding.keys.spelled(glyphs))
            .plain(" ")
            .push(Tone::Muted, binding.does.as_str());
    }
    line.cut(room, glyphs)
}

fn on_decision_edge(row: Line, glyphs: Glyphs, cells: usize) -> Line {
    let fill = row.fill().unwrap_or(Fill::Tint);
    let edge = Line::new().push(Tone::NeedsYou, glyphs.decision_edge().to_string());
    let drawn = if row.text().is_empty() {
        edge
    } else {
        edge.plain(" ").then(row)
    };
    drawn.cut(cells, glyphs).filled(fill)
}
