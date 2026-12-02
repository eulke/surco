//! Workspace-wide property and contrast guard tests backed by `surco-test`.

use std::path::Path;

use surco_cli::{Surface, Terminal};
use surco_core::components::{
    Cell, Code, Column, Diagram, Fields, Fold, Holds, Horizon, Prose, Region, Row, Screen, Section,
    Sight, Table,
};
use surco_core::diagram::{Direction, Flowchart, Link, Node, Shape};
use surco_core::width::cell_width;
use surco_core::{
    Align, Block, Doc, Element, Glyphs, InAscii, Line, Look, Paint, PanelStyle, Tone, Width,
};
use surco_desktop::{ContractSurface, DesktopSurface, Element as DesktopElement, SurfaceBridge};
use surco_test::{
    ENVIRONMENTS, assert_ascii_screen_zero_fact_loss, assert_ascii_zero_fact_loss,
    assert_blocks_draw_within_exact_width, assert_in_ascii_roundtrip, assert_pane_within_bounds,
    assert_screen_in_ascii_roundtrip, assert_strip_sgr_invariant, assert_wcag_floors,
    check_ascii_screen_zero_fact_loss, check_ascii_zero_fact_loss, check_wcag_floors, fixtures,
    normalized_html_words, normalized_markdown_words, normalized_words,
};
use surco_tokens::{Rgb, Theme};

#[test]
fn wcag_floors_hold_for_dark_light_and_reject_broken_contrast() {
    assert_wcag_floors(&Theme::dark());
    assert_wcag_floors(&Theme::light());

    let mut broken = Theme::dark();
    broken.page.ink = broken.page.ground;
    assert!(check_wcag_floors(&broken).is_err());

    let mut low_fg = Theme::light();
    low_fg.tones.done = Rgb::new(250, 249, 245);
    assert!(check_wcag_floors(&low_fg).is_err());
}

#[test]
fn every_block_draws_within_an_exact_width_from_20_to_60() {
    assert_blocks_draw_within_exact_width(&fixtures::catalog(), 20, 60);
    assert_blocks_draw_within_exact_width(&fixtures::elements_doc(), 20, 60);
    assert_blocks_draw_within_exact_width(&fixtures::problem_evolved_doc(), 20, 60);
    assert_blocks_draw_within_exact_width(&fixtures::segment_bar_doc(), 20, 60);
}

#[test]
fn ascii_80_and_non_terminal_surfaces_preserve_every_word() {
    assert_ascii_zero_fact_loss(&fixtures::catalog());
    assert_ascii_zero_fact_loss(&fixtures::elements_doc());
    assert_ascii_zero_fact_loss(&fixtures::problem_evolved_doc());
    assert_ascii_zero_fact_loss(&fixtures::segment_bar_doc());

    for (name, screen) in fixtures::screen_cases() {
        if let Err(err) = surco_test::check_ascii_screen_zero_fact_loss(&screen) {
            panic!("screen `{name}` failed zero-fact-loss: {err}");
        }
        assert_ascii_screen_zero_fact_loss(&screen);
    }
}

#[test]
fn in_ascii_roundtrip_is_idempotent_and_pure_ascii() {
    let widths = [58, 78, 118];
    assert_in_ascii_roundtrip(&fixtures::catalog(), &widths);
    assert_in_ascii_roundtrip(&fixtures::elements_doc(), &widths);
    assert_in_ascii_roundtrip(&fixtures::problem_evolved_doc(), &widths);

    for (_name, screen) in fixtures::screen_cases() {
        assert_screen_in_ascii_roundtrip(&screen, &widths);
    }
}

#[test]
fn strip_sgr_recovers_plain_output_across_all_blocks() {
    assert_strip_sgr_invariant(&fixtures::catalog());
}

#[test]
fn pane_within_bounds_holds_across_modes_and_widths() {
    let instead = vec![
        Block::Heading("what stands in its way".to_string()),
        Block::Rows(vec![
            Line::new().plain("the suite is not set"),
            Line::new().plain("enter sets it"),
        ]),
    ];

    let regions = [
        Region::new(Doc::new().with(fixtures::card_choosing())).titled(["decision"]),
        Region::new(Doc::new().with(fixtures::desk_plan())),
        Region::new(Doc::new().with(fixtures::form_new_run())),
        Region::new(Doc::new().with(fixtures::feed_scrolled_back()))
            .titled(["activity"])
            .in_sight(Sight::at_the_end()),
        Region::new(
            Doc::new()
                .with(Block::Rows(vec![Line::new().plain("status line")]))
                .with(Horizon { tone: Tone::Done }),
        ),
    ];

    for env in ENVIRONMENTS {
        let terminal = Terminal::on(Look {
            width: Width::exact(env.width),
            ..env.look()
        });
        for region in &regions {
            assert_pane_within_bounds(&terminal, region, &instead, 24);
        }
    }
}

#[test]
fn desktop_contract_surface_bridges_catalog_without_terminal_deps() {
    let contract = ContractSurface::dark();
    let bridge = SurfaceBridge(contract);
    let element = bridge.draw(&fixtures::catalog());
    assert!(matches!(element, DesktopElement::VStack { .. }));
    let desktop_screen = contract.render_core_screen(&fixtures::screen_run());
    assert!(!desktop_screen.trail.is_empty());

    let look = Look {
        glyphs: Glyphs::Ascii,
        paint: Paint::Plain,
        width: Width::exact(80),
        motion: surco_core::Motion::Still,
    };
    let drawn = Terminal::on(look).draw(&fixtures::catalog().in_ascii());
    assert!(drawn.lines().all(|line| cell_width(line) <= 80));
}

#[test]
fn zero_fact_loss_handles_code_html_screen_angle_brackets_and_entities() {
    assert_eq!(
        check_ascii_zero_fact_loss(&Doc::new().with(fixtures::code_html())),
        Ok(())
    );
    assert_eq!(
        check_ascii_screen_zero_fact_loss(&Screen::new(Region::new(
            Doc::new().with(fixtures::code_html()),
        ))),
        Ok(())
    );
    assert_eq!(
        check_ascii_zero_fact_loss(&Doc::new().with(Prose::new("compare a<b and c>d carefully"))),
        Ok(())
    );
    assert_eq!(
        check_ascii_zero_fact_loss(
            &Doc::new().with(Prose::new("literal &lt;tag&gt; and &amp; entity")),
        ),
        Ok(())
    );
}

#[test]
fn normalized_word_helpers_detect_dropped_words_and_separate_html_surfaces() {
    let baseline = normalized_words("compare a<b and c>d carefully unique_token_xyz");
    for token in ["a", "b", "and", "c", "d", "carefully", "unique_token_xyz"] {
        assert!(baseline.contains(token), "missing `{token}`: {baseline:?}");
    }

    let dropped_surface = normalized_html_words("<p>compare a&lt;b carefully</p>");
    let lost: Vec<String> = baseline.difference(&dropped_surface).cloned().collect();
    assert_eq!(
        lost,
        vec![
            "and".to_string(),
            "c".to_string(),
            "d".to_string(),
            "unique_token_xyz".to_string(),
        ]
    );
}

#[test]
fn zero_fact_loss_handles_links_diagrams_markdown_escapes_and_empty_title_region_edge() {
    // 1. Line::link + Line::path
    let links_doc = Doc::new().with(Block::Lines(vec![
        Line::new().link(Tone::Plain, "https://example.com/a/b?x=1&y=2", "docs"),
        Line::new().path("src/lib.rs", Path::new("/tmp/src/lib.rs")),
        Line::new().link(Tone::Plain, "mailto:ada@example.com", "ada@example.com"),
    ]));
    assert_eq!(check_ascii_zero_fact_loss(&links_doc), Ok(()));

    // 2. Diagram::of / Diagram::chain / Diagram::linked
    assert_eq!(
        check_ascii_zero_fact_loss(
            &Doc::new().with(Diagram::of("flowchart LR\n  A[Start] --> B[End]\n",))
        ),
        Ok(())
    );
    assert_eq!(
        check_ascii_zero_fact_loss(&Doc::new().with(Diagram::chain(["Parse", "Resolve", "Emit"]))),
        Ok(())
    );
    assert_eq!(
        check_ascii_zero_fact_loss(
            &Doc::new().with(Diagram::linked(&["Alpha", "Beta"], &[(0, 1)]))
        ),
        Ok(())
    );

    // 3. Fields::push_literal + Table Cell::plain escapes
    assert_eq!(
        check_ascii_zero_fact_loss(
            &Doc::new().with(
                Fields::new()
                    .push_literal("url", "https://example.com/a/b?x=1&y=2")
                    .push_literal("glob", "src/*.rs and foo*bar"),
            ),
        ),
        Ok(())
    );
    assert_eq!(
        check_ascii_zero_fact_loss(
            &Doc::new().with(
                Table::new(vec![Column::new("expr", Holds::Words)])
                    .row(Row::new(vec![Cell::plain("a|b and foo*bar")])),
            ),
        ),
        Ok(())
    );

    // 4. Screen with empty-title Region carrying edge
    let edge_screen =
        Screen::new(Region::new(Doc::new().with(Prose::new("body text"))).edge("edge_label_only"));
    assert_eq!(check_ascii_screen_zero_fact_loss(&edge_screen), Ok(()));

    // Negative dropped-word checks across normalized_markdown_words and normalized_html_words
    let md_baseline = normalized_words("docs src/lib.rs Parse Resolve Start End 1&y src/.rs a|b");
    let md_dropped = normalized_markdown_words(
        "[docs](https://example.com/a/b?x=1&y=2) \
         [src/lib.rs](file:///tmp/src/lib.rs)\n\n\
         - url: https://example.com/a/b?x=1\\&y=2\n\
         - glob: src/\\*.rs\n\n\
         ```mermaid\nflowchart LR\n  A[Start]\n  n0[\"Parse\"]\n```\n",
    );
    let md_lost: Vec<String> = md_baseline.difference(&md_dropped).cloned().collect();
    assert_eq!(
        md_lost,
        vec!["End".to_string(), "Resolve".to_string(), "a|b".to_string()]
    );

    let html_dropped = normalized_html_words(
        r#"<section class="region main"><p class="prose">body text</p></section>"#,
    );
    let edge_baseline = normalized_words("body text edge_label_only");
    let html_lost: Vec<String> = edge_baseline.difference(&html_dropped).cloned().collect();
    assert_eq!(html_lost, vec!["edge_label_only".to_string()]);
}

#[test]
fn zero_fact_loss_handles_panels_fold_entities_mermaid_edges_and_prose_escapes() {
    // 1. Element::Panel with PanelStyle::default() (padding: 0)
    assert_eq!(
        check_ascii_zero_fact_loss(&Doc::new().with(Element::Panel {
            title: Some("snippet".into()),
            subtitle: None,
            style: PanelStyle::default(),
            child: Box::new(Element::Text {
                line: Line::new().link(Tone::Plain, "https://example.com/p", "panel_link"),
                wrap: true,
                align: Align::Start,
            }),
        })),
        Ok(())
    );

    // 2. Block::Fold with `&` in title
    assert_eq!(
        check_ascii_zero_fact_loss(&Doc::new().with(Fold(Section {
            lead: None,
            title: Line::new().plain("alpha&beta"),
            blocks: vec![Block::Prose(Prose::new("inside fold"))],
        }))),
        Ok(())
    );

    // 3. Diagram::from_flowchart with `|...|` edge label containing `go(now)`
    assert_eq!(
        check_ascii_zero_fact_loss(
            &Doc::new().with(Diagram::from_flowchart(
                Flowchart::new(Direction::Right)
                    .with_node(Node::new("start", "start"))
                    .with_node(Node::new("end", "end"))
                    .with_link(Link::new(0, 1).with_label("go(now)")),
            ))
        ),
        Ok(())
    );

    // 4. Diagram::from_flowchart with quoted Shape::Round unbalanced `(`
    assert_eq!(
        check_ascii_zero_fact_loss(
            &Doc::new().with(Diagram::from_flowchart(
                Flowchart::new(Direction::Right)
                    .with_node(Node::new("r", "foo(bar").with_shape(Shape::Round))
                    .with_node(Node::new("b", "next")),
            ))
        ),
        Ok(())
    );

    // 5. Diagram::of with `#nbsp;` and `<br/>`
    assert_eq!(
        check_ascii_zero_fact_loss(&Doc::new().with(Diagram::of(
            "flowchart LR\n  A[alpha#nbsp;beta] --> B[gamma<br/>delta]\n",
        ))),
        Ok(())
    );

    // 6. Prose with literal `\*` and `\&`
    assert_eq!(
        check_ascii_zero_fact_loss(&Doc::new().with(Prose::new(r"glob a\*b and literal c\&d"))),
        Ok(())
    );

    // Negative dropped-word checks for Mermaid edge labels, Fold summaries, and quoted nodes
    let diag_baseline = normalized_words("start go(now) end foo(bar alpha beta gamma delta");
    let diag_dropped = normalized_markdown_words(
        "```mermaid\nflowchart LR\n  start -->|go(now)| end\n  A[alpha#nbsp;beta]\n```\n",
    );
    let diag_lost: Vec<String> = diag_baseline.difference(&diag_dropped).cloned().collect();
    assert_eq!(
        diag_lost,
        vec![
            "delta".to_string(),
            "foo(bar".to_string(),
            "gamma".to_string()
        ]
    );
}

#[test]
fn zero_fact_loss_handles_inline_mermaid_links_inline_html_tags_and_word_diff() {
    // 1. All 9 Challenger r4 inline Mermaid link cases
    for src in [
        "flowchart LR\n  A-- yes -->B\n",
        "flowchart LR\n  A-- yes ---B\n",
        "flowchart LR\n  A-- go(now) -->B\n",
        "flowchart LR\n  A -- go(now)--> B\n",
        "flowchart LR\n  A-. maybe(x) .->B\n",
        "flowchart LR\n  A -. maybe(x).-> B\n",
        "flowchart LR\n  A== sure(y) ==>B\n",
        "flowchart LR\n  A == sure(y)==> B\n",
        "flowchart LR\n  A-- go(now) ---B\n",
    ] {
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Diagram::of(src))),
            Ok(()),
            "failed for: {src}"
        );
    }

    // 2. All 4 Challenger r4 inline phrasing tag adjacency cases
    assert_eq!(
        check_ascii_zero_fact_loss(&Doc::new().with(Prose::new("check `user`'s role"))),
        Ok(())
    );
    assert_eq!(
        check_ascii_zero_fact_loss(&Doc::new().with(Prose::new("foo`bar`baz"))),
        Ok(())
    );
    assert_eq!(
        check_ascii_zero_fact_loss(&Doc::new().with(Prose::new(r"foo\`bar\`baz"))),
        Ok(())
    );
    assert_eq!(
        check_ascii_zero_fact_loss(
            &Doc::new().with(vec![Line::new().push(Tone::Strong, "foo").plain("bar")])
        ),
        Ok(())
    );

    // 3. Word-diff <del>old</del><ins>new</ins> keeps old and new separated
    let diff_words = normalized_html_words("<pre><del>old</del><ins>new</ins></pre>");
    assert!(diff_words.contains("old"), "{diff_words:?}");
    assert!(diff_words.contains("new"), "{diff_words:?}");
    assert!(!diff_words.contains("oldnew"), "{diff_words:?}");

    assert_eq!(
        check_ascii_zero_fact_loss(
            &Doc::new().with(
                Code::whole("src/ex.rs", None, "let value = new_name;")
                    .against(Some("let value = old_name;")),
            )
        ),
        Ok(())
    );

    // 4. Negative dropped-word checks
    let md_baseline = normalized_words("A go(now sure(y B");
    let md_dropped =
        normalized_markdown_words("```mermaid\nflowchart LR\n  A-- go(now) -->B\n```\n");
    let md_lost: Vec<String> = md_baseline.difference(&md_dropped).cloned().collect();
    assert_eq!(md_lost, vec!["sure(y".to_string()]);

    let html_baseline = normalized_words("check user's role foobarbaz foobar old new");
    let html_dropped =
        normalized_html_words("<p>check <code>user</code>&#39;s role <b>foo</b><ins>new</ins></p>");
    let html_lost: Vec<String> = html_baseline.difference(&html_dropped).cloned().collect();
    assert_eq!(
        html_lost,
        vec![
            "foobar".to_string(),
            "foobarbaz".to_string(),
            "old".to_string(),
        ]
    );
}

#[test]
fn zero_fact_loss_handles_unspaced_mermaid_links_tone_spans_and_nested_wm_strong() {
    // 1. All 9 Challenger r5 unspaced bare & pipe Mermaid link cases + A-1-->B-2
    for src in [
        "flowchart LR\n  A-->B\n",
        "flowchart LR\n  A---B\n",
        "flowchart LR\n  A-.->B\n",
        "flowchart LR\n  A---->B\n",
        "flowchart LR\n  A----B\n",
        "flowchart LR\n  A-->|yes|B\n",
        "flowchart LR\n  A---|yes|B\n",
        "flowchart LR\n  A-.->|yes|B\n",
        "flowchart LR\n  A-->B-->C\n",
        "flowchart LR\n  A-1-->B-2\n",
    ] {
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Diagram::of(src))),
            Ok(()),
            "failed for: {src}"
        );
    }
    let hyphen_words = normalized_markdown_words("```mermaid\nflowchart LR\n  A-1-->B-2\n```\n");
    assert!(hyphen_words.contains("A-1"), "{hyphen_words:?}");
    assert!(hyphen_words.contains("B-2"), "{hyphen_words:?}");

    // 2. All 7 inline Tone <span> variants adjacent to plain text & adjacent Tone spans
    for tone in [
        Tone::Done,
        Tone::Failed,
        Tone::Running,
        Tone::NeedsYou,
        Tone::Caution,
        Tone::Muted,
        Tone::Faint,
    ] {
        assert_eq!(
            check_ascii_zero_fact_loss(
                &Doc::new().with(vec![Line::new().push(tone, "user").plain("'s")])
            ),
            Ok(()),
            "failed for tone {tone:?}"
        );
    }
    assert_eq!(
        check_ascii_zero_fact_loss(&Doc::new().with(vec![
            Line::new()
                .push(Tone::Done, "foo")
                .push(Tone::Failed, "bar")
        ])),
        Ok(())
    );

    // 3. Structural <span> contexts and nested <strong> inside <strong class="wm-name">
    let ln_words = normalized_html_words(r#"<span class="ln faint">1</span>let"#);
    assert!(ln_words.contains("1"), "{ln_words:?}");
    assert!(ln_words.contains("let"), "{ln_words:?}");
    assert!(!ln_words.contains("1let"), "{ln_words:?}");

    let bar_words = normalized_html_words(
        r#"<td class="bar"><span class="done">1</span><span class="failed">2</span></td>"#,
    );
    assert!(bar_words.contains("1"), "{bar_words:?}");
    assert!(bar_words.contains("2"), "{bar_words:?}");
    assert!(!bar_words.contains("12"), "{bar_words:?}");

    let wm_adj_words = normalized_html_words(
        r#"<strong class="wm-name">surco</strong><span class="muted">tag</span>"#,
    );
    assert!(wm_adj_words.contains("surco"), "{wm_adj_words:?}");
    assert!(wm_adj_words.contains("tag"), "{wm_adj_words:?}");
    assert!(!wm_adj_words.contains("surcotag"), "{wm_adj_words:?}");

    let nested_wm = normalized_html_words(
        r#"<strong class="wm-name">a<strong>b</strong>c</strong><code>0.1.0</code>"#,
    );
    assert!(nested_wm.contains("abc"), "{nested_wm:?}");
    assert!(nested_wm.contains("0.1.0"), "{nested_wm:?}");

    // 4. Negative dropped-word checks
    let md_baseline = normalized_words("A B C");
    let md_dropped = normalized_markdown_words("```mermaid\nflowchart LR\n  A-->B\n```\n");
    let md_lost: Vec<String> = md_baseline.difference(&md_dropped).cloned().collect();
    assert_eq!(md_lost, vec!["C".to_string()]);

    let html_baseline = normalized_words("user's 1 2 0.1.0");
    let html_dropped = normalized_html_words(
        r#"<td class="bar"><span class="done">1</span></td><strong class="wm-name">a<strong>b</strong>c</strong>"#,
    );
    let html_lost: Vec<String> = html_baseline.difference(&html_dropped).cloned().collect();
    assert_eq!(
        html_lost,
        vec!["0.1.0".to_string(), "2".to_string(), "user's".to_string(),]
    );
}

#[test]
fn zero_fact_loss_handles_mermaid_groups_semicolons_classes_and_typed_prompts() {
    use surco_core::Surface;
    use surco_core::components::{
        Card, CardBody, ChoiceRow, Choices, Form, FormRow, FormValue, RoundRow, TypedAnswer,
        TypedRow,
    };
    use surco_markdown::Markdown;
    use surco_web::Html;

    // 1. All 6 Challenger r6 Mermaid &, ;, and ::: cases
    for src in [
        "flowchart LR\n  A&B-->C&D\n",
        "flowchart LR\n  A&B --> C&D\n",
        "flowchart LR\n  A&B-->|go|C\n",
        "flowchart LR\n  A-->B;B-->C\n",
        "flowchart LR\n  A-->|yes|B;C-->|no|D\n",
        "flowchart LR\n  A:::c1 --> B:::c2\n",
    ] {
        assert!(
            surco_core::diagram::flowchart(src).is_some(),
            "expected flowchart() to parse: {src}"
        );
        assert_eq!(
            check_ascii_zero_fact_loss(&Doc::new().with(Diagram::of(src))),
            Ok(()),
            "failed for: {src}"
        );
    }

    // Negative dropped-word checks for A, B, C, D
    let abcd = normalized_words("A B C D");
    let only_ab = normalized_markdown_words("```mermaid\nflowchart LR\n  A:::c1 --> B:::c2\n```\n");
    assert_eq!(
        abcd.difference(&only_ab).cloned().collect::<Vec<_>>(),
        vec!["C".to_string(), "D".to_string()]
    );
    let only_cd = normalized_markdown_words("```mermaid\nflowchart LR\n  C&D-->C\n```\n");
    assert_eq!(
        abcd.difference(&only_cd).cloned().collect::<Vec<_>>(),
        vec!["A".to_string(), "B".to_string()]
    );

    // 2. TypedAnswer, Form, and Card with non-space-terminated TypedRow::prompt + placeholder/text
    let typed_doc = Doc::new().with(
        TypedAnswer::new(Line::new().plain("User"), TypedRow::new("login")).placeholder("alice"),
    );
    assert_eq!(check_ascii_zero_fact_loss(&typed_doc), Ok(()));
    assert!(normalized_markdown_words(&Markdown::new().draw(&typed_doc)).contains("alice"));
    assert!(normalized_html_words(&Html::new().body(&typed_doc)).contains("alice"));

    let form_doc = Doc::new().with(Form::new().row(FormRow::new(FormValue::Typed {
        typed: TypedRow::new("login"),
        placeholder: Some("localhost".into()),
    })));
    assert_eq!(check_ascii_zero_fact_loss(&form_doc), Ok(()));
    assert!(normalized_markdown_words(&Markdown::new().draw(&form_doc)).contains("localhost"));
    assert!(normalized_html_words(&Html::new().body(&form_doc)).contains("localhost"));

    let card_doc = Doc::new().with(Card::new(
        "Confirm",
        CardBody::Saying {
            choices: Choices::new([ChoiceRow::new("ok")]),
            asks: "reason".into(),
            typed: TypedRow::new("why:").before("needed"),
            refused: None,
        },
    ));
    assert_eq!(check_ascii_zero_fact_loss(&card_doc), Ok(()));

    let round_doc = Doc::new().with(Card::new(
        "Round",
        CardBody::Round(vec![RoundRow::typing(
            "User",
            TypedRow::new("login").before("bob"),
        )]),
    ));
    assert_eq!(check_ascii_zero_fact_loss(&round_doc), Ok(()));

    // Negative dropped-word checks for placeholder/typed words
    let expected = normalized_words("User alice localhost needed bob");
    let md_missing = normalized_markdown_words("User\n\nlogin _other_\n");
    assert_eq!(
        expected
            .difference(&md_missing)
            .cloned()
            .collect::<Vec<_>>(),
        vec![
            "alice".to_string(),
            "bob".to_string(),
            "localhost".to_string(),
            "needed".to_string(),
        ]
    );
    let html_missing = normalized_html_words(
        r#"<p>User</p><p><span class="muted">login</span> <span class="faint">other</span></p>"#,
    );
    assert_eq!(
        expected
            .difference(&html_missing)
            .cloned()
            .collect::<Vec<_>>(),
        vec![
            "alice".to_string(),
            "bob".to_string(),
            "localhost".to_string(),
            "needed".to_string(),
        ]
    );
}
