//! Portable surface-agnostic document IR: [`Document`], the 15-variant [`Block`]
//! enum, and static data-visualization specifications ([`ChartSpec`]).
//!
//! Write a structured report, receipt, diff, table, static chart, or static
//! directed graph once, and render it faithfully across ANSI/ASCII terminals
//! (`surco-term`/`surco-cli`), GitHub-Flavored Markdown & chat (`surco-markdown`),
//! and static HTML5 + inline SVG (`surco-html`).

use surco_tokens::v2::{Tone, TypeRole};

pub use crate::v1::chart::{AxisSpec, BarMode, ChartHeight, ChartKind, CurveStyle, SeriesTone};
use crate::v1::graph::GraphSpec;
use crate::v1::icon::IconKind;
pub use crate::v1::node::{Axis, BadgeVariant, ColumnAlign, ColumnWidth};
use crate::v1::text::{CodeLineRole, Depth, HeadingLevel, RichText, WrapMode};

/// Total number of orthogonal variants in [`Block`].
pub const BLOCK_VARIANT_COUNT: usize = 15;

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

/// One static datum inside a [`ChartSeries`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChartPoint {
    pub x_label: String,
    pub x_num: Option<f64>,
    pub value: f64,
    pub baseline: Option<f64>,
    pub detail: Option<String>,
}

impl ChartPoint {
    #[must_use]
    pub fn new(x_label: impl Into<String>, value: f64) -> Self {
        Self {
            x_label: x_label.into(),
            x_num: None,
            value,
            baseline: None,
            detail: None,
        }
    }

    #[must_use]
    pub const fn x_num(mut self, x: f64) -> Self {
        self.x_num = Some(x);
        self
    }

    #[must_use]
    pub const fn baseline(mut self, baseline: f64) -> Self {
        self.baseline = Some(baseline);
        self
    }

    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// One static named series inside a [`ChartSpec`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChartSeries {
    pub id: String,
    pub label: String,
    pub tone: SeriesTone,
    pub points: Vec<ChartPoint>,
}

impl ChartSeries {
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, points: Vec<ChartPoint>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tone: SeriesTone::Palette(0),
            points,
        }
    }

    #[must_use]
    pub const fn tone(mut self, tone: SeriesTone) -> Self {
        self.tone = tone;
        self
    }
}

/// Purely static data-visualization specification inside [`Block::Chart`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChartSpec {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub kind: ChartKind,
    pub series: Vec<ChartSeries>,
    pub x_axis: AxisSpec,
    pub y_axis: AxisSpec,
    pub denominator: Option<f64>,
    pub show_grid: bool,
    pub show_legend: bool,
    pub show_values: bool,
    pub height: ChartHeight,
    pub empty_label: Option<String>,
}

impl ChartSpec {
    /// Creates a static chart specification with sensible defaults.
    #[must_use]
    pub fn new(kind: ChartKind) -> Self {
        Self {
            title: None,
            subtitle: None,
            kind,
            series: Vec::new(),
            x_axis: AxisSpec::default(),
            y_axis: AxisSpec::default(),
            denominator: None,
            show_grid: true,
            show_legend: true,
            show_values: false,
            height: ChartHeight::Standard,
            empty_label: None,
        }
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    #[must_use]
    pub fn series(mut self, series: ChartSeries) -> Self {
        self.series.push(series);
        self
    }

    #[must_use]
    pub fn x_axis(mut self, axis: AxisSpec) -> Self {
        self.x_axis = axis;
        self
    }

    #[must_use]
    pub fn y_axis(mut self, axis: AxisSpec) -> Self {
        self.y_axis = axis;
        self
    }

    #[must_use]
    pub const fn denominator(mut self, denominator: f64) -> Self {
        self.denominator = Some(denominator);
        self
    }

    #[must_use]
    pub const fn show_values(mut self, show: bool) -> Self {
        self.show_values = show;
        self
    }

    #[must_use]
    pub const fn height(mut self, height: ChartHeight) -> Self {
        self.height = height;
        self
    }

    /// Computes sanitized `(min, max)` value domain across all finite points,
    /// honoring explicit `y_axis.min`/`y_axis.max` and `denominator`.
    #[must_use]
    pub fn value_domain(&self) -> Option<(f64, f64)> {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let stacked = matches!(
            self.kind,
            ChartKind::Bar {
                mode: BarMode::Stacked,
                ..
            } | ChartKind::Area { stacked: true, .. }
        );
        if stacked && !self.series.is_empty() {
            let max_pts = self
                .series
                .iter()
                .map(|s| s.points.len())
                .max()
                .unwrap_or(0);
            for i in 0..max_pts {
                let mut pos_sum = 0.0_f64;
                let mut neg_sum = 0.0_f64;
                let mut saw = false;
                for s in &self.series {
                    if let Some(pt) = s.points.get(i)
                        && let Some(v) = sanitize_value(pt.value)
                    {
                        saw = true;
                        if v >= 0.0 {
                            pos_sum += v;
                        } else {
                            neg_sum += v;
                        }
                    }
                }
                if saw {
                    lo = lo.min(neg_sum).min(0.0);
                    hi = hi.max(pos_sum);
                }
            }
        } else {
            for s in &self.series {
                for pt in &s.points {
                    if let Some(v) = sanitize_value(pt.value) {
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                }
            }
        }
        if !lo.is_finite() || !hi.is_finite() {
            return None;
        }
        let include_zero = match self.kind {
            ChartKind::Bar { .. } | ChartKind::Histogram { .. } => true,
            ChartKind::Sparkline { include_zero, .. } => include_zero,
            ChartKind::Line { .. } | ChartKind::Area { .. } => false,
        };
        if include_zero {
            lo = lo.min(0.0);
            hi = hi.max(0.0);
        }
        if let Some(denom) = self.denominator.and_then(sanitize_value)
            && denom > 0.0
        {
            hi = hi.max(denom);
        }
        if let Some(min) = self.y_axis.min.and_then(sanitize_value) {
            lo = min;
        }
        if let Some(max) = self.y_axis.max.and_then(sanitize_value) {
            hi = max;
        }
        if hi < lo {
            core::mem::swap(&mut lo, &mut hi);
        }
        if (hi - lo).abs() < 1e-12 {
            hi = lo + 1.0;
        }
        Some((lo, hi))
    }

    /// Projects this chart's data into an accessible [`Block::Table`] for Markdown
    /// and screen-reader HTML `<details>` disclosures.
    #[must_use]
    pub fn to_table(&self) -> Block {
        let x_title = self
            .x_axis
            .label
            .clone()
            .unwrap_or_else(|| String::from("Category"));
        let unit_suffix = self
            .y_axis
            .unit
            .as_deref()
            .filter(|u| !u.is_empty())
            .map(|u| format!(" {u}"))
            .unwrap_or_default();

        let mut columns = vec![TableColumn::new(x_title)];
        for s in &self.series {
            columns.push(TableColumn::new(s.label.clone()).align(ColumnAlign::Right));
        }

        let max_len = self
            .series
            .iter()
            .map(|s| s.points.len())
            .max()
            .unwrap_or(0);
        let mut rows = Vec::with_capacity(max_len);
        for idx in 0..max_len {
            let label = self
                .series
                .iter()
                .find_map(|s| s.points.get(idx).map(|p| p.x_label.clone()))
                .unwrap_or_else(|| format!("#{idx}"));
            let mut cells = Vec::with_capacity(columns.len());
            cells.push(RichText::plain(label));
            for s in &self.series {
                let cell_text = match s.points.get(idx).and_then(|p| sanitize_value(p.value)) {
                    Some(v) => format!("{}{unit_suffix}", format_chart_number(v)),
                    None => String::from("-"),
                };
                cells.push(RichText::plain(cell_text));
            }
            rows.push(TableRow::new(cells));
        }

        Block::Table {
            caption: self.title.clone(),
            columns,
            rows,
            empty: self
                .empty_label
                .clone()
                .or_else(|| Some(String::from("No data"))),
        }
    }
}

/// Sanitizes an arbitrary `f64`, discarding `NaN` and `+/-Infinity`.
#[must_use]
pub fn sanitize_value(value: f64) -> Option<f64> {
    value
        .is_finite()
        .then_some(if value == 0.0 { 0.0 } else { value })
}

/// Computes human-friendly axis tick values covering `[min, max]` using
/// Heckbert's "nice numbers" (`1, 2, 5 × 10^k`) algorithm.
#[must_use]
pub fn nice_ticks(min: f64, max: f64, target_ticks: usize) -> Vec<f64> {
    let (Some(mut lo), Some(mut hi)) = (sanitize_value(min), sanitize_value(max)) else {
        return Vec::new();
    };
    if hi < lo {
        core::mem::swap(&mut lo, &mut hi);
    }
    let count = target_ticks.clamp(2, 12);
    let span = hi - lo;
    if span <= 1e-12 {
        return vec![lo, lo + 1.0];
    }
    let range = nice_number(span, false);
    let step = nice_number(range / (count - 1) as f64, true);
    if !step.is_finite() || step <= 0.0 {
        return vec![lo, hi];
    }
    let graph_min = (lo / step).floor() * step;
    let graph_max = (hi / step).ceil() * step;
    if !graph_min.is_finite() || !graph_max.is_finite() {
        return vec![lo, hi];
    }
    let mut ticks = Vec::new();
    let mut cur = graph_min;
    // Cap iterations tightly to guarantee termination even for tiny floating steps.
    for _ in 0..32 {
        let clean = if cur.abs() < step * 1e-6 { 0.0 } else { cur };
        ticks.push(clean);
        if cur >= graph_max - step * 1e-6 {
            break;
        }
        cur += step;
    }
    ticks
}

fn nice_number(range: f64, round: bool) -> f64 {
    let exp = range.log10().floor();
    let pow10 = 10.0_f64.powf(exp);
    let frac = range / pow10;
    let nice = if round {
        if frac < 1.5 {
            1.0
        } else if frac < 3.0 {
            2.0
        } else if frac < 7.0 {
            5.0
        } else {
            10.0
        }
    } else if frac <= 1.0 {
        1.0
    } else if frac <= 2.0 {
        2.0
    } else if frac <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * pow10
}

/// Formats a finite numeric chart datum concisely without trailing `.00` noise.
#[must_use]
pub fn format_chart_number(value: f64) -> String {
    let Some(v) = sanitize_value(value) else {
        return String::from("-");
    };
    if (v - v.round()).abs() < 1e-6 && v.abs() < 1e12 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.2}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        if trimmed == "-0" || trimmed.is_empty() {
            String::from("0")
        } else {
            trimmed.to_string()
        }
    }
}

/// Closed 15-variant portable document block IR.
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
