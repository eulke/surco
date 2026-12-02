//! What a surface says, apart from how any medium draws it.
//!
//! A surface builds a [`Doc`] from blocks — headings, prose, composed lines,
//! tables, diagnostics, interactive prompts — and each target surface renders
//! it according to its own medium: a terminal lays it out in columns at a
//! width, painted for its stream, while Markdown and HTML renderers emit
//! structured documents. A block holds what is said and the role each part
//! plays, never a width, an escape, or a glyph, so a medium added later draws
//! the documents every caller already builds without changing them.

use crate::components::{
    Attention, Card, Checklist, ChoiceList, Code, Concern, Decision, Desk, Diagram, Diffstat,
    Evidence, Feed, Fields, FindingList, Fold, Form, Gist, Headline, Horizon, KeyList, Labelled,
    Legend, Marked, Meter, Next, Note, Noted, Paths, Problem, Prose, Refusal, Said, SameAtAShell,
    Section, SegmentBar, Survey, Table, Title, TypedAnswer, WordChoice, Wordmark,
};
use crate::element::{Component, Element, RenderContext};
use crate::glyphs::InAscii;
use crate::line::Line;

/// How much of a page its reader asked for. A page opens at a glance —
/// where the thing stands, what it asks, what failed — and what the
/// glance leaves out is one step away: the whole story, then every trace
/// kept. No fact is only at a depth nothing reaches.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum Depth {
    /// What a reader needs to act on: the page a command opens on.
    #[default]
    Glance,
    /// The whole story: every part with what it said, took and spent.
    Full,
    /// Every trace kept: whole ids, the paths things live at, whole
    /// outputs.
    Dig,
}

impl Depth {
    /// The depth of a reader who asked for the whole story (`full`) or for
    /// every trace (`dig`): digging tells the whole story too.
    #[must_use]
    pub const fn of(full: bool, dig: bool) -> Self {
        match (full, dig) {
            (_, true) => Self::Dig,
            (true, false) => Self::Full,
            (false, false) => Self::Glance,
        }
    }

    /// Whether a page at this depth says what a page at `depth` says.
    #[must_use]
    pub fn reaches(self, depth: Depth) -> bool {
        self >= depth
    }
}

/// A medium a [`Doc`] is drawn on.
///
/// Each surface (`surco-cli`, `surco-markdown`, `surco-web`, `surco-desktop`)
/// implements this trait to render a semantic document into its target
/// representation (painted terminal lines, Markdown, HTML, or native nodes).
pub trait Surface {
    /// What the medium produces when drawing a [`Doc`].
    type Output;

    /// Renders `doc` for this surface.
    fn draw(&self, doc: &Doc) -> Self::Output;
}

/// Contract for a block or widget that asks a person for input while it is
/// held in a pane or inline prompt session.
///
/// Rendering surfaces inspect [`Block::is_prompt`] and [`Doc::prompt_at`]
/// through this contract so [`Doc`] remains decoupled from concrete prompt
/// component types.
pub trait Prompt {
    /// Short semantic identifier for the prompt shape (for example `"card"`,
    /// `"typed-answer"`, `"choice-list"`, `"form"`, or `"survey"`).
    fn kind(&self) -> &'static str;

    /// Whether this prompt holds interactive cursor or key focus when laid out.
    fn is_interactive(&self) -> bool {
        true
    }
}

/// One semantic part of a [`Doc`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Block {
    /// First-line headline: mark, subject, status pill, facts, and edge.
    Headline(Headline),
    /// Multi-segment status or ratio bar.
    SegmentBar(SegmentBar),
    /// Single-sentence summary under a headline.
    Gist(Gist),
    /// Labelled key-value facts in a fixed label column.
    Fields(Fields),
    /// Labelled rows aligned dynamically at the rendering width.
    Labelled(Labelled),
    /// Tabular rows under typed columns.
    Table(Table),
    /// Quoted trailing command output with a pointer to the complete output.
    Evidence(Evidence),
    /// Verbatim multi-line text preserved as broken by its author.
    Said(Said),
    /// Heading followed by annotated file paths.
    Paths(Paths),
    /// File-by-file change summary and overflow totals.
    Diffstat(Diffstat),
    /// Document title paired with summary facts.
    Title(Title),
    /// The title of what follows it, inside a document.
    Heading(String),
    /// A titled section containing nested blocks.
    Section(Section),
    /// A collapsible section that interactive surfaces may fold closed.
    Fold(Fold),
    /// A paragraph of prose wrapped to the surface width.
    Prose(Prose),
    /// A secondary remark set in a muted or parenthetical style.
    Note(Note),
    /// Text already written as Markdown — a description or detail — which a
    /// Markdown surface keeps as written and a terminal reads as prose and code.
    Markdown(String),
    /// Items sharing a single leading status mark.
    Marked(Marked),
    /// Aligned list of findings with optional trailing notes and overflow line.
    Findings(FindingList),
    /// Compiler-style diagnostic problem with optional source place and fix.
    Problem(Problem),
    /// Command refusal message with optional context detail.
    Refusal(Refusal),
    /// A caution stating fact, consequence, and remediation fix.
    Concern(Concern),
    /// Verification checklist with optional folding of passing checks.
    Checklist(Checklist),
    /// Lines a caller composed, each span carrying its semantic role.
    Lines(Vec<Line>),
    /// Lines a caller composed, one to a row, along which a pointer moves: a
    /// row that passes the edge it is drawn at is cut there with the ellipsis,
    /// never folded onto the row under it. Not [`Block::Lines`], which a
    /// pane's edge folds.
    Rows(Vec<Line>),
    /// Pending decision options with tradeoffs and resolution paths.
    Decision(Decision),
    /// Interactive prompt card holding choices, typed input, or rounds.
    Card(Card),
    /// Interactive workspace desk combining a navigation rail, pane, and foot.
    Desk(Box<Desk>),
    /// Single-line prompted answer input.
    TypedAnswer(TypedAnswer),
    /// Filterable choice list prompt with key legend.
    ChoiceList(ChoiceList),
    /// Horizontal single-row word selector.
    WordChoice(WordChoice),
    /// Multi-row configuration form prompt.
    Form(Form),
    /// Multi-section interactive survey prompt.
    Survey(Survey),
    /// Attention banner asking for human response.
    Attention(Attention),
    /// Transient outcome notice pairing a status mark with a sentence.
    Noted(Noted),
    /// Follow-up shell commands paired with short glosses.
    Next(Next),
    /// Equivalent shell commands listed without glosses.
    SameAtAShell(SameAtAShell),
    /// Compact inline key-binding legend.
    Legend(Legend),
    /// Grouped vertical list of key bindings.
    KeyList(KeyList),
    /// Flowchart diagram parsed from Mermaid or built programmatically.
    Diagram(Diagram),
    /// Source code snippet with optional word-diff comparison and line start.
    Code(Code),
    /// Window over an append-only event stream.
    Feed(Feed),
    /// Single-row resource usage meter with sparkline and durations.
    Meter(Meter),
    /// Two-row product wordmark with optional version and tagline.
    Wordmark(Wordmark),
    /// Decorative perspective horizon filling remaining vertical pane space.
    Horizon(Horizon),
    /// Composable GPUI-style element tree lowered by surfaces at render time.
    Element(Element),
}

macro_rules! block_from {
    ($($kind:ident),* $(,)?) => {
        $(impl From<$kind> for Block {
            fn from(value: $kind) -> Self {
                Self::$kind(value)
            }
        })*
    };
}

block_from!(
    Headline,
    SegmentBar,
    Gist,
    Fields,
    Labelled,
    Table,
    Evidence,
    Said,
    Paths,
    Diffstat,
    Title,
    Section,
    Fold,
    Prose,
    Note,
    Marked,
    Problem,
    Refusal,
    Concern,
    Checklist,
    Decision,
    Card,
    TypedAnswer,
    ChoiceList,
    WordChoice,
    Form,
    Survey,
    Attention,
    Noted,
    Next,
    SameAtAShell,
    Legend,
    KeyList,
    Diagram,
    Code,
    Feed,
    Meter,
    Wordmark,
    Horizon,
    Element,
);

impl From<Desk> for Block {
    fn from(value: Desk) -> Self {
        Self::Desk(Box::new(value))
    }
}

impl From<FindingList> for Block {
    fn from(value: FindingList) -> Self {
        Self::Findings(value)
    }
}

impl From<Vec<Line>> for Block {
    fn from(lines: Vec<Line>) -> Self {
        Self::Lines(lines)
    }
}

impl Block {
    /// Whether this block asks a person for input as an interactive prompt.
    #[must_use]
    pub const fn is_prompt(&self) -> bool {
        match self {
            Self::Card(_)
            | Self::Desk(_)
            | Self::TypedAnswer(_)
            | Self::ChoiceList(_)
            | Self::Form(_)
            | Self::Survey(_) => true,
            Self::Headline(_)
            | Self::SegmentBar(_)
            | Self::Gist(_)
            | Self::Fields(_)
            | Self::Labelled(_)
            | Self::Table(_)
            | Self::Evidence(_)
            | Self::Said(_)
            | Self::Paths(_)
            | Self::Diffstat(_)
            | Self::Title(_)
            | Self::Heading(_)
            | Self::Section(_)
            | Self::Fold(_)
            | Self::Prose(_)
            | Self::Note(_)
            | Self::Markdown(_)
            | Self::Marked(_)
            | Self::Findings(_)
            | Self::Problem(_)
            | Self::Refusal(_)
            | Self::Concern(_)
            | Self::Checklist(_)
            | Self::Lines(_)
            | Self::Rows(_)
            | Self::Decision(_)
            | Self::WordChoice(_)
            | Self::Attention(_)
            | Self::Noted(_)
            | Self::Next(_)
            | Self::SameAtAShell(_)
            | Self::Legend(_)
            | Self::KeyList(_)
            | Self::Diagram(_)
            | Self::Code(_)
            | Self::Feed(_)
            | Self::Meter(_)
            | Self::Wordmark(_)
            | Self::Horizon(_)
            | Self::Element(_) => false,
        }
    }

    /// Whether this block represents or contains a pending decision waiting on
    /// human action.
    #[must_use]
    pub fn is_decision(&self) -> bool {
        match self {
            Self::Decision(_) => true,
            Self::Section(section) => section.blocks.iter().any(Block::is_decision),
            Self::Fold(fold) => fold.0.blocks.iter().any(Block::is_decision),
            Self::Headline(_)
            | Self::SegmentBar(_)
            | Self::Gist(_)
            | Self::Fields(_)
            | Self::Labelled(_)
            | Self::Table(_)
            | Self::Evidence(_)
            | Self::Said(_)
            | Self::Paths(_)
            | Self::Diffstat(_)
            | Self::Title(_)
            | Self::Heading(_)
            | Self::Prose(_)
            | Self::Note(_)
            | Self::Markdown(_)
            | Self::Marked(_)
            | Self::Findings(_)
            | Self::Problem(_)
            | Self::Refusal(_)
            | Self::Concern(_)
            | Self::Checklist(_)
            | Self::Lines(_)
            | Self::Rows(_)
            | Self::Card(_)
            | Self::Desk(_)
            | Self::TypedAnswer(_)
            | Self::ChoiceList(_)
            | Self::WordChoice(_)
            | Self::Form(_)
            | Self::Survey(_)
            | Self::Attention(_)
            | Self::Noted(_)
            | Self::Next(_)
            | Self::SameAtAShell(_)
            | Self::Legend(_)
            | Self::KeyList(_)
            | Self::Diagram(_)
            | Self::Code(_)
            | Self::Feed(_)
            | Self::Meter(_)
            | Self::Wordmark(_)
            | Self::Horizon(_)
            | Self::Element(_) => false,
        }
    }

    /// Semantic identifier when this block acts as a [`Prompt`], or `None` for
    /// non-interactive blocks.
    #[must_use]
    pub const fn prompt_kind(&self) -> Option<&'static str> {
        match self {
            Self::Card(_) => Some("card"),
            Self::Desk(_) => Some("desk"),
            Self::TypedAnswer(_) => Some("typed-answer"),
            Self::ChoiceList(_) => Some("choice-list"),
            Self::Form(_) => Some("form"),
            Self::Survey(_) => Some("survey"),
            Self::Headline(_)
            | Self::SegmentBar(_)
            | Self::Gist(_)
            | Self::Fields(_)
            | Self::Labelled(_)
            | Self::Table(_)
            | Self::Evidence(_)
            | Self::Said(_)
            | Self::Paths(_)
            | Self::Diffstat(_)
            | Self::Title(_)
            | Self::Heading(_)
            | Self::Section(_)
            | Self::Fold(_)
            | Self::Prose(_)
            | Self::Note(_)
            | Self::Markdown(_)
            | Self::Marked(_)
            | Self::Findings(_)
            | Self::Problem(_)
            | Self::Refusal(_)
            | Self::Concern(_)
            | Self::Checklist(_)
            | Self::Lines(_)
            | Self::Rows(_)
            | Self::Decision(_)
            | Self::WordChoice(_)
            | Self::Attention(_)
            | Self::Noted(_)
            | Self::Next(_)
            | Self::SameAtAShell(_)
            | Self::Legend(_)
            | Self::KeyList(_)
            | Self::Diagram(_)
            | Self::Code(_)
            | Self::Feed(_)
            | Self::Meter(_)
            | Self::Wordmark(_)
            | Self::Horizon(_)
            | Self::Element(_) => None,
        }
    }

    /// Returns this block as a [`Prompt`] trait object when it is an
    /// interactive prompt.
    #[must_use]
    pub fn as_prompt(&self) -> Option<&dyn Prompt> {
        match self {
            Self::Card(card) => Some(card),
            Self::Desk(desk) => Some(desk.as_ref()),
            Self::TypedAnswer(answer) => Some(answer),
            Self::ChoiceList(list) => Some(list),
            Self::Form(form) => Some(form),
            Self::Survey(survey) => Some(survey),
            Self::Headline(_)
            | Self::SegmentBar(_)
            | Self::Gist(_)
            | Self::Fields(_)
            | Self::Labelled(_)
            | Self::Table(_)
            | Self::Evidence(_)
            | Self::Said(_)
            | Self::Paths(_)
            | Self::Diffstat(_)
            | Self::Title(_)
            | Self::Heading(_)
            | Self::Section(_)
            | Self::Fold(_)
            | Self::Prose(_)
            | Self::Note(_)
            | Self::Markdown(_)
            | Self::Marked(_)
            | Self::Findings(_)
            | Self::Problem(_)
            | Self::Refusal(_)
            | Self::Concern(_)
            | Self::Checklist(_)
            | Self::Lines(_)
            | Self::Rows(_)
            | Self::Decision(_)
            | Self::WordChoice(_)
            | Self::Attention(_)
            | Self::Noted(_)
            | Self::Next(_)
            | Self::SameAtAShell(_)
            | Self::Legend(_)
            | Self::KeyList(_)
            | Self::Diagram(_)
            | Self::Code(_)
            | Self::Feed(_)
            | Self::Meter(_)
            | Self::Wordmark(_)
            | Self::Horizon(_)
            | Self::Element(_) => None,
        }
    }
}

/// What a surface says: its blocks, in the order a reader reads them, with
/// optional minimum [`Depth`] tags for progressive disclosure.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Doc {
    blocks: Vec<Block>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    min_depths: Vec<Depth>,
}

impl Doc {
    /// An empty document with no blocks.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// This document with `block` after what it says so far (at [`Depth::Glance`]).
    #[must_use]
    pub fn with(mut self, block: impl Into<Block>) -> Self {
        self.push(block);
        self
    }

    /// This document with `block` disclosed only when the requested depth
    /// reaches `min_depth`.
    #[must_use]
    pub fn with_at(mut self, min_depth: Depth, block: impl Into<Block>) -> Self {
        self.push_at(min_depth, block);
        self
    }

    /// Appends `block` at `required` depth only when `actual` already reaches it.
    #[must_use]
    pub fn with_at_depth(
        mut self,
        required: Depth,
        actual: Depth,
        block: impl Into<Block>,
    ) -> Self {
        if actual.reaches(required) {
            self.push_at(required, block);
        }
        self
    }

    /// This document with each of `blocks` after what it says so far (at
    /// [`Depth::Glance`]).
    #[must_use]
    pub fn with_all(mut self, blocks: impl IntoIterator<Item = Block>) -> Self {
        self.extend(blocks);
        self
    }

    /// Appends `block` at [`Depth::Glance`], returning `&mut Self` for chaining.
    pub fn push(&mut self, block: impl Into<Block>) -> &mut Self {
        self.blocks.push(block.into());
        if !self.min_depths.is_empty() {
            self.min_depths.push(Depth::Glance);
        }
        self
    }

    /// Appends `block` tagged with `min_depth`, returning `&mut Self` for chaining.
    pub fn push_at(&mut self, min_depth: Depth, block: impl Into<Block>) -> &mut Self {
        if min_depth != Depth::Glance && self.min_depths.is_empty() {
            self.min_depths.resize(self.blocks.len(), Depth::Glance);
            self.blocks.push(block.into());
            self.min_depths.push(min_depth);
        } else {
            self.blocks.push(block.into());
            if !self.min_depths.is_empty() {
                self.min_depths.push(min_depth);
            }
        }
        self
    }

    /// Appends all `blocks` at [`Depth::Glance`].
    pub fn extend(&mut self, blocks: impl IntoIterator<Item = Block>) -> &mut Self {
        self.blocks.extend(blocks);
        if !self.min_depths.is_empty() {
            self.min_depths.resize(self.blocks.len(), Depth::Glance);
        }
        self
    }

    /// This document with `element` appended as [`Block::Element`] at [`Depth::Glance`].
    #[must_use]
    pub fn with_element(self, element: Element) -> Self {
        self.with(Block::Element(element))
    }

    /// Appends `element` as [`Block::Element`] at [`Depth::Glance`].
    pub fn push_element(&mut self, element: Element) -> &mut Self {
        self.push(Block::Element(element))
    }

    /// This document with `component` rendered under `cx` and appended as [`Block::Element`].
    #[must_use]
    pub fn with_component(self, component: &impl Component, cx: &RenderContext) -> Self {
        self.with_element(component.render(cx))
    }

    /// Renders `component` under `cx` and appends it as [`Block::Element`].
    pub fn push_component(&mut self, component: &impl Component, cx: &RenderContext) -> &mut Self {
        self.push_element(component.render(cx))
    }

    /// The blocks in this document in reading order.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Number of blocks currently held in this document.
    #[must_use]
    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    /// Whether this document holds zero blocks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Minimum [`Depth`] required to reveal the block at `index`, if `index` is
    /// in bounds.
    #[must_use]
    pub fn block_depth(&self, index: usize) -> Option<Depth> {
        self.blocks
            .get(index)
            .map(|_| self.min_depths.get(index).copied().unwrap_or(Depth::Glance))
    }

    /// Returns a filtered copy keeping only blocks whose minimum depth is
    /// reached by `depth`.
    #[must_use]
    pub fn at_depth(&self, depth: Depth) -> Doc {
        let mut filtered = Doc::new();
        for (index, block) in self.blocks.iter().enumerate() {
            let min_depth = self.min_depths.get(index).copied().unwrap_or(Depth::Glance);
            if depth.reaches(min_depth) {
                filtered.push_at(min_depth, block.clone());
            }
        }
        filtered
    }

    /// Where the decision this document waits on stands: the last block that
    /// is or holds one. A page draws it apart, and what it is about goes before
    /// it.
    #[must_use]
    pub fn decision_at(&self) -> Option<usize> {
        self.blocks.iter().rposition(Block::is_decision)
    }

    /// Where the prompt a person answers in this document stands: its first
    /// block that acts as a [`Prompt`]. A pane holds it fitted to the rows the
    /// other blocks leave.
    #[must_use]
    pub fn prompt_at(&self) -> Option<usize> {
        self.blocks.iter().position(Block::is_prompt)
    }

    /// Iterates `(index, block)` for every interactive prompt block in order.
    pub fn prompts(&self) -> impl Iterator<Item = (usize, &Block)> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, block)| block.is_prompt())
    }

    /// What this document says, as blocks another document can hold.
    #[must_use]
    pub fn into_blocks(self) -> Vec<Block> {
        self.blocks
    }
}

/// The document with each of its blocks in ASCII.
impl InAscii for Doc {
    fn in_ascii(&self) -> Self {
        let Doc { blocks, min_depths } = self;
        Doc {
            blocks: blocks.in_ascii(),
            min_depths: min_depths.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::Tone;

    #[test]
    fn depth_of_and_reaches_follow_ordered_detail_levels() {
        assert_eq!(Depth::default(), Depth::Glance);
        assert_eq!(Depth::of(false, false), Depth::Glance);
        assert_eq!(Depth::of(true, false), Depth::Full);
        assert_eq!(Depth::of(false, true), Depth::Dig);
        assert_eq!(Depth::of(true, true), Depth::Dig);

        assert!(Depth::Glance.reaches(Depth::Glance));
        assert!(!Depth::Glance.reaches(Depth::Full));
        assert!(!Depth::Glance.reaches(Depth::Dig));

        assert!(Depth::Full.reaches(Depth::Glance));
        assert!(Depth::Full.reaches(Depth::Full));
        assert!(!Depth::Full.reaches(Depth::Dig));

        assert!(Depth::Dig.reaches(Depth::Glance));
        assert!(Depth::Dig.reaches(Depth::Full));
        assert!(Depth::Dig.reaches(Depth::Dig));
    }

    #[cfg(feature = "clap")]
    #[test]
    fn depth_implements_clap_value_enum() {
        use clap::ValueEnum;
        assert_eq!(Depth::from_str("glance", false), Ok(Depth::Glance));
        assert_eq!(Depth::from_str("full", false), Ok(Depth::Full));
        assert_eq!(Depth::from_str("dig", false), Ok(Depth::Dig));
    }

    #[test]
    fn doc_builder_collects_and_converts_blocks_in_order() {
        let lines = vec![Line::new().push(Tone::Done, "✓ ok")];
        let rows = vec![Line::new().plain("diseño — más")];
        let doc = Doc::new().with(lines.clone()).with_all([
            Block::Heading("Summary › Details".into()),
            Block::Markdown("**Fixed** — ready".into()),
            Block::Rows(rows),
        ]);

        assert_eq!(doc.len(), 4);
        assert!(!doc.is_empty());
        assert_eq!(doc.blocks()[0], Block::Lines(lines));
        assert_eq!(doc.decision_at(), None);
        assert_eq!(doc.prompt_at(), None);
        assert_eq!(doc.prompts().count(), 0);
        assert_eq!(doc.block_depth(0), Some(Depth::Glance));
        assert_eq!(doc.block_depth(99), None);

        let ascii = doc.in_ascii();
        assert_eq!(
            ascii.blocks(),
            &[
                Block::Lines(vec![Line::new().push(Tone::Done, "+ ok")]),
                Block::Heading("Summary :: Details".into()),
                Block::Markdown("**Fixed** -- ready".into()),
                Block::Rows(vec![Line::new().plain("diseno -- mas")]),
            ]
        );
        assert_eq!(ascii.into_blocks().len(), 4);
    }

    #[test]
    fn doc_progressive_disclosure_filters_and_preserves_depths() {
        let mut doc = Doc::new()
            .with(Headline::done("acme/web"))
            .with_at(Depth::Full, Prose::new("full story"))
            .with_at(Depth::Dig, Note::new("dig trace"));
        doc.push(Gist::new("summary"))
            .push_at(Depth::Full, Prose::new("second full"))
            .extend([Block::Heading("tail".into())]);

        assert_eq!(doc.len(), 6);
        assert_eq!(doc.block_depth(0), Some(Depth::Glance));
        assert_eq!(doc.block_depth(1), Some(Depth::Full));
        assert_eq!(doc.block_depth(2), Some(Depth::Dig));
        assert_eq!(doc.block_depth(3), Some(Depth::Glance));
        assert_eq!(doc.block_depth(4), Some(Depth::Full));
        assert_eq!(doc.block_depth(5), Some(Depth::Glance));

        let glance = doc.at_depth(Depth::Glance);
        assert_eq!(glance.len(), 3);
        assert_eq!(glance.min_depths, Vec::<Depth>::new());

        let full = doc.at_depth(Depth::Full);
        assert_eq!(full.len(), 5);
        assert_eq!(full.at_depth(Depth::Glance).len(), 3);
        assert_eq!(full.block_depth(1), Some(Depth::Full));

        let dig = doc.at_depth(Depth::Dig);
        assert_eq!(dig, doc);

        let conditional = Doc::new()
            .with_at_depth(Depth::Full, Depth::Glance, Prose::new("skipped"))
            .with_at_depth(Depth::Full, Depth::Full, Prose::new("included"));
        assert_eq!(conditional.len(), 1);
        assert_eq!(conditional.block_depth(0), Some(Depth::Full));

        assert!(!Block::Prose(Prose::new("x")).is_prompt());
        assert!(!Block::Prose(Prose::new("x")).is_decision());
        assert_eq!(Block::Prose(Prose::new("x")).prompt_kind(), None);
        assert!(!Block::Section(Section::new(Line::new().plain("s"))).is_decision());
    }

    struct TestPrompt;

    impl Prompt for TestPrompt {
        fn kind(&self) -> &'static str {
            "typed-answer"
        }
    }

    #[test]
    fn prompt_trait_defaults_to_interactive() {
        let prompt = TestPrompt;
        assert_eq!(prompt.kind(), "typed-answer");
        assert!(prompt.is_interactive());
    }

    #[test]
    fn all_block_variants_convert_preserve_depths_and_fold_to_ascii() {
        use crate::components::{DeskFoot, FileRow, Fix, FootRow, Pane, PathNote, Row, TypedRow};
        use std::collections::BTreeMap;
        use std::path::PathBuf;

        let desk = Desk::new(
            Pane::new("pane — 1", Doc::new().with(Prose::new("body — 1"))),
            DeskFoot::new(
                "Approve — ?",
                FootRow::Options {
                    named: vec!["apply — ok".into()],
                    more: 0,
                },
            ),
        );

        let doc = Doc::new()
            .with(Headline::caution("diseño").fact("1 — issue"))
            .with(SegmentBar::ratio(0.5).label("half — done"))
            .with(Gist::new("summary — ok"))
            .with(Fields::new().push_if("k", "v — 1"))
            .with(Labelled::new().row(Line::new().plain("ñ"), Some("1")))
            .with(Table::new(vec![]).row(Row::new(vec![])))
            .with(Evidence::new(vec!["tail — line".into()]))
            .with(Said::new(vec!["said — line".into()]))
            .with(Paths::new(
                "paths — ok",
                vec![PathNote::new(PathBuf::from("a.rs")).with_reason("why — so")],
            ))
            .with(Diffstat::new().file(FileRow::new("a.rs", 1, 2).with_note("note — x")))
            .with(Title::named(Line::new().plain("Title — 1")))
            .with(Block::Heading("Heading — 1".into()))
            .with_at(
                Depth::Full,
                Section::new(Line::new().plain("Section — 1")).with(Prose::new("inner — x")),
            )
            .with_at(
                Depth::Dig,
                Fold::new(Section::new(Line::new().plain("Fold — 1"))),
            )
            .with(Prose::new("prose — 1"))
            .with(Note::new("note — 1"))
            .with(Block::Markdown("md — 1".into()))
            .with(Marked::new(crate::glyphs::Mark::Done, ["item — 1".into()]))
            .with(FindingList::new(vec![]))
            .with(Problem::warning("warn — 1"))
            .with(Refusal::new("refused — 1"))
            .with(Concern::new("fact — 1", "so — 1", Fix::said("fix — 1")))
            .with(Checklist::default())
            .with(vec![Line::new().plain("lines — 1")])
            .with(Block::Rows(vec![Line::new().plain("rows — 1")]))
            .with(Decision::here(BTreeMap::new()))
            .with(Card::decide("Apply — fix?"))
            .with(desk)
            .with(TypedAnswer::new(
                Line::new().plain("Name — ?"),
                TypedRow::new("> "),
            ))
            .with(ChoiceList::empty())
            .with(WordChoice::new(["fast — 1".into()]))
            .with(Form::new())
            .with(Survey::new(Line::new().plain("enter — ok")))
            .with(Attention::command("review — 1", "kndo fix -i"))
            .with(Noted::new(crate::glyphs::Mark::Done, "done — ok"))
            .with(Next::one("kndo fix", "apply — all"))
            .with(SameAtAShell::new(["cargo test — ok".into()]))
            .with(Legend::new().arrows("move — up/down"))
            .with(KeyList::new().said("keys — help"))
            .with(Diagram::chain(["invoice — 1", "tax"]).cyclic())
            .with(Code::whole(
                "src/lib.rs",
                Some("fn — x".into()),
                "fn x() {}",
            ))
            .with(Feed::new())
            .with(Meter::new("100 — tokens"))
            .with(Wordmark::new(["█▄▀ — 1", "█ █ — 2"], "kndo"))
            .with(Horizon::faint())
            .with_element(crate::element::panel(crate::element::text("elem — 1")).title("t — 1"));

        assert_eq!(doc.len(), 46);
        let prompt_indices: Vec<usize> = doc.prompts().map(|(i, _)| i).collect();
        assert_eq!(prompt_indices, vec![26, 27, 28, 29, 31, 32]);
        assert_eq!(doc.prompt_at(), Some(26));
        assert_eq!(doc.decision_at(), Some(25));

        for (idx, block) in doc.blocks().iter().enumerate() {
            let expected_prompt = prompt_indices.contains(&idx);
            assert_eq!(block.is_prompt(), expected_prompt, "block {idx}");
            assert_eq!(block.as_prompt().is_some(), expected_prompt, "block {idx}");
            assert_eq!(
                block.prompt_kind(),
                block.as_prompt().map(Prompt::kind),
                "block {idx}"
            );
            assert_eq!(block.is_decision(), idx == 25, "block {idx}");
        }
        assert_eq!(doc.blocks()[27].prompt_kind(), Some("desk"));
        assert_eq!(doc.blocks()[43].prompt_kind(), None);
        assert_eq!(doc.blocks()[44].prompt_kind(), None);
        assert_eq!(doc.blocks()[45].prompt_kind(), None);

        let ascii = doc.in_ascii();
        assert_eq!(ascii.block_depth(12), Some(Depth::Full));
        assert_eq!(ascii.block_depth(13), Some(Depth::Dig));
        assert_eq!(ascii.at_depth(Depth::Glance).len(), 44);
        assert_eq!(ascii.at_depth(Depth::Full).len(), 45);
        assert_eq!(ascii.at_depth(Depth::Dig).len(), 46);
    }

    #[test]
    fn doc_decision_at_recurses_into_section_and_fold_but_excludes_card_and_desk() {
        use crate::components::{DeskFoot, FootRow, Pane};
        use std::collections::BTreeMap;

        let card_only = Doc::new().with(Card::decide("Pick?"));
        assert!(!card_only.blocks()[0].is_decision());
        assert_eq!(card_only.decision_at(), None);
        assert_eq!(card_only.prompt_at(), Some(0));

        let desk_only = Doc::new().with(Desk::new(
            Pane::new("p", Doc::new()),
            DeskFoot::new(
                "Approve?",
                FootRow::Options {
                    named: vec!["yes".into()],
                    more: 0,
                },
            ),
        ));
        assert!(!desk_only.blocks()[0].is_decision());
        assert_eq!(desk_only.decision_at(), None);
        assert_eq!(desk_only.prompt_at(), Some(0));
        assert_eq!(desk_only.blocks()[0].prompt_kind(), Some("desk"));

        let decision = Decision::here(BTreeMap::new());
        let nested_in_section =
            Doc::new().with(Section::new(Line::new().plain("Review")).with(decision.clone()));
        assert_eq!(nested_in_section.decision_at(), Some(0));

        let nested_in_fold = Doc::new().with(Fold::new(
            Section::new(Line::new().plain("Collapsed")).with(decision.clone()),
        ));
        assert_eq!(nested_in_fold.decision_at(), Some(0));

        let nested_in_fold_section = Doc::new()
            .with(Fold::new(Section::new(Line::new().plain("Outer")).with(
                Section::new(Line::new().plain("Inner")).with(decision),
            )));
        assert_eq!(nested_in_fold_section.decision_at(), Some(0));
    }
}
