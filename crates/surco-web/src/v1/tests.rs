use std::collections::BTreeSet;
use std::sync::Arc;

use surco_core::v1::{
    Align, Axis, BadgeVariant, BarMode, BarSegment, BreadcrumbItem, ButtonVariant, CardSurface,
    ChartHeight, ChartKind, ChartPoint, ChartSeries, ChartSpec, CheckState, CodeLine, CodeLineRole,
    ColumnAlign, ColumnWidth, ControlSize, Copyable, CurveStyle, Depth, DiffMark, DropTargetSpec,
    EdgeRouting, Env, Flex, FlowChosen, FlowDirection, FlowEdge, FlowEdgeKind, FlowNode, FlowShape,
    FlowSpec, Form, FormField, GridColumns, GridItem, HeadingLevel, IconKind, InputKind, Justify,
    KeyCode, KeyLabelStyle, Layer, LayerKind, LayerSize, Link, ListItem, Measure, MemoCache,
    MenuEntry, Node, NodeId, Notice, Pane, PaneWidth, ProgressKind, RichText, ScrollAnchor,
    SelectMode, SelectOption, SeriesTone, SheetEdge, Shell, ShellPanes, Shortcut, SkeletonShape,
    SortDirection, StackItem, TabItem, TabStyle, TableColumn, TableRow, TextFill, TextRun,
    TextSelection, ToggleKind, TrackSize, TreeNode, ViewCtx, ViewportClass, VirtualWindow,
    WrapMode,
};
use surco_tokens::v2::{Density, Space, Syntax, Theme, Tone, TypeRole};

use super::icons::icon_paths;
use super::page::{COPY_SCRIPT, Page};
use super::style::{adaptive_stylesheet, stylesheet, theme_css_properties};
use super::vdom::{
    PatchMetrics, VNode, WebUiState, aria_keyshortcuts, build_shell_vnode, build_vnode,
    clamp_anchored_position, collect_toc, dom_id, patch_vnode, serialize_vnode, vnode_contains_id,
};

fn collect_emitted_s_classes(node: &VNode, out: &mut BTreeSet<String>) {
    if let VNode::Element(el) = node {
        if let Some(cls) = el.attr_value("class") {
            for tok in cls.split_whitespace() {
                if tok.starts_with("s-") {
                    out.insert(tok.to_string());
                }
            }
        }
        for ch in &el.children {
            collect_emitted_s_classes(ch, out);
        }
    }
}

fn css_defines_class(css: &str, class_name: &str) -> bool {
    let needle = format!(".{class_name}");
    for (idx, _) in css.match_indices(&needle) {
        let after = idx + needle.len();
        let boundary = css[after..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
        if boundary {
            return true;
        }
    }
    false
}

/// Builds a rich multi-pane `Shell` exercising ALL 30 `Node` variants and every
/// visual/layout/layer sub-variant so both rendering and the CSS class-coverage
/// guard verify every single branch.
fn comprehensive_shell() -> Shell {
    let cache = MemoCache::new();
    let cx = ViewCtx::new(Env::default(), &cache);

    let mut all_controls = Node::column().gap(Space::Md).padding(Space::Sm);

    // Buttons: all 4 variants x all 8 tones x all 3 sizes + loading + disabled + shortcut + hint
    let mut btn_row = Node::row()
        .gap(Space::Xs)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .wrap_items(true);
    for (vi, variant) in [
        ButtonVariant::Solid,
        ButtonVariant::Soft,
        ButtonVariant::Outline,
        ButtonVariant::Ghost,
    ]
    .into_iter()
    .enumerate()
    {
        for (ti, tone) in Tone::ALL.into_iter().enumerate() {
            let size = match (vi + ti) % 3 {
                0 => ControlSize::Sm,
                1 => ControlSize::Md,
                _ => ControlSize::Lg,
            };
            btn_row = btn_row.with(Node::Button {
                id: NodeId::new(format!("btn-{vi}-{ti}")),
                variant,
                tone,
                size,
                label: Box::new(Node::text(format!("B{vi}{ti}"))),
                icon: Some(IconKind::Sparkles),
                shortcut: (vi == 0 && ti == 0).then(|| Shortcut::primary('k')),
                disabled: vi == 3 && ti == 7,
                loading: vi == 0 && ti == 3,
                hint: (vi == 1 && ti == 0).then(|| Box::new(Node::text("hint"))),
            });
        }
    }
    all_controls = all_controls.with(btn_row);

    // RichText runs covering all tones, fills, syntax, diff marks, formatting, and safe link
    let mut rich = RichText::new()
        .push_run(
            TextRun::plain("bold ")
                .strong()
                .emphasis()
                .strikethrough()
                .code(),
        )
        .push_run(TextRun::plain("sel ").bg(TextFill::Selected))
        .push_run(TextRun::plain("sub ").bg(TextFill::Subtle))
        .push_run(
            TextRun::plain("add ")
                .bg(TextFill::DiffAdded)
                .diff_mark(DiffMark::Added),
        )
        .push_run(
            TextRun::plain("rem ")
                .bg(TextFill::DiffRemoved)
                .diff_mark(DiffMark::Removed),
        )
        .push_run(
            TextRun::plain("docs")
                .link(Link::parse("https://example.com/docs").expect("valid link")),
        );
    for tone in Tone::ALL {
        rich = rich.push_run(TextRun::plain("t ").tone(tone).bg(TextFill::Tone(tone)));
    }
    for syn in Syntax::ALL {
        rich = rich.push_run(TextRun::plain("s ").syntax(syn));
    }
    for role in [
        TypeRole::Title1,
        TypeRole::Title2,
        TypeRole::Title3,
        TypeRole::Body,
        TypeRole::Label,
        TypeRole::Caption,
        TypeRole::Code,
    ] {
        let wrap = match role {
            TypeRole::Title1 => WrapMode::Wrap,
            TypeRole::Caption => WrapMode::NoWrap,
            _ => WrapMode::Truncate,
        };
        all_controls = all_controls.with(Node::Text {
            id: None,
            role,
            content: rich.clone(),
            wrap,
        });
    }

    // Heading + subtitle + trailing
    all_controls = all_controls.with(Node::Heading {
        level: Some(HeadingLevel::H1),
        title: Box::new(Node::text("Studio Showcase")),
        subtitle: Some(Box::new(Node::text("Subtitle copy"))),
        trailing: Some(Box::new(Node::Badge {
            variant: BadgeVariant::Solid,
            tone: Tone::Accent,
            icon: Some(IconKind::Check),
            dot: true,
            label: "v1".to_string(),
            remove_id: Some(NodeId::new("badge-rm")),
        })),
    });
    all_controls = all_controls.with(Node::Heading {
        level: Some(HeadingLevel::H2),
        title: Box::new(Node::text("Controls")),
        subtitle: None,
        trailing: None,
    });
    all_controls = all_controls.with(Node::Heading {
        level: Some(HeadingLevel::H3),
        title: Box::new(Node::text("Forms")),
        subtitle: None,
        trailing: None,
    });

    // Form + FormField + TextInput (Password, Multiline, Search clearable) + Select (all 4 modes) + Toggle (Switch & Checkbox)
    let opts = vec![
        SelectOption::new("a", "Alpha")
            .group("Primary")
            .icon(IconKind::Code)
            .description("First"),
        SelectOption::new("b", "Beta")
            .group("Secondary")
            .disabled(true),
    ];
    let form = Form::new()
        .field(
            cx.render(
                &FormField::new(
                    "secret",
                    "API Token",
                    Node::TextInput {
                        id: NodeId::new("tok"),
                        kind: InputKind::Password,
                        label: "API Token".to_string(),
                        value: "super-secret-value".to_string(),
                        selection: TextSelection::collapsed(5),
                        placeholder: "Enter token".to_string(),
                        field_meta: None,
                        disabled: false,
                        read_only: false,
                        invalid: false,
                        max_len: Some(64),
                        clearable: true,
                    },
                )
                .required(true)
                .description("Never exposed in static HTML")
                .error("Token expired"),
            ),
        )
        .field(Node::TextInput {
            id: NodeId::new("notes"),
            kind: InputKind::Multiline,
            label: "Notes".to_string(),
            value: "Line 1\nLine 2".to_string(),
            selection: TextSelection::collapsed(0),
            placeholder: String::new(),
            field_meta: None,
            disabled: true,
            read_only: true,
            invalid: false,
            max_len: None,
            clearable: false,
        })
        .field(Node::Select {
            id: NodeId::new("sel-compact"),
            label: "Compact".to_string(),
            mode: SelectMode::Compact,
            multiple: false,
            options: opts.clone(),
            selected: vec![],
            placeholder: Some("Pick one".to_string()),
            filter: None,
            field_meta: None,
            disabled: false,
            invalid: true,
        })
        .field(Node::Select {
            id: NodeId::new("sel-inline"),
            label: "Inline".to_string(),
            mode: SelectMode::Inline,
            multiple: false,
            options: opts.clone(),
            selected: vec!["a".to_string()],
            placeholder: None,
            filter: None,
            field_meta: None,
            disabled: false,
            invalid: false,
        })
        .field(Node::Select {
            id: NodeId::new("sel-list"),
            label: "List".to_string(),
            mode: SelectMode::List,
            multiple: true,
            options: opts.clone(),
            selected: vec!["a".to_string()],
            placeholder: None,
            filter: None,
            field_meta: None,
            disabled: false,
            invalid: false,
        })
        .field(Node::Select {
            id: NodeId::new("sel-search"),
            label: "Searchable".to_string(),
            mode: SelectMode::Searchable,
            multiple: false,
            options: opts,
            selected: vec!["a".to_string()],
            placeholder: Some("Filter…".to_string()),
            filter: Some("alp".to_string()),
            field_meta: None,
            disabled: false,
            invalid: false,
        })
        .field(Node::Toggle {
            id: NodeId::new("tog-sw"),
            kind: ToggleKind::Switch,
            state: CheckState::Checked,
            label: Box::new(Node::text("Enable sync")),
            description: Some(Box::new(Node::text("Runs in background"))),
            field_meta: None,
            disabled: false,
            invalid: true,
        })
        .field(Node::Toggle {
            id: NodeId::new("tog-cb"),
            kind: ToggleKind::Checkbox,
            state: CheckState::Indeterminate,
            label: Box::new(Node::text("Select all")),
            description: None,
            field_meta: None,
            disabled: true,
            invalid: false,
        });
    all_controls = all_controls.with(cx.render(&form));

    // Copyable + Cards (all 5 CardSurface variants)
    all_controls =
        all_controls.with(cx.render(&Copyable::new(NodeId::new("copy-cmd"), "cargo xtask ci")));
    for (ci, surf) in [
        CardSurface::Bordered,
        CardSurface::Subtle,
        CardSurface::Raised,
        CardSurface::Accent(Tone::Info),
        CardSurface::Plain,
    ]
    .into_iter()
    .enumerate()
    {
        all_controls = all_controls.with(Node::Card {
            id: Some(NodeId::new(format!("card-{ci}"))),
            surface: surf,
            padding: Space::Md,
            header: Some(Box::new(Node::text("Card Header"))),
            body: Box::new(Node::text("Card Body")),
            footer: Some(Box::new(Node::text("Card Footer"))),
            interactive: ci == 0,
            selected: ci == 0,
            disabled: ci == 1,
        });
    }

    // Disclosure, Tabs (Underline & Segmented), Callout, Menu, Badges, Dividers, Spacer, Empty
    all_controls = all_controls
        .with(Node::Empty)
        .with(Node::Spacer)
        .with(Node::Divider {
            axis: Axis::Horizontal,
            label: None,
        })
        .with(Node::Divider {
            axis: Axis::Horizontal,
            label: Some(Box::new(Node::text("OR"))),
        })
        .with(Node::Divider {
            axis: Axis::Vertical,
            label: None,
        })
        .with(Node::Disclosure {
            id: NodeId::new("disc"),
            open: true,
            summary: Box::new(Node::text("Advanced")),
            body: Box::new(Node::text("Hidden details")),
            disabled: false,
        })
        .with(Node::Tabs {
            id: NodeId::new("tabs-u"),
            style: TabStyle::Underline,
            active: "one".to_string(),
            tabs: vec![
                TabItem {
                    id: NodeId::new("tab-1"),
                    key: "one".to_string(),
                    label: Node::text("One"),
                    badge: Some(Node::Badge {
                        variant: BadgeVariant::Soft,
                        tone: Tone::Success,
                        icon: None,
                        dot: false,
                        label: "3".to_string(),
                        remove_id: None,
                    }),
                    disabled: false,
                },
                TabItem {
                    id: NodeId::new("tab-2"),
                    key: "two".to_string(),
                    label: Node::text("Two"),
                    badge: Some(Node::Badge {
                        variant: BadgeVariant::Outline,
                        tone: Tone::Warning,
                        icon: None,
                        dot: false,
                        label: "!".to_string(),
                        remove_id: None,
                    }),
                    disabled: true,
                },
            ],
            panel: Box::new(Node::text("Tab panel")),
        })
        .with(Node::Tabs {
            id: NodeId::new("tabs-s"),
            style: TabStyle::Segmented,
            active: "a".to_string(),
            tabs: vec![TabItem {
                id: NodeId::new("tab-a"),
                key: "a".to_string(),
                label: Node::text("Seg"),
                badge: None,
                disabled: false,
            }],
            panel: Box::new(Node::text("Seg panel")),
        })
        .with(Node::Callout {
            id: Some(NodeId::new("cal-1")),
            tone: Tone::Warning,
            icon: Some(IconKind::Warning),
            title: Some(Box::new(Node::text("Heads up"))),
            body: Box::new(Node::text("Careful now")),
            actions: vec![Node::Button {
                id: NodeId::new("cal-act"),
                variant: ButtonVariant::Outline,
                tone: Tone::Default,
                size: ControlSize::Sm,
                label: Box::new(Node::text("Learn more")),
                icon: None,
                shortcut: None,
                disabled: false,
                loading: false,
                hint: None,
            }],
            dismissible: true,
        })
        .with(Node::Menu {
            id: NodeId::new("ctx-menu"),
            label: "Actions".to_string(),
            entries: vec![
                MenuEntry::Item {
                    id: NodeId::new("m-copy"),
                    label: "Copy".to_string(),
                    icon: Some(IconKind::Copy),
                    shortcut: Some(Shortcut::primary('c')),
                    tone: Tone::Default,
                    disabled: false,
                    checked: Some(true),
                },
                MenuEntry::Separator,
                MenuEntry::Group {
                    label: "Danger".to_string(),
                    entries: vec![MenuEntry::Item {
                        id: NodeId::new("m-del"),
                        label: "Delete".to_string(),
                        icon: Some(IconKind::Trash),
                        shortcut: None,
                        tone: Tone::Danger,
                        disabled: false,
                        checked: None,
                    }],
                },
            ],
        });

    // DataTable (virtualized + sortable + sticky + all alignments), List (virtualized), Tree, CodeBlock (diff + virtualized + copy + under)
    all_controls = all_controls
        .with(Node::DataTable {
            id: NodeId::new("tbl"),
            label: "Runs".to_string(),
            columns: vec![
                TableColumn::new("name", "Name")
                    .align(ColumnAlign::Left)
                    .sortable(true)
                    .sort(Some(SortDirection::Ascending))
                    .width(ColumnWidth::Grow(2)),
                TableColumn::new("status", "Status")
                    .align(ColumnAlign::Center)
                    .width(ColumnWidth::Shrink),
                TableColumn::new("ms", "Duration")
                    .align(ColumnAlign::Right)
                    .sortable(true)
                    .width(ColumnWidth::Percent(20)),
            ],
            rows: vec![
                TableRow::new(vec![
                    Node::text("build"),
                    Node::text("ok"),
                    Node::text("12ms"),
                ])
                .id(NodeId::new("row-1"))
                .selected(true),
                TableRow::new(vec![
                    Node::text("lint"),
                    Node::text("skip"),
                    Node::text("0ms"),
                ])
                .id(NodeId::new("row-2"))
                .disabled(true),
            ],
            virtual_window: Some(VirtualWindow::new(200, 10, Density::Default)),
            sticky_header: true,
            empty: None,
        })
        .with(Node::List {
            id: NodeId::new("lst"),
            label: "Items".to_string(),
            items: vec![
                ListItem::new(NodeId::new("li-1"), Node::text("First")).selected(true),
                ListItem::new(NodeId::new("li-2"), Node::text("Second")).disabled(true),
            ],
            virtual_window: Some(VirtualWindow::new(150, 5, Density::Compact)),
            empty: None,
        })
        .with(Node::Tree {
            id: NodeId::new("tree"),
            label: "Files".to_string(),
            nodes: vec![TreeNode {
                id: NodeId::new("t-root"),
                label: Node::text("src"),
                icon: Some(IconKind::FolderOpen),
                expanded: true,
                selected: true,
                children: vec![TreeNode {
                    id: NodeId::new("t-leaf"),
                    label: Node::text("lib.rs"),
                    icon: Some(IconKind::FileCode),
                    expanded: false,
                    selected: false,
                    children: vec![],
                }],
            }],
        })
        .with(Node::CodeBlock {
            id: NodeId::new("code-1"),
            title: Some("main.rs".to_string()),
            caption: Some("Entrypoint".to_string()),
            language: Some("rust".to_string()),
            copy_text: Some("fn main() {}".to_string()),
            lines: vec![
                CodeLine {
                    line: RichText::plain("fn main() {}"),
                    number: Some(1),
                    base: Some(1),
                    head: Some(1),
                    role: CodeLineRole::Context,
                    marked: true,
                    id: Some(NodeId::new("cl-1")),
                    under: Some(Box::new(Node::text("Annotation"))),
                },
                CodeLine {
                    line: RichText::plain("+ let x = 1;"),
                    number: Some(2),
                    base: None,
                    head: Some(2),
                    role: CodeLineRole::Added,
                    marked: false,
                    id: None,
                    under: None,
                },
                CodeLine {
                    line: RichText::plain("- let x = 0;"),
                    number: Some(3),
                    base: Some(2),
                    head: None,
                    role: CodeLineRole::Removed,
                    marked: false,
                    id: None,
                    under: None,
                },
                CodeLine {
                    line: RichText::plain("... 4 lines folded ..."),
                    number: None,
                    base: None,
                    head: None,
                    role: CodeLineRole::Folded,
                    marked: false,
                    id: None,
                    under: None,
                },
            ],
            virtual_window: Some(VirtualWindow::new(100, 2, Density::Default)),
        });

    // Progress (all 4 variants), Grid (Fixed & Responsive), Split (H & V resizable), Frame (all measures + drop), ScrollArea, Chart, FlowCanvas, AtDepth, Memo
    all_controls = all_controls
        .with(Node::Progress {
            kind: ProgressKind::Bar {
                value: Some(0.65),
                label: "Upload".to_string(),
                tone: Tone::Accent,
            },
        })
        .with(Node::Progress {
            kind: ProgressKind::Bar {
                value: None,
                label: "Syncing".to_string(),
                tone: Tone::Info,
            },
        })
        .with(Node::Progress {
            kind: ProgressKind::Segmented {
                id: NodeId::new("seg-bar"),
                label: "Tasks".to_string(),
                denominator: 10,
                segments: vec![
                    BarSegment {
                        id: Some(NodeId::new("seg-ok")),
                        label: "Done".to_string(),
                        count: 7,
                        tone: Tone::Success,
                        selected: true,
                    },
                    BarSegment {
                        id: Some(NodeId::new("seg-fail")),
                        label: "Fail".to_string(),
                        count: 3,
                        tone: Tone::Danger,
                        selected: false,
                    },
                ],
                show_legend: true,
            },
        })
        .with(Node::Progress {
            kind: ProgressKind::Spinner {
                label: "Loading".to_string(),
                size: ControlSize::Lg,
            },
        })
        .with(Node::Progress {
            kind: ProgressKind::Skeleton {
                shape: SkeletonShape::TextLine,
            },
        })
        .with(Node::Progress {
            kind: ProgressKind::Skeleton {
                shape: SkeletonShape::Block,
            },
        })
        .with(Node::Progress {
            kind: ProgressKind::Skeleton {
                shape: SkeletonShape::Circle,
            },
        })
        .with(Node::Grid {
            columns: GridColumns::Fixed(2),
            gap: Space::Sm,
            items: vec![GridItem::new(Node::text("G1")).col_span(2)],
        })
        .with(Node::Grid {
            columns: GridColumns::Responsive(TrackSize::Md),
            gap: Space::Lg,
            items: vec![GridItem::new(Node::text("G2"))],
        })
        .with(Node::Split {
            id: NodeId::new("sp-h"),
            axis: Axis::Horizontal,
            ratio_percent: 45,
            collapse_below: ViewportClass::Compact,
            resizable: true,
            primary: Box::new(Node::text("Left")),
            secondary: Box::new(Node::text("Right")),
        })
        .with(Node::Split {
            id: NodeId::new("sp-v"),
            axis: Axis::Vertical,
            ratio_percent: 50,
            collapse_below: ViewportClass::Medium,
            resizable: true,
            primary: Box::new(Node::text("Top")),
            secondary: Box::new(Node::text("Bottom")),
        })
        .with(Node::Frame {
            max_width: Some(Measure::Viewport(ViewportClass::Compact)),
            padding: Space::Lg,
            drop_target: Some(DropTargetSpec {
                id: NodeId::new("drop-zone"),
                accept: vec![".rs".to_string()],
                label: "Drop files".to_string(),
            }),
            child: Box::new(Node::ScrollArea {
                id: NodeId::new("scroll-1"),
                label: "Logs".to_string(),
                anchor: ScrollAnchor::End,
                sticky_header: Some(Box::new(Node::text("Log Header"))),
                sticky_footer: Some(Box::new(Node::text("Log Footer"))),
                child: Box::new(Node::text("Log Body")),
            }),
        })
        .with(Node::Chart(Box::new(
            ChartSpec::new(
                NodeId::new("ch-bar"),
                ChartKind::Bar {
                    orientation: Axis::Vertical,
                    mode: BarMode::Grouped,
                },
            )
            .title("Latency")
            .subtitle("p95 ms")
            .height(ChartHeight::Standard)
            .series(
                ChartSeries::new(
                    "s1",
                    "v1",
                    vec![
                        ChartPoint::new("a", 12.0).id(NodeId::new("pt-a")),
                        ChartPoint::new("b", f64::NAN),
                    ],
                )
                .tone(SeriesTone::Palette(0)),
            ),
        )))
        .with(Node::Chart(Box::new(ChartSpec::new(
            NodeId::new("ch-empty"),
            ChartKind::Line {
                curve: CurveStyle::Smooth,
                show_points: true,
            },
        ))))
        .with(Node::FlowCanvas(Box::new({
            let mut f = FlowSpec::new(NodeId::new("fl-1"))
                .interactive(true)
                .node(
                    FlowNode::new("a", "Start")
                        .note("init")
                        .shape(FlowShape::Round),
                )
                .node(FlowNode::new("b", "Check").shape(FlowShape::Decision))
                .edge(
                    FlowEdge::new("a", "b")
                        .label("next")
                        .kind(FlowEdgeKind::Arrow),
                );
            f.direction = FlowDirection::Right;
            f.routing = EdgeRouting::Bezier;
            f.selected = vec![FlowChosen::Node("a".to_string())];
            f.faults = vec![(FlowChosen::Node("b".to_string()), "timeout".to_string())];
            f
        })))
        .with(Node::AtDepth {
            depth: Depth::Dig,
            child: Box::new(Node::Icon {
                icon: IconKind::Workflow,
                tone: Tone::Accent,
                size: ControlSize::Lg,
                label: Some("Workflow".to_string()),
            }),
        })
        .with(Node::Memo {
            id: NodeId::new("memo-box"),
            revision: 3,
            child: Arc::new(Node::text("Memoized")),
        });

    let panes = ShellPanes::single(Pane::new(NodeId::new("primary"), all_controls).title("Main"))
        .left(
            Pane::new(NodeId::new("nav"), Node::text("Nav"))
                .title("Navigation")
                .width(PaneWidth::Narrow),
        )
        .right(
            Pane::new(NodeId::new("insp"), Node::text("Inspector"))
                .title("Details")
                .width(PaneWidth::Wide),
        );

    Shell::with_panes("Surco Studio", panes)
        .breadcrumbs(vec![
            BreadcrumbItem::new(NodeId::new("bc-home"), "Studio"),
            BreadcrumbItem::new(NodeId::new("bc-cur"), "Controls").current(true),
        ])
        .header(Node::text("Header"))
        .footer(Node::text("Footer"))
        .push_layer(
            Layer::new(
                NodeId::new("dlg-1"),
                LayerKind::Dialog,
                Node::text("Dialog Title"),
                Node::text("Dialog Body"),
            )
            .size(LayerSize::Md)
            .footer(Node::text("Dialog Footer")),
        )
        .push_layer(
            Layer::new(
                NodeId::new("cfm-1"),
                LayerKind::Confirm,
                Node::text("Confirm"),
                Node::text("Are you sure?"),
            )
            .size(LayerSize::Sm),
        )
        .push_layer(
            Layer::new(
                NodeId::new("sh-1"),
                LayerKind::Sheet {
                    edge: SheetEdge::Right,
                },
                Node::text("Sheet"),
                Node::text("Sheet Body"),
            )
            .size(LayerSize::Lg),
        )
        .push_layer(
            Layer::new(
                NodeId::new("anc-1"),
                LayerKind::Anchored {
                    anchor: NodeId::new("btn-0-0"),
                },
                Node::text("Popover"),
                Node::text("Anchored Body"),
            )
            .size(LayerSize::Full),
        )
        .push_notice(
            Notice::new(NodeId::new("not-1"), Tone::Success, "Saved")
                .body("All changes persisted")
                .action(NodeId::new("not-undo"), "Undo"),
        )
}

#[test]
fn every_emitted_s_class_exists_in_v2_stylesheet() {
    let mut ui = WebUiState::default();
    ui.canvas_rubber_band
        .insert("fl-1".to_string(), (0.0, 0.0, 40.0, 40.0));
    let shell = comprehensive_shell();
    let vnode = build_shell_vnode(&shell, &ui);

    let mut emitted = BTreeSet::new();
    collect_emitted_s_classes(&vnode, &mut emitted);

    // Also include static Page wrapper + TOC + remaining Space/Align/Justify/Measure/SheetEdge/Flow variants
    let doc_html = Page::new("Doc").render(&shell.panes.primary.body);
    assert!(doc_html.contains("s-doc-page"));
    assert!(doc_html.contains("s-toc"));

    let extra_nodes = Node::column()
        .gap(Space::None)
        .align(Align::Start)
        .justify(Justify::Center)
        .with_flex(Flex::Fixed, Node::text("fixed"))
        .with_flex(Flex::Grow(2), Node::text("grow"))
        .with(Node::Stack {
            axis: Axis::Horizontal,
            gap: Space::Xxs,
            align: Align::End,
            justify: Justify::End,
            wrap: false,
            padding: Space::Xxl,
            children: vec![
                StackItem::auto(Node::text("a")),
                StackItem::flex(Flex::Auto, Node::text("b")),
            ],
        })
        .with(Node::Stack {
            axis: Axis::Vertical,
            gap: Space::Xl,
            align: Align::Baseline,
            justify: Justify::SpaceAround,
            wrap: false,
            padding: Space::Xl,
            children: vec![StackItem::auto(Node::text("c"))],
        })
        .with(Node::Frame {
            max_width: Some(Measure::Narrow),
            padding: Space::Xs,
            drop_target: None,
            child: Box::new(Node::Frame {
                max_width: Some(Measure::Reading),
                padding: Space::None,
                drop_target: None,
                child: Box::new(Node::Frame {
                    max_width: Some(Measure::Wide),
                    padding: Space::None,
                    drop_target: None,
                    child: Box::new(Node::Frame {
                        max_width: Some(Measure::Full),
                        padding: Space::None,
                        drop_target: None,
                        child: Box::new(Node::Frame {
                            max_width: Some(Measure::Viewport(ViewportClass::Medium)),
                            padding: Space::None,
                            drop_target: None,
                            child: Box::new(Node::Frame {
                                max_width: Some(Measure::Viewport(ViewportClass::Expanded)),
                                padding: Space::None,
                                drop_target: None,
                                child: Box::new(Node::text("nested")),
                            }),
                        }),
                    }),
                }),
            }),
        })
        .with(Node::Grid {
            columns: GridColumns::Responsive(TrackSize::Sm),
            gap: Space::Xxl,
            items: vec![GridItem::new(Node::text("sm"))],
        })
        .with(Node::Grid {
            columns: GridColumns::Responsive(TrackSize::Lg),
            gap: Space::Sm,
            items: vec![GridItem::new(Node::text("lg"))],
        });
    collect_emitted_s_classes(&build_vnode(&extra_nodes, &ui), &mut emitted);

    let css = adaptive_stylesheet();
    assert!(!emitted.is_empty());
    let missing: Vec<String> = emitted
        .into_iter()
        .filter(|cls| !css_defines_class(&css, cls))
        .collect();
    assert!(
        missing.is_empty(),
        "emitted CSS classes missing from v1::style::adaptive_stylesheet(): {missing:?}"
    );
}

#[test]
fn stylesheet_v2_emits_all_tokens_logical_properties_and_zero_data_uris() {
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast_dark(),
        Theme::high_contrast_light(),
    ] {
        let props = theme_css_properties(&theme);
        let keys: BTreeSet<&str> = props.iter().map(|(k, _)| *k).collect();
        for required in [
            "--s-surface-canvas",
            "--s-surface-base",
            "--s-surface-subtle",
            "--s-surface-raised",
            "--s-surface-overlay",
            "--s-surface-scrim",
            "--s-ink-primary",
            "--s-ink-body",
            "--s-ink-muted",
            "--s-ink-disabled",
            "--s-ink-inverse",
            "--s-border-subtle",
            "--s-border-default",
            "--s-border-strong",
            "--s-border-focus",
            "--s-ctrl-highlight",
            "--s-ctrl-active",
            "--s-ctrl-selected",
            "--s-ctrl-selected-border",
            "--s-ctrl-primary-bg",
            "--s-ctrl-primary-highlight",
            "--s-tone-accent-solid",
            "--s-tone-success-fg",
            "--s-tone-warning-bg",
            "--s-tone-danger-border",
            "--s-tone-info-solid",
            "--s-diff-add-em",
            "--s-diff-rem-em",
            "--s-viz-0",
            "--s-viz-7",
            "--s-syn-keyword",
            "--s-syn-macro",
            "--s-type-body-size",
            "--s-type-title1-weight",
            "--s-space-xxs",
            "--s-radius-full",
            "--s-shadow-sm",
            "--s-shadow-md",
            "--s-shadow-lg",
            "--s-motion-fast",
            "--s-ease-standard",
            "--s-font-sans",
            "--s-font-mono",
        ] {
            assert!(keys.contains(required), "missing token {required}");
        }
        let body_size = props
            .iter()
            .find(|(k, _)| *k == "--s-type-body-size")
            .map(|(_, v)| v.as_str());
        assert_eq!(body_size, Some("0.8750rem"));
    }

    let css = adaptive_stylesheet();
    assert!(
        !css.contains("data:image"),
        "CSS must never contain data: URIs"
    );
    assert!(
        !css.contains("max-height:70vh"),
        "CSS must not contain hardcoded 70vh scroll traps"
    );
    assert!(css.contains("padding-inline"));
    assert!(css.contains("border-inline-start"));
    assert!(css.contains("@container surco-workspace"));
    assert!(css.contains("@container surco-split"));
    assert!(css.contains("@media (prefers-reduced-motion:reduce)"));
    assert!(css.contains("@media (forced-colors:active)"));
    assert!(css.contains("tabular-nums"));
    assert!(css.contains("-webkit-font-smoothing:antialiased"));
    assert!(css.contains("text-wrap:balance"));
    assert!(css.contains("cubic-bezier("));

    let single = stylesheet(&Theme::dark());
    assert!(single.contains("color-scheme:dark"));
}

#[test]
fn static_page_security_external_stylesheet_and_copy_script() {
    let shell = comprehensive_shell();
    let html_inline = Page::new("Release <script>x</script>").render(&shell.panes.primary.body);

    // XSS & secret password protection
    assert!(!html_inline.contains("<script>x</script>"));
    assert!(html_inline.contains("&lt;script&gt;x&lt;/script&gt;"));
    assert!(
        !html_inline.contains("super-secret-value"),
        "Password value must never leak into static HTML source"
    );
    assert!(html_inline.contains(r#"type="password""#));

    // CSP3 compliance (no frame-ancestors in <meta>, strict script hash for copy_v1.js)
    assert!(!html_inline.contains("frame-ancestors"));
    assert!(html_inline.contains("script-src 'sha256-"));
    assert!(html_inline.contains("style-src 'self' 'unsafe-inline'"));
    assert!(html_inline.contains(COPY_SCRIPT));
    assert!(html_inline.contains("data-copy=\"cargo xtask ci\""));
    assert!(html_inline.contains("data-copy=\"fn main() {}\""));

    // No split_top_note: Callout stays inside main document flow
    assert!(html_inline.contains("s-callout"));
    assert!(!html_inline.contains("s-aside"));

    // External stylesheet mode omits inline <style>
    let html_ext = Page::new("Ext")
        .with_external_stylesheet("./surco.css")
        .with_theme(Theme::light())
        .render_shell(&shell);
    assert!(html_ext.contains(r#"<link rel="stylesheet" href="./surco.css">"#));
    assert!(!html_ext.contains("<style>"));
    assert!(html_ext.contains(r#"data-theme="light""#));
    assert!(html_ext.contains(r#"class="s-app""#));
    assert!(html_ext.contains(r#"aria-label="Breadcrumb""#));
    assert!(html_ext.contains(r#"aria-current="page""#));
    assert!(html_ext.contains(r#"aria-live="polite""#));
    assert!(!html_ext.contains("NaN"));

    // FormField ARIA wiring resolves to matching DOM ids
    let label_dom = dom_id("secret/label");
    let desc_dom = dom_id("secret/desc");
    let err_dom = dom_id("secret/error");
    assert!(html_ext.contains(&format!(r#"id="{label_dom}""#)));
    assert!(html_ext.contains(&format!(r#"aria-labelledby="{label_dom}""#)));
    assert!(html_ext.contains(&format!(r#"aria-describedby="{desc_dom} {err_dom}""#)));
    assert!(html_ext.contains(r#"aria-invalid="true""#));

    // Anchored layer automatically wires aria-haspopup/expanded/controls on anchor button
    let anc_dom = dom_id("anc-1");
    assert!(html_ext.contains(&format!(r#"aria-controls="{anc_dom}""#)));
    assert!(html_ext.contains(r#"aria-haspopup="dialog""#));
    assert!(html_ext.contains(r#"aria-expanded="true""#));

    // Loading button remains focusable (`aria-disabled` + `aria-busy`, NOT HTML `disabled`)
    assert!(html_ext.contains(r#"aria-busy="true""#));
    assert!(html_ext.contains(r#"aria-keyshortcuts="Control+K""#));
}

#[test]
fn vdom_patching_skips_memo_preserves_focus_and_keys_virtual_spacers() {
    let ui = WebUiState::default();
    let make_doc = |banner: bool, rev: u64| {
        let mut col = Node::column();
        if banner {
            col = col.with(Node::text("Inserted banner"));
        }
        col.with(Node::Memo {
            id: NodeId::new("stable-memo"),
            revision: rev,
            child: Arc::new(Node::TextInput {
                id: NodeId::new("search"),
                kind: InputKind::Search,
                label: "Search".to_string(),
                value: "surco".to_string(),
                selection: TextSelection::collapsed(5),
                placeholder: String::new(),
                field_meta: None,
                disabled: false,
                read_only: false,
                invalid: false,
                max_len: None,
                clearable: false,
            }),
        })
    };

    let mut live = build_vnode(&make_doc(false, 7), &ui);
    let target = build_vnode(&make_doc(true, 7), &ui);
    let mut metrics = PatchMetrics::default();
    patch_vnode(&mut live, &target, Some("search"), &mut metrics);
    assert_eq!(live, target);
    assert!(metrics.memo_skips >= 1, "expected O(1) Memo skip");
    assert!(
        !metrics.focused_node_moved,
        "focused input must not be replaced"
    );
    assert!(vnode_contains_id(&live, "search"));

    // Virtualized List spacers have distinct top & bottom keys
    let list_top = Node::List {
        id: NodeId::new("big"),
        label: "Big".to_string(),
        items: vec![ListItem::new(NodeId::new("r0"), Node::text("Row 0"))],
        virtual_window: Some(VirtualWindow::new(200, 0, Density::Default)),
        empty: None,
    };
    let list_bot = Node::List {
        id: NodeId::new("big"),
        label: "Big".to_string(),
        items: vec![ListItem::new(NodeId::new("r199"), Node::text("Row 199"))],
        virtual_window: Some(VirtualWindow::new(200, 199, Density::Default)),
        empty: None,
    };
    let mut vn_top = build_vnode(&list_top, &ui);
    let vn_bot = build_vnode(&list_bot, &ui);
    let VNode::Element(el_top) = &vn_top else {
        panic!("expected list element");
    };
    let Some(VNode::Element(bot_spacer)) = el_top.children.last() else {
        panic!("expected bottom spacer");
    };
    assert_eq!(
        bot_spacer.reconciliation_key(),
        Some("__surco-spacer-bottom")
    );

    let mut m2 = PatchMetrics::default();
    patch_vnode(&mut vn_top, &vn_bot, None, &mut m2);
    assert_eq!(vn_top, vn_bot);
    assert_eq!(
        m2.nodes_replaced, 2,
        "top spacer and new row must not reuse bottom spacer"
    );
}

#[test]
fn icons_aria_shortcuts_toc_and_anchored_clamping() {
    for icon in IconKind::ALL {
        assert!(
            !icon_paths(icon).is_empty(),
            "icon {:?} must provide at least one SVG path",
            icon
        );
    }
    assert_eq!(
        aria_keyshortcuts(Shortcut::primary('k'), KeyLabelStyle::Apple),
        "Meta+K"
    );
    assert_eq!(
        aria_keyshortcuts(Shortcut::primary('k'), KeyLabelStyle::Standard),
        "Control+K"
    );
    assert_eq!(
        aria_keyshortcuts(Shortcut::shift(KeyCode::F(10)), KeyLabelStyle::Standard),
        "Shift+F10"
    );
    assert_eq!(
        aria_keyshortcuts(Shortcut::key(KeyCode::Enter), KeyLabelStyle::Standard),
        "Enter"
    );

    let (l, t) = clamp_anchored_position(
        Some((1200.0, 740.0, 1260.0, 770.0)),
        280.0,
        160.0,
        1280.0,
        800.0,
    );
    assert!(l + 280.0 <= 1280.0 - 8.0);
    assert!(t <= 740.0 - 160.0);

    let doc = Node::column()
        .with(Node::Heading {
            level: Some(HeadingLevel::H1),
            title: Box::new(Node::text("Intro")),
            subtitle: None,
            trailing: None,
        })
        .with(Node::Heading {
            level: Some(HeadingLevel::H2),
            title: Box::new(Node::text("Intro")),
            subtitle: None,
            trailing: None,
        });
    let vn = build_vnode(&doc, &WebUiState::for_static());
    let toc = collect_toc(&vn);
    assert_eq!(toc.len(), 2);
    assert_eq!(toc[0].id, "intro");
    assert_eq!(toc[1].id, "intro-2");
    let html = serialize_vnode(&vn);
    assert!(html.contains(r#"id="intro""#));
    assert!(html.contains(r#"id="intro-2""#));
}

#[test]
fn aria_and_reconciliation_edge_cases_hold() {
    let ui = WebUiState::default();

    // 1. Keyed <option> in SelectMode::Compact with placeholder patches cleanly
    let make_sel = |selected: Vec<String>| Node::Select {
        id: NodeId::new("env"),
        label: "Env".to_string(),
        mode: SelectMode::Compact,
        multiple: false,
        options: vec![
            SelectOption::new("a", "Alpha"),
            SelectOption::new("b", "Beta"),
        ],
        selected,
        placeholder: Some("Choose".to_string()),
        filter: None,
        field_meta: None,
        disabled: false,
        invalid: false,
    };
    let sel_empty = make_sel(vec![]);
    let sel_a = make_sel(vec!["a".to_string()]);
    let mut vn_empty = build_vnode(&sel_empty, &ui);
    let vn_a = build_vnode(&sel_a, &ui);
    let mut metrics = PatchMetrics::default();
    patch_vnode(&mut vn_empty, &vn_a, None, &mut metrics);
    assert_eq!(vn_empty, vn_a);
    let html_a = serialize_vnode(&vn_empty);
    assert!(html_a.contains(r#"<option value="a" selected>Alpha</option>"#));
    assert!(!html_a.contains(r#"<option value="b" selected>"#));

    // 2. Nested Memo never emits duplicate data-memo-rev attributes
    let nested_memo = Node::Memo {
        id: NodeId::new("outer"),
        revision: 2,
        child: Arc::new(Node::Memo {
            id: NodeId::new("inner"),
            revision: 1,
            child: Arc::new(Node::text("hi")),
        }),
    };
    let memo_html = serialize_vnode(&build_vnode(&nested_memo, &ui));
    assert_eq!(memo_html.matches("data-memo-rev").count(), 1);

    // 3. Tree places single tabindex="0" on selected role="treeitem" <li>
    let tree = Node::Tree {
        id: NodeId::new("t"),
        label: "Tree".to_string(),
        nodes: vec![TreeNode {
            id: NodeId::new("n1"),
            label: Node::text("One"),
            icon: None,
            expanded: true,
            selected: false,
            children: vec![TreeNode {
                id: NodeId::new("n2"),
                label: Node::text("Two"),
                icon: None,
                expanded: false,
                selected: true,
                children: vec![],
            }],
        }],
    };
    let tree_html = serialize_vnode(&build_vnode(&tree, &ui));
    assert_eq!(tree_html.matches(r#"tabindex="0""#).count(), 1);
    assert!(tree_html.contains(r#"role="treeitem" tabindex="-1""#));
    assert!(tree_html.contains(r#"role="treeitem" tabindex="0" aria-selected="true""#));

    // 4. Segmented progress uses role="group" for interactive segments & role="img" + <div> for static
    let seg_interactive = Node::Progress {
        kind: ProgressKind::Segmented {
            id: NodeId::new("s-int"),
            label: "Status".to_string(),
            denominator: 10,
            segments: vec![BarSegment {
                id: Some(NodeId::new("ok")),
                label: "OK".to_string(),
                count: 10,
                tone: Tone::Success,
                selected: false,
            }],
            show_legend: false,
        },
    };
    let seg_static = Node::Progress {
        kind: ProgressKind::Segmented {
            id: NodeId::new("s-st"),
            label: "Status".to_string(),
            denominator: 10,
            segments: vec![BarSegment {
                id: None,
                label: "OK".to_string(),
                count: 10,
                tone: Tone::Success,
                selected: false,
            }],
            show_legend: true,
        },
    };
    let int_html = serialize_vnode(&build_vnode(&seg_interactive, &ui));
    assert!(int_html.contains(r#"class="s-segmented-track" role="group""#));
    assert!(int_html.contains("<button"));
    let st_html = serialize_vnode(&build_vnode(&seg_static, &ui));
    assert!(st_html.contains(r#"class="s-segmented-track" role="img""#));
    assert!(!st_html.contains("<button"));

    // 5. Anchored wrapping Menu omits role="presentation"/aria-labelledby; Switch Indeterminate avoids aria-checked="mixed"
    let shell_menu = Shell::new("Menu", Node::text("body")).push_layer(
        Layer::new(
            NodeId::new("anc-menu"),
            LayerKind::Anchored {
                anchor: NodeId::new("btn"),
            },
            Node::Empty,
            Node::Menu {
                id: NodeId::new("m1"),
                label: "Actions".to_string(),
                entries: vec![],
            },
        )
        .dismissible(false),
    );
    let menu_html = serialize_vnode(&build_shell_vnode(&shell_menu, &ui));
    assert!(!menu_html.contains(r#"role="presentation""#));
    assert!(!menu_html.contains("aria-labelledby"));

    let sw_indet = Node::Toggle {
        id: NodeId::new("sw"),
        kind: ToggleKind::Switch,
        state: CheckState::Indeterminate,
        label: Box::new(Node::text("Switch")),
        description: None,
        field_meta: None,
        disabled: false,
        invalid: false,
    };
    let sw_html = serialize_vnode(&build_vnode(&sw_indet, &ui));
    assert!(!sw_html.contains(r#"aria-checked="mixed""#));
    assert!(sw_html.contains(r#"aria-checked="false""#));

    // 6. Multi-selected List & Select(Inline) emit strictly one tabindex="0"
    let multi_list = Node::List {
        id: NodeId::new("ml"),
        label: "Multi".to_string(),
        items: vec![
            ListItem::new(NodeId::new("a"), Node::text("A")).selected(true),
            ListItem::new(NodeId::new("b"), Node::text("B")).selected(true),
        ],
        virtual_window: None,
        empty: None,
    };
    assert_eq!(
        serialize_vnode(&build_vnode(&multi_list, &ui))
            .matches(r#"tabindex="0""#)
            .count(),
        1
    );
}

#[test]
fn container_queries_use_ancestor_wrappers_and_solid_tones_meet_wcag_aa() {
    use surco_tokens::v2::{Theme, contrast};

    let css = adaptive_stylesheet();
    // Container query names MUST live on dedicated wrappers, never on the queried element itself.
    assert!(
        css.contains(".s-workspace-wrap{")
            && css.contains("container-name:surco-workspace}")
            && !css.contains(".s-workspace{display:grid;flex:1 1 0%;min-block-size:0;min-inline-size:0;container-type"),
        "surco-workspace container must live on .s-workspace-wrap, not .s-workspace"
    );
    assert!(
        css.contains(".s-split-wrap{")
            && css.contains("container-name:surco-split}")
            && !css.contains(".s-split{display:grid;min-block-size:0;min-inline-size:0;gap:var(--s-space-sm);container-type"),
        "surco-split container must live on .s-split-wrap, not .s-split"
    );

    let ui = WebUiState::default();
    let split = Node::Split {
        id: NodeId::new("sp"),
        axis: Axis::Horizontal,
        ratio_percent: 50,
        collapse_below: ViewportClass::Medium,
        resizable: true,
        primary: Box::new(Node::text("left")),
        secondary: Box::new(Node::text("right")),
    };
    let shell_html = serialize_vnode(&build_shell_vnode(&Shell::new("S", split), &ui));
    assert!(shell_html.contains(r#"<div class="s-workspace-wrap"><div class="s-workspace"#));
    assert!(
        shell_html.contains(r#"<div class="s-split-wrap" data-node-id="sp"><div class="s-split"#)
    );
    // All 5 chromatic tone-boxes MUST explicitly reset --s-box-solid-ink so a
    // chromatic solid Badge nested inside a neutral Callout/Card never inherits
    // --s-surface-base.
    for tone in ["accent", "success", "warning", "danger", "info"] {
        let needle = format!(
            ".s-tone-box-{tone}{{--s-box-solid:var(--s-tone-{tone}-solid);--s-box-solid-ink:var(--s-ink-inverse);"
        );
        assert!(
            css.contains(&needle),
            "chromatic tone-box `{tone}` must explicitly declare --s-box-solid-ink:var(--s-ink-inverse)"
        );
    }

    // Verify all neutral + chromatic solid Button & Badge pairings pass WCAG AA (>= 4.5:1)
    // across every built-in preset (especially neutral solid tokens in Theme::dark()).
    let presets = [
        ("light", Theme::light()),
        ("dark", Theme::dark()),
        ("high_contrast_light", Theme::high_contrast_light()),
        ("high_contrast_dark", Theme::high_contrast_dark()),
    ];
    for (name, t) in presets {
        let pairs = [
            ("btn-default", t.controls.primary_ink, t.controls.primary_bg),
            ("btn-strong", t.surfaces.base, t.ink.primary),
            ("btn-strong-active", t.surfaces.base, t.ink.body),
            ("btn-muted", t.ink.body, t.surfaces.raised),
            ("btn-muted-hover", t.ink.body, t.controls.highlight),
            ("btn-muted-active", t.ink.body, t.controls.active),
            ("btn-accent", t.controls.primary_ink, t.controls.primary_bg),
            ("btn-success", t.ink.inverse, t.tones.success.solid),
            ("btn-warning", t.ink.inverse, t.tones.warning.solid),
            ("btn-danger", t.ink.inverse, t.tones.danger.solid),
            ("btn-info", t.ink.inverse, t.tones.info.solid),
            ("badge-default", t.surfaces.base, t.ink.primary),
            ("badge-strong", t.surfaces.base, t.ink.primary),
            ("badge-muted", t.surfaces.base, t.ink.muted),
            ("badge-accent", t.ink.inverse, t.tones.accent.solid),
            ("badge-success", t.ink.inverse, t.tones.success.solid),
            ("badge-warning", t.ink.inverse, t.tones.warning.solid),
            ("badge-danger", t.ink.inverse, t.tones.danger.solid),
            ("badge-info", t.ink.inverse, t.tones.info.solid),
        ];
        for (label, fg, bg) in pairs {
            let ratio = contrast(fg, bg);
            assert!(
                ratio >= 4.5,
                "preset `{name}` solid `{label}` failed WCAG AA contrast: {ratio:.2}:1 (fg={fg:?}, bg={bg:?})"
            );
        }
    }
}
