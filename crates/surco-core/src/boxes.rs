//! Unitless tree of boxes shared by the web and desktop hosts.
//!
//! Every interactive or stateful element carries a [`PartId`] path scoped by
//! its enclosing screen slot and parent pieces so graphical hosts preserve
//! focus, scroll offsets, selection, folds, split ratios, and canvas viewports
//! across redraws without losing DOM or native element identity.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::{self, Write as _};
use std::rc::Rc;
use std::sync::Arc;

use surco_tokens::{Space, Tone, TypeRole};

use crate::glyphs::Mark;
use crate::line::Line;
use crate::motion::Motion;
use crate::prompt::{Selection, Stroke};

/// Stable hierarchical identifier of a screen part (`slot/piece/child`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartId(String);

impl PartId {
    /// Creates a root part path from one segment.
    #[must_use]
    pub fn new(segment: impl Into<String>) -> Self {
        Self(segment.into())
    }

    /// Extends this path with one child segment separated by `/`.
    #[must_use]
    pub fn child(&self, segment: &str) -> Self {
        if self.0.is_empty() {
            Self(segment.to_string())
        } else if segment.is_empty() {
            self.clone()
        } else {
            Self(format!("{}/{segment}", self.0))
        }
    }

    /// Strips a leading `scope` prefix if present, returning the local sub-path
    /// owned by a nested prompt or widget.
    #[must_use]
    pub fn under(&self, scope: &PartId) -> Option<Self> {
        if scope.0.is_empty() {
            return Some(self.clone());
        }
        if self.0 == scope.0 {
            return Some(Self(String::new()));
        }
        let prefix = format!("{}/", scope.0);
        self.0
            .strip_prefix(&prefix)
            .map(|rest| Self(rest.to_string()))
    }

    /// Returns the `/`-separated path string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns true if the path is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Display for PartId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for PartId {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for PartId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

type MemoMap = HashMap<PartId, (u64, Arc<Element>)>;

/// Shared cache of memoized box subtrees keyed by `(PartId, revision)`.
#[derive(Debug, Default, Clone)]
pub struct MemoCache {
    entries: Rc<RefCell<MemoMap>>,
}

impl MemoCache {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Looks up a cached element for `(id, revision)`.
    #[must_use]
    pub fn get(&self, id: &PartId, revision: u64) -> Option<Arc<Element>> {
        self.entries
            .borrow()
            .get(id)
            .and_then(|(rev, el)| (*rev == revision).then(|| Arc::clone(el)))
    }

    /// Stores a built element for `(id, revision)`.
    pub fn insert(&self, id: PartId, revision: u64, element: Arc<Element>) {
        self.entries.borrow_mut().insert(id, (revision, element));
    }
}

/// Context passed to [`crate::Piece::boxes`]. Carries no pixel or cell size.
#[derive(Debug, Clone)]
pub struct Boxes {
    pub motion: Motion,
    scope: PartId,
    memo: MemoCache,
}

impl Default for Boxes {
    fn default() -> Self {
        Self::new(Motion::Moves)
    }
}

impl Boxes {
    /// Creates a root boxes context with a fresh memo cache.
    #[must_use]
    pub fn new(motion: Motion) -> Self {
        Self {
            motion,
            scope: PartId::default(),
            memo: MemoCache::new(),
        }
    }

    /// Creates a root boxes context sharing an existing [`MemoCache`] across frames.
    #[must_use]
    pub fn with_cache(motion: Motion, memo: MemoCache) -> Self {
        Self {
            motion,
            scope: PartId::default(),
            memo,
        }
    }

    /// Names a part under the current scope.
    #[must_use]
    pub fn part(&self, segment: &str) -> PartId {
        self.scope.child(segment)
    }

    /// Returns a child context scoped under `segment`.
    #[must_use]
    pub fn within(&self, segment: &str) -> Self {
        Self {
            motion: self.motion,
            scope: self.scope.child(segment),
            memo: self.memo.clone(),
        }
    }

    /// Current scope path.
    #[must_use]
    pub fn scope(&self) -> &PartId {
        &self.scope
    }

    /// Memoizes a subtree at `(scope/segment, revision)`, skipping `build` when cached.
    #[must_use]
    pub fn memoized(
        &self,
        segment: &str,
        revision: u64,
        build: impl FnOnce(&Boxes) -> Element,
    ) -> Element {
        let id = self.part(segment);
        let child = if let Some(cached) = self.memo.get(&id, revision) {
            cached
        } else {
            let child_ctx = self.within(segment);
            let built = Arc::new(build(&child_ctx));
            self.memo.insert(id.clone(), revision, Arc::clone(&built));
            built
        };
        Element::Memo {
            part: id,
            revision,
            child,
        }
    }
}

/// Flex stack axis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Axis {
    #[default]
    Vertical,
    Horizontal,
}

/// Cross-axis alignment inside a stack.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

/// Visual frame variant for [`Element::Panel`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PanelFrame {
    #[default]
    Bordered,
    Tinted,
    Accent(Tone),
    Plain,
}

/// Semantic ARIA/accessibility landmark role for [`Element::Group`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupRole {
    Region,
    Navigation,
    Status,
    Alert,
    List,
    Item,
    Dialog,
    Heading(u8),
    Figure,
    Note,
}

impl GroupRole {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Navigation => "navigation",
            Self::Status => "status",
            Self::Alert => "alert",
            Self::List => "list",
            Self::Item => "listitem",
            Self::Dialog => "dialog",
            Self::Heading(_) => "heading",
            Self::Figure => "figure",
            Self::Note => "note",
        }
    }
}

/// Column alignment in [`Element::Table`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ColumnAlign {
    #[default]
    Left,
    Right,
}

/// Column header specification for [`Element::Table`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableColumn {
    pub title: String,
    pub align: ColumnAlign,
}

/// One proportional segment inside [`Element::Bar`] or [`Element::SummaryStrip`].
#[derive(Debug, Clone, PartialEq)]
pub struct BarSegment {
    pub label: String,
    pub count: u64,
    pub tone: Tone,
    pub part: Option<PartId>,
}

/// Kind of editorial quantitative chart in [`Element::Chart`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChartKind {
    HorizontalBars,
    Histogram,
    SummarySeries,
}

/// One datum inside [`Element::Chart`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChartDatum {
    pub label: String,
    pub value: f64,
    pub secondary: Option<f64>,
    pub detail: String,
    pub tone: Tone,
    pub part: Option<PartId>,
}

/// One branch in [`Element::Tree`].
#[derive(Debug, Clone, PartialEq)]
pub struct TreeBranch {
    pub label: Line,
    pub children: Vec<TreeBranch>,
}

/// Role of one line inside [`Element::Code`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum CodeLineRole {
    #[default]
    Context,
    Added,
    Removed,
    Folded,
}

/// One line inside [`Element::Code`] with optional dual `base`/`head` diff line
/// numbers, marked state, pickable `PartId`, and embedded child element (e.g. a note).
#[derive(Debug, Clone, PartialEq)]
pub struct BoxCodeLine {
    pub line: Line,
    pub number: Option<u32>,
    pub base: Option<u32>,
    pub head: Option<u32>,
    pub role: CodeLineRole,
    pub marked: bool,
    pub part: Option<PartId>,
    pub under: Option<Box<Element>>,
}

/// Presentation style for [`Element::Select`] and [`crate::components::Select`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SelectStyle {
    /// Compact native dropdown/menu selector.
    #[default]
    Dropdown,
    /// Inline horizontal row of clickable option chips (`role="radiogroup"`).
    Chips,
}

/// Option entry inside [`Element::Select`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
}

/// Desired scroll sight in [`Element::Scroll`], [`Element::List`], and [`Element::Stream`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum BoxSight {
    #[default]
    Start,
    Row(usize),
    End,
    Pointer(usize),
}

/// Placed vector box in monospace-advance coordinates for [`Element::Drawing`] and [`Element::Canvas`].
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedBox {
    pub id: String,
    pub label: String,
    pub note: Option<String>,
    pub mark: Option<Mark>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub group: bool,
    pub diamond: bool,
    pub rounded: bool,
    pub selected: bool,
    pub fault: Option<String>,
}

/// Placed vector edge in monospace-advance coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    pub label_at: Option<(f32, f32, f32, f32)>,
    pub points: Vec<(f32, f32)>,
    pub arrow: bool,
    pub dotted: bool,
    pub thick: bool,
    pub back: bool,
    pub selected: bool,
    pub fault: Option<String>,
}

/// Pure unitless diagram placement (in monospace-advance units) shared by web and desktop.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlacedDrawing {
    pub width: f32,
    pub height: f32,
    pub summary: String,
    pub boxes: Vec<PlacedBox>,
    pub edges: Vec<PlacedEdge>,
}

/// Complete unitless boxes IR consumed by `surco-web` and `surco-desktop`.
#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    Text {
        role: TypeRole,
        lines: Vec<Line>,
        wrap: bool,
    },
    Stack {
        axis: Axis,
        gap: Space,
        align: Align,
        wrap: bool,
        children: Vec<Element>,
    },
    Table {
        columns: Vec<TableColumn>,
        show_head: bool,
        labelled_facts: bool,
        rows: Vec<Vec<Line>>,
        accessible_only: bool,
    },
    Panel {
        title: Option<String>,
        frame: PanelFrame,
        padding: Space,
        child: Box<Element>,
    },
    Rule {
        axis: Axis,
        label: Option<String>,
    },
    Pill {
        label: String,
        tone: Tone,
    },
    Status {
        mark: Mark,
        label: String,
    },
    Bar {
        label: String,
        segments: Vec<BarSegment>,
    },
    Spark {
        label: String,
        values: Vec<f64>,
        tone: Tone,
    },
    SummaryStrip {
        part: PartId,
        label: String,
        denominator: u64,
        segments: Vec<BarSegment>,
        table: Box<Element>,
    },
    Chart {
        part: PartId,
        label: String,
        kind: ChartKind,
        unit: String,
        denominator: u64,
        data: Vec<ChartDatum>,
        table: Box<Element>,
    },
    Tree {
        branches: Vec<TreeBranch>,
    },
    Code {
        part: PartId,
        title: Option<String>,
        caption: Option<String>,
        copy_text: Option<String>,
        language: Option<String>,
        lines: Vec<BoxCodeLine>,
        fold_after: Option<usize>,
    },
    Drawing {
        drawing: PlacedDrawing,
    },
    Art {
        label: String,
        rows: Vec<String>,
    },
    Group {
        role: GroupRole,
        label: String,
        child: Box<Element>,
    },
    Fold {
        part: PartId,
        summary: String,
        open: bool,
        body: Box<Element>,
    },
    Scroll {
        part: PartId,
        label: String,
        sight: BoxSight,
        child: Box<Element>,
    },
    List {
        part: PartId,
        label: String,
        sight: BoxSight,
        items: Vec<Element>,
    },
    Stream {
        part: PartId,
        label: String,
        sight: BoxSight,
        rows: Vec<Element>,
    },
    Split {
        part: PartId,
        ratio_percent: u8,
        collapse_at_ch: u16,
        resizable: bool,
        primary: Box<Element>,
        secondary: Box<Element>,
    },
    Grid {
        min_column_ch: u16,
        gap: Space,
        children: Vec<Element>,
    },
    Button {
        part: PartId,
        label: String,
        stroke: Stroke,
        primary: bool,
    },
    Pick {
        part: PartId,
        label: String,
        selected: bool,
        content: Box<Element>,
    },
    Field {
        part: PartId,
        label: String,
        value: String,
        selection: Selection,
        hint: String,
        multiline: bool,
    },
    Select {
        part: PartId,
        label: String,
        selected: String,
        options: Vec<SelectOption>,
        style: SelectStyle,
        hint: Option<String>,
        placeholder: Option<String>,
    },
    Toggle {
        part: PartId,
        label: String,
        hint: Option<String>,
        checked: bool,
    },
    Copy {
        part: PartId,
        command: String,
    },
    Canvas {
        part: PartId,
        drawing: PlacedDrawing,
        connecting_from: Option<String>,
    },
    Memo {
        part: PartId,
        revision: u64,
        child: Arc<Element>,
    },
}

impl Element {
    /// Convenience vertical stack of children.
    #[must_use]
    pub fn column(gap: Space, children: Vec<Element>) -> Self {
        Self::Stack {
            axis: Axis::Vertical,
            gap,
            align: Align::Stretch,
            wrap: false,
            children,
        }
    }

    /// Convenience horizontal stack of children.
    #[must_use]
    pub fn row(gap: Space, children: Vec<Element>) -> Self {
        Self::Stack {
            axis: Axis::Horizontal,
            gap,
            align: Align::Center,
            wrap: false,
            children,
        }
    }

    /// Convenience body text from plain string.
    #[must_use]
    pub fn text(role: TypeRole, text: impl Into<String>) -> Self {
        Self::Text {
            role,
            lines: vec![Line::new().plain(text)],
            wrap: true,
        }
    }

    /// Deterministic indented outline used for boxes goldens.
    #[must_use]
    pub fn outline(&self) -> String {
        let mut out = String::new();
        self.write_outline(&mut out, 0);
        out
    }

    fn write_outline(&self, out: &mut String, depth: usize) {
        let pad = "  ".repeat(depth);
        match self {
            Self::Text { role, lines, wrap } => {
                let preview: Vec<String> = lines.iter().map(Line::text).collect();
                let _ = writeln!(
                    out,
                    "{pad}Text(role={role:?}, wrap={wrap}, {:?})",
                    preview.join("\\n")
                );
            }
            Self::Stack {
                axis,
                gap,
                align,
                wrap,
                children,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Stack(axis={axis:?}, gap={gap:?}, align={align:?}, wrap={wrap})"
                );
                for c in children {
                    c.write_outline(out, depth + 1);
                }
            }
            Self::Table {
                columns,
                show_head,
                labelled_facts,
                rows,
                accessible_only,
            } => {
                let names: Vec<&str> = columns.iter().map(|c| c.title.as_str()).collect();
                let _ = writeln!(
                    out,
                    "{pad}Table(head={show_head}, facts={labelled_facts}, sr_only={accessible_only}, cols={names:?}, rows={})",
                    rows.len()
                );
            }
            Self::Panel {
                title,
                frame,
                padding,
                child,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Panel(title={title:?}, frame={frame:?}, pad={padding:?})"
                );
                child.write_outline(out, depth + 1);
            }
            Self::Rule { axis, label } => {
                let _ = writeln!(out, "{pad}Rule(axis={axis:?}, label={label:?})");
            }
            Self::Pill { label, tone } => {
                let _ = writeln!(out, "{pad}Pill({label:?}, tone={tone:?})");
            }
            Self::Status { mark, label } => {
                let _ = writeln!(out, "{pad}Status({mark:?}, {label:?})");
            }
            Self::Bar { label, segments } => {
                let _ = writeln!(out, "{pad}Bar({label:?}, segments={})", segments.len());
            }
            Self::Spark {
                label,
                values,
                tone,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Spark({label:?}, points={}, tone={tone:?})",
                    values.len()
                );
            }
            Self::SummaryStrip {
                part,
                label,
                denominator,
                segments,
                table,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}SummaryStrip(part={:?}, label={label:?}, denom={denominator}, cohorts={})",
                    part.as_str(),
                    segments.len()
                );
                table.write_outline(out, depth + 1);
            }
            Self::Chart {
                part,
                label,
                kind,
                unit,
                denominator,
                data,
                table,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Chart(part={:?}, label={label:?}, kind={kind:?}, unit={unit:?}, denom={denominator}, points={})",
                    part.as_str(),
                    data.len()
                );
                table.write_outline(out, depth + 1);
            }
            Self::Tree { branches } => {
                let _ = writeln!(out, "{pad}Tree(roots={})", branches.len());
            }
            Self::Code {
                part,
                title,
                lines,
                fold_after,
                ..
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Code(part={:?}, title={title:?}, lines={}, fold_after={fold_after:?})",
                    part.as_str(),
                    lines.len()
                );
            }
            Self::Drawing { drawing } => {
                let _ = writeln!(
                    out,
                    "{pad}Drawing({:.1}x{:.1}, boxes={}, edges={})",
                    drawing.width,
                    drawing.height,
                    drawing.boxes.len(),
                    drawing.edges.len()
                );
            }
            Self::Art { label, rows } => {
                let _ = writeln!(out, "{pad}Art(label={label:?}, rows={})", rows.len());
            }
            Self::Group { role, label, child } => {
                let _ = writeln!(out, "{pad}Group(role={}, label={label:?})", role.as_str());
                child.write_outline(out, depth + 1);
            }
            Self::Fold {
                part,
                summary,
                open,
                body,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Fold(part={:?}, summary={summary:?}, open={open})",
                    part.as_str()
                );
                body.write_outline(out, depth + 1);
            }
            Self::Scroll {
                part,
                label,
                sight,
                child,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Scroll(part={:?}, label={label:?}, sight={sight:?})",
                    part.as_str()
                );
                child.write_outline(out, depth + 1);
            }
            Self::List {
                part,
                label,
                sight,
                items,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}List(part={:?}, label={label:?}, sight={sight:?}, items={})",
                    part.as_str(),
                    items.len()
                );
                for item in items {
                    item.write_outline(out, depth + 1);
                }
            }
            Self::Stream {
                part,
                label,
                sight,
                rows,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Stream(part={:?}, label={label:?}, sight={sight:?}, rows={})",
                    part.as_str(),
                    rows.len()
                );
                for row in rows {
                    row.write_outline(out, depth + 1);
                }
            }
            Self::Split {
                part,
                ratio_percent,
                collapse_at_ch,
                resizable,
                primary,
                secondary,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Split(part={:?}, ratio={ratio_percent}%, collapse_at={collapse_at_ch}ch, resizable={resizable})",
                    part.as_str()
                );
                primary.write_outline(out, depth + 1);
                secondary.write_outline(out, depth + 1);
            }
            Self::Grid {
                min_column_ch,
                gap,
                children,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Grid(min_col={min_column_ch}ch, gap={gap:?}, children={})",
                    children.len()
                );
                for c in children {
                    c.write_outline(out, depth + 1);
                }
            }
            Self::Button {
                part,
                label,
                stroke,
                primary,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Button(part={:?}, label={label:?}, stroke={stroke:?}, primary={primary})",
                    part.as_str()
                );
            }
            Self::Pick {
                part,
                label,
                selected,
                content,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Pick(part={:?}, label={label:?}, selected={selected})",
                    part.as_str()
                );
                content.write_outline(out, depth + 1);
            }
            Self::Field {
                part,
                label,
                value,
                selection,
                multiline,
                ..
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Field(part={:?}, label={label:?}, value={value:?}, sel={}..{}, multiline={multiline})",
                    part.as_str(),
                    selection.anchor,
                    selection.head
                );
            }
            Self::Select {
                part,
                label,
                selected,
                options,
                style,
                hint,
                placeholder,
            } => {
                let mut extras = String::new();
                if *style != SelectStyle::Dropdown {
                    let _ = write!(extras, ", style={style:?}");
                }
                if let Some(p) = placeholder {
                    let _ = write!(extras, ", placeholder={p:?}");
                }
                if let Some(h) = hint {
                    let _ = write!(extras, ", hint={h:?}");
                }
                let _ = writeln!(
                    out,
                    "{pad}Select(part={:?}, label={label:?}, selected={selected:?}, options={}{extras})",
                    part.as_str(),
                    options.len()
                );
            }
            Self::Toggle {
                part,
                label,
                checked,
                ..
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Toggle(part={:?}, label={label:?}, checked={checked})",
                    part.as_str()
                );
            }
            Self::Copy { part, command } => {
                let _ = writeln!(
                    out,
                    "{pad}Copy(part={:?}, command={command:?})",
                    part.as_str()
                );
            }
            Self::Canvas {
                part,
                drawing,
                connecting_from,
            } => {
                let _ = writeln!(
                    out,
                    "{pad}Canvas(part={:?}, boxes={}, edges={}, connecting={connecting_from:?})",
                    part.as_str(),
                    drawing.boxes.len(),
                    drawing.edges.len()
                );
            }
            Self::Memo {
                part,
                revision,
                child,
            } => {
                let _ = writeln!(out, "{pad}Memo(part={:?}, rev={revision})", part.as_str());
                child.write_outline(out, depth + 1);
            }
        }
    }
}
