//! Built-in composite [`Component`]s built purely on top of the 30-variant [`Node`] IR.
//!
//! Because these compose standard [`Node`] primitives, zero per-host rendering
//! code is needed for `Form`, `FormField`, `KeyValue`, `Copyable`, `ActionBar`,
//! `ShortcutList`, `EmptyState`, `Avatar`, or `StatCard`.

use std::sync::Arc;

use surco_tokens::v2::{Space, Tone, TypeRole};

use crate::v1::chart::{ChartHeight, ChartKind, ChartPoint, ChartSeries, ChartSpec, SeriesTone};
use crate::v1::env::{Component, ViewCtx};
use crate::v1::icon::IconKind;
use crate::v1::id::{NodeId, Strings};
use crate::v1::node::{
    Align, BadgeVariant, ButtonVariant, CardSurface, CodeLine, ControlSize, FieldMeta, Flex,
    GridColumns, GridItem, Justify, ListItem, MenuEntry, Node, StackItem, TabItem, TableColumn,
    TableRow, TrackSize, TreeNode,
};
use crate::v1::shortcut::{KeyLabelStyle, Shortcut};
use crate::v1::text::{RichText, TextRun, WrapMode};

/// Vertical form container that groups fields with consistent spacing and
/// propagates container-level `disabled` into all child interactive controls.
#[derive(Debug, Clone)]
pub struct Form {
    pub gap: Space,
    pub disabled: bool,
    pub fields: Vec<Node>,
    pub footer: Option<Node>,
}

impl Default for Form {
    fn default() -> Self {
        Self::new()
    }
}

impl Form {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            gap: Space::Md,
            disabled: false,
            fields: Vec::new(),
            footer: None,
        }
    }

    #[must_use]
    pub const fn gap(mut self, gap: Space) -> Self {
        self.gap = gap;
        self
    }

    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn field(mut self, field: impl Into<Node>) -> Self {
        self.fields.push(field.into());
        self
    }

    #[must_use]
    pub fn footer(mut self, footer: impl Into<Node>) -> Self {
        self.footer = Some(footer.into());
        self
    }
}

impl Component for Form {
    fn render(&self, _cx: &ViewCtx<'_>) -> Node {
        let mut col = Node::column().gap(self.gap);
        for field in &self.fields {
            let child = if self.disabled {
                propagate_disabled(field.clone())
            } else {
                field.clone()
            };
            col = col.with(child);
        }
        if let Some(footer) = &self.footer {
            let child = if self.disabled {
                propagate_disabled(footer.clone())
            } else {
                footer.clone()
            };
            col = col.with(child);
        }
        col
    }
}

/// Accessible form field wrapper pairing a label, optional required indicator,
/// inner control (`TextInput`, `Select`, or `Toggle`), optional description,
/// and optional validation error — automatically wiring [`FieldMeta`] IDs.
#[derive(Debug, Clone)]
pub struct FormField {
    pub segment: String,
    pub label: String,
    pub required: bool,
    pub description: Option<String>,
    pub error: Option<String>,
    pub control: Node,
}

impl FormField {
    #[must_use]
    pub fn new(segment: impl Into<String>, label: impl Into<String>, control: Node) -> Self {
        Self {
            segment: segment.into(),
            label: label.into(),
            required: false,
            description: None,
            error: None,
            control,
        }
    }

    #[must_use]
    pub const fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    #[must_use]
    pub fn error(mut self, error: impl Into<String>) -> Self {
        self.error = Some(error.into());
        self
    }
}

impl Component for FormField {
    fn render(&self, cx: &ViewCtx<'_>) -> Node {
        let field_cx = cx.scoped(&self.segment);
        let label_id = field_cx.id("label");
        let desc_id = self.description.as_ref().map(|_| field_cx.id("desc"));
        let err_id = self.error.as_ref().map(|_| field_cx.id("error"));

        let mut described_by = Vec::new();
        if let Some(id) = &desc_id {
            described_by.push(id.clone());
        }
        if let Some(id) = &err_id {
            described_by.push(id.clone());
        }

        let meta = FieldMeta {
            labelled_by: Some(label_id.clone()),
            described_by,
            required: self.required,
        };
        let has_error = self.error.is_some();
        let control = attach_field_meta(self.control.clone(), meta, has_error);

        let mut label_text = RichText::new().push_run(TextRun::plain(self.label.clone()));
        if self.required {
            label_text = label_text.push_run(TextRun::plain(" *").tone(Tone::Danger));
        }

        let mut col = Node::column().gap(Space::Xs).with(Node::Text {
            id: Some(label_id),
            role: TypeRole::Label,
            content: label_text,
            wrap: WrapMode::Wrap,
        });
        col = col.with(control);
        if let (Some(id), Some(desc)) = (desc_id, &self.description) {
            col = col.with(Node::Text {
                id: Some(id),
                role: TypeRole::Caption,
                content: RichText::toned(Tone::Muted, desc.clone()),
                wrap: WrapMode::Wrap,
            });
        }
        if let (Some(id), Some(err)) = (err_id, &self.error) {
            col = col.with(Node::Text {
                id: Some(id),
                role: TypeRole::Caption,
                content: RichText::toned(Tone::Danger, err.clone()),
                wrap: WrapMode::Wrap,
            });
        }
        col
    }
}

fn attach_field_meta(control: Node, meta: FieldMeta, invalid: bool) -> Node {
    attach_field_meta_inner(control, &meta, invalid).0
}

fn attach_field_meta_inner(control: Node, meta: &FieldMeta, invalid: bool) -> (Node, bool) {
    match control {
        Node::TextInput {
            id,
            kind,
            label,
            value,
            selection,
            placeholder,
            disabled,
            read_only,
            invalid: inv,
            max_len,
            clearable,
            ..
        } => (
            Node::TextInput {
                id,
                kind,
                label,
                value,
                selection,
                placeholder,
                field_meta: Some(meta.clone()),
                disabled,
                read_only,
                invalid: inv || invalid,
                max_len,
                clearable,
            },
            true,
        ),
        Node::Select {
            id,
            label,
            mode,
            multiple,
            options,
            selected,
            placeholder,
            filter,
            disabled,
            invalid: inv,
            ..
        } => (
            Node::Select {
                id,
                label,
                mode,
                multiple,
                options,
                selected,
                placeholder,
                filter,
                field_meta: Some(meta.clone()),
                disabled,
                invalid: inv || invalid,
            },
            true,
        ),
        Node::Toggle {
            id,
            kind,
            state,
            label,
            description,
            disabled,
            invalid: inv,
            ..
        } => (
            Node::Toggle {
                id,
                kind,
                state,
                label,
                description,
                field_meta: Some(meta.clone()),
                disabled,
                invalid: inv || invalid,
            },
            true,
        ),
        Node::AtDepth { depth, child } => {
            let (new_child, attached) = attach_field_meta_inner(*child, meta, invalid);
            (
                Node::AtDepth {
                    depth,
                    child: Box::new(new_child),
                },
                attached,
            )
        }
        Node::Frame {
            max_width,
            padding,
            drop_target,
            child,
        } => {
            let (new_child, attached) = attach_field_meta_inner(*child, meta, invalid);
            (
                Node::Frame {
                    max_width,
                    padding,
                    drop_target,
                    child: Box::new(new_child),
                },
                attached,
            )
        }
        Node::Memo {
            id,
            revision,
            child,
        } => {
            let (new_child, attached) = attach_field_meta_inner((*child).clone(), meta, invalid);
            if attached {
                // Unwrap Memo when mutated so host memo caches cannot be poisoned.
                (new_child, true)
            } else {
                (
                    Node::Memo {
                        id,
                        revision,
                        child,
                    },
                    false,
                )
            }
        }
        Node::Stack {
            axis,
            gap,
            align,
            justify,
            wrap,
            padding,
            children,
        } => {
            let mut attached = false;
            let mut new_children = Vec::with_capacity(children.len());
            for item in children {
                if attached {
                    new_children.push(item);
                } else {
                    let (node, did_attach) = attach_field_meta_inner(item.node, meta, invalid);
                    attached = did_attach;
                    new_children.push(StackItem {
                        flex: item.flex,
                        node,
                    });
                }
            }
            (
                Node::Stack {
                    axis,
                    gap,
                    align,
                    justify,
                    wrap,
                    padding,
                    children: new_children,
                },
                attached,
            )
        }
        other => (other, false),
    }
}

/// Recursively propagates container-level `disabled = true` onto all child
/// interactive controls and containers.
///
/// Unwraps [`Node::Memo`] so host memo caches keyed on `(NodeId, revision)` are
/// never poisoned by disabled clones.
#[must_use]
pub fn propagate_disabled(node: Node) -> Node {
    match node {
        Node::Button {
            id,
            variant,
            tone,
            size,
            label,
            icon,
            shortcut,
            loading,
            hint,
            ..
        } => Node::Button {
            id,
            variant,
            tone,
            size,
            label: Box::new(propagate_disabled(*label)),
            icon,
            shortcut,
            disabled: true,
            loading,
            hint: hint.map(|h| Box::new(propagate_disabled(*h))),
        },
        Node::TextInput {
            id,
            kind,
            label,
            value,
            selection,
            placeholder,
            field_meta,
            read_only,
            invalid,
            max_len,
            clearable,
            ..
        } => Node::TextInput {
            id,
            kind,
            label,
            value,
            selection,
            placeholder,
            field_meta,
            disabled: true,
            read_only,
            invalid,
            max_len,
            clearable,
        },
        Node::Select {
            id,
            label,
            mode,
            multiple,
            options,
            selected,
            placeholder,
            filter,
            field_meta,
            invalid,
            ..
        } => Node::Select {
            id,
            label,
            mode,
            multiple,
            options,
            selected,
            placeholder,
            filter,
            field_meta,
            disabled: true,
            invalid,
        },
        Node::Toggle {
            id,
            kind,
            state,
            label,
            description,
            field_meta,
            invalid,
            ..
        } => Node::Toggle {
            id,
            kind,
            state,
            label: Box::new(propagate_disabled(*label)),
            description: description.map(|d| Box::new(propagate_disabled(*d))),
            field_meta,
            disabled: true,
            invalid,
        },
        Node::Menu { id, label, entries } => Node::Menu {
            id,
            label,
            entries: propagate_disabled_menu_entries(entries),
        },
        Node::Heading {
            level,
            title,
            subtitle,
            trailing,
        } => Node::Heading {
            level,
            title: Box::new(propagate_disabled(*title)),
            subtitle: subtitle.map(|s| Box::new(propagate_disabled(*s))),
            trailing: trailing.map(|t| Box::new(propagate_disabled(*t))),
        },
        Node::Divider { axis, label } => Node::Divider {
            axis,
            label: label.map(|l| Box::new(propagate_disabled(*l))),
        },
        Node::Disclosure {
            id,
            open,
            summary,
            body,
            ..
        } => Node::Disclosure {
            id,
            open,
            summary: Box::new(propagate_disabled(*summary)),
            body: Box::new(propagate_disabled(*body)),
            disabled: true,
        },
        Node::Card {
            id,
            surface,
            padding,
            header,
            body,
            footer,
            interactive,
            selected,
            ..
        } => Node::Card {
            id,
            surface,
            padding,
            header: header.map(|h| Box::new(propagate_disabled(*h))),
            body: Box::new(propagate_disabled(*body)),
            footer: footer.map(|f| Box::new(propagate_disabled(*f))),
            interactive,
            selected,
            disabled: true,
        },
        Node::Stack {
            axis,
            gap,
            align,
            justify,
            wrap,
            padding,
            children,
        } => Node::Stack {
            axis,
            gap,
            align,
            justify,
            wrap,
            padding,
            children: children
                .into_iter()
                .map(|item| StackItem {
                    flex: item.flex,
                    node: propagate_disabled(item.node),
                })
                .collect(),
        },
        Node::Grid {
            columns,
            gap,
            items,
        } => Node::Grid {
            columns,
            gap,
            items: items
                .into_iter()
                .map(|item| GridItem {
                    col_span: item.col_span,
                    node: propagate_disabled(item.node),
                })
                .collect(),
        },
        Node::Frame {
            max_width,
            padding,
            drop_target,
            child,
        } => Node::Frame {
            max_width,
            padding,
            drop_target,
            child: Box::new(propagate_disabled(*child)),
        },
        Node::Split {
            id,
            axis,
            ratio_percent,
            collapse_below,
            resizable,
            primary,
            secondary,
        } => Node::Split {
            id,
            axis,
            ratio_percent,
            collapse_below,
            resizable,
            primary: Box::new(propagate_disabled(*primary)),
            secondary: Box::new(propagate_disabled(*secondary)),
        },
        Node::ScrollArea {
            id,
            label,
            anchor,
            sticky_header,
            sticky_footer,
            child,
        } => Node::ScrollArea {
            id,
            label,
            anchor,
            sticky_header: sticky_header.map(|h| Box::new(propagate_disabled(*h))),
            sticky_footer: sticky_footer.map(|f| Box::new(propagate_disabled(*f))),
            child: Box::new(propagate_disabled(*child)),
        },
        Node::Tabs {
            id,
            style,
            active,
            tabs,
            panel,
        } => Node::Tabs {
            id,
            style,
            active,
            tabs: tabs
                .into_iter()
                .map(|t| TabItem {
                    id: t.id,
                    key: t.key,
                    label: propagate_disabled(t.label),
                    badge: t.badge.map(propagate_disabled),
                    disabled: true,
                })
                .collect(),
            panel: Box::new(propagate_disabled(*panel)),
        },
        Node::List {
            id,
            label,
            items,
            virtual_window,
            empty,
        } => Node::List {
            id,
            label,
            items: items
                .into_iter()
                .map(|item| ListItem {
                    id: item.id,
                    content: propagate_disabled(item.content),
                    selected: item.selected,
                    disabled: true,
                })
                .collect(),
            virtual_window,
            empty: empty.map(|e| Box::new(propagate_disabled(*e))),
        },
        Node::DataTable {
            id,
            label,
            columns,
            rows,
            virtual_window,
            sticky_header,
            empty,
        } => Node::DataTable {
            id,
            label,
            columns,
            rows: rows
                .into_iter()
                .map(|row| TableRow {
                    id: row.id,
                    cells: row.cells.into_iter().map(propagate_disabled).collect(),
                    selected: row.selected,
                    disabled: true,
                })
                .collect(),
            virtual_window,
            sticky_header,
            empty: empty.map(|e| Box::new(propagate_disabled(*e))),
        },
        Node::Tree { id, label, nodes } => Node::Tree {
            id,
            label,
            nodes: propagate_disabled_tree_nodes(nodes),
        },
        Node::CodeBlock {
            id,
            title,
            caption,
            language,
            copy_text,
            lines,
            virtual_window,
        } => Node::CodeBlock {
            id,
            title,
            caption,
            language,
            copy_text,
            lines: lines
                .into_iter()
                .map(|l| CodeLine {
                    under: l.under.map(|u| Box::new(propagate_disabled(*u))),
                    ..l
                })
                .collect(),
            virtual_window,
        },
        Node::Callout {
            id,
            tone,
            icon,
            title,
            body,
            actions,
            dismissible,
        } => Node::Callout {
            id,
            tone,
            icon,
            title: title.map(|t| Box::new(propagate_disabled(*t))),
            body: Box::new(propagate_disabled(*body)),
            actions: actions.into_iter().map(propagate_disabled).collect(),
            dismissible,
        },
        Node::FlowCanvas(mut spec) => {
            spec.interactive = false;
            Node::FlowCanvas(spec)
        }
        Node::AtDepth { depth, child } => Node::AtDepth {
            depth,
            child: Box::new(propagate_disabled(*child)),
        },
        Node::Memo { child, .. } => propagate_disabled(Arc::unwrap_or_clone(child)),
        other @ (Node::Empty
        | Node::Spacer
        | Node::Text { .. }
        | Node::Icon { .. }
        | Node::Badge { .. }
        | Node::Progress { .. }
        | Node::Chart(_)) => other,
    }
}

fn propagate_disabled_menu_entries(entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    entries
        .into_iter()
        .map(|entry| match entry {
            MenuEntry::Item {
                id,
                label,
                icon,
                shortcut,
                tone,
                checked,
                ..
            } => MenuEntry::Item {
                id,
                label,
                icon,
                shortcut,
                tone,
                disabled: true,
                checked,
            },
            MenuEntry::Group { label, entries } => MenuEntry::Group {
                label,
                entries: propagate_disabled_menu_entries(entries),
            },
            MenuEntry::Separator => MenuEntry::Separator,
        })
        .collect()
}

fn propagate_disabled_tree_nodes(nodes: Vec<TreeNode>) -> Vec<TreeNode> {
    nodes
        .into_iter()
        .map(|n| TreeNode {
            id: n.id,
            label: propagate_disabled(n.label),
            icon: n.icon,
            expanded: n.expanded,
            selected: n.selected,
            children: propagate_disabled_tree_nodes(n.children),
        })
        .collect()
}

/// Layout mode for [`KeyValue`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum KeyValueLayout {
    /// Two-column semantic [`Node::DataTable`] for crisp alignment.
    #[default]
    Table,
    /// Responsive multi-column [`Node::Grid`] of stacked label/value pairs.
    Grid,
}

/// One label-value pair inside [`KeyValue`].
#[derive(Debug, Clone)]
pub struct KeyValueRow {
    pub key: String,
    pub value: Node,
}

/// Structured key/value facts table or responsive summary grid supporting rich [`Node`] values.
#[derive(Debug, Clone)]
pub struct KeyValue {
    pub id: NodeId,
    pub label: String,
    pub layout: KeyValueLayout,
    pub rows: Vec<KeyValueRow>,
}

impl KeyValue {
    #[must_use]
    pub fn new(id: NodeId, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            layout: KeyValueLayout::Table,
            rows: Vec::new(),
        }
    }

    #[must_use]
    pub const fn layout(mut self, layout: KeyValueLayout) -> Self {
        self.layout = layout;
        self
    }

    #[must_use]
    pub fn row(mut self, key: impl Into<String>, value: impl Into<Node>) -> Self {
        self.rows.push(KeyValueRow {
            key: key.into(),
            value: value.into(),
        });
        self
    }
}

impl Component for KeyValue {
    fn render(&self, _cx: &ViewCtx<'_>) -> Node {
        match self.layout {
            KeyValueLayout::Table => Node::DataTable {
                id: self.id.clone(),
                label: self.label.clone(),
                columns: vec![
                    TableColumn::new("key", "Property"),
                    TableColumn::new("value", "Value"),
                ],
                rows: self
                    .rows
                    .iter()
                    .map(|r| {
                        TableRow::new(vec![
                            Node::text_role(
                                TypeRole::Label,
                                RichText::toned(Tone::Muted, r.key.clone()),
                            ),
                            r.value.clone(),
                        ])
                    })
                    .collect(),
                virtual_window: None,
                sticky_header: false,
                empty: None,
            },
            KeyValueLayout::Grid => Node::Grid {
                columns: GridColumns::Responsive(TrackSize::Sm),
                gap: Space::Md,
                items: self
                    .rows
                    .iter()
                    .map(|r| {
                        GridItem::new(
                            Node::column()
                                .gap(Space::Xxs)
                                .with(Node::text_role(
                                    TypeRole::Caption,
                                    RichText::toned(Tone::Muted, r.key.clone()),
                                ))
                                .with(r.value.clone()),
                        )
                    })
                    .collect(),
            },
        }
    }
}

/// Copyable monospace snippet card with a ghost copy button and transient copied state.
#[derive(Debug, Clone)]
pub struct Copyable {
    pub copy_id: NodeId,
    pub text: String,
    pub copied: bool,
    pub strings: Strings,
}

impl Copyable {
    #[must_use]
    pub fn new(copy_id: NodeId, text: impl Into<String>) -> Self {
        Self {
            copy_id,
            text: text.into(),
            copied: false,
            strings: Strings::english(),
        }
    }

    #[must_use]
    pub const fn copied(mut self, copied: bool) -> Self {
        self.copied = copied;
        self
    }

    #[must_use]
    pub fn strings(mut self, strings: Strings) -> Self {
        self.strings = strings;
        self
    }
}

impl Component for Copyable {
    fn render(&self, _cx: &ViewCtx<'_>) -> Node {
        let button_label = if self.copied {
            self.strings.copied.clone()
        } else {
            self.strings.copy.clone()
        };
        let button_icon = if self.copied {
            IconKind::Check
        } else {
            IconKind::Copy
        };
        let tone = if self.copied {
            Tone::Success
        } else {
            Tone::Default
        };
        let row = Node::row()
            .gap(Space::Sm)
            .align(Align::Center)
            .with_flex(
                Flex::Grow(1),
                Node::Text {
                    id: None,
                    role: TypeRole::Code,
                    content: RichText::plain(self.text.clone()),
                    wrap: WrapMode::Truncate,
                },
            )
            .with(Node::Button {
                id: self.copy_id.clone(),
                variant: ButtonVariant::Ghost,
                tone,
                size: ControlSize::Sm,
                label: Box::new(Node::text(button_label)),
                icon: Some(button_icon),
                shortcut: None,
                disabled: false,
                loading: false,
                hint: None,
            });
        Node::Card {
            id: None,
            surface: CardSurface::Subtle,
            padding: Space::Sm,
            header: None,
            body: Box::new(row),
            footer: None,
            interactive: false,
            selected: false,
            disabled: false,
        }
    }
}

/// Horizontal group of related action controls (buttons, menus, or links).
#[derive(Debug, Clone)]
pub struct ActionBar {
    pub gap: Space,
    pub justify: Justify,
    pub wrap: bool,
    pub items: Vec<Node>,
}

impl Default for ActionBar {
    fn default() -> Self {
        Self::new()
    }
}

impl ActionBar {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            gap: Space::Sm,
            justify: Justify::Start,
            wrap: true,
            items: Vec::new(),
        }
    }

    #[must_use]
    pub const fn justify(mut self, justify: Justify) -> Self {
        self.justify = justify;
        self
    }

    #[must_use]
    pub fn item(mut self, node: impl Into<Node>) -> Self {
        self.items.push(node.into());
        self
    }
}

impl Component for ActionBar {
    fn render(&self, _cx: &ViewCtx<'_>) -> Node {
        let mut row = Node::row()
            .gap(self.gap)
            .justify(self.justify)
            .wrap_items(self.wrap);
        for item in &self.items {
            row = row.with(item.clone());
        }
        row
    }
}

/// One keyboard shortcut legend entry inside [`ShortcutList`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ShortcutItem {
    pub shortcut: Shortcut,
    pub description: String,
}

/// Clean keyboard shortcut reference list rendering each key cap once (never duplicating key labels).
#[derive(Debug, Clone)]
pub struct ShortcutList {
    pub style: KeyLabelStyle,
    pub items: Vec<ShortcutItem>,
}

impl ShortcutList {
    #[must_use]
    pub const fn new(style: KeyLabelStyle) -> Self {
        Self {
            style,
            items: Vec::new(),
        }
    }

    #[must_use]
    pub fn item(mut self, shortcut: Shortcut, description: impl Into<String>) -> Self {
        self.items.push(ShortcutItem {
            shortcut,
            description: description.into(),
        });
        self
    }
}

impl Component for ShortcutList {
    fn render(&self, _cx: &ViewCtx<'_>) -> Node {
        let mut row = Node::row().gap(Space::Md).wrap_items(true);
        for entry in &self.items {
            let pair = Node::row()
                .gap(Space::Xs)
                .align(Align::Center)
                .with(Node::Badge {
                    variant: BadgeVariant::Outline,
                    tone: Tone::Muted,
                    icon: None,
                    dot: false,
                    label: entry.shortcut.format_label(self.style),
                    remove_id: None,
                })
                .with(Node::text_role(
                    TypeRole::Caption,
                    RichText::toned(Tone::Muted, entry.description.clone()),
                ));
            row = row.with(pair);
        }
        row
    }
}

/// Centered empty-state placeholder with icon, heading, muted explanation, and optional CTA.
#[derive(Debug, Clone)]
pub struct EmptyState {
    pub icon: IconKind,
    pub title: String,
    pub description: Option<String>,
    pub action: Option<Node>,
}

impl EmptyState {
    #[must_use]
    pub fn new(icon: IconKind, title: impl Into<String>) -> Self {
        Self {
            icon,
            title: title.into(),
            description: None,
            action: None,
        }
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl Into<Node>) -> Self {
        self.action = Some(action.into());
        self
    }
}

impl Component for EmptyState {
    fn render(&self, _cx: &ViewCtx<'_>) -> Node {
        let mut col = Node::column()
            .gap(Space::Sm)
            .align(Align::Center)
            .padding(Space::Xl)
            .with(Node::Icon {
                icon: self.icon,
                tone: Tone::Muted,
                size: ControlSize::Lg,
                label: None,
            })
            .with(Node::Heading {
                level: None,
                title: Box::new(Node::text(self.title.clone())),
                subtitle: None,
                trailing: None,
            });
        if let Some(desc) = &self.description {
            col = col.with(Node::text_role(
                TypeRole::Body,
                RichText::toned(Tone::Muted, desc.clone()),
            ));
        }
        if let Some(action) = &self.action {
            col = col.with(action.clone());
        }
        col
    }
}

/// Compact initials or icon avatar rendered over a soft semantic [`Node::Badge`].
#[derive(Debug, Clone)]
pub struct Avatar {
    pub initials: String,
    pub icon: Option<IconKind>,
    pub tone: Tone,
}

impl Avatar {
    #[must_use]
    pub fn initials(initials: impl Into<String>, tone: Tone) -> Self {
        Self {
            initials: initials.into(),
            icon: None,
            tone,
        }
    }

    #[must_use]
    pub const fn icon(icon: IconKind, tone: Tone) -> Self {
        Self {
            initials: String::new(),
            icon: Some(icon),
            tone,
        }
    }
}

impl Component for Avatar {
    fn render(&self, _cx: &ViewCtx<'_>) -> Node {
        Node::Badge {
            variant: BadgeVariant::Soft,
            tone: self.tone,
            icon: self.icon,
            dot: false,
            label: self.initials.clone(),
            remove_id: None,
        }
    }
}

/// KPI summary card composing label, large tabular metric, optional delta badge,
/// and optional sparkline chart.
#[derive(Debug, Clone)]
pub struct StatCard {
    pub id: NodeId,
    pub label: String,
    pub value: String,
    pub delta: Option<(String, Tone)>,
    pub sparkline: Option<Vec<f64>>,
    pub tone: Tone,
}

impl StatCard {
    #[must_use]
    pub fn new(id: NodeId, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            value: value.into(),
            delta: None,
            sparkline: None,
            tone: Tone::Accent,
        }
    }

    #[must_use]
    pub fn delta(mut self, text: impl Into<String>, tone: Tone) -> Self {
        self.delta = Some((text.into(), tone));
        self
    }

    #[must_use]
    pub fn sparkline(mut self, values: Vec<f64>) -> Self {
        self.sparkline = Some(values);
        self
    }

    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

impl Component for StatCard {
    fn render(&self, _cx: &ViewCtx<'_>) -> Node {
        let mut header_row = Node::row()
            .gap(Space::Sm)
            .justify(Justify::SpaceBetween)
            .align(Align::Center)
            .with(Node::text_role(
                TypeRole::Caption,
                RichText::toned(Tone::Muted, self.label.clone()),
            ));
        if let Some((delta_text, delta_tone)) = &self.delta {
            header_row = header_row.with(Node::Badge {
                variant: BadgeVariant::Soft,
                tone: *delta_tone,
                icon: None,
                dot: false,
                label: delta_text.clone(),
                remove_id: None,
            });
        }

        let mut body = Node::column()
            .gap(Space::Xs)
            .with(header_row)
            .with(Node::text_role(TypeRole::Title1, self.value.clone()));

        if let Some(values) = &self.sparkline {
            let points: Vec<ChartPoint> = values
                .iter()
                .enumerate()
                .map(|(i, &v)| ChartPoint::new(i.to_string(), v))
                .collect();
            let mut spec = ChartSpec::new(
                self.id.child("sparkline"),
                ChartKind::Sparkline {
                    include_zero: false,
                    show_area: true,
                    show_endpoint: true,
                },
            )
            .height(ChartHeight::Compact)
            .series(
                ChartSeries::new("trend", self.label.clone(), points)
                    .tone(SeriesTone::Semantic(self.tone)),
            );
            spec.show_grid = false;
            spec.show_legend = false;
            body = body.with(Node::Chart(Box::new(spec)));
        }

        Node::Card {
            id: Some(self.id.clone()),
            surface: CardSurface::Bordered,
            padding: Space::Md,
            header: None,
            body: Box::new(body),
            footer: None,
            interactive: false,
            selected: false,
            disabled: false,
        }
    }
}
