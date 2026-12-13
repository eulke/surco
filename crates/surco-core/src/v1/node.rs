//! Closed 30-variant surface-agnostic semantic [`Node`] intermediate representation.
//!
//! Every Surco host (`surco-web`, `surco-desktop`, `surco-term`/`surco-tui`/
//! `surco-cli`, and `surco-markdown`) compiles this single closed IR into its
//! native representation. Composite widgets live on top as [`crate::v1::Component`]s.

use std::sync::Arc;

use surco_tokens::v2::{Density, Space, Tone, TypeRole};

use crate::v1::chart::ChartSpec;
use crate::v1::env::ViewportClass;
use crate::v1::flow::FlowSpec;
use crate::v1::icon::IconKind;
use crate::v1::id::NodeId;
use crate::v1::shortcut::Shortcut;
use crate::v1::text::{CodeLineRole, Depth, HeadingLevel, RichText, TextSelection, WrapMode};

/// Primary layout orientation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Axis {
    Horizontal,
    #[default]
    Vertical,
}

/// Cross-axis alignment inside [`Node::Stack`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    Stretch,
    Baseline,
}

/// Main-axis distribution inside [`Node::Stack`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
}

/// Flex sizing rule for a child inside [`Node::Stack`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Flex {
    /// Intrinsic content size (`flex: 0 1 auto`).
    #[default]
    Auto,
    /// Grow proportionally to fill remaining space (`flex: weight 1 0`).
    Grow(u8),
    /// Fixed intrinsic size that does not shrink (`flex: 0 0 auto`).
    Fixed,
}

/// One child entry inside [`Node::Stack`].
#[derive(Debug, Clone, PartialEq)]
pub struct StackItem {
    pub flex: Flex,
    pub node: Node,
}

impl StackItem {
    #[must_use]
    pub fn auto(node: impl Into<Node>) -> Self {
        Self {
            flex: Flex::Auto,
            node: node.into(),
        }
    }

    #[must_use]
    pub fn flex(flex: Flex, node: impl Into<Node>) -> Self {
        Self {
            flex,
            node: node.into(),
        }
    }
}

/// Minimum responsive column track width for [`GridColumns::Responsive`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TrackSize {
    Sm,
    #[default]
    Md,
    Lg,
}

/// Column track specification for [`Node::Grid`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GridColumns {
    /// Fixed number of equal columns (`1..=12`).
    Fixed(u8),
    /// Auto-fit columns using a semantic minimum track width.
    Responsive(TrackSize),
}

/// One child item inside [`Node::Grid`].
#[derive(Debug, Clone, PartialEq)]
pub struct GridItem {
    pub col_span: u8,
    pub node: Node,
}

impl GridItem {
    #[must_use]
    pub fn new(node: impl Into<Node>) -> Self {
        Self {
            col_span: 1,
            node: node.into(),
        }
    }

    #[must_use]
    pub const fn col_span(mut self, span: u8) -> Self {
        self.col_span = if span == 0 { 1 } else { span };
        self
    }
}

/// Semantic max-width reading measure for [`Node::Frame`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Measure {
    Narrow,
    Reading,
    Wide,
    Full,
    Viewport(ViewportClass),
}

/// Explicit drag-and-drop acceptance target attached to [`Node::Frame`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DropTargetSpec {
    pub id: NodeId,
    /// Accepted MIME types or extensions (empty means any file/text/node payload).
    pub accept: Vec<String>,
    pub label: String,
}

/// Scroll pinning / positioning anchor for [`Node::ScrollArea`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum ScrollAnchor {
    #[default]
    Start,
    End,
    Item(NodeId),
    Index(usize),
}

/// Surface visual treatment for [`Node::Card`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum CardSurface {
    #[default]
    Bordered,
    Subtle,
    Raised,
    Accent(Tone),
    Plain,
}

/// Uniform control sizing scale shared by icons, buttons, and spinners.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ControlSize {
    Sm,
    #[default]
    Md,
    Lg,
}

/// Presentation style for [`Node::Tabs`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TabStyle {
    #[default]
    Underline,
    Segmented,
}

/// One tab header entry inside [`Node::Tabs`].
#[derive(Debug, Clone, PartialEq)]
pub struct TabItem {
    pub id: NodeId,
    pub key: String,
    pub label: Node,
    pub badge: Option<Node>,
    pub disabled: bool,
}

/// Visual prominence variant for [`Node::Button`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ButtonVariant {
    Solid,
    Soft,
    #[default]
    Outline,
    Ghost,
}

/// Input semantics and masking policy for [`Node::TextInput`].
///
/// [`InputKind::Password`] MUST be masked across every host, including
/// static HTML and Markdown exports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum InputKind {
    #[default]
    Text,
    Multiline,
    Search,
    Password,
    Number,
    Email,
}

/// Accessible label, description, error, and required-state linkage attached by
/// composite `FormField` onto inner controls (`TextInput`, `Select`, `Toggle`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct FieldMeta {
    pub labelled_by: Option<NodeId>,
    pub described_by: Vec<NodeId>,
    pub required: bool,
}

/// Presentation mode for [`Node::Select`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SelectMode {
    #[default]
    Compact,
    Inline,
    List,
    Searchable,
}

/// One selectable option inside [`Node::Select`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
    pub description: Option<String>,
    pub icon: Option<IconKind>,
    pub group: Option<String>,
    pub disabled: bool,
}

impl SelectOption {
    #[must_use]
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            description: None,
            icon: None,
            group: None,
            disabled: false,
        }
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    #[must_use]
    pub const fn icon(mut self, icon: IconKind) -> Self {
        self.icon = Some(icon);
        self
    }

    #[must_use]
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Visual presentation kind for [`Node::Toggle`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ToggleKind {
    #[default]
    Switch,
    Checkbox,
}

/// Tri-state check status for [`Node::Toggle`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum CheckState {
    #[default]
    Unchecked,
    Checked,
    Indeterminate,
}

impl CheckState {
    /// Converts a boolean into [`CheckState::Checked`] or [`CheckState::Unchecked`].
    #[must_use]
    pub const fn from_bool(checked: bool) -> Self {
        if checked {
            Self::Checked
        } else {
            Self::Unchecked
        }
    }

    /// Returns `true` only for [`CheckState::Checked`].
    #[must_use]
    pub const fn is_checked(self) -> bool {
        matches!(self, Self::Checked)
    }
}

/// Hierarchical entry inside [`Node::Menu`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MenuEntry {
    Item {
        id: NodeId,
        label: String,
        icon: Option<IconKind>,
        shortcut: Option<Shortcut>,
        tone: Tone,
        disabled: bool,
        checked: Option<bool>,
    },
    Separator,
    Group {
        label: String,
        entries: Vec<MenuEntry>,
    },
}

/// Visual fill style for [`Node::Badge`].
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

/// Active sort direction on a [`TableColumn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortDirection {
    Ascending,
    Descending,
}

/// Column width hint for a [`TableColumn`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ColumnWidth {
    #[default]
    Auto,
    Shrink,
    Grow(u8),
    Percent(u8),
}

/// Column header definition inside [`Node::DataTable`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableColumn {
    pub id: String,
    pub title: String,
    pub align: ColumnAlign,
    pub sortable: bool,
    pub sort: Option<SortDirection>,
    pub width: ColumnWidth,
}

impl TableColumn {
    #[must_use]
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            align: ColumnAlign::Left,
            sortable: false,
            sort: None,
            width: ColumnWidth::Auto,
        }
    }

    #[must_use]
    pub const fn align(mut self, align: ColumnAlign) -> Self {
        self.align = align;
        self
    }

    #[must_use]
    pub const fn sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }

    #[must_use]
    pub const fn sort(mut self, sort: Option<SortDirection>) -> Self {
        self.sort = sort;
        self
    }

    #[must_use]
    pub const fn width(mut self, width: ColumnWidth) -> Self {
        self.width = width;
        self
    }
}

/// One row inside [`Node::DataTable`] whose cells may hold arbitrary rich [`Node`]s.
#[derive(Debug, Clone, PartialEq)]
pub struct TableRow {
    pub id: Option<NodeId>,
    pub cells: Vec<Node>,
    pub selected: bool,
    pub disabled: bool,
}

impl TableRow {
    #[must_use]
    pub fn new(cells: Vec<Node>) -> Self {
        Self {
            id: None,
            cells,
            selected: false,
            disabled: false,
        }
    }

    #[must_use]
    pub fn id(mut self, id: NodeId) -> Self {
        self.id = Some(id);
        self
    }

    #[must_use]
    pub const fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// One row inside [`Node::List`].
#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    pub id: NodeId,
    pub content: Node,
    pub selected: bool,
    pub disabled: bool,
}

impl ListItem {
    #[must_use]
    pub fn new(id: NodeId, content: impl Into<Node>) -> Self {
        Self {
            id,
            content: content.into(),
            selected: false,
            disabled: false,
        }
    }

    #[must_use]
    pub const fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// One hierarchical item inside [`Node::Tree`].
#[derive(Debug, Clone, PartialEq)]
pub struct TreeNode {
    pub id: NodeId,
    pub label: Node,
    pub icon: Option<IconKind>,
    pub expanded: bool,
    pub selected: bool,
    pub children: Vec<TreeNode>,
}

/// One line inside [`Node::CodeBlock`], supporting dual diff line numbers and
/// inline anchored annotations (`under`).
#[derive(Debug, Clone, PartialEq)]
pub struct CodeLine {
    pub line: RichText,
    pub number: Option<u32>,
    pub base: Option<u32>,
    pub head: Option<u32>,
    pub role: CodeLineRole,
    pub marked: bool,
    pub id: Option<NodeId>,
    pub under: Option<Box<Node>>,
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
            id: None,
            under: None,
        }
    }

    #[must_use]
    pub const fn number(mut self, number: u32) -> Self {
        self.number = Some(number);
        self
    }

    #[must_use]
    pub const fn role(mut self, role: CodeLineRole) -> Self {
        self.role = role;
        self
    }
}

/// One proportional cohort segment inside [`ProgressKind::Segmented`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BarSegment {
    pub id: Option<NodeId>,
    pub label: String,
    pub count: u64,
    pub tone: Tone,
    pub selected: bool,
}

/// Placeholder shape for [`ProgressKind::Skeleton`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SkeletonShape {
    #[default]
    TextLine,
    Block,
    Circle,
}

/// Variant payload for [`Node::Progress`].
#[derive(Debug, Clone, PartialEq)]
pub enum ProgressKind {
    /// Determinate (`Some(0.0..=1.0)`) or indeterminate (`None`) progress bar.
    Bar {
        value: Option<f32>,
        label: String,
        tone: Tone,
    },
    /// Proportional multi-cohort bar with optional interactive legend.
    Segmented {
        id: NodeId,
        label: String,
        denominator: u64,
        segments: Vec<BarSegment>,
        show_legend: bool,
    },
    /// Indeterminate busy spinner.
    Spinner { label: String, size: ControlSize },
    /// Content loading placeholder.
    Skeleton { shape: SkeletonShape },
}

/// Windowed virtualization descriptor for [`Node::DataTable`], [`Node::List`],
/// and [`Node::CodeBlock`].
///
/// When `env.capabilities.virtual_window == true`, applications materialize only
/// the slice starting at `offset` out of `total_rows`. When `false` (static HTML
/// or Markdown export), applications render the full dataset or an explicit
/// bounded preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VirtualWindow {
    /// Total logical number of rows in the dataset.
    pub total_rows: usize,
    /// Starting logical index of the first materialized row in the slice.
    pub offset: usize,
    /// Uniform row density used by hosts for spacer sizing and scroll math.
    pub row_density: Density,
}

impl VirtualWindow {
    /// Default frame-1 materialized row count before a host emits `ViewportScrolled`.
    pub const INITIAL_VISIBLE: usize = 60;

    #[must_use]
    pub const fn new(total_rows: usize, offset: usize, row_density: Density) -> Self {
        Self {
            total_rows,
            offset,
            row_density,
        }
    }
}

/// Closed 30-variant semantic UI intermediate representation.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// 1. No-op placeholder.
    Empty,

    /// 2. One-dimensional flex container (`Row` / `Column` builders).
    Stack {
        axis: Axis,
        gap: Space,
        align: Align,
        justify: Justify,
        wrap: bool,
        padding: Space,
        children: Vec<StackItem>,
    },

    /// 3. Flexible empty spacer (`flex_grow = 1`) inside a [`Node::Stack`].
    Spacer,

    /// 4. Two-dimensional grid container.
    Grid {
        columns: GridColumns,
        gap: Space,
        items: Vec<GridItem>,
    },

    /// 5. Horizontal or vertical split pane with responsive collapse.
    Split {
        id: NodeId,
        axis: Axis,
        ratio_percent: u8,
        collapse_below: ViewportClass,
        resizable: bool,
        primary: Box<Node>,
        secondary: Box<Node>,
    },

    /// 6. Bounded reading measure, padding, and optional drop target container.
    Frame {
        max_width: Option<Measure>,
        padding: Space,
        drop_target: Option<DropTargetSpec>,
        child: Box<Node>,
    },

    /// 7. Scrollable region with optional sticky header/footer and scroll anchor.
    ScrollArea {
        id: NodeId,
        label: String,
        anchor: ScrollAnchor,
        sticky_header: Option<Box<Node>>,
        sticky_footer: Option<Box<Node>>,
        child: Box<Node>,
    },

    /// 8. Structural horizontal or vertical separator with optional centered label.
    Divider {
        axis: Axis,
        label: Option<Box<Node>>,
    },

    /// 9. Rich inline text run sequence with typography role and optional accessible `id`.
    Text {
        id: Option<NodeId>,
        role: TypeRole,
        content: RichText,
        wrap: WrapMode,
    },

    /// 10. Semantic heading with optional auto-level, subtitle, and trailing slot.
    Heading {
        level: Option<HeadingLevel>,
        title: Box<Node>,
        subtitle: Option<Box<Node>>,
        trailing: Option<Box<Node>>,
    },

    /// 11. Semantic vector/glyph icon (`label: None` marks decorative iconography).
    Icon {
        icon: IconKind,
        tone: Tone,
        size: ControlSize,
        label: Option<String>,
    },

    /// 12. Structured surface container with optional header, footer, and interactive state.
    Card {
        id: Option<NodeId>,
        surface: CardSurface,
        padding: Space,
        header: Option<Box<Node>>,
        body: Box<Node>,
        footer: Option<Box<Node>>,
        interactive: bool,
        selected: bool,
        disabled: bool,
    },

    /// 13. Collapsible disclosure / accordion section.
    Disclosure {
        id: NodeId,
        open: bool,
        summary: Box<Node>,
        body: Box<Node>,
        disabled: bool,
    },

    /// 14. Tabbed navigation container.
    Tabs {
        id: NodeId,
        style: TabStyle,
        active: String,
        tabs: Vec<TabItem>,
        panel: Box<Node>,
    },

    /// 15. Inline semantic callout / alert banner with optional actions.
    Callout {
        id: Option<NodeId>,
        tone: Tone,
        icon: Option<IconKind>,
        title: Option<Box<Node>>,
        body: Box<Node>,
        actions: Vec<Node>,
        dismissible: bool,
    },

    /// 16. Interactive action trigger (`loading: true` stays keyboard-focusable but ignores activation).
    Button {
        id: NodeId,
        variant: ButtonVariant,
        tone: Tone,
        size: ControlSize,
        label: Box<Node>,
        icon: Option<IconKind>,
        shortcut: Option<Shortcut>,
        disabled: bool,
        loading: bool,
        hint: Option<Box<Node>>,
    },

    /// 17. Single-line or multi-line editable text input.
    TextInput {
        id: NodeId,
        kind: InputKind,
        label: String,
        value: String,
        selection: TextSelection,
        placeholder: String,
        field_meta: Option<FieldMeta>,
        disabled: bool,
        read_only: bool,
        invalid: bool,
        max_len: Option<usize>,
        clearable: bool,
    },

    /// 18. Single- or multi-value selection control.
    Select {
        id: NodeId,
        label: String,
        mode: SelectMode,
        multiple: bool,
        options: Vec<SelectOption>,
        selected: Vec<String>,
        placeholder: Option<String>,
        filter: Option<String>,
        field_meta: Option<FieldMeta>,
        disabled: bool,
        invalid: bool,
    },

    /// 19. Switch or tri-state checkbox control.
    Toggle {
        id: NodeId,
        kind: ToggleKind,
        state: CheckState,
        label: Box<Node>,
        description: Option<Box<Node>>,
        field_meta: Option<FieldMeta>,
        disabled: bool,
        invalid: bool,
    },

    /// 20. Command / contextual action menu.
    Menu {
        id: NodeId,
        label: String,
        entries: Vec<MenuEntry>,
    },

    /// 21. Compact status chip or removable tag.
    Badge {
        variant: BadgeVariant,
        tone: Tone,
        icon: Option<IconKind>,
        dot: bool,
        label: String,
        remove_id: Option<NodeId>,
    },

    /// 22. Rich multi-column data table supporting arbitrary cell [`Node`]s and virtualization.
    DataTable {
        id: NodeId,
        label: String,
        columns: Vec<TableColumn>,
        rows: Vec<TableRow>,
        virtual_window: Option<VirtualWindow>,
        sticky_header: bool,
        empty: Option<Box<Node>>,
    },

    /// 23. Vertical selectable item list with optional virtualization.
    List {
        id: NodeId,
        label: String,
        items: Vec<ListItem>,
        virtual_window: Option<VirtualWindow>,
        empty: Option<Box<Node>>,
    },

    /// 24. Expandable hierarchical tree view.
    Tree {
        id: NodeId,
        label: String,
        nodes: Vec<TreeNode>,
    },

    /// 25. Syntax-highlighted code or diff block with optional virtualization.
    CodeBlock {
        id: NodeId,
        title: Option<String>,
        caption: Option<String>,
        language: Option<String>,
        copy_text: Option<String>,
        lines: Vec<CodeLine>,
        virtual_window: Option<VirtualWindow>,
    },

    /// 26. Determinate/indeterminate progress bar, segmented cohort bar, spinner, or skeleton.
    Progress { kind: ProgressKind },

    /// 27. Multi-type data visualization chart.
    Chart(Box<ChartSpec>),

    /// 28. Static or interactive node-link flow diagram canvas.
    FlowCanvas(Box<FlowSpec>),

    /// 29. Progressive disclosure wrapper filtered deterministically by [`Node::at_depth`].
    AtDepth { depth: Depth, child: Box<Node> },

    /// 30. Lazily memoized subtree constructed via [`crate::v1::ViewCtx::memo`].
    Memo {
        id: NodeId,
        revision: u64,
        child: Arc<Node>,
    },
}

/// Exact number of variants in the closed [`Node`] enum.
pub const NODE_VARIANT_COUNT: usize = 30;

impl Node {
    /// Constructs a [`Node::Text`] with `TypeRole::Body`.
    #[must_use]
    pub fn text(content: impl Into<RichText>) -> Self {
        Self::Text {
            id: None,
            role: TypeRole::Body,
            content: content.into(),
            wrap: WrapMode::Wrap,
        }
    }

    /// Constructs a [`Node::Text`] with an explicit [`TypeRole`].
    #[must_use]
    pub fn text_role(role: TypeRole, content: impl Into<RichText>) -> Self {
        Self::Text {
            id: None,
            role,
            content: content.into(),
            wrap: WrapMode::Wrap,
        }
    }

    /// Starts an empty vertical [`Node::Stack`].
    #[must_use]
    pub const fn column() -> Self {
        Self::Stack {
            axis: Axis::Vertical,
            gap: Space::None,
            align: Align::Stretch,
            justify: Justify::Start,
            wrap: false,
            padding: Space::None,
            children: Vec::new(),
        }
    }

    /// Starts an empty horizontal [`Node::Stack`].
    #[must_use]
    pub const fn row() -> Self {
        Self::Stack {
            axis: Axis::Horizontal,
            gap: Space::None,
            align: Align::Center,
            justify: Justify::Start,
            wrap: false,
            padding: Space::None,
            children: Vec::new(),
        }
    }

    /// Wraps `self` in [`Node::AtDepth`] so [`Node::at_depth`] includes it only when
    /// `depth.shown_at(requested)`.
    #[must_use]
    pub fn depth(self, depth: Depth) -> Self {
        Self::AtDepth {
            depth,
            child: Box::new(self),
        }
    }

    /// Appends a default [`Flex::Auto`] child to a [`Node::Stack`].
    ///
    /// If called on a non-`Stack` node, wraps both nodes into a vertical [`Node::Stack`].
    #[must_use]
    pub fn with(self, child: impl Into<Node>) -> Self {
        self.with_flex(Flex::Auto, child)
    }

    /// Appends a child with an explicit [`Flex`] rule to a [`Node::Stack`].
    #[must_use]
    pub fn with_flex(mut self, flex: Flex, child: impl Into<Node>) -> Self {
        let child = child.into();
        if matches!(child, Self::Empty) {
            return self;
        }
        match &mut self {
            Self::Stack { children, .. } => {
                children.push(StackItem { flex, node: child });
                self
            }
            Self::Empty => child,
            _ => Self::Stack {
                axis: Axis::Vertical,
                gap: Space::None,
                align: Align::Stretch,
                justify: Justify::Start,
                wrap: false,
                padding: Space::None,
                children: vec![
                    StackItem {
                        flex: Flex::Auto,
                        node: self,
                    },
                    StackItem { flex, node: child },
                ],
            },
        }
    }

    /// Sets the `gap` on a [`Node::Stack`] or [`Node::Grid`].
    #[must_use]
    pub fn gap(mut self, new_gap: Space) -> Self {
        match &mut self {
            Self::Stack { gap, .. } | Self::Grid { gap, .. } => *gap = new_gap,
            _ => {}
        }
        self
    }

    /// Sets cross-axis `align` on a [`Node::Stack`].
    #[must_use]
    pub fn align(mut self, new_align: Align) -> Self {
        if let Self::Stack { align, .. } = &mut self {
            *align = new_align;
        }
        self
    }

    /// Sets main-axis `justify` on a [`Node::Stack`].
    #[must_use]
    pub fn justify(mut self, new_justify: Justify) -> Self {
        if let Self::Stack { justify, .. } = &mut self {
            *justify = new_justify;
        }
        self
    }

    /// Enables or disables wrapping on a [`Node::Stack`].
    #[must_use]
    pub fn wrap_items(mut self, enabled: bool) -> Self {
        if let Self::Stack { wrap, .. } = &mut self {
            *wrap = enabled;
        }
        self
    }

    /// Sets `padding` on a [`Node::Stack`], [`Node::Frame`], or [`Node::Card`].
    #[must_use]
    pub fn padding(mut self, new_padding: Space) -> Self {
        match &mut self {
            Self::Stack { padding, .. }
            | Self::Frame { padding, .. }
            | Self::Card { padding, .. } => *padding = new_padding,
            _ => {}
        }
        self
    }

    /// Returns a canonical stable variant tag name (1-to-1 with all 30 variants).
    #[must_use]
    pub const fn variant_name(&self) -> &'static str {
        match self {
            Self::Empty => "Empty",
            Self::Stack { .. } => "Stack",
            Self::Spacer => "Spacer",
            Self::Grid { .. } => "Grid",
            Self::Split { .. } => "Split",
            Self::Frame { .. } => "Frame",
            Self::ScrollArea { .. } => "ScrollArea",
            Self::Divider { .. } => "Divider",
            Self::Text { .. } => "Text",
            Self::Heading { .. } => "Heading",
            Self::Icon { .. } => "Icon",
            Self::Card { .. } => "Card",
            Self::Disclosure { .. } => "Disclosure",
            Self::Tabs { .. } => "Tabs",
            Self::Callout { .. } => "Callout",
            Self::Button { .. } => "Button",
            Self::TextInput { .. } => "TextInput",
            Self::Select { .. } => "Select",
            Self::Toggle { .. } => "Toggle",
            Self::Menu { .. } => "Menu",
            Self::Badge { .. } => "Badge",
            Self::DataTable { .. } => "DataTable",
            Self::List { .. } => "List",
            Self::Tree { .. } => "Tree",
            Self::CodeBlock { .. } => "CodeBlock",
            Self::Progress { .. } => "Progress",
            Self::Chart(_) => "Chart",
            Self::FlowCanvas(_) => "FlowCanvas",
            Self::AtDepth { .. } => "AtDepth",
            Self::Memo { .. } => "Memo",
        }
    }

    /// Recursively filters nested [`Node::AtDepth`] wrappers against `limit`.
    ///
    /// Nodes wrapped at a deeper level than `limit` collapse to [`Node::Empty`]
    /// (and are pruned from container lists like `Stack`, `Grid`, `Tabs`, and
    /// `Callout.actions`). Non-empty `Stack`/`Grid` containers whose children all
    /// collapse also collapse to [`Node::Empty`].
    ///
    /// Unchanged [`Node::Memo`] subtrees preserve their `Arc` handle in O(1);
    /// mutated [`Node::Memo`] subtrees unwrap `Node::Memo` so host memo caches
    /// keyed on `(NodeId, revision)` can never be poisoned by depth-filtered trees.
    #[must_use]
    pub fn at_depth(&self, limit: Depth) -> Self {
        self.at_depth_checked(limit).unwrap_or_else(|| self.clone())
    }

    fn at_depth_checked(&self, limit: Depth) -> Option<Self> {
        match self {
            Self::AtDepth { depth, child } => {
                if depth.shown_at(limit) {
                    Some(
                        child
                            .at_depth_checked(limit)
                            .unwrap_or_else(|| (**child).clone()),
                    )
                } else {
                    Some(Self::Empty)
                }
            }
            Self::Memo { child, .. } => child.at_depth_checked(limit),
            Self::Stack {
                axis,
                gap,
                align,
                justify,
                wrap,
                padding,
                children,
            } => {
                let mut changed = false;
                let mut filtered = Vec::with_capacity(children.len());
                for item in children {
                    match item.node.at_depth_checked(limit) {
                        None => filtered.push(item.clone()),
                        Some(Self::Empty) => changed = true,
                        Some(node) => {
                            changed = true;
                            filtered.push(StackItem {
                                flex: item.flex,
                                node,
                            });
                        }
                    }
                }
                if !changed {
                    return None;
                }
                if !children.is_empty() && filtered.is_empty() {
                    return Some(Self::Empty);
                }
                Some(Self::Stack {
                    axis: *axis,
                    gap: *gap,
                    align: *align,
                    justify: *justify,
                    wrap: *wrap,
                    padding: *padding,
                    children: filtered,
                })
            }
            Self::Grid {
                columns,
                gap,
                items,
            } => {
                let mut changed = false;
                let mut filtered = Vec::with_capacity(items.len());
                for item in items {
                    match item.node.at_depth_checked(limit) {
                        None => filtered.push(item.clone()),
                        Some(Self::Empty) => changed = true,
                        Some(node) => {
                            changed = true;
                            filtered.push(GridItem {
                                col_span: item.col_span,
                                node,
                            });
                        }
                    }
                }
                if !changed {
                    return None;
                }
                if !items.is_empty() && filtered.is_empty() {
                    return Some(Self::Empty);
                }
                Some(Self::Grid {
                    columns: *columns,
                    gap: *gap,
                    items: filtered,
                })
            }
            Self::Split {
                id,
                axis,
                ratio_percent,
                collapse_below,
                resizable,
                primary,
                secondary,
            } => {
                let p = primary.at_depth_checked(limit);
                let s = secondary.at_depth_checked(limit);
                if p.is_none() && s.is_none() {
                    return None;
                }
                Some(Self::Split {
                    id: id.clone(),
                    axis: *axis,
                    ratio_percent: *ratio_percent,
                    collapse_below: *collapse_below,
                    resizable: *resizable,
                    primary: Box::new(p.unwrap_or_else(|| (**primary).clone())),
                    secondary: Box::new(s.unwrap_or_else(|| (**secondary).clone())),
                })
            }
            Self::Frame {
                max_width,
                padding,
                drop_target,
                child,
            } => {
                let c = child.at_depth_checked(limit)?;
                Some(Self::Frame {
                    max_width: *max_width,
                    padding: *padding,
                    drop_target: drop_target.clone(),
                    child: Box::new(c),
                })
            }
            Self::ScrollArea {
                id,
                label,
                anchor,
                sticky_header,
                sticky_footer,
                child,
            } => {
                let (h_chg, new_h) = filter_opt_box_checked(sticky_header.as_deref(), limit);
                let (f_chg, new_f) = filter_opt_box_checked(sticky_footer.as_deref(), limit);
                let c = child.at_depth_checked(limit);
                if !h_chg && !f_chg && c.is_none() {
                    return None;
                }
                Some(Self::ScrollArea {
                    id: id.clone(),
                    label: label.clone(),
                    anchor: anchor.clone(),
                    sticky_header: new_h,
                    sticky_footer: new_f,
                    child: Box::new(c.unwrap_or_else(|| (**child).clone())),
                })
            }
            Self::Divider { axis, label } => {
                let (l_chg, new_l) = filter_opt_box_checked(label.as_deref(), limit);
                if !l_chg {
                    return None;
                }
                Some(Self::Divider {
                    axis: *axis,
                    label: new_l,
                })
            }
            Self::Heading {
                level,
                title,
                subtitle,
                trailing,
            } => {
                let t = title.at_depth_checked(limit);
                let (s_chg, new_s) = filter_opt_box_checked(subtitle.as_deref(), limit);
                let (tr_chg, new_tr) = filter_opt_box_checked(trailing.as_deref(), limit);
                if t.is_none() && !s_chg && !tr_chg {
                    return None;
                }
                Some(Self::Heading {
                    level: *level,
                    title: Box::new(t.unwrap_or_else(|| (**title).clone())),
                    subtitle: new_s,
                    trailing: new_tr,
                })
            }
            Self::Card {
                id,
                surface,
                padding,
                header,
                body,
                footer,
                interactive,
                selected,
                disabled,
            } => {
                let (h_chg, new_h) = filter_opt_box_checked(header.as_deref(), limit);
                let b = body.at_depth_checked(limit);
                let (f_chg, new_f) = filter_opt_box_checked(footer.as_deref(), limit);
                if !h_chg && b.is_none() && !f_chg {
                    return None;
                }
                Some(Self::Card {
                    id: id.clone(),
                    surface: *surface,
                    padding: *padding,
                    header: new_h,
                    body: Box::new(b.unwrap_or_else(|| (**body).clone())),
                    footer: new_f,
                    interactive: *interactive,
                    selected: *selected,
                    disabled: *disabled,
                })
            }
            Self::Disclosure {
                id,
                open,
                summary,
                body,
                disabled,
            } => {
                let s = summary.at_depth_checked(limit);
                let b = body.at_depth_checked(limit);
                if s.is_none() && b.is_none() {
                    return None;
                }
                Some(Self::Disclosure {
                    id: id.clone(),
                    open: *open,
                    summary: Box::new(s.unwrap_or_else(|| (**summary).clone())),
                    body: Box::new(b.unwrap_or_else(|| (**body).clone())),
                    disabled: *disabled,
                })
            }
            Self::Tabs {
                id,
                style,
                active,
                tabs,
                panel,
            } => {
                let mut changed = false;
                let mut new_tabs = Vec::with_capacity(tabs.len());
                for t in tabs {
                    let lbl = t.label.at_depth_checked(limit);
                    let (b_chg, new_badge) = match &t.badge {
                        None => (false, None),
                        Some(b) => match b.at_depth_checked(limit) {
                            None => (false, Some(b.clone())),
                            Some(Self::Empty) => (true, None),
                            Some(nb) => (true, Some(nb)),
                        },
                    };
                    if lbl.is_some() || b_chg {
                        changed = true;
                    }
                    let final_lbl = lbl.unwrap_or_else(|| t.label.clone());
                    if matches!(final_lbl, Self::Empty) {
                        changed = true;
                        continue;
                    }
                    new_tabs.push(TabItem {
                        id: t.id.clone(),
                        key: t.key.clone(),
                        label: final_lbl,
                        badge: new_badge,
                        disabled: t.disabled,
                    });
                }
                let p = panel.at_depth_checked(limit);
                if !changed && p.is_none() {
                    return None;
                }
                Some(Self::Tabs {
                    id: id.clone(),
                    style: *style,
                    active: active.clone(),
                    tabs: new_tabs,
                    panel: Box::new(p.unwrap_or_else(|| (**panel).clone())),
                })
            }
            Self::Callout {
                id,
                tone,
                icon,
                title,
                body,
                actions,
                dismissible,
            } => {
                let (t_chg, new_t) = filter_opt_box_checked(title.as_deref(), limit);
                let b = body.at_depth_checked(limit);
                let mut a_chg = false;
                let mut new_actions = Vec::with_capacity(actions.len());
                for a in actions {
                    match a.at_depth_checked(limit) {
                        None => new_actions.push(a.clone()),
                        Some(Self::Empty) => a_chg = true,
                        Some(na) => {
                            a_chg = true;
                            new_actions.push(na);
                        }
                    }
                }
                if !t_chg && b.is_none() && !a_chg {
                    return None;
                }
                Some(Self::Callout {
                    id: id.clone(),
                    tone: *tone,
                    icon: *icon,
                    title: new_t,
                    body: Box::new(b.unwrap_or_else(|| (**body).clone())),
                    actions: new_actions,
                    dismissible: *dismissible,
                })
            }
            Self::Button {
                id,
                variant,
                tone,
                size,
                label,
                icon,
                shortcut,
                disabled,
                loading,
                hint,
            } => {
                let l = label.at_depth_checked(limit);
                let (h_chg, new_h) = filter_opt_box_checked(hint.as_deref(), limit);
                if l.is_none() && !h_chg {
                    return None;
                }
                Some(Self::Button {
                    id: id.clone(),
                    variant: *variant,
                    tone: *tone,
                    size: *size,
                    label: Box::new(l.unwrap_or_else(|| (**label).clone())),
                    icon: *icon,
                    shortcut: *shortcut,
                    disabled: *disabled,
                    loading: *loading,
                    hint: new_h,
                })
            }
            Self::Toggle {
                id,
                kind,
                state,
                label,
                description,
                field_meta,
                disabled,
                invalid,
            } => {
                let l = label.at_depth_checked(limit);
                let (d_chg, new_d) = filter_opt_box_checked(description.as_deref(), limit);
                if l.is_none() && !d_chg {
                    return None;
                }
                Some(Self::Toggle {
                    id: id.clone(),
                    kind: *kind,
                    state: *state,
                    label: Box::new(l.unwrap_or_else(|| (**label).clone())),
                    description: new_d,
                    field_meta: field_meta.clone(),
                    disabled: *disabled,
                    invalid: *invalid,
                })
            }
            Self::DataTable {
                id,
                label,
                columns,
                rows,
                virtual_window,
                sticky_header,
                empty,
            } => {
                let mut r_chg = false;
                let mut new_rows = Vec::with_capacity(rows.len());
                for r in rows {
                    let mut cells = Vec::with_capacity(r.cells.len());
                    for c in &r.cells {
                        match c.at_depth_checked(limit) {
                            None => cells.push(c.clone()),
                            Some(nc) => {
                                r_chg = true;
                                cells.push(nc);
                            }
                        }
                    }
                    new_rows.push(TableRow {
                        id: r.id.clone(),
                        cells,
                        selected: r.selected,
                        disabled: r.disabled,
                    });
                }
                let (e_chg, new_e) = filter_opt_box_checked(empty.as_deref(), limit);
                if !r_chg && !e_chg {
                    return None;
                }
                Some(Self::DataTable {
                    id: id.clone(),
                    label: label.clone(),
                    columns: columns.clone(),
                    rows: new_rows,
                    virtual_window: *virtual_window,
                    sticky_header: *sticky_header,
                    empty: new_e,
                })
            }
            Self::List {
                id,
                label,
                items,
                virtual_window,
                empty,
            } => {
                let mut i_chg = false;
                let mut new_items = Vec::with_capacity(items.len());
                for item in items {
                    match item.content.at_depth_checked(limit) {
                        None => new_items.push(item.clone()),
                        Some(Self::Empty) => i_chg = true,
                        Some(content) => {
                            i_chg = true;
                            new_items.push(ListItem {
                                id: item.id.clone(),
                                content,
                                selected: item.selected,
                                disabled: item.disabled,
                            });
                        }
                    }
                }
                let (e_chg, new_e) = filter_opt_box_checked(empty.as_deref(), limit);
                if !i_chg && !e_chg {
                    return None;
                }
                Some(Self::List {
                    id: id.clone(),
                    label: label.clone(),
                    items: new_items,
                    virtual_window: *virtual_window,
                    empty: new_e,
                })
            }
            Self::Tree { id, label, nodes } => {
                let new_nodes = filter_tree_nodes_checked(nodes, limit)?;
                Some(Self::Tree {
                    id: id.clone(),
                    label: label.clone(),
                    nodes: new_nodes,
                })
            }
            Self::CodeBlock {
                id,
                title,
                caption,
                language,
                copy_text,
                lines,
                virtual_window,
            } => {
                let mut l_chg = false;
                let mut new_lines = Vec::with_capacity(lines.len());
                for l in lines {
                    let (u_chg, new_u) = filter_opt_box_checked(l.under.as_deref(), limit);
                    if u_chg {
                        l_chg = true;
                    }
                    new_lines.push(CodeLine {
                        line: l.line.clone(),
                        number: l.number,
                        base: l.base,
                        head: l.head,
                        role: l.role,
                        marked: l.marked,
                        id: l.id.clone(),
                        under: new_u,
                    });
                }
                if !l_chg {
                    return None;
                }
                Some(Self::CodeBlock {
                    id: id.clone(),
                    title: title.clone(),
                    caption: caption.clone(),
                    language: language.clone(),
                    copy_text: copy_text.clone(),
                    lines: new_lines,
                    virtual_window: *virtual_window,
                })
            }
            // Leaf variants with no child `Node`s.
            Self::Empty
            | Self::Spacer
            | Self::Text { .. }
            | Self::Icon { .. }
            | Self::TextInput { .. }
            | Self::Select { .. }
            | Self::Menu { .. }
            | Self::Badge { .. }
            | Self::Progress { .. }
            | Self::Chart(_)
            | Self::FlowCanvas(_) => None,
        }
    }
}

fn filter_opt_box_checked(opt: Option<&Node>, limit: Depth) -> (bool, Option<Box<Node>>) {
    let Some(node) = opt else {
        return (false, None);
    };
    match node.at_depth_checked(limit) {
        None => (false, Some(Box::new(node.clone()))),
        Some(Node::Empty) => (true, None),
        Some(filtered) => (true, Some(Box::new(filtered))),
    }
}

fn filter_tree_nodes_checked(nodes: &[TreeNode], limit: Depth) -> Option<Vec<TreeNode>> {
    let mut changed = false;
    let mut out = Vec::with_capacity(nodes.len());
    for n in nodes {
        let lbl = n.label.at_depth_checked(limit);
        let kids = filter_tree_nodes_checked(&n.children, limit);
        if lbl.is_some() || kids.is_some() {
            changed = true;
        }
        let final_lbl = lbl.unwrap_or_else(|| n.label.clone());
        if matches!(final_lbl, Node::Empty) {
            changed = true;
            continue;
        }
        out.push(TreeNode {
            id: n.id.clone(),
            label: final_lbl,
            icon: n.icon,
            expanded: n.expanded,
            selected: n.selected,
            children: kids.unwrap_or_else(|| n.children.clone()),
        });
    }
    changed.then_some(out)
}

impl From<&str> for Node {
    fn from(s: &str) -> Self {
        Self::text(s)
    }
}

impl From<String> for Node {
    fn from(s: String) -> Self {
        Self::text(s)
    }
}

impl From<RichText> for Node {
    fn from(rt: RichText) -> Self {
        Self::text(rt)
    }
}
