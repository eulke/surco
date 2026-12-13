use surco_core::v1::{
    Axis, BadgeVariant, BarMode, BreadcrumbItem, ButtonVariant, CardSurface, ChartKind, ChartPoint,
    ChartSeries, ChartSpec, CheckState, CodeLine, CodeLineRole, ColumnAlign, ControlSize, Flex,
    FlowChosen, FlowEdge, FlowNode, FlowSpec, IconKind, InputKind, Layer, LayerKind, LayerSize,
    ListItem, MenuEntry, Node, NodeId, Notice, Pane, PaneWidth, ProgressKind, RichText,
    ScrollAnchor, SelectMode, SelectOption, SheetEdge, Shell, ShellPanes, Shortcut, TableColumn,
    TableRow, TextRun, TextSelection, ToggleKind, TreeNode, VirtualWindow, WrapMode,
};
use surco_tokens::v2::{Density, Rgb, Space, Theme, Tone, TypeRole};

use super::*;

#[test]
fn two_pass_flex_keeps_header_and_footer_bounded_at_45_80_and_160_cols() {
    let items: Vec<ListItem> = (0..200)
        .map(|i| {
            ListItem::new(
                NodeId::new(format!("row-{i}")),
                format!("Entry #{i:03} — status ok"),
            )
        })
        .collect();
    let app_node = Node::column()
        .with(Node::Heading {
            level: None,
            title: Box::new(Node::text("Header Title")),
            subtitle: None,
            trailing: None,
        })
        .with_flex(
            Flex::Grow(1),
            Node::List {
                id: NodeId::new("big-list"),
                label: String::from("Entries"),
                items,
                virtual_window: None,
                empty: None,
            },
        )
        .with(Node::text("Footer Ready"));

    for cols in [45u16, 80, 160] {
        let height = 20u16;
        let opts = RenderOptions::new(cols, height).scroll_offset(NodeId::new("big-list"), 50);
        let res = render_node(&app_node, &opts);
        assert_eq!(res.grid.width(), cols);
        assert_eq!(res.grid.height(), height);
        assert!(res.grid.has_valid_grapheme_invariants());

        let plain = res.grid.to_plain_string();
        let rows: Vec<&str> = plain.lines().collect();
        assert_eq!(rows.len(), usize::from(height));
        assert!(
            rows[0].contains("Header Title"),
            "cols={cols}: header must stay on row 0: {:?}",
            rows[0]
        );
        assert!(
            rows[1].contains("Entry #050"),
            "cols={cols}: scrolled list must start at row #050: {:?}",
            rows[1]
        );
        assert!(
            rows[usize::from(height) - 1].contains("Footer Ready"),
            "cols={cols}: footer must stay pinned on final row: {:?}",
            rows[usize::from(height) - 1]
        );
        assert_eq!(
            res.scrollbars.len(),
            1,
            "200-row list must paint scrollbar rail"
        );
        assert_eq!(res.scrollbars[0].offset, 50);
    }
}

#[test]
fn wide_grapheme_zwj_emoji_and_layer_compositing_preserve_invariants_and_corners() {
    // Base screen filled with wide graphemes (ZWJ family, skin-tone, flag, CJK, NFD accent).
    let wide_line = "👨‍👩‍👧‍👦👍🏽🇦🇷日本語e\u{0301} ".repeat(6);
    let mut rows = Node::column();
    for _ in 0..16 {
        rows = rows.with(Node::text(wide_line.clone()));
    }

    let bg_btn = Node::Button {
        id: NodeId::new("bg-action"),
        variant: ButtonVariant::Outline,
        tone: Tone::Default,
        size: ControlSize::Md,
        label: Box::new(Node::text("Background")),
        icon: None,
        shortcut: None,
        disabled: false,
        loading: false,
        hint: None,
    };
    let modal_btn = Node::Button {
        id: NodeId::new("modal-ok"),
        variant: ButtonVariant::Solid,
        tone: Tone::Accent,
        size: ControlSize::Md,
        label: Box::new(Node::text("Confirm")),
        icon: Some(IconKind::Check),
        shortcut: None,
        disabled: false,
        loading: false,
        hint: None,
    };

    let shell = Shell::new("Emoji Test", Node::column().with(bg_btn).with(rows)).push_layer(
        Layer::new(
            NodeId::new("confirm-dlg"),
            LayerKind::Dialog,
            Node::text("Very Long Dialog Title That Must Truncate Cleanly Before Corner"),
            Node::text("Dialog Body 日本語 👨‍👩‍👧‍👦"),
        )
        .size(LayerSize::Sm)
        .footer(modal_btn),
    );

    let res = render_shell(&shell, &RenderOptions::new(45, 16));
    assert!(
        res.grid.has_valid_grapheme_invariants(),
        "compositing modal over wide graphemes must NEVER leave orphaned halves"
    );

    // Check top-right corner of the dialog box stayed intact (`╮`)!
    let plain = res.grid.to_plain_string();
    assert!(
        plain.contains('╭') && plain.contains('╮') && plain.contains('╰') && plain.contains('╯'),
        "dialog box corners must never be broken by long titles:\n{plain}"
    );
    assert!(plain.contains("Confirm"));

    // Modal layer must trap FocusOrder and occlude background hits!
    assert_eq!(
        res.focus_order.ids(),
        &[NodeId::new("modal-ok")],
        "modal dialog must trap keyboard FocusOrder"
    );
    let bg_rect = res
        .hit_map
        .rect_of(&NodeId::new("bg-action"))
        .expect("background hit recorded");
    assert_eq!(
        res.hit_map.hit_test(bg_rect.x, bg_rect.y),
        None,
        "modal dialog must occlude clicks on background widgets"
    );
    let ok_rect = res
        .hit_map
        .rect_of(&NodeId::new("modal-ok"))
        .expect("modal button hit recorded");
    assert_eq!(
        res.hit_map.hit_test(ok_rect.x, ok_rect.y),
        Some(&NodeId::new("modal-ok"))
    );

    // Explicit direct edge-slice composite test: place a 2-col emoji at col 4..6 and
    // composite an overlay starting at col 5 (slicing right through the wide grapheme!).
    let mut base = CellGrid::new(12, 3);
    let _ = base.write_str(0, 1, 12, "abcd👨‍👩‍👧‍👦ef", CellStyle::plain(), None);
    assert!(base.has_valid_grapheme_invariants());
    assert_eq!(base.get(4, 1).map(|c| c.width), Some(2));
    assert_eq!(base.get(5, 1).map(|c| c.width), Some(0));

    let mut overlay = CellGrid::new(4, 1);
    let _ = overlay.write_str(0, 0, 4, "XXXX", CellStyle::plain(), None);
    base.composite_overlay((5, 1), &overlay, false);
    assert!(
        base.has_valid_grapheme_invariants(),
        "slicing the trailing half of a wide grapheme must clear its leading half at x=4"
    );
    assert_eq!(base.get(4, 1).map(|c| c.symbol.as_str()), Some(" "));
    assert_eq!(base.get(4, 1).map(|c| c.width), Some(1));
    assert_eq!(base.get(5, 1).map(|c| c.symbol.as_str()), Some("X"));
}

#[test]
fn password_input_masks_plaintext_and_focused_text_input_tracks_scrolled_caret() {
    let secret = Node::TextInput {
        id: NodeId::new("secret"),
        kind: InputKind::Password,
        label: String::from("API Key"),
        value: String::from("sk-super-secret-token"),
        selection: TextSelection::collapsed(5),
        placeholder: String::new(),
        field_meta: None,
        disabled: false,
        read_only: false,
        invalid: false,
        max_len: None,
        clearable: false,
    };
    let res_pw = render_node(
        &secret,
        &RenderOptions::new(30, 3).focus(Some(NodeId::new("secret"))),
    );
    let plain_pw = res_pw.grid.to_plain_string();
    assert!(
        !plain_pw.contains("sk-super")
            && !plain_pw.contains("secret")
            && !plain_pw.contains("token"),
        "Password input MUST NEVER leak plaintext characters: {plain_pw:?}"
    );
    assert!(
        plain_pw.contains("•••••"),
        "Password must mask with bullets: {plain_pw:?}"
    );
    let caret_pw = res_pw
        .caret
        .expect("focused password input must report caret");
    assert_eq!(
        caret_pw,
        CaretState {
            col: 1 + 5,
            row: 0,
            bar: true
        }
    );

    // Long text input exceeding width 10 (inner width 8) scrolls horizontally keeping caret visible.
    let long_input = Node::TextInput {
        id: NodeId::new("search"),
        kind: InputKind::Text,
        label: String::from("Query"),
        value: String::from("abcdefghijklmno"),
        selection: TextSelection::range(10, 15),
        placeholder: String::new(),
        field_meta: None,
        disabled: false,
        read_only: false,
        invalid: false,
        max_len: None,
        clearable: false,
    };
    let res_long = render_node(
        &long_input,
        &RenderOptions::new(10, 1).focus(Some(NodeId::new("search"))),
    );
    let caret = res_long
        .caret
        .expect("focused text input must emit CaretState");
    assert!(
        caret.col >= 1 && caret.col < 9 && caret.row == 0 && caret.bar,
        "scrolled caret must stay inside inner brackets [1..9): {caret:?}"
    );
    assert!(res_long.grid.to_plain_string().contains("ijklmno"));
}

#[test]
fn three_pane_shell_degrades_across_compact_medium_expanded_and_anchors_popovers() {
    let anchor_btn = Node::Button {
        id: NodeId::new("menu-trigger"),
        variant: ButtonVariant::Outline,
        tone: Tone::Default,
        size: ControlSize::Md,
        label: Box::new(Node::text("Actions")),
        icon: None,
        shortcut: Some(Shortcut::primary('k')),
        disabled: false,
        loading: false,
        hint: None,
    };
    let shell = Shell::with_panes(
        "Workspace",
        ShellPanes::single(Pane::new(NodeId::new("main"), anchor_btn).title("Primary"))
            .left(
                Pane::new(NodeId::new("nav"), Node::text("Nav Items"))
                    .title("Nav")
                    .width(PaneWidth::Narrow),
            )
            .right(
                Pane::new(NodeId::new("insp"), Node::text("Inspector Props"))
                    .title("Inspector")
                    .width(PaneWidth::Narrow),
            ),
    )
    .breadcrumbs(vec![
        BreadcrumbItem::new(NodeId::new("b-root"), "Surco"),
        BreadcrumbItem::new(NodeId::new("b-cur"), "Demo").current(true),
    ])
    .push_notice(Notice::new(NodeId::new("n1"), Tone::Success, "Saved"))
    .push_layer(
        Layer::new(
            NodeId::new("popover"),
            LayerKind::Anchored {
                anchor: NodeId::new("menu-trigger"),
            },
            Node::text("Menu"),
            Node::Menu {
                id: NodeId::new("pop-menu"),
                label: String::from("Menu"),
                entries: vec![MenuEntry::Item {
                    id: NodeId::new("m-copy"),
                    label: String::from("Copy"),
                    icon: Some(IconKind::Copy),
                    shortcut: None,
                    tone: Tone::Default,
                    disabled: false,
                    checked: None,
                }],
            },
        )
        .size(LayerSize::Sm),
    );

    // Expanded (160 cols): all 3 panes visible simultaneously!
    let exp = render_shell(&shell, &RenderOptions::new(160, 24));
    let exp_plain = exp.grid.to_plain_string();
    assert!(exp_plain.contains("Nav Items") && exp_plain.contains("Inspector Props"));
    assert!(exp_plain.contains("Saved"));
    // Anchored layer positions directly below `menu-trigger`!
    let trig_r = exp
        .hit_map
        .rect_of(&NodeId::new("menu-trigger"))
        .expect("trigger rect");
    let pop_r = exp
        .hit_map
        .rect_of(&NodeId::new("popover"))
        .expect("popover rect");
    assert_eq!(
        pop_r.y,
        trig_r.bottom(),
        "anchored layer must dock beneath anchor"
    );
    assert!(pop_r.right() <= 160 && pop_r.bottom() <= 24);

    // Medium (80 cols): left + primary visible by default; right visible when active_pane=Right.
    let med = render_shell(&shell, &RenderOptions::new(80, 20));
    let med_plain = med.grid.to_plain_string();
    assert!(med_plain.contains("Nav Items"));
    let med_right = render_shell(
        &shell,
        &RenderOptions::new(80, 20).active_pane(ActivePane::Right),
    );
    assert!(med_right.grid.to_plain_string().contains("Inspector Props"));

    // Compact (45 cols): single full-width pane with pane switcher tabs (`[Primary]`).
    let cmp = render_shell(&shell, &RenderOptions::new(45, 16));
    let cmp_plain = cmp.grid.to_plain_string();
    assert!(
        cmp_plain.contains("[Primary]"),
        "compact switcher must show active pane:\n{cmp_plain}"
    );
    assert!(!cmp_plain.contains("Nav Items"));

    // Compact Sheet docks along the bottom half instead of crushing narrow width.
    let sheet_shell = Shell::new("Sheet", Node::text("Body")).push_layer(Layer::new(
        NodeId::new("sh"),
        LayerKind::Sheet {
            edge: SheetEdge::Right,
        },
        Node::text("Details"),
        Node::text("Sheet content"),
    ));
    let sh_cmp = render_shell(&sheet_shell, &RenderOptions::new(45, 16));
    let sh_rect = sh_cmp
        .hit_map
        .rect_of(&NodeId::new("sh"))
        .expect("sheet rect");
    assert_eq!(sh_rect.x, 0);
    assert_eq!(sh_rect.width, 45);
    assert!(
        sh_rect.y >= 8,
        "compact sheet must dock on bottom half: {sh_rect:?}"
    );
}

#[test]
fn data_table_collapses_narrow_and_flattens_rich_cells() {
    let table = Node::DataTable {
        id: NodeId::new("tbl"),
        label: String::from("Services"),
        columns: vec![
            TableColumn::new("name", "Service").sortable(true),
            TableColumn::new("state", "State").align(ColumnAlign::Center),
            TableColumn::new("p95", "P95").align(ColumnAlign::Right),
        ],
        rows: vec![TableRow::new(vec![
            Node::text("gateway"),
            Node::Badge {
                variant: BadgeVariant::Soft,
                tone: Tone::Success,
                icon: None,
                dot: true,
                label: String::from("Healthy"),
                remove_id: None,
            },
            Node::text("1.8ms"),
        ])],
        virtual_window: None,
        sticky_header: true,
        empty: None,
    };

    // Wide (80 cols): tabular columns with flattened Badge cell.
    let wide = render_node(&table, &RenderOptions::new(80, 8));
    let wp = wide.grid.to_plain_string();
    assert!(
        wp.contains("Service")
            && wp.contains("gateway")
            && wp.contains("[• Healthy]")
            && wp.contains("1.8ms")
    );

    // Narrow (40 cols < 48): collapses cleanly into stacked key-value cards!
    let narrow = render_node(&table, &RenderOptions::new(40, 10));
    let np = narrow.grid.to_plain_string();
    assert!(
        np.contains("Service: gateway"),
        "narrow table must collapse to cards:\n{np}"
    );
    assert!(np.contains("State: [• Healthy]"));
    assert!(np.contains("P95: 1.8ms"));
}

#[test]
fn oklch_to_ansi_quantizer_maps_primaries_grays_and_all_4_theme_presets_accurately() {
    // Exact ANSI-16 primaries map to their expected hue families.
    assert!(matches!(
        nearest_ansi16(Rgb(220, 40, 40)),
        Ansi16::Red | Ansi16::BrightRed
    ));
    assert!(matches!(
        nearest_ansi16(Rgb(30, 195, 110)),
        Ansi16::Green | Ansi16::BrightGreen
    ));
    assert!(matches!(
        nearest_ansi16(Rgb(235, 225, 30)),
        Ansi16::Yellow | Ansi16::BrightYellow
    ));
    assert!(matches!(
        nearest_ansi16(Rgb(40, 115, 220)),
        Ansi16::Blue | Ansi16::BrightBlue
    ));
    assert!(matches!(
        nearest_ansi16(Rgb(20, 175, 210)),
        Ansi16::Cyan | Ansi16::BrightCyan
    ));
    assert_eq!(nearest_ansi16(Rgb(0, 0, 0)), Ansi16::Black);
    assert_eq!(nearest_ansi16(Rgb(255, 255, 255)), Ansi16::BrightWhite);

    // ANSI-256 maps near-grays onto the 24-step grayscale ramp (232..=255) or cube corners (16, 231).
    let mid_gray = nearest_ansi256(Rgb(128, 128, 128));
    assert!(
        mid_gray >= 232,
        "mid-gray should quantize to grayscale ramp, got {mid_gray}"
    );
    assert_eq!(nearest_ansi256(Rgb(255, 0, 0)), 196); // (5, 0, 0) in 6x6x6 cube: 16 + 36*5 = 196
    assert_eq!(nearest_ansi256(Rgb(0, 255, 0)), 46); // (0, 5, 0): 16 + 6*5 = 46
    assert_eq!(nearest_ansi256(Rgb(0, 0, 255)), 21); // (0, 0, 5): 16 + 5 = 21

    // All 4 v2 presets resolve semantic tones cleanly across Plain, Ansi16, Ansi256, and Truecolor.
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast_dark(),
        Theme::high_contrast_light(),
    ] {
        // Danger, Success, Warning, Info, Accent tones map to expected chromatic ANSI-16 slots.
        let danger_16 = nearest_ansi16(theme.tones.danger.fg);
        assert!(
            matches!(danger_16, Ansi16::Red | Ansi16::BrightRed),
            "danger fg {:?} mapped unexpectedly to {:?}",
            theme.tones.danger.fg,
            danger_16
        );
        let success_16 = nearest_ansi16(theme.tones.success.fg);
        assert!(
            matches!(
                success_16,
                Ansi16::Green | Ansi16::BrightGreen | Ansi16::Cyan | Ansi16::BrightCyan
            ),
            "success fg {:?} mapped unexpectedly to {:?}",
            theme.tones.success.fg,
            success_16
        );
        let warning_16 = nearest_ansi16(theme.tones.warning.fg);
        assert!(
            matches!(warning_16, Ansi16::Yellow | Ansi16::BrightYellow),
            "warning fg {:?} mapped unexpectedly to {:?}",
            theme.tones.warning.fg,
            warning_16
        );
        let info_16 = nearest_ansi16(theme.tones.info.fg);
        assert!(
            matches!(
                info_16,
                Ansi16::Blue | Ansi16::BrightBlue | Ansi16::Cyan | Ansi16::BrightCyan
            ),
            "info fg {:?} mapped unexpectedly to {:?}",
            theme.tones.info.fg,
            info_16
        );
        let accent_16 = nearest_ansi16(theme.tones.accent.fg);
        assert!(
            !matches!(
                accent_16,
                Ansi16::Black | Ansi16::BrightBlack | Ansi16::White | Ansi16::BrightWhite
            ),
            "accent fg {:?} must stay chromatic, got {:?}",
            theme.tones.accent.fg,
            accent_16
        );

        // ANSI-16 focus_border must NOT be overridden to dim Default when Tone::Muted is also set.
        let focus_ansi16 = resolve_cell_style(
            CellStyle::plain().tone(Tone::Muted).focus_border(),
            &theme,
            ColorDepth::Ansi16,
        );
        assert!(
            matches!(focus_ansi16.fg, TermColor::Ansi16(_)),
            "focus_border in Ansi16 must resolve to a chromatic ANSI-16 color, got {:?}",
            focus_ansi16
        );
        assert!(!focus_ansi16.dim);

        // ANSI-256 resolves both fg and bg into fixed 16..=255 palette indices.
        let a256 = resolve_cell_style(
            CellStyle::plain()
                .tone(Tone::Accent)
                .bg(CellBg::ControlSelected),
            &theme,
            ColorDepth::Ansi256,
        );
        assert!(matches!(a256.fg, TermColor::Ansi256(16..=255)));
        assert!(matches!(a256.bg, TermColor::Ansi256(16..=255)));

        let plain = resolve_cell_style(
            CellStyle::plain().tone(Tone::Danger),
            &theme,
            ColorDepth::Plain,
        );
        assert_eq!(plain.fg, TermColor::Default);
        assert_eq!(plain.bg, TermColor::Default);

        let tc = resolve_cell_style(
            CellStyle::plain()
                .tone(Tone::Accent)
                .bg(CellBg::ControlSelected),
            &theme,
            ColorDepth::Truecolor,
        );
        let a_fg = theme.tones.accent.fg;
        let sel = theme.controls.selected;
        assert_eq!(tc.fg, TermColor::Rgb(a_fg.0, a_fg.1, a_fg.2));
        assert_eq!(tc.bg, TermColor::Rgb(sel.0, sel.1, sel.2));
    }
}

#[test]
fn preview_node_projection_and_ascii_icons_emit_zero_raw_ansi_escapes() {
    let widget_showcase = Node::column().with(Node::Card {
        id: Some(NodeId::new("c1")),
        surface: CardSurface::Bordered,
        padding: Space::Sm,
        header: Some(Box::new(Node::text("Overview"))),
        body: Box::new(
            Node::column()
                .with(Node::Toggle {
                    id: NodeId::new("tog"),
                    kind: ToggleKind::Switch,
                    state: CheckState::Checked,
                    label: Box::new(Node::text("Telemetry")),
                    description: None,
                    field_meta: None,
                    disabled: false,
                    invalid: false,
                })
                .with(Node::Select {
                    id: NodeId::new("sel"),
                    label: String::from("Env"),
                    mode: SelectMode::Inline,
                    multiple: false,
                    options: vec![
                        SelectOption::new("dev", "Dev"),
                        SelectOption::new("prod", "Prod"),
                    ],
                    selected: vec![String::from("prod")],
                    placeholder: None,
                    filter: None,
                    field_meta: None,
                    disabled: false,
                    invalid: false,
                })
                .with(Node::Progress {
                    kind: ProgressKind::Bar {
                        value: Some(0.75),
                        label: String::from("Sync"),
                        tone: Tone::Success,
                    },
                })
                .with(Node::Tree {
                    id: NodeId::new("tr"),
                    label: String::from("Tree"),
                    nodes: vec![TreeNode {
                        id: NodeId::new("src"),
                        label: Node::text("src"),
                        icon: Some(IconKind::FolderOpen),
                        expanded: true,
                        selected: false,
                        children: vec![TreeNode {
                            id: NodeId::new("lib"),
                            label: Node::text("lib.rs"),
                            icon: Some(IconKind::FileCode),
                            expanded: false,
                            selected: true,
                            children: Vec::new(),
                        }],
                    }],
                })
                .with(Node::CodeBlock {
                    id: NodeId::new("code"),
                    title: Some(String::from("diff.rs")),
                    caption: None,
                    language: Some(String::from("rust")),
                    copy_text: None,
                    lines: vec![
                        CodeLine::new(RichText::plain("let x = 1;"))
                            .number(1)
                            .role(CodeLineRole::Added),
                    ],
                    virtual_window: None,
                })
                .with(Node::Chart(Box::new(
                    ChartSpec::new(
                        NodeId::new("ch"),
                        ChartKind::Bar {
                            orientation: Axis::Horizontal,
                            mode: BarMode::Single,
                        },
                    )
                    .title("Latency")
                    .series(ChartSeries::new(
                        "s",
                        "ms",
                        vec![ChartPoint::new("p50", 1.2), ChartPoint::new("p99", 4.5)],
                    )),
                )))
                .with(Node::FlowCanvas(Box::new(
                    FlowSpec::new(NodeId::new("fl"))
                        .node(FlowNode::new("a", "Ingest"))
                        .node(FlowNode::new("b", "Emit"))
                        .edge(FlowEdge::new("a", "b").label("ok")),
                ))),
        ),
        footer: None,
        interactive: false,
        selected: false,
        disabled: false,
    });

    let res = render_node(&widget_showcase, &RenderOptions::new(72, 24));
    assert!(res.grid.has_valid_grapheme_invariants());
    let preview = res.grid.to_preview_node(&Theme::dark());
    let Node::CodeBlock {
        lines, copy_text, ..
    } = preview
    else {
        panic!("to_preview_node must produce Node::CodeBlock");
    };
    assert_eq!(lines.len(), 24);
    let plain = copy_text.expect("preview copy_text");
    assert!(
        !plain.contains('\x1b'),
        "preview must never contain raw ESC bytes"
    );
    assert!(plain.contains("Overview") && plain.contains("Telemetry") && plain.contains("lib.rs"));

    // FocusOrder cycling wraps forward and backward cleanly.
    assert!(res.focus_order.len() >= 3);
    let first = res.focus_order.next_after(None).expect("first focusable");
    let last = res
        .focus_order
        .prev_before(Some(first))
        .expect("wrap backward");
    assert_eq!(res.focus_order.next_after(Some(last)), Some(first));

    // All 80 IconKind ASCII fallbacks are strictly 7-bit printable ASCII.
    for icon in IconKind::ALL {
        let asc = icon_glyph(icon, GlyphSet::Ascii);
        assert!(
            !asc.is_empty() && asc.bytes().all(|b| b.is_ascii_graphic()),
            "ASCII icon glyph for {icon:?} must be printable ASCII: {asc:?}"
        );
    }

    // Pure TypeRole text check in ASCII mode.
    let ascii_res = render_node(
        &Node::text_role(TypeRole::Body, "Hello\x1b[31m\tworld"),
        &RenderOptions::new(30, 1).glyphs(GlyphSet::Ascii),
    );
    let ascii_plain = ascii_res.grid.to_plain_string();
    assert!(
        !ascii_plain.contains('\x1b'),
        "control escapes must be stripped"
    );
    assert!(ascii_plain.contains("Hello") && ascii_plain.contains("world"));
}

#[test]
fn dialog_and_sheet_small_viewports_never_panic_and_double_modal_occludes_cleanly() {
    let make_btn = |id: &str, lbl: &str| Node::Button {
        id: NodeId::new(id),
        variant: ButtonVariant::Outline,
        tone: Tone::Default,
        size: ControlSize::Md,
        label: Box::new(Node::text(lbl)),
        icon: None,
        shortcut: None,
        disabled: false,
        loading: false,
        hint: None,
    };

    let dlg_shell = Shell::new("Tiny", make_btn("bg", "BG")).push_layer(
        Layer::new(
            NodeId::new("dlg1"),
            LayerKind::Dialog,
            Node::text("Confirm"),
            Node::text("Proceed?"),
        )
        .footer(make_btn("ok1", "OK")),
    );

    // Exhaustive small-viewport sweep (including w in 5..=25 and h in 4..=6) must NEVER panic.
    for w in 0..=30u16 {
        for h in 0..=10u16 {
            let res = render_shell(&dlg_shell, &RenderOptions::new(w, h));
            assert!(
                res.grid.has_valid_grapheme_invariants(),
                "invalid grapheme invariants at {w}x{h}"
            );
        }
    }

    // Double-stacked modal Dialog traps focus in top modal and occludes first modal.
    let stacked = dlg_shell.push_layer(
        Layer::new(
            NodeId::new("dlg2"),
            LayerKind::Confirm,
            Node::text("Second"),
            Node::text("Really?"),
        )
        .size(LayerSize::Sm)
        .footer(make_btn("ok2", "Yes")),
    );
    let res = render_shell(&stacked, &RenderOptions::new(60, 18));
    assert_eq!(res.focus_order.ids(), &[NodeId::new("ok2")]);
    let ok1_r = res.hit_map.rect_of(&NodeId::new("ok1")).expect("ok1 rect");
    assert_ne!(
        res.hit_map.hit_test(ok1_r.x, ok1_r.y),
        Some(&NodeId::new("ok1"))
    );
    let ok2_r = res.hit_map.rect_of(&NodeId::new("ok2")).expect("ok2 rect");
    assert_eq!(
        res.hit_map.hit_test(ok2_r.x, ok2_r.y),
        Some(&NodeId::new("ok2"))
    );
}

#[test]
fn virtual_window_preserves_slice_offset_and_reports_global_scrollbar_metrics() {
    let list_items: Vec<ListItem> = (150..210)
        .map(|i| ListItem::new(NodeId::new(format!("r-{i}")), format!("Row #{i}")))
        .collect();
    let list = Node::List {
        id: NodeId::new("vlist"),
        label: String::from("VList"),
        items: list_items,
        virtual_window: Some(VirtualWindow::new(500, 150, Density::Default)),
        empty: None,
    };
    let res = render_node(
        &list,
        &RenderOptions::new(40, 10).scroll_offset(NodeId::new("vlist"), 150),
    );
    let plain = res.grid.to_plain_string();
    let first_line = plain.lines().next().unwrap_or("");
    assert!(
        first_line.contains("Row #150"),
        "VirtualWindow slice at offset=150 with scroll=150 must render Row #150 on line 0, got: {first_line:?}"
    );
    assert_eq!(res.scrollbars.len(), 1);
    assert_eq!(res.scrollbars[0].total_rows, 500);
    assert_eq!(res.scrollbars[0].offset, 150);

    let rows: Vec<TableRow> = (200..240)
        .map(|i| TableRow::new(vec![Node::text(format!("T-{i}")), Node::text("ok")]))
        .collect();
    let table = Node::DataTable {
        id: NodeId::new("vtbl"),
        label: String::from("VTbl"),
        columns: vec![
            TableColumn::new("id", "ID"),
            TableColumn::new("st", "State"),
        ],
        rows,
        virtual_window: Some(VirtualWindow::new(500, 200, Density::Default)),
        sticky_header: true,
        empty: None,
    };
    let tres = render_node(
        &table,
        &RenderOptions::new(40, 8).scroll_offset(NodeId::new("vtbl"), 205),
    );
    let tplain = tres.grid.to_plain_string();
    assert!(
        tplain.lines().nth(2).unwrap_or("").contains("T-205"),
        "VirtualWindow DataTable must start at T-205:\n{tplain}"
    );
    assert_eq!(tres.scrollbars[0].total_rows, 500);
    assert_eq!(tres.scrollbars[0].offset, 205);
}

#[test]
fn narrow_tables_charts_and_code_blocks_never_bleed_past_rect_bounds() {
    let cols: Vec<TableColumn> = (0..40)
        .map(|i| TableColumn::new(format!("c{i}"), format!("C{i}")))
        .collect();
    let row_cells: Vec<Node> = (0..40).map(|i| Node::text(format!("v{i}"))).collect();
    let wide_table = Node::DataTable {
        id: NodeId::new("many-col"),
        label: String::from("Wide"),
        columns: cols,
        rows: vec![TableRow::new(row_cells)],
        virtual_window: None,
        sticky_header: false,
        empty: None,
    };
    let split = Node::Split {
        id: NodeId::new("sp"),
        axis: Axis::Horizontal,
        ratio_percent: 50,
        collapse_below: surco_core::v1::ViewportClass::Compact,
        resizable: false,
        primary: Box::new(wide_table),
        secondary: Box::new(Node::text("GUARD")),
    };
    let res = render_node(&split, &RenderOptions::new(101, 6));
    assert!(res.grid.has_valid_grapheme_invariants());
    let row0 = res.grid.to_plain_string();
    assert!(
        row0.lines().next().unwrap_or("").contains("GUARD"),
        "many-col table must not bleed into secondary Split pane:\n{row0}"
    );

    let nan_chart = Node::Chart(Box::new(
        ChartSpec::new(
            NodeId::new("nan-ch"),
            ChartKind::Bar {
                orientation: Axis::Horizontal,
                mode: BarMode::Single,
            },
        )
        .series(ChartSeries::new(
            "s",
            "S",
            vec![
                ChartPoint::new("ok", 5.0),
                ChartPoint::new("bad", f64::NAN),
                ChartPoint::new("neg", -2.5),
            ],
        )),
    ));
    let ch_res = render_node(&nan_chart, &RenderOptions::new(30, 5));
    let ch_plain = ch_res.grid.to_plain_string();
    assert!(
        ch_plain.contains('—'),
        "NaN point must paint em-dash:\n{ch_plain}"
    );
    assert!(ch_plain.contains("-2.5"));

    let mut empty_spec = ChartSpec::new(
        NodeId::new("empty-ch"),
        ChartKind::Bar {
            orientation: Axis::Horizontal,
            mode: BarMode::Single,
        },
    );
    empty_spec.empty_label = Some(String::from("Nothing recorded"));
    let empty_res = render_node(
        &Node::Chart(Box::new(empty_spec)),
        &RenderOptions::new(25, 3),
    );
    assert!(
        empty_res
            .grid
            .to_plain_string()
            .contains("Nothing recorded")
    );

    let tiny_row = Node::row()
        .with_flex(Flex::Fixed, nan_chart)
        .with(Node::text("SAFE"));
    let tiny_res = render_node(&tiny_row, &RenderOptions::new(10, 4));
    assert!(tiny_res.grid.has_valid_grapheme_invariants());
}

#[test]
fn multiline_text_input_scrolls_vertically_expands_tabs_and_gates_disabled_caret() {
    let val = "line0\nline1\n\tindented\nline3\nline4";
    let head = val.len() - 1;
    let input = Node::TextInput {
        id: NodeId::new("ml"),
        kind: InputKind::Multiline,
        label: String::from("Notes"),
        value: val.to_string(),
        selection: TextSelection::collapsed(head),
        placeholder: String::new(),
        field_meta: None,
        disabled: false,
        read_only: false,
        invalid: false,
        max_len: None,
        clearable: false,
    };
    let res = render_node(
        &input,
        &RenderOptions::new(20, 3).focus(Some(NodeId::new("ml"))),
    );
    assert!(res.grid.has_valid_grapheme_invariants());
    let plain = res.grid.to_plain_string();
    assert!(
        plain.contains("indented") && plain.contains("line3") && plain.contains("line4"),
        "multiline input must scroll vertically to lines 2..=4:\n{plain}"
    );
    let caret = res
        .caret
        .expect("focused multiline input must report caret");
    assert_eq!(
        caret.row, 2,
        "caret on last line must sit on bottom visible row"
    );
    let hit = res
        .hit_map
        .rect_of(&NodeId::new("ml"))
        .expect("multiline hit");
    assert_eq!(
        hit.height, 3,
        "multiline hit rect must span full field height"
    );

    let dis_input = Node::TextInput {
        id: NodeId::new("dis"),
        kind: InputKind::Text,
        label: String::from("Locked"),
        value: String::from("a\tb"),
        selection: TextSelection::collapsed(1),
        placeholder: String::new(),
        field_meta: None,
        disabled: true,
        read_only: false,
        invalid: false,
        max_len: None,
        clearable: false,
    };
    let dis_res = render_node(
        &dis_input,
        &RenderOptions::new(16, 1).focus(Some(NodeId::new("dis"))),
    );
    assert!(
        dis_res.caret.is_none(),
        "disabled input must never emit CaretState"
    );
    assert!(dis_res.grid.has_valid_grapheme_invariants());
    assert_eq!(dis_res.grid.get(2, 0).map(|c| c.width), Some(1));
    assert_eq!(dis_res.grid.get(3, 0).map(|c| c.width), Some(1));
}

#[test]
fn card_headers_scroll_area_anchor_grapheme_width_word_wrap_notices_and_flow_faults() {
    let plain_card = Node::Card {
        id: None,
        surface: CardSurface::Plain,
        padding: Space::None,
        header: Some(Box::new(Node::text("Plain Header"))),
        body: Box::new(Node::text("Plain Body")),
        footer: None,
        interactive: false,
        selected: false,
        disabled: false,
    };
    let pc_res = render_node(&plain_card, &RenderOptions::new(30, 4));
    assert!(pc_res.grid.to_plain_string().contains("Plain Header"));

    let hdr_btn = Node::Button {
        id: NodeId::new("card-hdr-btn"),
        variant: ButtonVariant::Ghost,
        tone: Tone::Accent,
        size: ControlSize::Sm,
        label: Box::new(Node::text("Edit")),
        icon: None,
        shortcut: None,
        disabled: false,
        loading: false,
        hint: None,
    };
    let int_card = Node::Card {
        id: None,
        surface: CardSurface::Bordered,
        padding: Space::None,
        header: Some(Box::new(hdr_btn)),
        body: Box::new(Node::text("Body")),
        footer: None,
        interactive: false,
        selected: false,
        disabled: false,
    };
    let ic_res = render_node(&int_card, &RenderOptions::new(30, 6));
    assert!(
        ic_res
            .focus_order
            .ids()
            .contains(&NodeId::new("card-hdr-btn"))
    );

    let mut long_col = Node::column();
    for i in 0..10 {
        long_col = long_col.with(Node::Button {
            id: NodeId::new(format!("b{i}")),
            variant: ButtonVariant::Ghost,
            tone: Tone::Default,
            size: ControlSize::Sm,
            label: Box::new(Node::text(format!("Item {i}"))),
            icon: None,
            shortcut: None,
            disabled: false,
            loading: false,
            hint: None,
        });
    }
    let sa_end = Node::ScrollArea {
        id: NodeId::new("sa"),
        label: String::from("Log"),
        anchor: ScrollAnchor::End,
        sticky_header: None,
        sticky_footer: None,
        child: Box::new(long_col.clone()),
    };
    let sa_end_res = render_node(&sa_end, &RenderOptions::new(24, 4));
    assert!(
        sa_end_res.grid.to_plain_string().contains("Item 9"),
        "ScrollAnchor::End must tail to Item 9:\n{}",
        sa_end_res.grid.to_plain_string()
    );
    let sa_top = Node::ScrollArea {
        id: NodeId::new("sa"),
        label: String::from("Log"),
        anchor: ScrollAnchor::Start,
        sticky_header: None,
        sticky_footer: None,
        child: Box::new(long_col),
    };
    let sa_top_res = render_node(&sa_top, &RenderOptions::new(24, 4));
    assert_eq!(
        sa_top_res.focus_order.len(),
        sa_end_res.focus_order.len(),
        "FocusOrder must be consistent between scroll==0 and scroll>0"
    );

    assert_eq!(grapheme_width("\t"), 2);
    assert_eq!(grapheme_width("\x1b"), 0);
    assert_eq!(grapheme_width("\u{200d}"), 0);
    assert_eq!(grapheme_width("\u{fe0f}"), 0);
    assert_eq!(grapheme_width("👨‍👩‍👧‍👦"), 2);
    assert_eq!(grapheme_width("👍🏽"), 2);
    assert_eq!(grapheme_width("🇦🇷"), 2);
    assert_eq!(grapheme_width("e\u{0301}"), 1);
    assert_eq!(grapheme_width("日"), 2);

    let wrap_node = Node::Text {
        id: None,
        role: TypeRole::Body,
        content: RichText::new()
            .push_run(TextRun::plain("hello "))
            .push_run(TextRun::plain("world").strong()),
        wrap: WrapMode::Wrap,
    };
    assert_eq!(measure_node_height(&wrap_node, 8), 2);
    let wrap_res = render_node(&wrap_node, &RenderOptions::new(8, 2));
    let wlines: Vec<String> = wrap_res
        .grid
        .to_plain_string()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(wlines, vec!["hello", "world"]);

    let splice_node = Node::Text {
        id: None,
        role: TypeRole::Body,
        content: RichText::new()
            .push_run(TextRun::plain("a日"))
            .push_run(TextRun::plain("X")),
        wrap: WrapMode::NoWrap,
    };
    let sp_res = render_node(&splice_node, &RenderOptions::new(2, 1));
    assert_eq!(
        sp_res.grid.to_plain_string(),
        "a",
        "Run 2 must not splice after Run 1's wide grapheme couldn't fit"
    );

    let notice_shell = Shell::new("N", Node::text("ok")).push_notice(
        Notice::new(NodeId::new("n"), Tone::Warning, "Disk low")
            .action(NodeId::new("na"), "VeryLongActionLabel"),
    );
    let n_res = render_shell(&notice_shell, &RenderOptions::new(14, 4));
    assert!(
        n_res.grid.to_plain_string().contains("Disk low"),
        "notice title must remain visible when action label overflows viewport:\n{}",
        n_res.grid.to_plain_string()
    );

    let mut flow = FlowSpec::new(NodeId::new("f"))
        .node(FlowNode::new("a", "Start"))
        .node(FlowNode::new("b", "End"))
        .edge(FlowEdge::new("a", "b"));
    flow.faults.push((
        FlowChosen::Node(String::from("b")),
        String::from("Unreachable"),
    ));
    let f_res = render_node(
        &Node::FlowCanvas(Box::new(flow)),
        &RenderOptions::new(50, 6),
    );
    let fp = f_res.grid.to_plain_string();
    assert!(
        fp.contains("1 faults") && fp.contains("Unreachable"),
        "flow faults missing:\n{fp}"
    );

    let hstack = Node::row()
        .gap(Space::Xs)
        .with(Node::text(
            "A very long leading text label that exceeds viewport width",
        ))
        .with(Node::Button {
            id: NodeId::new("trail-btn"),
            variant: ButtonVariant::Outline,
            tone: Tone::Accent,
            size: ControlSize::Sm,
            label: Box::new(Node::text("Go")),
            icon: None,
            shortcut: None,
            disabled: false,
            loading: false,
            hint: None,
        });
    let h_res = render_node(&hstack, &RenderOptions::new(24, 1));
    assert!(
        h_res.focus_order.ids().contains(&NodeId::new("trail-btn")),
        "trailing button in overflowing horizontal stack must remain visible and focusable"
    );
}
