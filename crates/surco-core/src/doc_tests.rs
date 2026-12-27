use std::path::Path;

use surco_tokens::{Tone, TypeRole};

use crate::bars::{Bars, BarsPart, BarsRow};
use crate::doc::{
    Axis, AxisSpec, BLOCK_VARIANT_COUNT, Badge, BadgeVariant, BarMode, BarSegment, Block,
    ChartKind, ChartPoint, ChartSeries, ChartSpec, CodeLine, ColumnAlign, Document, KeyValueRow,
    ListItem, ProgressKind, SeriesTone, TableColumn, TableRow, format_chart_number, nice_ticks,
    sanitize_value,
};
use crate::graph::{
    DefaultProportionalMetrics, EdgeKind, EdgeRole, EdgeRouting, GraphDirection, GraphEdge,
    GraphGroup, GraphLane, GraphNode, GraphShape, GraphSpec, TextMetrics, layout_graph,
};
use crate::icon::IconKind;
use crate::link::{Link, Target};
use crate::markdown::{parse, parse_inline};
use crate::meter::{Certainty, Meter, MeterBar};
use crate::text::{CodeLineRole, Depth, HeadingLevel, RichText, WrapMode};

#[test]
fn link_parse_strictly_validates_schemes_relative_paths_and_traversal() {
    assert_eq!(
        Link::parse("https://surco.dev/docs?a=1#top")
            .map(|l| l.target() == Target::Web("https://surco.dev/docs?a=1#top")),
        Some(true)
    );
    assert_eq!(
        Link::parse("http://127.0.0.1:4173/")
            .map(|l| l.target() == Target::Web("http://127.0.0.1:4173/")),
        Some(true)
    );
    assert_eq!(
        Link::parse("mailto:team@example.com")
            .map(|l| l.target() == Target::Mail("mailto:team@example.com")),
        Some(true)
    );
    assert_eq!(
        Link::parse("#section-2").map(|l| l.target() == Target::Within("section-2")),
        Some(true)
    );
    for rel in [
        "tokens.html",
        "./tokens.html#dark",
        "docs/guide.html?v=1",
        "/surco/charts.html",
    ] {
        let parsed = Link::parse(rel).unwrap_or_else(|| panic!("expected safe relative `{rel}`"));
        assert_eq!(parsed.target(), Target::Relative(rel));
    }

    // Unsafe schemes, protocol-relative URLs, path traversal, and injection chars MUST be rejected.
    for bad in [
        "",
        "   ",
        "#",
        "file:///etc/passwd",
        "FILE:///C:/Windows/System32",
        "javascript:alert(1)",
        "JavaScript:void(0)",
        "data:text/html,<script>alert(1)</script>",
        "vbscript:msgbox(1)",
        "ftp://example.com/file",
        "//evil.example/payload",
        "../secret.txt",
        "docs/../../etc/passwd",
        "docs/%2e%2e/secret",
        "docs/.%2E/secret",
        "https:///",
        "https://?q=1",
        "mailto:",
        "https://example.com/a b",
        "https://example.com/a\"b",
        "https://example.com/a'b",
        "https://example.com/a<b>c",
        "docs\\secret.txt",
        "https://example.com/\nfoo",
    ] {
        assert!(
            Link::parse(bad).is_none(),
            "Link::parse must reject unsafe target: `{bad}`"
        );
    }

    // Target::File can ONLY be built via Link::file(...).
    let f = Link::file("/tmp/report.txt");
    assert_eq!(f.target(), Target::File(Path::new("/tmp/report.txt")));
    assert_eq!(
        Link::file_url(Path::new("/tmp/my report.txt")),
        "file:///tmp/my%20report.txt"
    );
}

#[test]
fn document_covers_every_block_and_filters_at_depth_recursively() {
    let chart = ChartSpec::new(ChartKind::Bar {
        orientation: Axis::Horizontal,
        mode: BarMode::Single,
    })
    .title("Latency")
    .y_axis(AxisSpec {
        label: Some(String::from("Duration")),
        unit: Some(String::from("ms")),
        min: None,
        max: None,
    })
    .series(
        ChartSeries::new(
            "p95",
            "p95",
            vec![
                ChartPoint::new("parse", 1.2),
                ChartPoint::new("layout", f64::NAN),
                ChartPoint::new("paint", 3.4),
            ],
        )
        .tone(SeriesTone::Palette(0)),
    );
    let graph = GraphSpec::new()
        .node(GraphNode::new("a", "Parse"))
        .node(GraphNode::new("b", "Render"))
        .edge(GraphEdge::new("a", "b").label("ir"));

    let blocks = vec![
        Block::Empty,
        Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Overview"),
            subtitle: Some(RichText::plain("Summary")),
            children: vec![Block::at_depth(
                Depth::Dig,
                Block::paragraph("deep section note"),
            )],
        },
        Block::Paragraph {
            role: TypeRole::Body,
            wrap: WrapMode::Wrap,
            content: RichText::plain("Body text"),
        },
        Block::List {
            ordered: false,
            items: vec![
                ListItem::new("First")
                    .checked(true)
                    .child(Block::at_depth(Depth::Full, Block::paragraph("full item"))),
            ],
        },
        Block::KeyValue {
            rows: vec![KeyValueRow::new("Version", "1.0.0").tone(Tone::Accent)],
        },
        Block::Table {
            caption: Some(String::from("Checks")),
            columns: vec![
                TableColumn::new("Name"),
                TableColumn::new("Time").align(ColumnAlign::Right),
            ],
            rows: vec![TableRow::new(vec![
                RichText::plain("wcag"),
                RichText::plain("1ms"),
            ])],
            empty: None,
        },
        Block::CodeBlock {
            title: Some(String::from("src/lib.rs")),
            caption: None,
            language: Some(String::from("rust")),
            lines: vec![
                CodeLine::new("let x = 1;")
                    .number(1)
                    .role(CodeLineRole::Added)
                    .marked(),
            ],
        },
        Block::Callout {
            tone: Tone::Info,
            icon: Some(IconKind::Info),
            title: Some(RichText::plain("Note")),
            body: vec![Block::at_depth(
                Depth::Dig,
                Block::paragraph("deep callout"),
            )],
        },
        Block::BadgeRow {
            badges: vec![
                Badge::new("v1.0")
                    .variant(BadgeVariant::Solid)
                    .tone(Tone::Success),
            ],
        },
        Block::Progress {
            kind: ProgressKind::Segmented {
                label: String::from("Tests"),
                denominator: 10,
                segments: vec![BarSegment {
                    label: String::from("pass"),
                    count: 10,
                    tone: Tone::Success,
                }],
                show_legend: true,
            },
        },
        Block::Meter(
            Meter::new("Disk", "42 of 50 GB").bar(MeterBar::new(50).part(Certainty::Settled, 42)),
        ),
        Block::Bars(Bars::new(50).row(BarsRow::new("logs", "12 GB").part(BarsPart::new(12)))),
        Block::Divider {
            label: Some(String::from("Details")),
        },
        Block::Disclosure {
            summary: RichText::plain("Raw trace"),
            open: false,
            body: vec![Block::at_depth(Depth::Dig, Block::paragraph("hidden deep"))],
        },
        Block::Chart(Box::new(chart)),
        Block::Graph(Box::new(graph)),
        Block::at_depth(Depth::Full, Block::paragraph("full-only top block")),
    ];
    assert_eq!(blocks.len(), BLOCK_VARIANT_COUNT);

    let doc = Document::new()
        .title("Release Report")
        .meta(KeyValueRow::new("Commit", "abc123"))
        .extend_blocks(blocks);

    let glance = doc.at_depth(Depth::Glance);
    assert_eq!(glance.blocks.len(), BLOCK_VARIANT_COUNT - 1);
    let Block::Section { children, .. } = &glance.blocks[1] else {
        panic!("expected Section");
    };
    assert!(
        children.is_empty(),
        "Dig child must be filtered out at Glance"
    );

    let full = doc.at_depth(Depth::Full);
    assert_eq!(full.blocks.len(), BLOCK_VARIANT_COUNT);
    assert!(matches!(&full.blocks[16], Block::Paragraph { .. }));

    let dig = doc.at_depth(Depth::Dig);
    let Block::Section { children, .. } = &dig.blocks[1] else {
        panic!("expected Section");
    };
    assert_eq!(children.len(), 1);
}

#[test]
fn static_chart_sanitizes_non_finite_computes_nice_ticks_and_projects_table() {
    assert_eq!(sanitize_value(f64::NAN), None);
    assert_eq!(sanitize_value(f64::INFINITY), None);
    assert_eq!(sanitize_value(-0.0), Some(0.0));
    assert_eq!(format_chart_number(42.0), "42");
    assert_eq!(format_chart_number(3.50), "3.5");
    assert_eq!(format_chart_number(f64::NAN), "-");

    let ticks = nice_ticks(0.0, 93.0, 5);
    assert!(ticks.len() >= 2 && ticks.len() <= 12);
    assert!(*ticks.first().unwrap_or(&1.0) <= 0.0);
    assert!(*ticks.last().unwrap_or(&0.0) >= 93.0);
    assert!(nice_ticks(f64::NAN, 10.0, 5).is_empty());

    let chart = ChartSpec::new(ChartKind::Line {
        curve: crate::doc::CurveStyle::Smooth,
        show_points: true,
    })
    .title("Throughput")
    .y_axis(AxisSpec {
        label: Some(String::from("Ops")),
        unit: Some(String::from("k/s")),
        min: None,
        max: None,
    })
    .series(ChartSeries::new(
        "s1",
        "Main",
        vec![
            ChartPoint::new("T1", 10.0),
            ChartPoint::new("T2", f64::INFINITY),
            ChartPoint::new("T3", 25.5),
        ],
    ));
    let (lo, hi) = chart.value_domain().expect("finite domain");
    assert!((lo - 10.0).abs() < 1e-6);
    assert!((hi - 25.5).abs() < 1e-6);

    let Block::Table { columns, rows, .. } = chart.to_table() else {
        panic!("to_table must produce Block::Table");
    };
    assert_eq!(columns.len(), 2);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].cells[1].plain_text(), "10 k/s");
    assert_eq!(rows[1].cells[1].plain_text(), "-");
    assert_eq!(rows[2].cells[1].plain_text(), "25.5 k/s");
}

#[test]
fn graph_sugiyama_layout_routes_through_waypoints_avoids_label_collisions_and_skips_control_chars()
{
    // Control chars (`width == None`) must contribute zero advance.
    let metrics = DefaultProportionalMetrics::new();
    let (clean_w, _) = metrics.measure_line("Build", TypeRole::Label, 1.0);
    let (ctrl_w, _) = metrics.measure_line("Bu\x00il\x1bd\x07", TypeRole::Label, 1.0);
    assert!(
        (clean_w - ctrl_w).abs() < 1e-4,
        "control characters must contribute zero advance: clean={clean_w}, ctrl={ctrl_w}"
    );

    // Multi-layer DAG with a skip edge (`a -> d` spanning layers 1 and 2 via Through waypoints),
    // cycle back-edge (`d -> a`), secondary standby group, and edge labels.
    let spec = GraphSpec::new()
        .title("Pipeline")
        .direction(GraphDirection::Right)
        .routing(EdgeRouting::Bezier)
        .node(
            GraphNode::new("a", "Source")
                .shape(GraphShape::Round)
                .tone(Tone::Accent),
        )
        .node(GraphNode::new("b", "Check").shape(GraphShape::Decision))
        .node(GraphNode::new("c", "Build").note("release"))
        .node(GraphNode::new("d", "Publish").tone(Tone::Success))
        .node(GraphNode::new("s", "Rollback").tone(Tone::Warning))
        .edge(GraphEdge::new("a", "b").label("diff"))
        .edge(GraphEdge::new("b", "c").label("pass").kind(EdgeKind::Thick))
        .edge(GraphEdge::new("c", "d").label("sign"))
        .edge(
            GraphEdge::new("a", "d")
                .id("skip")
                .label("fast-path")
                .kind(EdgeKind::Dotted),
        )
        .edge(
            GraphEdge::new("d", "a")
                .id("retry")
                .label("retry")
                .role(EdgeRole::LoopBack),
        )
        .group(GraphGroup::new("core", "Core", ["b", "c"]))
        .group(GraphGroup::new("standby", "Standby", ["s"]).lane(GraphLane::Secondary));

    let layout = layout_graph(&spec, &metrics);
    assert!(layout.width > 0.0 && layout.height > 0.0);
    assert_eq!(layout.nodes.len(), 5);
    assert_eq!(layout.edges.len(), 5);
    assert_eq!(layout.groups.len(), 2);

    // Skip edge `a -> d` spans layers 0 -> 3, so it MUST carry 2 intermediate Through waypoints (4 points total).
    let skip_edge = layout
        .edges
        .iter()
        .find(|e| e.id == "skip")
        .expect("skip edge");
    assert_eq!(
        skip_edge.waypoints.len(),
        4,
        "skip edge spanning 2 intermediate layers must route through 2 Through waypoints: {:?}",
        skip_edge.waypoints
    );

    // Verify no edge label collides with any node or any other edge label.
    for (i, e1) in layout.edges.iter().enumerate() {
        let Some(r1) = e1.label_rect else { continue };
        for n in &layout.nodes {
            let overlaps = r1.x < n.rect.x + n.rect.width
                && r1.x + r1.width > n.rect.x
                && r1.y < n.rect.y + n.rect.height
                && r1.y + r1.height > n.rect.y;
            assert!(
                !overlaps,
                "label `{:?}` overlapped node `{}`",
                e1.label, n.id
            );
        }
        for (j, e2) in layout.edges.iter().enumerate() {
            if i >= j {
                continue;
            }
            if let Some(r2) = e2.label_rect {
                let overlaps = r1.x < r2.x + r2.width
                    && r1.x + r1.width > r2.x
                    && r1.y < r2.y + r2.height
                    && r1.y + r1.height > r2.y;
                assert!(
                    !overlaps,
                    "label `{:?}` overlapped `{:?}`",
                    e1.label, e2.label
                );
            }
        }
    }

    // Mermaid & outline projections.
    let mmd = spec.to_mermaid();
    assert!(mmd.starts_with("flowchart LR\n"));
    assert!(mmd.contains("subgraph g0[\"Core\"]"));
    assert!(mmd.contains("-.->|\"fast-path\"|"));
    assert!(mmd.contains("==>|\"pass\"|"));

    let outline = spec.outline();
    assert!(
        outline
            .iter()
            .any(|l| l.contains("Source") && l.contains("Check"))
    );
    assert!(outline.iter().any(|l| l == "Core: Check, Build"));
}

#[test]
fn markdown_parse_handles_sections_alerts_lists_tables_and_strict_parsing() {
    // Empty-label links must emit zero TextRuns (no zero-length run).
    let empty_link = parse_inline("before [](https://example.com) after");
    assert!(
        empty_link.runs.iter().all(|r| !r.text.is_empty()),
        "empty-label link must not produce a zero-length TextRun: {:?}",
        empty_link.runs
    );
    assert_eq!(empty_link.plain_text(), "before  after");

    // Double-colon table delimiter (`::---::`) must be rejected (not parsed as a table).
    let bad_table_doc = parse("| A | B |\n| ::---:: | --- |\n| 1 | 2 |");
    assert!(
        !bad_table_doc
            .blocks
            .iter()
            .any(|b| matches!(b, Block::Table { .. })),
        "invalid double-colon delimiter must not parse as Block::Table"
    );

    let md = "\
# Overview

Intro with [safe](docs/tokens.html) and [bad](javascript:alert(1)).

## Alerts & Lists

> [!WARNING]
> Check contrast before merging.

- [x] Done task
- [ ] Open task

1. First step
2. Second step

| Metric | Value |
| :--- | ---: |
| Latency | 2ms |

```rust
fn main() {}
```

---
";
    let doc = parse(md);
    assert_eq!(doc.blocks.len(), 1);
    let Block::Section {
        level,
        title,
        children,
        ..
    } = &doc.blocks[0]
    else {
        panic!("expected top-level Section");
    };
    assert_eq!(*level, Some(HeadingLevel::H1));
    assert_eq!(title.plain_text(), "Overview");
    assert_eq!(children.len(), 2);

    // Check safe relative link preserved and javascript: degraded to plain text.
    let Block::Paragraph { content, .. } = &children[0] else {
        panic!("expected intro Paragraph");
    };
    assert!(content.runs.iter().any(|r| {
        r.text == "safe"
            && r.link
                .as_ref()
                .is_some_and(|l| l.target() == Target::Relative("docs/tokens.html"))
    }));
    assert!(
        content
            .runs
            .iter()
            .any(|r| r.text == "bad" && r.link.is_none())
    );

    // Nested H2 section holds Callout (Warning), task List, ordered List, Table, CodeBlock, Divider.
    let Block::Section {
        level: h2,
        children: sub,
        ..
    } = &children[1]
    else {
        panic!("expected nested H2 Section");
    };
    assert_eq!(*h2, Some(HeadingLevel::H2));
    assert!(matches!(
        &sub[0],
        Block::Callout {
            tone: Tone::Warning,
            icon: Some(IconKind::Warning),
            ..
        }
    ));
    assert!(matches!(
        &sub[1],
        Block::List {
            ordered: false,
            items,
        } if items.len() == 2 && items[0].checked == Some(true) && items[1].checked == Some(false)
    ));
    assert!(matches!(
        &sub[2],
        Block::List {
            ordered: true,
            items,
        } if items.len() == 2
    ));
    assert!(matches!(
        &sub[3],
        Block::Table { columns, rows, .. }
            if columns.len() == 2
                && columns[0].align == ColumnAlign::Left
                && columns[1].align == ColumnAlign::Right
                && rows.len() == 1
    ));
    assert!(matches!(
        &sub[4],
        Block::CodeBlock {
            language: Some(lang),
            lines,
            ..
        } if lang == "rust" && lines.len() == 1
    ));
    assert!(matches!(&sub[5], Block::Divider { label: None }));
}

#[test]
fn link_rejects_encoded_separator_traversal_and_graph_handles_groups_and_back_edges() {
    for bad in [
        "docs/%2e%2e%2fsecret",
        "docs/..%2fsecret",
        "docs/..%5csecret",
        "%2e%2e%2Fetc/passwd",
    ] {
        assert!(
            Link::parse(bad).is_none(),
            "must reject encoded traversal: {bad}"
        );
    }

    assert_eq!(format_chart_number(-0.001), "0");
    let huge = nice_ticks(1.7e308, 1.79e308, 5);
    assert!(huge.iter().all(|v| v.is_finite()));

    // Reverse-ordered chain merges cleanly in outline().
    let rev_chain = GraphSpec::new()
        .node(GraphNode::new("a", "A"))
        .node(GraphNode::new("b", "B"))
        .node(GraphNode::new("c", "C"))
        .edge(GraphEdge::new("b", "c"))
        .edge(GraphEdge::new("a", "b"));
    assert_eq!(rev_chain.outline(), vec![String::from("A -> B -> C")]);

    // Vertical back-edges step linearly (no quadratic drift) and top group header clears nodes.
    let vgraph = GraphSpec::new()
        .direction(GraphDirection::Down)
        .node(GraphNode::new("a", "Alpha"))
        .node(GraphNode::new("b", "Beta"))
        .node(GraphNode::new("c", "Gamma"))
        .edge(GraphEdge::new("a", "b"))
        .edge(GraphEdge::new("b", "c"))
        .edge(GraphEdge::new("b", "a").role(EdgeRole::LoopBack))
        .edge(GraphEdge::new("c", "a").role(EdgeRole::LoopBack))
        .edge(GraphEdge::new("c", "b").role(EdgeRole::LoopBack))
        .group(GraphGroup::new("g", "Top", ["a"]));
    let layout = layout_graph(&vgraph, &DefaultProportionalMetrics::new());
    let g_rect = layout.groups[0].rect;
    let a_rect = layout.nodes.iter().find(|n| n.id == "a").unwrap().rect;
    assert!(
        a_rect.y - g_rect.y >= 34.0,
        "group header must leave clearance above top node: g.y={}, a.y={}",
        g_rect.y,
        a_rect.y
    );
    let back_xs: Vec<f32> = layout
        .edges
        .iter()
        .filter(|e| e.back)
        .map(|e| e.waypoints[1].0)
        .collect();
    assert_eq!(back_xs.len(), 3);
    let step1 = back_xs[1] - back_xs[0];
    let step2 = back_xs[2] - back_xs[1];
    assert!(
        (step1 - 18.0).abs() < 0.01 && (step2 - 18.0).abs() < 0.01,
        "vertical back-edges must step linearly by 18.0, got {back_xs:?}"
    );
}

#[test]
fn markdown_edge_cases_utf8_escapes_commonmark_and_linear_time() {
    let utf8_em = parse_inline("*\\é* **\\🎉** `\\é` `\\` `C:\\`");
    assert!(utf8_em.runs.iter().any(|r| r.emphasis && r.text == "\\é"));
    assert!(utf8_em.runs.iter().any(|r| r.strong && r.text == "\\🎉"));
    assert!(utf8_em.runs.iter().any(|r| r.code && r.text == "\\é"));
    assert!(utf8_em.runs.iter().any(|r| r.code && r.text == "\\"));
    assert!(utf8_em.runs.iter().any(|r| r.code && r.text == "C:\\"));

    let utf8_table = parse("| \\é | **Title** | A \\| B |\n| --- | --- | --- |\n| 1 | 2 | 3 |");
    let Block::Table { columns, .. } = &utf8_table.blocks[0] else {
        panic!("expected Table for UTF-8/escaped table");
    };
    assert_eq!(columns[0].title, "\\é");
    assert_eq!(columns[1].title, "Title");
    assert_eq!(columns[2].title, "A | B");

    let headings = parse("# C#\n\n## F# ##\n\n### Title ###\n\n### ###");
    let Block::Section {
        title: h1,
        children: h1_children,
        ..
    } = &headings.blocks[0]
    else {
        panic!("expected H1 Section");
    };
    assert_eq!(h1.plain_text(), "C#");
    let Block::Section {
        title: h2,
        children: h2_children,
        ..
    } = &h1_children[0]
    else {
        panic!("expected H2 Section");
    };
    assert_eq!(h2.plain_text(), "F#");
    assert!(
        matches!(&h2_children[0], Block::Section { title, .. } if title.plain_text() == "Title")
    );
    assert!(
        matches!(&h2_children[1], Block::Section { title, .. } if title.plain_text().is_empty())
    );

    let not_table = parse("Run `a | b`\n---");
    assert_eq!(not_table.blocks.len(), 2);
    assert!(matches!(&not_table.blocks[0], Block::Paragraph { .. }));
    assert!(matches!(&not_table.blocks[1], Block::Divider { .. }));

    let wiki = parse_inline("[Rust](https://en.wikipedia.org/wiki/Rust_(programming_language))");
    let link = wiki
        .runs
        .iter()
        .find_map(|r| r.link.as_ref())
        .expect("expected balanced-paren link");
    assert_eq!(
        link.target(),
        Target::Web("https://en.wikipedia.org/wiki/Rust_(programming_language)")
    );

    let intraword = parse_inline("foo__bar__baz and a ** b ** c and (__ok__)");
    assert!(!intraword.runs.iter().any(|r| r.strong && r.text == "bar"));
    assert!(
        !intraword
            .runs
            .iter()
            .any(|r| r.strong && r.text.trim() == "b")
    );
    assert!(intraword.runs.iter().any(|r| r.strong && r.text == "ok"));

    let deep_quote = "> ".repeat(40) + "deep";
    let quoted = parse(&deep_quote);
    assert!(matches!(&quoted.blocks[0], Block::Callout { .. }));

    for payload in [
        "[a".repeat(20_000),
        "[a](".repeat(10_000),
        "**a ".repeat(10_000),
        " __a__x".repeat(10_000),
    ] {
        assert_eq!(parse_inline(&payload).plain_text().len(), payload.len());
    }
}

#[test]
fn elevated_horizontal_back_edge_centers_label_along_elevated_span() {
    let spec = GraphSpec::new()
        .direction(GraphDirection::Right)
        .node(GraphNode::new("a", "Step A"))
        .node(GraphNode::new("b", "Step B"))
        .edge(GraphEdge::new("a", "b"))
        .edge(
            GraphEdge::new("b", "a")
                .role(EdgeRole::LoopBack)
                .kind(EdgeKind::Dotted)
                .label("retry"),
        );

    let layout = layout_graph(&spec, &DefaultProportionalMetrics::default());
    let back = layout
        .edges
        .iter()
        .find(|e| e.from == "b" && e.to == "a")
        .expect("back edge");
    assert!(
        back.waypoints.len() >= 4,
        "expected elevated back-edge polyline with >=4 points: {:?}",
        back.waypoints
    );
    let label_rect = back.label_rect.expect("back-edge label rect");
    let expected_mid_y = (back.waypoints[1].1 + back.waypoints[2].1) * 0.5;
    let label_center_y = label_rect.y + label_rect.height * 0.5;
    assert!(
        (label_center_y - expected_mid_y).abs() < 24.0,
        "back-edge label center_y={label_center_y} should track elevated span y={expected_mid_y} (rect={label_rect:?}, pts={:?})",
        back.waypoints
    );
}
