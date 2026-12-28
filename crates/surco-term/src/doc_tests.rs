use surco_core::bars::{Bars, BarsPart, BarsRow};
use surco_core::doc::{
    Axis, Badge, BadgeVariant, BarMode, BarSegment, Block, ChartKind, ChartPoint, ChartSeries,
    ChartSpec, CodeLine, ColumnAlign, ColumnWidth, Document, KeyValueRow, ListItem, ProgressKind,
    TableColumn, TableRow,
};
use surco_core::graph::{
    EdgeKind, EdgeRole, GraphDirection, GraphEdge, GraphNode, GraphShape, GraphSpec,
};
use surco_core::icon::IconKind;
use surco_core::link::Link;
use surco_core::meter::{Certainty, Meter, MeterBar, MeterLevel};
use surco_core::text::{CodeLineRole, Depth, HeadingLevel, RichText, TextFill, TextRun, WrapMode};
use surco_tokens::{Theme, Tone, TypeRole};

use crate::{
    CellBg, CellGrid, CellStyle, ColorDepth, GlyphSet, TermColor, TermOptions, TermPalette,
    render_document, render_graph, render_plain,
};

#[test]
fn term_palette_quantizes_every_slot_across_all_color_depths() {
    let dark = Theme::dark();
    let plain = TermPalette::from_theme(&dark, ColorDepth::Plain);
    assert_eq!(plain.depth, ColorDepth::Plain);
    assert_eq!(plain.surfaces.base, TermColor::Default);
    assert_eq!(plain.ink.primary, TermColor::Default);
    assert_eq!(plain.dataviz[0], TermColor::Default);

    let a16 = TermPalette::from_theme(&dark, ColorDepth::Ansi16);
    assert!(matches!(a16.tones.danger.fg, TermColor::Ansi16(_)));
    assert!(matches!(a16.borders.focus, TermColor::Ansi16(_)));

    let a256 = TermPalette::from_theme(&dark, ColorDepth::Ansi256);
    assert!(matches!(a256.syntax.keyword, TermColor::Ansi256(_)));
    assert!(matches!(a256.diff.added_fg, TermColor::Ansi256(_)));

    let tc = TermPalette::from_theme(&dark, ColorDepth::Truecolor);
    let rgb = dark.surfaces.base;
    assert_eq!(tc.surfaces.base, TermColor::Rgb(rgb.0, rgb.1, rgb.2));
    let viz = dark.dataviz.series[7];
    assert_eq!(tc.dataviz[7], TermColor::Rgb(viz.0, viz.1, viz.2));
}

#[test]
fn put_grapheme_expands_tab_to_spaces_and_preserves_invariants() {
    let mut grid = CellGrid::new(6, 1);
    let used = grid.put_grapheme(1, 0, "\t", CellStyle::plain().tone(Tone::Accent), None);
    assert_eq!(used, 2);
    assert!(grid.has_valid_grapheme_invariants());
    assert_eq!(grid.get(1, 0).map(|c| c.symbol.as_str()), Some(" "));
    assert_eq!(grid.get(2, 0).map(|c| c.symbol.as_str()), Some(" "));
    assert!(!grid.to_plain_string().contains('\t'));

    // Tab on final column consumes 1 col cleanly without overflow.
    let last_used = grid.put_grapheme(5, 0, "\t", CellStyle::plain(), None);
    assert_eq!(last_used, 1);
    assert!(grid.has_valid_grapheme_invariants());
}

#[test]
fn render_document_covers_every_block_ascii_hygiene_narrow_widths_and_preview_block() {
    let chart = ChartSpec::new(ChartKind::Bar {
        orientation: Axis::Horizontal,
        mode: BarMode::Single,
    })
    .title("Latency")
    .series(ChartSeries::new(
        "s",
        "p95",
        vec![
            ChartPoint::new("Parse", 1.2),
            ChartPoint::new("Bad", f64::NAN),
            ChartPoint::new("Paint", 4.5),
        ],
    ));

    let graph = GraphSpec::new()
        .title("Flow")
        .node(
            GraphNode::new("a", "Source")
                .shape(GraphShape::Round)
                .tone(Tone::Accent),
        )
        .node(GraphNode::new("b", "Check").shape(GraphShape::Decision))
        .node(GraphNode::new("c", "Ship").tone(Tone::Success))
        .edge(GraphEdge::new("a", "b").label("ok"))
        .edge(GraphEdge::new("b", "c").kind(EdgeKind::Thick))
        .edge(GraphEdge::new("a", "c").kind(EdgeKind::Dotted))
        .edge(GraphEdge::new("c", "a").role(EdgeRole::LoopBack));

    let link = Link::parse("https://surco.dev/docs").expect("link");
    let wrapped_rt = RichText::new().push_run(
        TextRun::plain("linked words spanning multiple lines cleanly")
            .bg(TextFill::Selected)
            .link(link.clone()),
    );

    let doc = Document::new()
        .title("Release Report")
        .subtitle(RichText::plain("All checks green"))
        .meta(KeyValueRow::new("Tag", "v1.0.0").hint("signed"))
        .with(Block::Empty)
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Summary"),
            subtitle: Some(RichText::plain("Quick glance")),
            children: vec![Block::Paragraph {
                role: TypeRole::Body,
                wrap: WrapMode::Wrap,
                content: wrapped_rt,
            }],
        })
        .with(Block::List {
            ordered: false,
            items: vec![ListItem::new("Verified WCAG").checked(true)],
        })
        .with(Block::KeyValue {
            rows: vec![KeyValueRow::new("Engine", "surco-term").hint("pure")],
        })
        .with(Block::Table {
            caption: Some(String::from("Benchmarks")),
            columns: vec![
                TableColumn::new("Suite"),
                TableColumn::new("Time").align(ColumnAlign::Right),
            ],
            rows: vec![TableRow::new(vec![
                RichText::plain("graph"),
                RichText::plain("1ms"),
            ])],
            empty: None,
        })
        .with(Block::CodeBlock {
            title: Some(String::from("diff.rs")),
            caption: Some(String::from("Added line")),
            language: Some(String::from("rust")),
            lines: vec![
                CodeLine::new("let a = 1;").diff_numbers(Some(1), Some(1)),
                CodeLine::new("let b = 2;")
                    .diff_numbers(None, Some(2))
                    .role(CodeLineRole::Added)
                    .note("new binding"),
            ],
        })
        .with(Block::Callout {
            tone: Tone::Warning,
            icon: Some(IconKind::Warning),
            title: Some(RichText::plain("Heads up")),
            body: vec![Block::paragraph("Check narrow width too.")],
        })
        .with(Block::BadgeRow {
            badges: vec![
                Badge::new("PASS")
                    .variant(BadgeVariant::Solid)
                    .tone(Tone::Success),
            ],
        })
        .with(Block::Progress {
            kind: ProgressKind::Segmented {
                label: String::from("Checks"),
                denominator: 4,
                segments: vec![BarSegment::new("pass", 4, Tone::Success)],
                show_legend: true,
            },
        })
        .with(Block::Divider {
            label: Some(String::from("Visuals")),
        })
        .with(Block::Disclosure {
            summary: RichText::plain("Details"),
            open: true,
            body: vec![Block::paragraph("Visible body")],
        })
        .with(Block::Meter(
            Meter::new("Disk", "44 of 50 GB")
                .level(MeterLevel::Near)
                .bar(
                    MeterBar::new(50)
                        .part(Certainty::Settled, 30)
                        .part(Certainty::InProgress, 10)
                        .part(Certainty::Reserved, 2)
                        .part(Certainty::Expected, 2),
                ),
        ))
        .with(Block::Bars(Bars::new(9).title("By step").row(
            BarsRow::new("tests", "9s").part(BarsPart::new(9).label("unit")),
        )))
        .with(Block::Chart(Box::new(chart)))
        .with(Block::Graph(Box::new(graph)))
        .with(Block::at_depth(Depth::Full, Block::paragraph("Depth body")));

    let theme = Theme::dark();

    // 1. ASCII mode must emit strictly 7-bit printable ASCII (no Unicode em-dash).
    let ascii_grid = render_document(
        &doc,
        &TermOptions::new(80, &theme)
            .color_depth(ColorDepth::Plain)
            .glyphs(GlyphSet::Ascii),
    );
    assert!(ascii_grid.has_valid_grapheme_invariants());
    let ascii_plain = render_plain(&ascii_grid);
    assert!(
        ascii_plain
            .bytes()
            .all(|b| b == b'\n' || (0x20..=0x7e).contains(&b)),
        "ASCII render must be strictly 7-bit ASCII:\n{ascii_plain}"
    );
    assert!(ascii_plain.contains("Release Report"));
    assert!(ascii_plain.contains("Source"));
    assert!(ascii_plain.contains("Ship"));
    assert!(ascii_plain.contains("-- signed"));

    // 2. Wrapped rich text preserves inter-word space `bg` and `link` continuity.
    let wrapped_doc = Document::new().with(Block::Paragraph {
        role: TypeRole::Body,
        wrap: WrapMode::Wrap,
        content: RichText::new().push_run(
            TextRun::plain("alpha beta gamma")
                .bg(TextFill::Selected)
                .link(link.clone()),
        ),
    });
    let wgrid = render_document(&wrapped_doc, &TermOptions::new(11, &theme));
    // Row 0 holds "alpha beta" -> cell at col 5 is the inter-word space!
    let space_cell = wgrid.get(5, 0).expect("space cell");
    assert_eq!(space_cell.symbol, " ");
    assert_eq!(space_cell.style.bg, Some(CellBg::ControlSelected));
    assert_eq!(space_cell.link.as_ref(), Some(&link));

    // 3. Narrow widths (`<= 4` cols) never panic or collapse callout inner width to 0.
    let narrow_grid = render_document(&doc, &TermOptions::new(4, &theme));
    assert!(narrow_grid.has_valid_grapheme_invariants());
    assert!(narrow_grid.height() > 0);

    // 4. `to_preview_block` projects styled cells without escape sequences.
    let preview = ascii_grid.to_preview_block();
    let Block::CodeBlock { lines, .. } = preview else {
        panic!("to_preview_block must return Block::CodeBlock");
    };
    assert_eq!(lines.len(), usize::from(ascii_grid.height()));
    assert!(lines.iter().all(|l| !l.line.plain_text().contains('\x1b')));
}

#[test]
fn render_graph_draws_all_four_directions_and_falls_back_cleanly_when_narrow() {
    let theme = Theme::dark();
    for dir in [
        GraphDirection::Right,
        GraphDirection::Left,
        GraphDirection::Down,
        GraphDirection::Up,
    ] {
        let spec = GraphSpec::new()
            .direction(dir)
            .node(GraphNode::new("a", "Start"))
            .node(GraphNode::new("b", "Middle"))
            .node(GraphNode::new("c", "Finish"))
            .edge(GraphEdge::new("a", "b").label("go"))
            .edge(GraphEdge::new("b", "c"))
            .edge(GraphEdge::new("a", "c").kind(EdgeKind::Dotted));

        let wide = render_graph(&spec, 90, &theme, ColorDepth::Truecolor, GlyphSet::Unicode);
        assert!(wide.has_valid_grapheme_invariants());
        let txt = render_plain(&wide);
        assert!(txt.contains("Start") && txt.contains("Middle") && txt.contains("Finish"));
        assert!(
            txt.contains('┌') || txt.contains('╭'),
            "expected box drawing:\n{txt}"
        );

        // Narrow width triggers clean outline fallback without panicking.
        let narrow = render_graph(&spec, 14, &theme, ColorDepth::Plain, GlyphSet::Ascii);
        assert!(narrow.has_valid_grapheme_invariants());
        assert!(narrow.height() > 0);
    }
}

#[test]
fn render_graph_preserves_reversed_back_edges_and_labels() {
    let theme = Theme::dark();
    for dir in [GraphDirection::Left, GraphDirection::Up] {
        let spec = GraphSpec::new()
            .direction(dir)
            .node(GraphNode::new("a", "Alpha"))
            .node(GraphNode::new("b", "Beta"))
            .node(GraphNode::new("c", "Gamma"))
            .edge(GraphEdge::new("a", "b").label("ok"))
            .edge(GraphEdge::new("b", "c"))
            .edge(GraphEdge::new("b", "a").role(surco_core::graph::EdgeRole::LoopBack));

        let grid = render_graph(&spec, 100, &theme, ColorDepth::Truecolor, GlyphSet::Unicode);
        assert!(grid.has_valid_grapheme_invariants());
        let plain = render_plain(&grid);
        assert!(plain.contains("Alpha") && plain.contains("Beta") && plain.contains("Gamma"));
        assert!(
            plain.contains("ok"),
            "reversed direction {dir:?} dropped forward edge label:\n{plain}"
        );
    }

    // Asymmetric widths under GraphDirection::Left (both short->long and long->short).
    for (src, dst) in [("A", "LongDestinationNode"), ("LongSourceNodeLabel", "B")] {
        let spec = GraphSpec::new()
            .direction(GraphDirection::Left)
            .node(GraphNode::new("a", src))
            .node(GraphNode::new("b", dst))
            .edge(GraphEdge::new("a", "b").label("ok"));
        let grid = render_graph(&spec, 100, &theme, ColorDepth::Truecolor, GlyphSet::Unicode);
        let plain = render_plain(&grid);
        assert!(plain.contains(src), "missing {src} in:\n{plain}");
        assert!(plain.contains(dst), "missing {dst} in:\n{plain}");
        assert!(plain.contains("ok"), "missing label in:\n{plain}");
    }

    // Asymmetric heights + fan-out labels under GraphDirection::Up.
    let up_asym = GraphSpec::new()
        .direction(GraphDirection::Up)
        .node(GraphNode::new("a", "Start"))
        .node(GraphNode::new("b", "Left").note("Extra note"))
        .node(GraphNode::new("c", "Right"))
        .edge(GraphEdge::new("a", "b").label("left"))
        .edge(GraphEdge::new("a", "c").label("right"));
    let up_grid = render_graph(
        &up_asym,
        100,
        &theme,
        ColorDepth::Truecolor,
        GlyphSet::Unicode,
    );
    let up_plain = render_plain(&up_grid);
    assert!(up_plain.contains("Start") && up_plain.contains("Left") && up_plain.contains("Right"));
    assert!(
        up_plain.contains("left") && up_plain.contains("right"),
        "GraphDirection::Up dropped fan-out labels:\n{up_plain}"
    );
}

/// The heading and the only row of a table of `text` and then `figures`, `width` wide.
fn heading_and_row(text: &[(&str, &str)], figures: &[(&str, &str)], width: u16) -> [String; 2] {
    let figure = |title: &str| {
        TableColumn::new(title)
            .align(ColumnAlign::Right)
            .width(ColumnWidth::Shrink)
    };
    let titles = text.iter().map(|(title, _)| TableColumn::new(*title));
    let cells = text.iter().chain(figures);
    let table = Document::new().with(Block::Table {
        caption: None,
        columns: titles
            .chain(figures.iter().map(|(title, _)| figure(title)))
            .collect(),
        rows: vec![TableRow::new(
            cells.map(|(_, cell)| RichText::plain(*cell)).collect(),
        )],
        empty: None,
    });
    let theme = Theme::dark();
    let plain = render_plain(&render_document(&table, &TermOptions::new(width, &theme)));
    let line = |at: usize| {
        plain
            .lines()
            .nth(at)
            .unwrap_or_default()
            .trim_end()
            .to_owned()
    };
    [line(0), line(2)]
}

/// A table with no room gives up a sentence first, then the headings wider than what is under
/// them, then the rest of its text, and at the end its figures and its short IDs.
#[test]
fn a_table_that_does_not_fit_cuts_last_what_says_the_most() {
    let run = [
        ("Run", "000024"),
        ("State", "running"),
        ("Workflow", "deploy"),
        ("Summary", "Cap the wait of a retry at 30 seconds"),
    ];
    let used = [("Cost", "at least $26.45")];
    for (width, heading, row) in [
        (
            64,
            "Run     State    Workflow  Summary                          Cost",
            "000024  running  deploy    Cap the wait of a r…  at least $26.45",
        ),
        (
            52,
            "Run     State    Workf…  Summary                Cost",
            "000024  running  deploy  Cap the w…  at least $26.45",
        ),
        (
            45,
            "Run     State  Workf…  Summ…             Cost",
            "000024  runn…  deploy  Cap …  at least $26.45",
        ),
    ] {
        assert_eq!(
            heading_and_row(&run, &used, width),
            [heading, row],
            "{width}"
        );
    }

    let prices = [
        ("New input", "$8"),
        ("Cache read", "$0.20"),
        ("Cache write", "$10 or $16"),
        ("Output", "$40"),
    ];
    let of_a_model = heading_and_row(&[("Model", "Fable 5.2")], &prices, 45);
    assert_eq!(
        of_a_model,
        [
            "Model      New …  Cache …  Cache write  Outp…",
            "Fable 5.2     $8    $0.20   $10 or $16    $40",
        ]
    );
}

#[test]
fn render_document_preserves_callout_bg_nonzero_chart_scale_and_u64_saturation() {
    let theme = Theme::dark();
    let doc = Document::new()
        .with(Block::Callout {
            tone: Tone::Warning,
            icon: Some(IconKind::Warning),
            title: Some(RichText::new()),
            body: vec![Block::paragraph("Body keeps warning tint")],
        })
        .with(Block::Chart(Box::new(
            ChartSpec::new(ChartKind::Line {
                curve: surco_core::doc::CurveStyle::Linear,
                show_points: false,
            })
            .series(ChartSeries::new(
                "s",
                "Series",
                vec![
                    ChartPoint::new("A", 100.0),
                    ChartPoint::new("B", 105.0),
                    ChartPoint::new("C", 110.0),
                ],
            )),
        )))
        .with(Block::Progress {
            kind: ProgressKind::Segmented {
                label: String::from("Sat"),
                denominator: 100,
                segments: vec![
                    BarSegment::new("One", u64::MAX, Tone::Accent),
                    BarSegment::new("Two", u64::MAX, Tone::Success),
                ],
                show_legend: false,
            },
        });

    let grid = render_document(&doc, &TermOptions::new(60, &theme));
    assert!(grid.has_valid_grapheme_invariants());
    // Callout body cell must keep `CellBg::ToneBg(Tone::Warning)` and render icon even with empty title.
    let body_cell = grid.get(4, 0).expect("callout body cell");
    assert_eq!(body_cell.style.bg, Some(CellBg::ToneBg(Tone::Warning)));
    let plain = render_plain(&grid);
    assert!(plain.contains(crate::glyph::icon_glyph(
        IconKind::Warning,
        GlyphSet::Unicode
    )));
    // Chart lines for 100 vs 110 must have distinct bar lengths (not all clamped to 100%).
    let bar_a = plain
        .lines()
        .find(|l| l.starts_with('A'))
        .expect("row A")
        .matches('█')
        .count();
    let bar_c = plain
        .lines()
        .find(|l| l.starts_with('C'))
        .expect("row C")
        .matches('█')
        .count();
    assert!(
        bar_c > bar_a,
        "expected bar C ({bar_c}) > bar A ({bar_a}) in:\n{plain}"
    );
}

#[test]
fn oklch_to_ansi_quantizer_maps_primaries_grays_and_all_4_theme_presets_accurately() {
    use crate::color::{Ansi16, TermColor, nearest_ansi16, nearest_ansi256, resolve_cell_style};
    use surco_tokens::Rgb;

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

    assert!(nearest_ansi256(Rgb(128, 128, 128)) >= 232);
    assert_eq!(nearest_ansi256(Rgb(255, 0, 0)), 196);
    assert_eq!(nearest_ansi256(Rgb(0, 255, 0)), 46);
    assert_eq!(nearest_ansi256(Rgb(0, 0, 255)), 21);

    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast_dark(),
        Theme::high_contrast_light(),
    ] {
        assert!(matches!(
            nearest_ansi16(theme.tones.danger.fg),
            Ansi16::Red | Ansi16::BrightRed
        ));
        assert!(matches!(
            nearest_ansi16(theme.tones.warning.fg),
            Ansi16::Yellow | Ansi16::BrightYellow
        ));
        let focus_ansi16 = resolve_cell_style(
            CellStyle::plain().tone(Tone::Muted).focus_border(),
            &theme,
            ColorDepth::Ansi16,
        );
        assert!(matches!(focus_ansi16.fg, TermColor::Ansi16(_)));
        assert!(!focus_ansi16.dim);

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
    }
}

#[test]
fn wide_grapheme_overlay_slicing_clears_orphaned_halves() {
    let mut base = CellGrid::new(12, 3);
    let _ = base.write_str(0, 1, 12, "abcd👨‍👩‍👧‍👦ef", CellStyle::plain(), None);
    assert!(base.has_valid_grapheme_invariants());
    assert_eq!(base.get(4, 1).map(|c| c.width), Some(2));
    assert_eq!(base.get(5, 1).map(|c| c.width), Some(0));

    let mut overlay = CellGrid::new(4, 1);
    let _ = overlay.write_str(0, 0, 4, "XXXX", CellStyle::plain(), None);
    base.composite_overlay((5, 1), &overlay, false);
    assert!(base.has_valid_grapheme_invariants());
    assert_eq!(base.get(4, 1).map(|c| c.symbol.as_str()), Some(" "));
    assert_eq!(base.get(4, 1).map(|c| c.width), Some(1));
    assert_eq!(base.get(5, 1).map(|c| c.symbol.as_str()), Some("X"));
}
