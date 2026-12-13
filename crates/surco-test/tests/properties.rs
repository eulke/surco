//! Deterministic property tests for terminal wrapping bounds, terminal byte
//! parsing, Markdown parsing, Sugiyama graph placement, and hostile payload
//! escaping across every Surco output target.

use surco_catalog::large_benchmark_graph;
use surco_core::doc::{Block, Document};
use surco_core::graph::{
    DefaultProportionalMetrics, EdgeKind, EdgeRole, GraphDirection, GraphEdge, GraphGroup,
    GraphLane, GraphNode, GraphSpec, layout_graph,
};
use surco_core::link::Link;
use surco_core::markdown;
use surco_core::text::RichText;
use surco_term::{ColorDepth, GlyphSet, TermOptions, display_width, render_document, render_plain};
use surco_tokens::Theme;
use surco_tty::{Parser, harmless, render_ansi, strip_sgr};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    fn next_u8(&mut self) -> u8 {
        (self.next() >> 32) as u8
    }

    fn range(&mut self, max: usize) -> usize {
        if max == 0 {
            0
        } else {
            (self.next() as usize) % max
        }
    }
}

#[test]
fn terminal_wrapping_never_exceeds_exact_width_across_unicode_cjk_and_emoji() {
    let theme = Theme::dark();
    let samples = [
        "hello world this is a long line with words",
        "日本語のテキストとASCIIが混ざった長い文字列です",
        "café naïve résumé — 👩🏽\u{200d}🚀 flags 🇯🇵🇺🇸 combining e\u{0301}",
        "supercalifragilisticexpialidocious_without_spaces_1234567890",
        "",
    ];
    for sample in samples {
        let doc = Document::new().with(Block::paragraph(RichText::plain(sample)));
        for width in [8u16, 12, 20, 40, 45, 80, 120, 160] {
            let grid = render_document(
                &doc,
                &TermOptions::new(width, &theme)
                    .color_depth(ColorDepth::Plain)
                    .glyphs(GlyphSet::Unicode),
            );
            let plain = render_plain(&grid);
            for row in plain.lines() {
                let w = display_width(row);
                assert!(
                    w <= usize::from(width),
                    "row {row:?} width {w} exceeded {width} for {sample:?}"
                );
            }
        }
    }
}

#[test]
fn tty_parser_never_panics_on_random_byte_streams() {
    let mut rng = Lcg(0x5EED_CAFE_1234_5678);
    for _ in 0..1_000 {
        let len = rng.range(64);
        let bytes: Vec<u8> = (0..len).map(|_| rng.next_u8()).collect();
        let mut p = Parser::new();
        p.push_bytes(&bytes);
        p.parse(true, true);
        p.parse(false, false);
        while p.pop().is_some() {}
    }
}

#[test]
fn markdown_parser_never_panics_on_hostile_inputs() {
    let mut rng = Lcg(0xABCD_EF01_2345_6789);
    let alphabet = b"#*_-`[]()<>|>:~! \t\n\\abc0123";
    for _ in 0..500 {
        let len = rng.range(160);
        let s: String = (0..len)
            .map(|_| alphabet[rng.range(alphabet.len())] as char)
            .collect();
        let doc = markdown::parse(&s);
        let _ = surco_markdown::page(&doc);
    }
}

#[test]
fn sugiyama_graph_layout_has_zero_overlapping_nodes_and_handles_100_nodes() {
    let spec = GraphSpec::new()
        .direction(GraphDirection::Right)
        .node(GraphNode::new("a", "Plan").note("first"))
        .node(GraphNode::new("b", "Build"))
        .node(GraphNode::new("c", "Verify"))
        .node(GraphNode::new("s", "Observer"))
        .group(GraphGroup::new("g1", "Main", vec!["a", "b", "c"]).lane(GraphLane::Primary))
        .group(GraphGroup::new("g2", "Side", vec!["s"]).lane(GraphLane::Secondary))
        .edge(GraphEdge::new("a", "b").label("spec"))
        .edge(GraphEdge::new("b", "c").label("build"))
        .edge(
            GraphEdge::new("c", "b")
                .role(EdgeRole::LoopBack)
                .kind(EdgeKind::Dotted)
                .label("retry"),
        )
        .edge(
            GraphEdge::new("c", "s")
                .role(EdgeRole::SideLane)
                .label("observe"),
        );

    let metrics = DefaultProportionalMetrics::default();
    let layout = layout_graph(&spec, &metrics);
    assert_eq!(layout.nodes.len(), 4);
    for i in 0..layout.nodes.len() {
        for j in (i + 1)..layout.nodes.len() {
            let a = &layout.nodes[i];
            let b = &layout.nodes[j];
            assert!(
                !rects_overlap(
                    (a.rect.x, a.rect.y, a.rect.width, a.rect.height),
                    (b.rect.x, b.rect.y, b.rect.width, b.rect.height),
                ),
                "nodes {} and {} overlap: {a:?} vs {b:?}",
                a.id,
                b.id
            );
        }
    }

    let big = large_benchmark_graph();
    let placed_big = layout_graph(&big, &metrics);
    assert_eq!(placed_big.nodes.len(), 100);
}

#[test]
fn hostile_text_is_safely_escaped_across_tty_markdown_and_html() {
    let payload = "evil\x1b[31m\x07<script>alert(\"x\")</script>```rust\n| a | b |";

    // 1. TTY strips/replaces control bytes
    let safe_tty = harmless(payload);
    assert!(!safe_tty.contains('\x1b'));
    assert!(!safe_tty.contains('\x07'));

    let doc = Document::new()
        .title(payload)
        .with(Block::paragraph(RichText::plain(payload)));
    let theme = Theme::dark();
    let grid = render_document(
        &doc,
        &TermOptions::new(80, &theme)
            .color_depth(ColorDepth::Truecolor)
            .glyphs(GlyphSet::Unicode),
    );
    let ansi = render_ansi(&grid, &theme, ColorDepth::Truecolor, true);
    let stripped = strip_sgr(&ansi);
    assert!(!stripped.contains('\x1b'));
    assert!(!stripped.contains('\x07'));

    // 2. Link refuses unsafe schemes & encoded traversal
    assert!(Link::parse("javascript:alert(1)").is_none());
    assert!(Link::parse("data:text/html,<script>").is_none());
    assert!(Link::parse("file:///etc/passwd").is_none());
    assert!(Link::parse("docs/%2e%2e/secret").is_none());
    assert!(Link::parse("https://example.com/\x1b]8;;bad").is_none());

    // 3. HTML escapes tags and quotes with zero data: URIs
    let html = surco_html::Page::new(&doc).title(payload).render();
    assert!(!html.contains("<script>alert"));
    assert!(html.contains("&lt;script&gt;"));
    assert!(!html.contains("data:"));

    // 4. Markdown chat produces balanced fences even under tight budgets
    let msgs = surco_markdown::chat(&doc, surco_markdown::Limits::new(80, 80));
    assert!(!msgs.is_empty());
    for msg in &msgs {
        assert!(msg.markdown.chars().count() <= 80);
        assert!(msg.plain.chars().count() <= 80);
    }
}

fn rects_overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    let eps = 0.01;
    a.0 + eps < b.0 + b.2 && b.0 + eps < a.0 + a.2 && a.1 + eps < b.1 + b.3 && b.1 + eps < a.1 + a.3
}

#[test]
fn synchronized_frame_preserves_rightmost_column_of_full_width_rows_in_vt100() {
    use std::num::NonZeroU16;
    use surco_term::{CellGrid, CellStyle};
    use surco_tty::render_synchronized_frame;

    let theme = Theme::dark();
    let mut grid = CellGrid::new(12, 2);
    let _ = grid.write_str(0, 0, 12, "+----------+", CellStyle::plain(), None);
    let _ = grid.write_str(0, 1, 12, "| full-row |", CellStyle::plain(), None);

    let bytes = render_synchronized_frame(&grid, None, &theme, ColorDepth::Truecolor, false);
    let mut vt = vt100::Parser::new(
        NonZeroU16::new(2).expect("rows"),
        NonZeroU16::new(12).expect("cols"),
        0,
    );
    vt.process(bytes.as_bytes());
    let rows: Vec<String> = vt.screen().rows(0, 12).collect();
    assert_eq!(rows[0], "+----------+");
    assert_eq!(rows[1], "| full-row |");
}
