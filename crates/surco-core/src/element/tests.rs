use super::*;
use crate::components::StatusMark;
use crate::glyphs::Glyphs;
use crate::width::cell_width;

fn unicode_look(cells: usize) -> Look {
    Look {
        glyphs: Glyphs::Unicode,
        paint: crate::look::Paint::Color {
            layer: surco_tokens::Layer::Truecolor(surco_tokens::Ground::Dark),
            links: false,
        },
        width: Width::exact(cells),
        motion: crate::motion::Motion::Still,
    }
}

fn ascii_look(cells: usize) -> Look {
    Look {
        glyphs: Glyphs::Ascii,
        paint: crate::look::Paint::Plain,
        width: Width::exact(cells),
        motion: crate::motion::Motion::Still,
    }
}

fn assert_width_bounded(lines: &[Line], max_cells: usize) {
    for line in lines {
        let w = cell_width(&line.text());
        assert!(
            w <= max_cells,
            "line {:?} has width {w} > {max_cells}",
            line.text()
        );
    }
}

#[test]
fn panel_rounded_uses_box_in_ascii_and_round_in_unicode() {
    let el = panel(text("hello"))
        .title("Title")
        .subtitle("Sub")
        .padding(1);

    let uni = el.to_lines(&unicode_look(20), Width::exact(20));
    assert_width_bounded(&uni, 20);
    assert_eq!(uni[0].text(), "╭─ Title ──────────╮");
    assert_eq!(uni[1].text(), "│ Sub              │");
    assert_eq!(uni[2].text(), "│ hello            │");
    assert_eq!(uni[3].text(), "╰──────────────────╯");

    let asc = el.to_lines(&ascii_look(20), Width::exact(20));
    assert_width_bounded(&asc, 20);
    assert_eq!(asc[0].text(), "+- Title ----------+");
    assert_eq!(asc[1].text(), "| Sub              |");
    assert_eq!(asc[2].text(), "| hello            |");
    assert_eq!(asc[3].text(), "+------------------+");
    for row in &asc {
        assert!(!row.text().contains('.'));
        assert!(!row.text().contains('\''));
    }
}

#[test]
fn panel_accent_edge_and_tinted_styles_work() {
    let accent = panel(text("Approve?")).accent_edge().title("Needs review");
    let uni = accent.to_lines(&unicode_look(24), Width::exact(24));
    assert_width_bounded(&uni, 24);
    assert!(uni[0].text().starts_with("▎ Needs review"));
    assert!(uni[1].text().starts_with("▎ Approve?"));
    assert_eq!(uni[0].spans()[0].tone, Tone::NeedsYou);
    assert_eq!(uni[0].spans()[1].fill, Some(Fill::Tint));

    let asc = accent.to_lines(&ascii_look(24), Width::exact(24));
    assert_width_bounded(&asc, 24);
    assert!(asc[0].text().starts_with("| Needs review"));
    assert!(asc[1].text().starts_with("| Approve?"));

    let tinted = panel(text("body")).style(PanelStyle::tinted());
    let tinted_lines = tinted.to_lines(&unicode_look(12), Width::exact(12));
    assert_eq!(tinted_lines[0].text(), " body       ");
    assert_eq!(tinted_lines[0].spans()[0].fill, Some(Fill::Tint));
}

#[test]
fn pill_promotes_plain_and_command_in_unicode_and_brackets_in_ascii() {
    for raw_tone in [Tone::Plain, Tone::Command, Tone::NeedsYou] {
        let p = pill(raw_tone, "needs you");
        let uni = p.to_lines(&unicode_look(40), Width::exact(40));
        assert_eq!(uni.len(), 1);
        assert_eq!(uni[0].text(), " needs you ");
        let expected_tone = match raw_tone {
            Tone::Plain | Tone::Command => Tone::Strong,
            other => other,
        };
        assert_eq!(uni[0].spans()[0].tone, expected_tone);
        assert_eq!(uni[0].spans()[0].fill, Some(Fill::Pill));

        let asc = p.to_lines(&ascii_look(40), Width::exact(40));
        assert_eq!(asc.len(), 1);
        assert_eq!(asc[0].text(), "[needs you]");
    }

    assert!(
        pill(Tone::Done, "")
            .to_lines(&unicode_look(20), Width::exact(20))
            .is_empty()
    );
}

#[test]
fn hstack_grid_and_split_isolate_line_fill_and_pad_columns() {
    let left_panel = panel(vstack([text("L1"), text("L2")])).accent_edge();
    let right_text = text("R1");
    let row_el = hstack([left_panel.clone(), right_text.clone()]).gap(2);

    let h_lines = row_el.to_lines(&unicode_look(30), Width::exact(30));
    assert_eq!(h_lines.len(), 2);
    assert_width_bounded(&h_lines, 30);
    for row in &h_lines {
        assert_eq!(row.fill(), None, "line-level fill must not leak");
        let right_span = row.spans().last();
        assert!(right_span.is_some());
        if let Some(span) = right_span {
            assert_ne!(span.fill, Some(Fill::Tint), "left tint leaked right");
        }
    }

    let s = split(
        panel(text("left")).style(PanelStyle::tinted()),
        text("right"),
    )
    .ratio(SplitRatio::percent(50))
    .gap(1)
    .rule(true);
    let s_lines = s.to_lines(&unicode_look(21), Width::exact(21));
    assert_eq!(s_lines.len(), 1);
    assert_width_bounded(&s_lines, 21);
    assert_eq!(s_lines[0].fill(), None);
    assert!(s_lines[0].text().contains('│'));
    assert!(s_lines[0].text().ends_with("right    "));
    let last_span = s_lines[0].spans().last();
    assert_eq!(last_span.and_then(|sp| sp.fill), None);

    let g = grid(
        2,
        [
            text("a").fill(Fill::Code),
            text("b"),
            text("c").fill(Fill::Tint),
        ],
    )
    .row_gap(1)
    .col_gap(2);
    let g_lines = g.to_lines(&unicode_look(20), Width::exact(20));
    assert_eq!(g_lines.len(), 3);
    assert_width_bounded(&g_lines, 20);
    assert_eq!(g_lines[0].fill(), None);
    assert_eq!(g_lines[1].text(), "");
    assert_eq!(g_lines[2].fill(), None);
    // "b" column in row 0 must not carry Fill::Code from "a".
    assert!(
        g_lines[0]
            .spans()
            .iter()
            .any(|sp| sp.text.contains('b') && sp.fill.is_none())
    );
}

#[test]
fn bars_and_sparklines_respect_tiny_widths_and_edge_values() {
    let fine_over = bar(200.0, 100.0).label("200%");
    let fine_half = bar(50.0, 100.0).toned(Tone::Done);
    let seg = Element::bar_segmented([
        crate::components::Segment::new(StatusMark::new(crate::glyphs::Mark::Done, "done"), 3),
        crate::components::Segment::new(StatusMark::new(crate::glyphs::Mark::Absent, "pending"), 1),
    ])
    .gapped(true);
    let spark = sparkline([1.0, 3.0, 2.0, 8.0, 4.0]).label("trend");

    for w in 0..=4 {
        for look in [unicode_look(w), ascii_look(w)] {
            for el in [&fine_over, &fine_half, &seg, &spark] {
                let lines = el.to_lines(&look, Width::exact(w));
                if w == 0 {
                    assert!(lines.is_empty(), "w=0 must be empty");
                } else {
                    assert_width_bounded(&lines, w);
                }
            }
        }
    }

    // Explicit cells=1 on over-scale fine bar and cells=2 on ASCII windowed sparkline must not overflow.
    let bar_1 = bar(10.0, 5.0).cells(1);
    assert_width_bounded(&bar_1.to_lines(&ascii_look(1), Width::exact(1)), 1);
    assert_width_bounded(&bar_1.to_lines(&unicode_look(1), Width::exact(1)), 1);

    let spark_2 = sparkline([1.0, 2.0, 3.0, 4.0, 5.0]).cells(2);
    let spark_2_asc = spark_2.to_lines(&ascii_look(2), Width::exact(2));
    assert_width_bounded(&spark_2_asc, 2);

    // NaN / negative values never panic.
    let weird = bar(f64::NAN, -5.0);
    assert_width_bounded(&weird.to_lines(&unicode_look(20), Width::exact(20)), 20);
}

#[test]
fn grid_zero_columns_and_split_zero_weights_never_divide_by_zero() {
    let g = grid(0, [text("one"), text("two")]);
    let g_lines = g.to_lines(&unicode_look(20), Width::exact(20));
    assert_eq!(g_lines.len(), 2);
    assert_eq!(g_lines[0].text(), "one                 ");
    assert_eq!(g_lines[1].text(), "two                 ");

    let empty_g = grid(0, []);
    assert!(
        empty_g
            .to_lines(&unicode_look(20), Width::exact(20))
            .is_empty()
    );

    let s = split(text("left"), text("right")).ratio(SplitRatio::Ratio(0, 0));
    let s_lines = s.to_lines(&unicode_look(21), Width::exact(21));
    assert_eq!(s_lines.len(), 1);
    assert_width_bounded(&s_lines, 21);
    assert!(s_lines[0].text().starts_with("left"));
    assert!(s_lines[0].text().contains("right"));

    let fixed = split(text("L"), text("R")).ratio(SplitRatio::FixedRight(5));
    let f_lines = fixed.to_lines(&unicode_look(16), Width::exact(16));
    assert_width_bounded(&f_lines, 16);
    assert!(f_lines[0].text().ends_with("R    "));
}

#[test]
fn tree_renders_guides_annotations_and_unicode_ascii() {
    let root = TreeNode::new("parse_file")
        .badge(Tone::Caution, "(direct)")
        .child(
            TreeNode::new("resolve_graph")
                .annotation(Line::new().push(Tone::Faint, "(hop 2)"))
                .child(TreeNode::new("emit_ir")),
        )
        .child(TreeNode::new("check_cycles"));

    let el = tree([root]);
    let uni = el.to_lines(&unicode_look(60), Width::exact(60));
    assert_eq!(uni[0].text(), "parse_file (direct)");
    assert_eq!(uni[1].text(), "├─ resolve_graph (hop 2)");
    assert_eq!(uni[2].text(), "│  └─ emit_ir");
    assert_eq!(uni[3].text(), "└─ check_cycles");
    assert_eq!(uni[1].spans()[0].tone, Tone::Faint);

    let asc = el.to_lines(&ascii_look(60), Width::exact(60));
    assert_eq!(asc[0].text(), "parse_file (direct)");
    assert_eq!(asc[1].text(), "+- resolve_graph (hop 2)");
    assert_eq!(asc[2].text(), "|  `- emit_ir");
    assert_eq!(asc[3].text(), "`- check_cycles");

    // Narrow clamp preserves grapheme boundaries.
    assert_width_bounded(&el.to_lines(&unicode_look(10), Width::exact(10)), 10);
    assert_width_bounded(&el.to_lines(&ascii_look(10), Width::exact(10)), 10);
}

#[test]
fn divider_and_spacer_and_cjk_emoji_widths_stay_bounded() {
    let hdiv = divider().label("Details").toned(Tone::Caution);
    let uni_d = hdiv.to_lines(&unicode_look(20), Width::exact(20));
    assert_eq!(cell_width(&uni_d[0].text()), 20);
    assert!(uni_d[0].text().starts_with("── Details ─"));

    let vd = vdivider().toned(Tone::Muted);
    assert_eq!(
        vd.to_lines(&unicode_look(10), Width::exact(10))[0].text(),
        "│"
    );
    assert_eq!(
        vd.to_lines(&ascii_look(10), Width::exact(10))[0].text(),
        "|"
    );

    // CJK, ZWJ astronaut, and Fitzpatrick skin-tone modifiers inside containers.
    let mixed = "中文👍🏽👩🏽‍🚀";
    let composed = panel(hstack([
        text(mixed),
        spacer_flex(),
        badge(Tone::Done, "ok").mark(crate::glyphs::Mark::Done),
    ]));
    for w in 0..=24 {
        let lines = composed.to_lines(&unicode_look(w), Width::exact(w));
        if w == 0 {
            assert!(lines.is_empty());
        } else {
            assert_width_bounded(&lines, w);
        }
    }
}

#[test]
fn vstack_alignment_and_spacers_behave_predictably() {
    let stack = vstack([
        Element::Empty,
        text("hi").align(Align::Center),
        spacer(1),
        text("end"),
    ])
    .gap(1)
    .align(Align::End);

    let lines = stack.to_lines(&unicode_look(10), Width::exact(10));
    assert_width_bounded(&lines, 10);
    // "hi" centered inside Text(10) -> "    hi" (width 6), then VStack Align::End pads to 10.
    // Then gap(1) -> "", then spacer(1) -> "", then gap(1) -> "", then "       end".
    assert_eq!(lines.last().map(Line::text).as_deref(), Some("       end"));
}

struct SummaryCard {
    title: String,
    items: Vec<String>,
}

impl Component for SummaryCard {
    fn render(&self, cx: &RenderContext) -> Element {
        let count = match cx.depth {
            Depth::Glance => 1,
            Depth::Full | Depth::Dig => self.items.len(),
        };
        panel_stack(
            self.items
                .iter()
                .take(count)
                .map(|item| text(item.as_str())),
        )
        .title(self.title.as_str())
    }
}

#[test]
fn component_and_doc_integration_respect_context_and_depths() {
    let comp = SummaryCard {
        title: "Check — 1".into(),
        items: vec!["first".into(), "second".into()],
    };
    let cx = RenderContext::new(unicode_look(30));
    assert_eq!(comp.render_lines(&cx).len(), 3);

    let full_cx = cx.at_depth(Depth::Full).at_width(Width::exact(24));
    assert_eq!(comp.render_lines(&full_cx).len(), 4);

    let doc = Doc::new()
        .with_element(Element::component(&comp, &cx))
        .with_component(&comp, &full_cx);
    assert_eq!(doc.len(), 2);
    assert!(matches!(doc.blocks()[0], Block::Element(_)));
    assert!(matches!(doc.blocks()[1], Block::Element(_)));
    assert!(!doc.blocks()[0].is_prompt());
    assert!(!doc.blocks()[0].is_decision());
    assert_eq!(doc.blocks()[0].prompt_kind(), None);
    assert!(doc.blocks()[0].as_prompt().is_none());

    let ascii_doc = doc.in_ascii();
    if let Block::Element(Element::Panel { title, .. }) = &ascii_doc.blocks()[0] {
        assert_eq!(title.as_deref(), Some("Check -- 1"));
    } else {
        panic!("expected Block::Element(Panel)");
    }

    let lowered_doc = Element::component(&comp, &cx).to_doc(&cx.look, cx.look.width);
    assert_eq!(lowered_doc.len(), 1);
    assert!(matches!(lowered_doc.blocks()[0], Block::Lines(_)));
}

#[test]
fn bar_kind_and_element_equality_and_in_ascii_cover_all_variants() {
    let b1 = bar(0.0, 10.0);
    let b2 = bar(-0.0, 10.0);
    assert_eq!(b1, b2);

    let s1 = sparkline([0.0, f64::NAN]);
    let s2 = sparkline([-0.0, f64::NAN]);
    assert_eq!(s1, s2);

    let all = vstack([
        Element::Empty,
        text("diseño — uno"),
        spacer(2),
        spacer_flex(),
        divider().label("sec — 1"),
        vdivider(),
        badge(Tone::Done, "ok — 1").mark(crate::glyphs::Mark::Done),
        pill(Tone::NeedsYou, "needs — you"),
        bar(1.0, 2.0).label("half — way"),
        Element::bar_ratio(0.5).label("ratio — 50%"),
        sparkline([1.0, 2.0]).label("spark — 1"),
        tree([TreeNode::new("root — 1").badge(Tone::Muted, "tag — 1")]),
        hstack([text("left — 1"), text("right — 1")]),
        grid(2, [text("g — 1"), text("g — 2")]),
        split(text("s — 1"), text("s — 2")).ratio(SplitRatio::percent(40)),
        panel(text("p — 1")).title("t — 1").subtitle("sub — 1"),
    ]);
    let folded = all.in_ascii();
    let lines = folded.to_lines(&ascii_look(80), Width::exact(80));
    assert!(!lines.is_empty());
    for row in &lines {
        assert!(row.text().is_ascii(), "non-ASCII leaked: {:?}", row.text());
    }
}

#[test]
fn text_wrapping_preserves_multi_codepoint_grapheme_clusters() {
    let cases = [
        ("a🇯🇵b", "🇯🇵"),
        ("a👩🏽\u{200d}🚀b", "👩🏽\u{200d}🚀"),
        ("a👍🏽b", "👍🏽"),
    ];

    for (sample, cluster) in cases {
        let el = text(sample).wrap(true);
        for width in [Width::exact(1), Width::row(1, None)] {
            let lines = el.to_lines(&unicode_look(1), width);
            assert_width_bounded(&lines, 1);
            let texts: Vec<String> = lines.iter().map(Line::text).collect();
            assert_eq!(texts, vec!["a", "…", "b"]);
            for t in &texts {
                assert!(
                    !t.contains('\u{200d}'),
                    "bare or broken ZWJ emitted at w=1: {t:?}"
                );
            }

            let asc_lines = el.to_lines(&ascii_look(1), width);
            assert_width_bounded(&asc_lines, 1);
        }

        for width in [Width::exact(2), Width::row(2, None)] {
            let lines = el.to_lines(&unicode_look(2), width);
            assert_width_bounded(&lines, 2);
            let texts: Vec<String> = lines.iter().map(Line::text).collect();
            assert_eq!(texts, vec!["a", cluster, "b"]);
        }

        for width in [Width::exact(3), Width::row(3, None)] {
            let lines = el.to_lines(&unicode_look(3), width);
            assert_width_bounded(&lines, 3);
            let texts: Vec<String> = lines.iter().map(Line::text).collect();
            assert_eq!(texts, vec![format!("a{cluster}"), "b".to_string()]);
        }
    }
}

#[test]
fn wrapped_text_with_leading_space_preserves_wide_clusters_at_exact_width_two() {
    for (sample, cluster) in [(" a 👩🏽\u{200d}🚀", "👩🏽\u{200d}🚀"), (" a 🇯🇵", "🇯🇵")]
    {
        let el = text(sample).wrap(true);
        for look in [Look::default(), ascii_look(2), unicode_look(2)] {
            let lines = el.to_lines(&look, Width::exact(2));
            assert_width_bounded(&lines, 2);
            let texts: Vec<String> = lines.iter().map(Line::text).collect();
            assert_eq!(texts, vec![" a", cluster]);
        }

        for look in [Look::default(), ascii_look(3), unicode_look(3)] {
            let lines = el.to_lines(&look, Width::exact(3));
            assert_width_bounded(&lines, 3);
            let texts: Vec<String> = lines.iter().map(Line::text).collect();
            assert_eq!(texts, vec![" a".to_string(), format!(" {cluster}")]);
        }
    }
}

#[test]
fn text_splits_embedded_newlines_and_preserves_styles_and_empty_rows() {
    let two = text("line1\nline2");
    let at_20: Vec<String> = two
        .to_lines(&unicode_look(20), Width::exact(20))
        .iter()
        .map(Line::text)
        .collect();
    assert_eq!(at_20, vec!["line1", "line2"]);

    let at_4: Vec<String> = two
        .to_lines(&unicode_look(4), Width::exact(4))
        .iter()
        .map(Line::text)
        .collect();
    assert_eq!(at_4, vec!["line", "1", "line", "2"]);

    let crlf: Vec<String> = text("line1\r\nline2")
        .to_lines(&unicode_look(20), Width::exact(20))
        .iter()
        .map(Line::text)
        .collect();
    assert_eq!(crlf, vec!["line1", "line2"]);

    let blank_mid: Vec<String> = text("a\n\nb")
        .to_lines(&unicode_look(20), Width::exact(20))
        .iter()
        .map(Line::text)
        .collect();
    assert_eq!(blank_mid, vec!["a", "", "b"]);

    let trailing: Vec<String> = text("a\n")
        .to_lines(&unicode_look(20), Width::exact(20))
        .iter()
        .map(Line::text)
        .collect();
    assert_eq!(trailing, vec!["a", ""]);

    let no_wrap: Vec<String> = text("abcdef\nghijkl")
        .wrap(false)
        .to_lines(&unicode_look(4), Width::exact(4))
        .iter()
        .map(Line::text)
        .collect();
    assert_eq!(no_wrap, vec!["abc…", "ghi…"]);

    // Preserve span tone, link, fill, and line-level fill across newline splits.
    let mut styled = Line::new()
        .filled(Fill::Tint)
        .push_filled(Tone::Done, Fill::Pill, "ok\n");
    let target = std::path::Path::new("/src/lib.rs");
    styled = styled.path("a.rs\nb.rs", target);
    let styled_lines = line(styled).to_lines(&unicode_look(20), Width::exact(20));
    assert_eq!(styled_lines.len(), 3);
    assert_eq!(styled_lines[0].text(), "ok");
    assert_eq!(styled_lines[0].fill(), Some(Fill::Tint));
    assert_eq!(styled_lines[0].spans()[0].tone, Tone::Done);
    assert_eq!(styled_lines[0].spans()[0].fill, Some(Fill::Pill));

    assert_eq!(styled_lines[1].text(), "a.rs");
    assert_eq!(styled_lines[1].fill(), Some(Fill::Tint));
    assert!(styled_lines[1].spans()[0].link.is_some());

    assert_eq!(styled_lines[2].text(), "b.rs");
    assert_eq!(styled_lines[2].fill(), Some(Fill::Tint));
    assert_eq!(
        styled_lines[2].spans()[0].link,
        styled_lines[1].spans()[0].link
    );

    for row in &styled_lines {
        assert!(!row.text().contains('\n'));
        assert!(!row.text().contains('\r'));
    }
}
