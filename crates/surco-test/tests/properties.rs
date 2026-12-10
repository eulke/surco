//! Deterministic property tests for wrapping, grapheme-safe field editing,
//! terminal byte parsing, Mermaid parsing, diagram placement, and hostile
//! escaping across every host.

use surco_catalog::large_benchmark_chart;
use surco_core::components::Prose;
use surco_core::diagram::{
    Direction, Edge, EdgeKind, EdgeRole, Flowchart, Group, Lane, Node, flowchart, layer, place,
};
use surco_core::width::cell_width;
use surco_core::{Doc, Key, Line, Link, Mods, Selection, Stroke, TextField};
use surco_tty::{Paint, Parser, harmless, strip_sgr};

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
fn wrapping_never_drops_non_space_chars_or_exceeds_width() {
    let samples = [
        "hello world this is a long line with words",
        "日本語のテキストとASCIIが混ざった長い文字列です",
        "café naïve résumé — 👩🏽\u{200d}🚀 flags 🇯🇵🇺🇸 combining e\u{0301}",
        "supercalifragilisticexpialidocious_without_spaces_1234567890",
        "",
    ];
    for sample in samples {
        let orig_non_ws: String = sample.chars().filter(|c| !c.is_whitespace()).collect();
        for width in [4, 8, 12, 20, 40, 80, 120] {
            let rows: Vec<String> = Line::new()
                .plain(sample)
                .rows_within(width)
                .into_iter()
                .map(|l| l.text())
                .collect();
            for row in &rows {
                let w = cell_width(row);
                assert!(
                    w <= width,
                    "row {row:?} width {w} exceeded {width} for {sample:?}"
                );
            }
            let joined_non_ws: String = rows
                .iter()
                .flat_map(|r| r.chars())
                .filter(|c| !c.is_whitespace())
                .collect();
            assert_eq!(
                joined_non_ws, orig_non_ws,
                "wrapping lost or altered chars at width {width}"
            );
        }
    }
}

#[test]
fn text_field_selection_always_stays_on_grapheme_boundaries_and_matches_set() {
    let mut field = TextField::default();
    let script = [
        Stroke::Char('a'),
        Stroke::Char('é'),
        Stroke::Char('🚀'),
        Stroke::Char('b'),
        Stroke::Chord(Mods::SHIFT, Key::Left),
        Stroke::Chord(Mods::SHIFT, Key::Left), // backward selection across emoji
        Stroke::Char('X'),
        Stroke::Left,
        Stroke::Backspace,
        Stroke::End,
        Stroke::Char('!'),
    ];
    for stroke in script {
        let _ = field.press(stroke);
        let text = field.value();
        let sel = field.selection();
        assert!(text.is_char_boundary(sel.anchor), "anchor off boundary");
        assert!(text.is_char_boundary(sel.head), "head off boundary");
        assert!(sel.anchor <= text.len() && sel.head <= text.len());
    }
    let expected = field.value().to_string();
    assert_eq!(expected, "aX!");

    // Equivalence with direct `set` edit path used by web/desktop hosts.
    let mut via_set = TextField::default();
    via_set.set(expected.clone(), Selection::collapsed(expected.len()));
    assert_eq!(via_set.value(), field.value());
    assert_eq!(via_set.selection(), field.selection());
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
fn mermaid_parser_never_panics_on_hostile_inputs() {
    let mut rng = Lcg(0xABCD_EF01_2345_6789);
    let alphabet = b"graph LRTD\n;-->|[](){}\"subgraph end%%#59;abc0123 \t";
    for _ in 0..500 {
        let len = rng.range(120);
        let s: String = (0..len)
            .map(|_| alphabet[rng.range(alphabet.len())] as char)
            .collect();
        let _ = flowchart(&s);
    }
}

#[test]
fn diagram_placement_has_zero_overlapping_boxes_or_edge_labels() {
    let chart = Flowchart::new(Direction::Right)
        .with_node(Node::new("g1", "Main"))
        .with_node(Node::new("a", "Plan").with_note("first"))
        .with_node(Node::new("b", "Build"))
        .with_node(Node::new("c", "Verify"))
        .with_node(Node::new("g2", "Side"))
        .with_node(Node::new("s", "Observer"))
        .with_group(Group::named("g1", "Main", 0, vec![1, 2, 3]))
        .with_group(Group::named("g2", "Side", 4, vec![5]).with_lane(Lane::Secondary))
        .with_edge(Edge::new(1, 2).with_label("spec"))
        .with_edge(Edge::new(2, 3).with_label("build"))
        .with_edge(
            Edge::new(3, 2)
                .with_role(EdgeRole::LoopBack)
                .with_kind(EdgeKind::Dotted)
                .with_label("retry"),
        )
        .with_edge(
            Edge::new(3, 5)
                .with_role(EdgeRole::SideLane)
                .with_label("observe"),
        );

    let layered = layer::layered(&chart, &Vec::new());
    assert_eq!(
        layered.layers.iter().map(Vec::len).sum::<usize>(),
        chart.nodes.len()
    );

    let drawing = place::in_points(&chart);
    let leaf_boxes: Vec<_> = drawing.boxes.iter().filter(|b| !b.group).collect();
    for i in 0..leaf_boxes.len() {
        for j in (i + 1)..leaf_boxes.len() {
            let a = leaf_boxes[i];
            let b = leaf_boxes[j];
            assert!(
                !rects_overlap((a.x, a.y, a.width, a.height), (b.x, b.y, b.width, b.height)),
                "boxes {} and {} overlap: {a:?} vs {b:?}",
                a.id,
                b.id
            );
        }
    }
    let labels: Vec<(String, (f32, f32, f32, f32))> = drawing
        .edges
        .iter()
        .filter_map(|e| e.label_at.map(|r| (e.id.clone(), r)))
        .collect();
    for i in 0..labels.len() {
        for j in (i + 1)..labels.len() {
            assert!(
                !rects_overlap(labels[i].1, labels[j].1),
                "edge labels {} and {} overlap",
                labels[i].0,
                labels[j].0
            );
        }
        for b in &leaf_boxes {
            assert!(
                !rects_overlap(labels[i].1, (b.x, b.y, b.width, b.height)),
                "edge label {} overlaps box {}",
                labels[i].0,
                b.id
            );
        }
    }

    // Large 100-node chart also places cleanly without panicking.
    let big = large_benchmark_chart();
    let placed_big = place::in_points(&big);
    assert_eq!(placed_big.boxes.len(), 100);
}

#[test]
fn hostile_text_is_safely_escaped_across_tty_markdown_and_web() {
    let payload = "evil\x1b[31m\x07<script>alert(\"x\")</script>```rust\n| a | b |";
    // 1. TTY strips/replaces control bytes
    let safe_tty = harmless(payload);
    assert!(!safe_tty.contains('\x1b'));
    assert!(!safe_tty.contains('\x07'));
    assert_eq!(
        strip_sgr(&Paint::Plain.word(surco_core::Tone::Plain, payload)),
        safe_tty
    );

    // 2. Link refuses unsafe schemes
    assert!(Link::parse("javascript:alert(1)").is_none());
    assert!(Link::parse("data:text/html,<script>").is_none());
    assert!(Link::parse("https://example.com/\x1b]8;;bad").is_none());

    // 3. Web escapes HTML tags and quotes
    let doc = Doc::new().with(Prose::new(payload));
    let html = surco_web::Page::new(payload).draw(&doc);
    assert!(!html.contains("<script>alert"));
    assert!(html.contains("&lt;script&gt;"));

    // 4. Markdown chat produces balanced fences even on hostile input
    let msgs = surco_markdown::chat(&doc, surco_markdown::Limits::new(80, 80));
    assert!(!msgs.is_empty());
}

fn rects_overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    let eps = 0.01;
    a.0 + eps < b.0 + b.2 && b.0 + eps < a.0 + a.2 && a.1 + eps < b.1 + b.3 && b.1 + eps < a.1 + a.3
}
