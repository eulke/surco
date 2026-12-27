use std::collections::BTreeSet;
use std::path::PathBuf;

use surco_core::bars::{Bars, BarsPart, BarsRow};
use surco_core::doc::{
    Axis, AxisSpec, Badge, BadgeVariant, BarMode, BarSegment, Block, ChartHeight, ChartKind,
    ChartPoint, ChartSeries, ChartSpec, CodeLine, ColumnAlign, CurveStyle, Document, KeyValueRow,
    ListItem, ProgressKind, SeriesTone, TableColumn, TableRow,
};
use surco_core::graph::{
    EdgeKind, EdgeRole, EdgeRouting, GraphDirection, GraphEdge, GraphGroup, GraphLane, GraphNode,
    GraphShape, GraphSpec,
};
use surco_core::icon::IconKind;
use surco_core::link::Link;
use surco_core::meter::{Certainty, Meter, MeterBar, MeterLevel};
use surco_core::text::{CodeLineRole, Depth, DiffMark, RichText, TextFill, TextRun, WrapMode};
use surco_tokens::{Rgb, Syntax, Theme, Tone, TypeRole};

use crate::csp::{script_hash, static_page_csp_meta};
use crate::icon::write_icon_svg;
use crate::{Page, document_css, render_chart_svg, render_document_fragment, render_graph_svg};

#[test]
fn sha256_matches_nist_vectors() {
    // SHA-256("") = e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
    // Base64: 47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=
    assert_eq!(
        script_hash(""),
        "'sha256-47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU='"
    );
    // SHA-256("abc") = ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
    // Base64: ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=
    assert_eq!(
        script_hash("abc"),
        "'sha256-ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0='"
    );
    // Multi-block input (> 64 bytes): "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
    // SHA-256 = 248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1
    // Base64: JI1qYdIGOLjlwCaTDD5gOaM85Flk/yFn9uzt1BnbBsE=
    assert_eq!(
        script_hash("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "'sha256-JI1qYdIGOLjlwCaTDD5gOaM85Flk/yFn9uzt1BnbBsE='"
    );
}

#[test]
fn csp_meta_is_hardened_and_omits_frame_ancestors() {
    let no_script = static_page_csp_meta(None);
    assert!(no_script.contains("default-src 'none'"));
    assert!(no_script.contains("base-uri 'none'"));
    assert!(no_script.contains("form-action 'none'"));
    assert!(no_script.contains("style-src 'self' 'unsafe-inline'"));
    assert!(!no_script.contains("script-src"));
    assert!(!no_script.contains("frame-ancestors"));

    let script = "document.documentElement.dataset.theme='dark';";
    let with_script = static_page_csp_meta(Some(script));
    assert!(with_script.contains(&format!("script-src {}", script_hash(script))));
    assert!(with_script.contains("form-action 'none'"));
    assert!(!with_script.contains("frame-ancestors"));
}

#[test]
fn page_sanitizes_inline_script_before_hashing() {
    let doc = Document::new().title("Script Test");
    let raw = "const s = '</script><script>alert(1)</script>';";
    let html = Page::new(&doc).with_inline_script(raw).render();

    // Extract exact <script>...</script> body.
    let start = html.find("<script>").expect("script tag present") + "<script>".len();
    let end = html[start..].find("</script>").expect("closing script tag") + start;
    let emitted_script = &html[start..end];

    // No premature breakout occurred.
    assert!(!emitted_script.contains("</script"));
    assert!(emitted_script.contains("<\\/script"));
    // And the CSP hash matches the exact emitted bytes 1:1.
    let expected_token = script_hash(emitted_script);
    assert!(
        html.contains(&expected_token),
        "expected CSP hash {expected_token} in HTML:\n{html}"
    );
}

#[test]
fn external_stylesheet_accepts_safe_relative_and_rejects_unsafe_urls() {
    let doc = Document::new().title("Styles");

    let safe = Page::new(&doc)
        .with_external_stylesheet("surco.css")
        .render();
    assert!(safe.contains(r#"<link rel="stylesheet" href="surco.css">"#));
    assert!(!safe.contains("<style>"));

    for bad in [
        "javascript:alert(1)",
        "data:text/css,body{}",
        "file:///etc/passwd",
        "//evil.example/a.css",
        "../secret.css",
    ] {
        let html = Page::new(&doc).with_external_stylesheet(bad).render();
        assert!(
            !html.contains(r#"<link rel="stylesheet""#),
            "unsafe stylesheet href {bad} was not rejected"
        );
        assert!(html.contains("<style>"));
    }
}

#[test]
fn every_icon_renders_a_valid_inline_svg() {
    for icon in IconKind::ALL {
        let mut s = String::new();
        write_icon_svg(&mut s, icon, "test-cls");
        assert!(s.starts_with(r#"<svg class="s-icon test-cls""#));
        assert!(s.ends_with("</svg>"));
        assert!(!s.contains("data:"));
    }
}

#[test]
fn renders_every_block_with_unique_scoped_svg_ids_and_zero_data_uris() {
    let chart_a = ChartSpec::new(ChartKind::Bar {
        orientation: Axis::Vertical,
        mode: BarMode::Grouped,
    })
    .title("Latency by Crate")
    .subtitle("Milliseconds (p95)")
    .y_axis(AxisSpec {
        label: Some(String::from("Latency")),
        unit: Some(String::from("ms")),
        min: Some(0.0),
        max: None,
    })
    .x_axis(AxisSpec {
        label: Some(String::from("Crate")),
        ..AxisSpec::default()
    })
    .show_values(true)
    .series(
        ChartSeries::new(
            "cold",
            "Cold",
            vec![
                ChartPoint::new("core", 12.0).baseline(10.0),
                ChartPoint::new("term", 18.5),
            ],
        )
        .tone(SeriesTone::Palette(0)),
    )
    .series(
        ChartSeries::new(
            "warm",
            "Warm",
            vec![ChartPoint::new("core", 4.2), ChartPoint::new("term", 6.1)],
        )
        .tone(SeriesTone::Palette(1)),
    );

    let chart_b = ChartSpec::new(ChartKind::Sparkline {
        include_zero: false,
        show_area: true,
        show_endpoint: true,
    })
    .title("Trend")
    .series(ChartSeries::new(
        "trend",
        "Trend",
        vec![
            ChartPoint::new("1", 10.0),
            ChartPoint::new("2", 14.0),
            ChartPoint::new("3", 12.0),
            ChartPoint::new("4", 19.0),
        ],
    ));

    let graph_a = GraphSpec::new()
        .title("Build Pipeline")
        .direction(GraphDirection::Right)
        .routing(EdgeRouting::Bezier)
        .node(
            GraphNode::new("a", "Tokens")
                .shape(GraphShape::Round)
                .icon(IconKind::Sparkles)
                .tone(Tone::Accent),
        )
        .node(
            GraphNode::new("b", "Check")
                .shape(GraphShape::Decision)
                .note("WCAG AA")
                .tone(Tone::Warning),
        )
        .node(
            GraphNode::new("c", "Render")
                .shape(GraphShape::Box)
                .tone(Tone::Success),
        )
        .edge(
            GraphEdge::new("a", "b")
                .label("export")
                .kind(EdgeKind::Thick),
        )
        .edge(
            GraphEdge::new("b", "c")
                .label("pass")
                .kind(EdgeKind::Arrow)
                .role(EdgeRole::Branch),
        )
        .edge(
            GraphEdge::new("c", "a")
                .label("retry")
                .kind(EdgeKind::Dotted)
                .role(EdgeRole::LoopBack),
        )
        .group(GraphGroup::new("g1", "Core", ["a", "b"]).lane(GraphLane::Primary));

    let graph_b = GraphSpec::new()
        .title("Hidden DAG")
        .direction(GraphDirection::Down)
        .routing(EdgeRouting::SmoothStep)
        .node(GraphNode::new("x", "Start"))
        .node(GraphNode::new("y", "End"))
        .edge(GraphEdge::new("x", "y").kind(EdgeKind::Open));

    let doc = Document::new()
        .title("Full Report")
        .subtitle(RichText::plain("Verification across every block"))
        .meta(
            KeyValueRow::new("Status", "Passed")
                .tone(Tone::Success)
                .hint("100%"),
        )
        .with(Block::Empty)
        .with(Block::Section {
            level: None,
            title: RichText::plain("Overview"),
            subtitle: Some(RichText::plain("Auto-ranked H2 under H1 title")),
            children: vec![
                Block::Paragraph {
                    role: TypeRole::Body,
                    wrap: WrapMode::Wrap,
                    content: RichText {
                        runs: vec![
                            TextRun::plain("See "),
                            TextRun::plain("docs")
                                .link(Link::parse("https://example.com").unwrap()),
                            TextRun::plain(" and "),
                            TextRun::plain("Cargo.toml")
                                .link(Link::file(PathBuf::from("/tmp/Cargo.toml"))),
                            TextRun::plain(" "),
                            TextRun::plain("added").diff_mark(DiffMark::Added),
                            TextRun::plain(" "),
                            TextRun::plain("removed").diff_mark(DiffMark::Removed),
                        ],
                    },
                },
                Block::List {
                    ordered: false,
                    items: vec![
                        ListItem::new("Checked task")
                            .checked(true)
                            .tone(Tone::Success),
                        ListItem::new("Open task").checked(false),
                        ListItem::new("Icon item").marker(IconKind::Terminal),
                    ],
                },
                Block::KeyValue {
                    rows: vec![KeyValueRow::new("Host", "surco-html")],
                },
                Block::Table {
                    caption: Some(String::from("Metrics")),
                    columns: vec![
                        TableColumn::new("Name"),
                        TableColumn::new("Score").align(ColumnAlign::Right),
                    ],
                    rows: vec![
                        TableRow::new(vec![RichText::plain("Contrast"), RichText::plain("9/9")])
                            .tone(Tone::Success),
                    ],
                    empty: None,
                },
                Block::CodeBlock {
                    title: Some(String::from("lib.rs")),
                    caption: Some(String::from("Unified diff")),
                    language: Some(String::from("rust")),
                    lines: vec![
                        CodeLine::new(RichText {
                            runs: vec![
                                TextRun::plain("fn").syntax(Syntax::Keyword),
                                TextRun::plain(" main() {}"),
                            ],
                        })
                        .diff_numbers(Some(1), Some(1))
                        .role(CodeLineRole::Context),
                        CodeLine::new("println!(\"ok\");")
                            .diff_numbers(None, Some(2))
                            .role(CodeLineRole::Added)
                            .marked()
                            .note("Added telemetry"),
                    ],
                },
                Block::Callout {
                    tone: Tone::Warning,
                    icon: Some(IconKind::Warning),
                    title: Some(RichText::plain("Heads up")),
                    body: vec![Block::paragraph("Check every invariant.")],
                },
                Block::BadgeRow {
                    badges: vec![
                        Badge::new("WCAG AA")
                            .variant(BadgeVariant::Soft)
                            .tone(Tone::Success)
                            .icon(IconKind::Check),
                        Badge::new("Zero WASM")
                            .variant(BadgeVariant::Solid)
                            .tone(Tone::Accent),
                        Badge::new("Static")
                            .variant(BadgeVariant::Outline)
                            .tone(Tone::Info),
                    ],
                },
                Block::Progress {
                    kind: ProgressKind::Bar {
                        value: Some(0.75),
                        label: String::from("Completion"),
                        tone: Tone::Success,
                    },
                },
                Block::Progress {
                    kind: ProgressKind::Segmented {
                        label: String::from("Checks"),
                        denominator: 10,
                        segments: vec![
                            BarSegment::new("Pass", 8, Tone::Success),
                            BarSegment::new("Warn", 2, Tone::Warning),
                        ],
                        show_legend: true,
                    },
                },
                Block::Meter(
                    Meter::new("Disk", "44 of 50 GB")
                        .level(MeterLevel::Near)
                        .bar(MeterBar::new(50).part(Certainty::Settled, 44)),
                ),
                Block::Bars(Bars::new(9).row(BarsRow::new("tests", "9s").part(BarsPart::new(9)))),
                Block::Divider {
                    label: Some(String::from("Visualizations")),
                },
                Block::Chart(Box::new(chart_a)),
                Block::Graph(Box::new(graph_a)),
                Block::Disclosure {
                    summary: RichText::plain("Closed disclosure with nested SVGs"),
                    open: false,
                    body: vec![
                        Block::Chart(Box::new(chart_b)),
                        Block::Graph(Box::new(graph_b)),
                    ],
                },
                Block::AtDepth {
                    depth: Depth::Dig,
                    child: Box::new(Block::paragraph("Deep diagnostic detail")),
                },
            ],
        });

    let html = Page::new(&doc).theme(Theme::dark()).render();

    assert!(html.contains(r#"data-theme="dark""#));
    assert!(html.contains("<h1 class=\"s-doc-title\">Full Report</h1>"));
    assert!(html.contains("<h2 class=\"s-heading s-h2\">Overview</h2>"));
    assert!(html.contains(r#"href="https://example.com" rel="noopener noreferrer""#));
    assert!(html.contains(r#"<code class="s-file-ref">Cargo.toml</code>"#));
    assert!(!html.contains("file://"));
    assert!(!html.contains("data:"));
    assert!(html.contains("View data table"));
    assert!(html.contains("s-svg-0-title"));
    assert!(html.contains("s-svg-1-arrow"));
    assert!(html.contains("s-svg-2-title"));
    assert!(html.contains("s-svg-3-arrow"));

    // Verify every id="..." in the entire HTML document is strictly unique, and
    // every url(#...) reference resolves to a declared id.
    let ids = extract_attr_values(&html, "id=\"");
    let unique: BTreeSet<&str> = ids.iter().copied().collect();
    assert_eq!(
        ids.len(),
        unique.len(),
        "duplicate SVG/HTML IDs found: {ids:?}"
    );
    assert!(unique.len() >= 12);

    for target in extract_url_refs(&html) {
        assert!(
            unique.contains(target),
            "broken SVG url(#{target}) reference; declared ids: {unique:?}"
        );
    }
}

#[test]
fn xss_payloads_are_escaped_across_html_charts_and_graphs() {
    let xss = r#"<script>alert("x")</script>'&"#;
    let chart = ChartSpec::new(ChartKind::Bar {
        orientation: Axis::Horizontal,
        mode: BarMode::Single,
    })
    .title(xss)
    .series(ChartSeries::new("s", xss, vec![ChartPoint::new(xss, 42.0)]));

    let graph = GraphSpec::new()
        .title(xss)
        .node(GraphNode::new("n1", xss).note(xss))
        .node(GraphNode::new("n2", "Safe"))
        .edge(GraphEdge::new("n1", "n2").label(xss))
        .group(GraphGroup::new("g", xss, ["n1"]));

    let doc = Document::new()
        .title(xss)
        .with(Block::paragraph(RichText {
            runs: vec![TextRun::plain(xss).bg(TextFill::Selected)],
        }))
        .with(Block::Meter(
            Meter::new(xss, xss)
                .note(xss)
                .description(xss)
                .bar(MeterBar::new(1)),
        ))
        .with(Block::Bars(Bars::new(1).title(xss).row(
            BarsRow::new(xss, xss).part(BarsPart::new(1).label(xss)),
        )))
        .with(Block::Chart(Box::new(chart)))
        .with(Block::Graph(Box::new(graph)));

    let html = Page::new(&doc).render();
    assert!(!html.contains("<script>alert"));
    assert!(html.contains("&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;&#39;&amp;"));
}

#[test]
fn renders_all_chart_families_and_sanitizes_non_finite_values() {
    let histogram = ChartSpec::new(ChartKind::Histogram { bins: Some(3) })
        .title("Distribution")
        .series(ChartSeries::new(
            "bins",
            "Count",
            vec![
                ChartPoint::new("0-10", 5.0),
                ChartPoint::new("10-20", f64::NAN),
                ChartPoint::new("20-30", 12.0),
                ChartPoint::new("30-40", f64::INFINITY),
            ],
        ));
    let h_svg = render_chart_svg(&histogram, 10);
    assert!(h_svg.contains("s-svg-10-title"));
    assert!(!h_svg.contains("NaN"));
    assert!(!h_svg.contains("inf"));

    let smooth_line = ChartSpec::new(ChartKind::Line {
        curve: CurveStyle::Smooth,
        show_points: true,
    })
    .height(ChartHeight::Tall)
    .series(ChartSeries::new(
        "s",
        "Throughput",
        vec![
            ChartPoint::new("T1", 10.0).x_num(1.0),
            ChartPoint::new("T2", 35.0).x_num(2.0),
            ChartPoint::new("T3", 20.0).x_num(4.0),
            ChartPoint::new("T4", 45.0).x_num(5.0),
        ],
    ));
    let l_svg = render_chart_svg(&smooth_line, 11);
    assert!(l_svg.contains(" C "));
    assert!(l_svg.contains("<circle"));

    let stacked_area = ChartSpec::new(ChartKind::Area {
        curve: CurveStyle::Step,
        stacked: true,
    })
    .series(ChartSeries::new(
        "a",
        "A",
        vec![ChartPoint::new("Q1", 10.0), ChartPoint::new("Q2", 20.0)],
    ))
    .series(
        ChartSeries::new(
            "b",
            "B",
            vec![ChartPoint::new("Q1", 5.0), ChartPoint::new("Q2", 15.0)],
        )
        .tone(SeriesTone::Semantic(Tone::Success)),
    );
    let a_svg = render_chart_svg(&stacked_area, 12);
    assert!(a_svg.contains("fill-opacity=\"0.18\""));
    assert!(a_svg.contains("var(--s-tone-success-solid)"));

    let empty = ChartSpec::new(ChartKind::Bar {
        orientation: Axis::Vertical,
        mode: BarMode::Single,
    });
    let e_svg = render_chart_svg(&empty, 13);
    assert!(e_svg.contains("No data"));
}

#[test]
fn renders_empty_and_custom_theme_pages() {
    let empty_graph = render_graph_svg(&GraphSpec::new(), 7);
    assert!(empty_graph.contains("Empty graph"));
    assert!(empty_graph.contains("s-svg-7-title"));

    let mut custom = Theme::light();
    custom.surfaces.base = Rgb(250, 248, 240);
    let doc = Document::new().with(Block::paragraph("Custom surface"));
    let html = Page::new(&doc).theme(custom).render();
    assert!(html.contains(r#"data-theme="custom" data-contrast="standard""#));
    assert!(html.contains(":root[data-theme=\"custom\"]"));
    assert!(html.contains("#faf8f0"));

    let css = document_css();
    assert!(css.contains("--s-surface-base:"));
    assert!(css.contains("--s-dataviz-7:"));
    assert!(!css.contains("data:"));

    let frag = render_document_fragment(&doc);
    assert!(frag.contains("Custom surface"));
}

#[test]
fn within_links_preserve_hash_and_block_scheme_injection() {
    let doc = Document::new().with(Block::Paragraph {
        role: TypeRole::Body,
        wrap: WrapMode::Wrap,
        content: RichText {
            runs: vec![
                TextRun::plain("Jump").link(Link::parse("#section-2").expect("valid anchor")),
                TextRun::plain(" "),
                TextRun::plain("Trap")
                    .link(Link::parse("#javascript:alert(1)").expect("fragment anchor")),
            ],
        },
    });
    let frag = render_document_fragment(&doc);
    assert!(frag.contains(r##"href="#section-2""##), "fragment:\n{frag}");
    assert!(
        frag.contains(r##"href="#javascript:alert(1)""##),
        "must preserve leading # on fragment anchor:\n{frag}"
    );
    assert!(
        !frag.contains(r#"href="javascript:"#),
        "must never emit javascript: scheme:\n{frag}"
    );
}

#[test]
fn inline_script_normalizes_crlf_and_escapes_html_comment_script_breakouts() {
    let doc = Document::new().title("Hardened Script");
    let raw = "const a = 1;\r\nconst b = '<!-- <script>alert(1)</script>';";
    let html = Page::new(&doc).with_inline_script(raw).render();

    let start = html.find("<script>").expect("script tag") + "<script>".len();
    let end = html[start..].find("</script>").expect("closing tag") + start;
    let emitted = &html[start..end];
    assert!(!emitted.contains('\r'));
    assert!(!emitted.contains("<!--"));
    assert!(!emitted.contains("<script"));
    assert!(!emitted.contains("</script"));
    assert!(html.contains(&script_hash(emitted)));
}

#[test]
fn external_stylesheet_rejects_external_web_urls_and_trims_relative() {
    let doc = Document::new().title("CSP Stylesheet");
    let ext = Page::new(&doc)
        .with_external_stylesheet("https://cdn.example.com/surco.css")
        .render();
    assert!(!ext.contains(r#"<link rel="stylesheet""#));
    assert!(ext.contains("<style>"));

    let trimmed = Page::new(&doc)
        .with_external_stylesheet("  surco.css  ")
        .render();
    assert!(trimmed.contains(r#"<link rel="stylesheet" href="surco.css">"#));
}

#[test]
fn stacked_area_separates_negative_and_positive_stacks_and_segmented_saturates() {
    let area = ChartSpec::new(ChartKind::Area {
        curve: CurveStyle::Linear,
        stacked: true,
    })
    .series(ChartSeries::new(
        "pos",
        "Positive",
        vec![ChartPoint::new("Q1", 10.0), ChartPoint::new("Q2", 20.0)],
    ))
    .series(ChartSeries::new(
        "neg",
        "Negative",
        vec![ChartPoint::new("Q1", -5.0), ChartPoint::new("Q2", -8.0)],
    ));
    let svg = render_chart_svg(&area, 30);
    assert!(svg.contains("fill-opacity=\"0.18\""));
    assert!(!svg.contains("NaN"));

    let doc = Document::new().with(Block::Progress {
        kind: ProgressKind::Segmented {
            label: String::from("Overflow"),
            denominator: 100,
            segments: vec![
                BarSegment::new("A", u64::MAX, Tone::Accent),
                BarSegment::new("B", u64::MAX, Tone::Success),
            ],
            show_legend: true,
        },
    });
    let frag = render_document_fragment(&doc);
    assert!(frag.contains("Overflow"));
}

fn extract_attr_values<'a>(html: &'a str, needle: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find(needle) {
        let after = &rest[pos + needle.len()..];
        if let Some(end) = after.find('"') {
            out.push(&after[..end]);
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    out
}

fn extract_url_refs(html: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("url(#") {
        let after = &rest[pos + 5..];
        if let Some(end) = after.find(')') {
            out.push(&after[..end]);
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    out
}

fn fragment(block: Block) -> String {
    render_document_fragment(&Document::new().with(block))
}

#[test]
fn a_meter_tells_its_figure_to_assistive_technology() {
    let bar = MeterBar::new(2_500)
        .part(Certainty::Settled, 1_675)
        .part(Certainty::InProgress, 556);
    let meter = Meter::new("Disk", "22.31 of 25 GB")
        .note("2.69 GB left")
        .level(MeterLevel::Near)
        .bar(bar);

    let html = fragment(Block::Meter(meter.clone()));
    assert!(html.contains(
        r#"role="meter" aria-valuemin="0" aria-valuemax="2500" aria-valuenow="2231" aria-valuetext="22.31 of 25 GB, 2.69 GB left" aria-label="Disk""#
    ), "{html}");
    assert!(html.contains(r#"role="img" aria-label="Near the limit""#));
    assert!(html.contains(r#"s-meter-settled" style="width: 67.00%""#));
    assert!(html.contains(r#"s-meter-in-progress" style="width: 22.24%""#));
    assert!(!html.contains("s-meter-limit"));

    let described = fragment(Block::Meter(
        meter.description("22.31 of 25 gigabytes, 5.56 of them being written"),
    ));
    assert!(
        described.contains(r#"aria-valuetext="22.31 of 25 gigabytes, 5.56 of them being written""#)
    );
}

#[test]
fn a_meter_past_its_limit_stays_inside_its_range_and_marks_the_limit() {
    let html = fragment(Block::Meter(
        Meter::new("Requests", "6,300 of 5,000")
            .level(MeterLevel::Reached)
            .bar(MeterBar::new(5_000).part(Certainty::Settled, 6_300)),
    ));
    assert!(html.contains(r#"aria-valuemax="5000" aria-valuenow="5000""#));
    assert!(html.contains(r#"aria-label="Limit reached""#));
    assert!(html.contains(r#"s-meter-settled" style="width: 100.00%""#));
    assert!(html.contains(r#"s-meter-limit" style="left: 79.36%""#));
}

#[test]
fn a_meter_without_a_bar_is_read_once() {
    let words = fragment(Block::Meter(Meter::new("Artifacts", "18 files")));
    assert!(!words.contains("role=\"meter\"") && !words.contains("aria-hidden"));

    let linked = RichText::new().push_link("18 files", Link::parse("#files").unwrap());
    let linked = fragment(Block::Meter(
        Meter::new("Artifacts", linked).description("18 files kept from this build"),
    ));
    assert!(linked.contains("<a ") && !linked.contains("aria-hidden"));
    assert!(!linked.contains("kept from this build"));

    let described = fragment(Block::Meter(
        Meter::new("Artifacts", "18 files").description("18 files kept from this build"),
    ));
    assert!(described.contains(r#"<div class="s-meter-head" aria-hidden="true">"#));
    assert!(
        described
            .contains(r#"<span class="s-visually-hidden">18 files kept from this build</span>"#)
    );
}

#[test]
fn bars_are_a_description_list_with_a_legend_of_named_parts() {
    let html = fragment(Block::Bars(
        Bars::new(10)
            .title("Reads and writes")
            .row(
                BarsRow::new("cache", "10 GB")
                    .part(BarsPart::new(6).label("read").tone(Tone::Info))
                    .part(BarsPart::new(4).label("written")),
            )
            .row(BarsRow::new("logs", "0 GB")),
    ));
    assert!(html.contains("Reads and writes</span></figcaption>"));
    assert!(html.contains(
        r#"<dt>cache</dt> <dd class="s-bars-bar" aria-hidden="true"><span class="s-bars-part s-pattern-0 s-tone-info" style="width: 60.00%" title="read"></span><span class="s-bars-part s-pattern-1 s-tone-accent" style="width: 40.00%" title="written"></span></dd> <dd class="s-bars-value">10 GB</dd>"#
    ), "{html}");
    assert!(html.contains(
        r#"<dt>logs</dt> <dd class="s-bars-bar" aria-hidden="true"></dd> <dd class="s-bars-value">0 GB</dd>"#
    ));
    assert!(html.contains(
        r#"<li class="s-legend-item s-tone-info"><span class="s-legend-swatch s-pattern-0" aria-hidden="true"></span>read</li>"#
    ));
}

#[test]
fn a_part_without_a_name_shares_its_pattern_with_none_of_the_first_names() {
    let html = fragment(Block::Bars(
        Bars::new(10).row(
            BarsRow::new("cache", "10 GB")
                .part(BarsPart::new(6))
                .part(BarsPart::new(4).label("written")),
        ),
    ));
    assert!(html.contains(r#"s-bars-part s-pattern-0 s-tone-accent" style="width: 60.00%""#));
    assert!(
        html.contains(
            r#"s-bars-part s-pattern-1 s-tone-accent" style="width: 40.00%" title="written""#
        ),
        "{html}"
    );
    assert!(html.contains(r#"s-legend-swatch s-pattern-1""#));
}
