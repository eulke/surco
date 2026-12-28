//! Portable surface-agnostic document IR: [`Document`], the closed [`Block`]
//! enum, and static data-visualization specifications ([`ChartSpec`]).
//!
//! Write a structured report, receipt, diff, table, static chart, or static
//! directed graph once, and render it faithfully across ANSI/ASCII terminals
//! (`surco-term`/`surco-cli`), GitHub-Flavored Markdown & chat (`surco-markdown`),
//! and static HTML5 + inline SVG (`surco-html`).

use surco_tokens::{Tone, TypeRole};

use crate::bars::Bars;
pub use crate::chart::{
    AxisSpec, BarMode, ChartHeight, ChartKind, ChartPoint, ChartSeries, ChartSpec, CurveStyle,
    SeriesTone, format_chart_number, nice_ticks, sanitize_value,
};
use crate::graph::GraphSpec;
use crate::icon::IconKind;
use crate::meter::Meter;
use crate::text::{CodeLineRole, Depth, HeadingLevel, RichText, WrapMode};

/// Primary layout orientation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Axis {
    Horizontal,
    #[default]
    Vertical,
}

/// Visual emphasis variant for a [`Badge`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum BadgeVariant {
    Solid,
    #[default]
    Soft,
    Outline,
}

/// Horizontal text alignment for a [`TableColumn`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ColumnAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Column width hint for a [`TableColumn`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ColumnWidth {
    /// As wide as its content.
    #[default]
    Auto,
    /// The same, for a figure: cut, it says something else, so the text of the other columns gives
    /// its width before this one does.
    Shrink,
    /// The same, with this share of the width that is left over.
    Grow(u8),
    /// This percentage of the table.
    Percent(u8),
}

/// Total number of orthogonal variants in [`Block`].
pub const BLOCK_VARIANT_COUNT: usize = 17;

/// Portable top-level document container rendered by all Surco output targets.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Document {
    pub title: Option<String>,
    pub subtitle: Option<RichText>,
    pub metadata: Vec<KeyValueRow>,
    pub blocks: Vec<Block>,
}

impl Document {
    /// Creates an empty [`Document`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the document title.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Sets the document subtitle.
    #[must_use]
    pub fn subtitle(mut self, subtitle: impl Into<RichText>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Appends one metadata [`KeyValueRow`].
    #[must_use]
    pub fn meta(mut self, row: KeyValueRow) -> Self {
        self.metadata.push(row);
        self
    }

    /// Appends one [`Block`].
    #[must_use]
    pub fn with(mut self, block: Block) -> Self {
        self.blocks.push(block);
        self
    }

    /// Appends multiple [`Block`]s.
    #[must_use]
    pub fn extend_blocks(mut self, blocks: impl IntoIterator<Item = Block>) -> Self {
        self.blocks.extend(blocks);
        self
    }

    /// Returns a deterministic clone filtered recursively to blocks visible at `depth`.
    ///
    /// [`Block::AtDepth`] nodes whose threshold satisfies [`Depth::shown_at`]
    /// are unwrapped cleanly; deeper nodes are omitted.
    #[must_use]
    pub fn at_depth(&self, depth: Depth) -> Self {
        Self {
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            metadata: self.metadata.clone(),
            blocks: filter_blocks(&self.blocks, depth),
        }
    }
}

fn filter_blocks(blocks: &[Block], depth: Depth) -> Vec<Block> {
    let mut out = Vec::with_capacity(blocks.len());
    for block in blocks {
        if let Some(filtered) = filter_block(block, depth) {
            out.push(filtered);
        }
    }
    out
}

fn filter_block(block: &Block, asked: Depth) -> Option<Block> {
    match block {
        Block::AtDepth { depth, child } => {
            if depth.shown_at(asked) {
                filter_block(child, asked)
            } else {
                None
            }
        }
        Block::Section {
            level,
            title,
            subtitle,
            children,
        } => Some(Block::Section {
            level: *level,
            title: title.clone(),
            subtitle: subtitle.clone(),
            children: filter_blocks(children, asked),
        }),
        Block::List { ordered, items } => Some(Block::List {
            ordered: *ordered,
            items: items
                .iter()
                .map(|item| ListItem {
                    marker: item.marker,
                    checked: item.checked,
                    tone: item.tone,
                    content: item.content.clone(),
                    children: filter_blocks(&item.children, asked),
                })
                .collect(),
        }),
        Block::Callout {
            tone,
            icon,
            title,
            body,
        } => Some(Block::Callout {
            tone: *tone,
            icon: *icon,
            title: title.clone(),
            body: filter_blocks(body, asked),
        }),
        Block::Disclosure {
            summary,
            open,
            body,
        } => Some(Block::Disclosure {
            summary: summary.clone(),
            open: *open,
            body: filter_blocks(body, asked),
        }),
        other => Some(other.clone()),
    }
}

/// One entry inside [`Block::List`].
#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    pub marker: Option<IconKind>,
    pub checked: Option<bool>,
    pub tone: Tone,
    pub content: RichText,
    pub children: Vec<Block>,
}

impl ListItem {
    /// Creates a plain list item with default tone and no nested blocks.
    #[must_use]
    pub fn new(content: impl Into<RichText>) -> Self {
        Self {
            marker: None,
            checked: None,
            tone: Tone::Default,
            content: content.into(),
            children: Vec::new(),
        }
    }

    #[must_use]
    pub const fn marker(mut self, marker: IconKind) -> Self {
        self.marker = Some(marker);
        self
    }

    #[must_use]
    pub const fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    #[must_use]
    pub fn child(mut self, block: Block) -> Self {
        self.children.push(block);
        self
    }
}

/// One key/value fact row inside [`Document::metadata`] or [`Block::KeyValue`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyValueRow {
    pub key: String,
    pub value: RichText,
    pub tone: Tone,
    pub hint: Option<String>,
}

impl KeyValueRow {
    #[must_use]
    pub fn new(key: impl Into<String>, value: impl Into<RichText>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            tone: Tone::Default,
            hint: None,
        }
    }

    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// Column specification inside [`Block::Table`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableColumn {
    pub title: String,
    pub align: ColumnAlign,
    pub width: ColumnWidth,
}

impl TableColumn {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            align: ColumnAlign::Left,
            width: ColumnWidth::Auto,
        }
    }

    #[must_use]
    pub const fn align(mut self, align: ColumnAlign) -> Self {
        self.align = align;
        self
    }

    #[must_use]
    pub const fn width(mut self, width: ColumnWidth) -> Self {
        self.width = width;
        self
    }
}

/// One row inside [`Block::Table`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableRow {
    pub cells: Vec<RichText>,
    pub tone: Option<Tone>,
}

impl TableRow {
    #[must_use]
    pub fn new(cells: Vec<RichText>) -> Self {
        Self { cells, tone: None }
    }

    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }
}

/// One line inside [`Block::CodeBlock`], supporting single-gutter line numbers,
/// unified diff dual gutters (`base`/`head`), highlight marks, and inline notes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodeLine {
    pub line: RichText,
    pub number: Option<u32>,
    pub base: Option<u32>,
    pub head: Option<u32>,
    pub role: CodeLineRole,
    pub marked: bool,
    pub note: Option<RichText>,
}

impl CodeLine {
    #[must_use]
    pub fn new(line: impl Into<RichText>) -> Self {
        Self {
            line: line.into(),
            number: None,
            base: None,
            head: None,
            role: CodeLineRole::Context,
            marked: false,
            note: None,
        }
    }

    #[must_use]
    pub const fn number(mut self, number: u32) -> Self {
        self.number = Some(number);
        self
    }

    #[must_use]
    pub const fn diff_numbers(mut self, base: Option<u32>, head: Option<u32>) -> Self {
        self.base = base;
        self.head = head;
        self
    }

    #[must_use]
    pub const fn role(mut self, role: CodeLineRole) -> Self {
        self.role = role;
        self
    }

    #[must_use]
    pub const fn marked(mut self) -> Self {
        self.marked = true;
        self
    }

    #[must_use]
    pub fn note(mut self, note: impl Into<RichText>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// One compact status badge inside [`Block::BadgeRow`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Badge {
    pub variant: BadgeVariant,
    pub tone: Tone,
    pub icon: Option<IconKind>,
    pub label: String,
}

impl Badge {
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            variant: BadgeVariant::Soft,
            tone: Tone::Default,
            icon: None,
            label: label.into(),
        }
    }

    #[must_use]
    pub const fn variant(mut self, variant: BadgeVariant) -> Self {
        self.variant = variant;
        self
    }

    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    #[must_use]
    pub const fn icon(mut self, icon: IconKind) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// One proportional slice inside [`ProgressKind::Segmented`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BarSegment {
    pub label: String,
    pub count: u64,
    pub tone: Tone,
}

impl BarSegment {
    /// Creates one labeled proportional segment.
    #[must_use]
    pub fn new(label: impl Into<String>, count: u64, tone: Tone) -> Self {
        Self {
            label: label.into(),
            count,
            tone,
        }
    }
}

/// Progress bar specification inside [`Block::Progress`].
#[derive(Debug, Clone, PartialEq)]
pub enum ProgressKind {
    /// Single determinate (`Some(0.0..=1.0)`) or indeterminate (`None`) progress bar.
    Bar {
        value: Option<f32>,
        label: String,
        tone: Tone,
    },
    /// Multi-segment proportional breakdown bar with optional legend.
    Segmented {
        label: String,
        denominator: u64,
        segments: Vec<BarSegment>,
        show_legend: bool,
    },
}

/// Closed portable document block IR.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// No-op conditional placeholder.
    Empty,
    /// Structured heading section containing nested blocks.
    Section {
        level: Option<HeadingLevel>,
        title: RichText,
        subtitle: Option<RichText>,
        children: Vec<Block>,
    },
    /// Rich text paragraph with typography role and wrapping mode.
    Paragraph {
        role: TypeRole,
        wrap: WrapMode,
        content: RichText,
    },
    /// Ordered, unordered, or task-check list with optional nested blocks.
    List { ordered: bool, items: Vec<ListItem> },
    /// Structured key/value fact rows.
    KeyValue { rows: Vec<KeyValueRow> },
    /// Structured multi-column data table.
    Table {
        caption: Option<String>,
        columns: Vec<TableColumn>,
        rows: Vec<TableRow>,
        empty: Option<String>,
    },
    /// Source code or unified diff listing with optional gutters and inline notes.
    CodeBlock {
        title: Option<String>,
        caption: Option<String>,
        language: Option<String>,
        lines: Vec<CodeLine>,
    },
    /// Toned callout / alert box with optional icon, title, and nested body blocks.
    Callout {
        tone: Tone,
        icon: Option<IconKind>,
        title: Option<RichText>,
        body: Vec<Block>,
    },
    /// Horizontal row of semantic status badges.
    BadgeRow { badges: Vec<Badge> },
    /// Determinate, indeterminate, or segmented progress bar.
    Progress { kind: ProgressKind },
    /// One figure against a limit, in words and on a bar.
    Meter(Meter),
    /// Rows compared at one scale.
    Bars(Bars),
    /// Horizontal rule with optional label.
    Divider { label: Option<String> },
    /// Collapsible disclosure (`<details>` in HTML/GFM, expanded inline in chat/terminal when open).
    Disclosure {
        summary: RichText,
        open: bool,
        body: Vec<Block>,
    },
    /// Static data visualization chart.
    Chart(Box<ChartSpec>),
    /// Static directed graph / flowchart.
    Graph(Box<GraphSpec>),
    /// Depth-gated wrapper filtered by [`Document::at_depth`].
    AtDepth { depth: Depth, child: Box<Block> },
}

impl Block {
    /// Creates a body paragraph block with standard wrapping.
    #[must_use]
    pub fn paragraph(content: impl Into<RichText>) -> Self {
        Self::Paragraph {
            role: TypeRole::Body,
            wrap: WrapMode::Wrap,
            content: content.into(),
        }
    }

    /// Creates a section block with explicit heading level.
    #[must_use]
    pub fn section(level: HeadingLevel, title: impl Into<RichText>, children: Vec<Self>) -> Self {
        Self::Section {
            level: Some(level),
            title: title.into(),
            subtitle: None,
            children,
        }
    }

    /// Creates a depth-gated block.
    #[must_use]
    pub fn at_depth(depth: Depth, child: Self) -> Self {
        Self::AtDepth {
            depth,
            child: Box::new(child),
        }
    }
}
