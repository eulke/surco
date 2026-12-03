use std::collections::BTreeMap;
use std::path::Path;

use surco_core::components::{
    Attention, Card, CardBody, Checklist, ChoiceList, ChoiceRow, Choices, Code, Column, Concern,
    Decision, DecisionOption, Desk, DeskFoot, Diffstat, Evidence, Feed, FeedRow, Fields, FileRow,
    FindingList, FindingRow, Fix, Fold, FootRow, Form, FormFoot, FormRow, FormStep, FormValue,
    Found, Gist, Headline, Holds, Horizon, KeyList, Labelled, Legend, Marked, Meter, MoreFiles,
    Next, Note, Noted, Overlay, Pane, PathNote, Paths, Place, Problem, Prose, RailGroup, RailRow,
    Refusal, Region, RoundRow, Row, Said, SameAtAShell, Screen, Section, Segment, SegmentBar,
    Severity, Side, StatusMark, Survey, SurveyList, SurveyRow, SurveyValue, Table, Title,
    TypedAnswer, TypedRow, Whole, WordChoice, Wordmark,
};
use surco_core::diagram::{Diagram, Direction, Flowchart, Group, Link, Node, Shape, Stroke};
use surco_core::{
    Align, BarKind, Block, Component, Doc, Element, Glyphs, Line, Mark, Motion, Paint, PanelStyle,
    RenderContext, SplitRatio, Surface, Tone, TreeNode, Width, badge, bar, divider, element::text,
    grid, hstack, panel, pill, spacer_flex, sparkline, split, tree, vstack,
};
use surco_tokens::{Rgb, Theme};
use surco_web::{Html, adaptive_token_stylesheet, sanitize_url, token_stylesheet};

fn assert_clean_html(rendered: &str) {
    assert!(
        !rendered.contains('\x1b'),
        "HTML output must never contain ANSI escape sequences: {rendered:?}"
    );
    assert!(
        !rendered.contains('\r'),
        "HTML output must never contain raw carriage returns: {rendered:?}"
    );
    assert!(
        !rendered.to_ascii_lowercase().contains("yunta"),
        "HTML output must not contain hardcoded yunta branding: {rendered:?}"
    );
}

#[test]
fn html_look_and_title_contracts_hold() {
    let html = Html::new();
    let look = html.look();
    assert_eq!(look.glyphs, Glyphs::Unicode);
    assert_eq!(look.paint, Paint::Plain);
    assert_eq!(look.width, Width::of(Some(120), None));
    assert_eq!(look.motion, Motion::Still);
    assert_eq!(Html::default(), html);

    let empty_doc = html.draw(&Doc::new());
    assert!(empty_doc.contains("<title>surco</title>"), "{empty_doc}");
    assert_clean_html(&empty_doc);

    let headline_doc = html.draw(&Doc::new().with(Headline::done("acme/web").edge("main")));
    assert!(
        headline_doc.contains("<title>acme/web · main</title>"),
        "{headline_doc}"
    );

    let custom_title_doc = Html::new()
        .with_title("Custom Report — <b>v2</b>")
        .draw(&Doc::new().with(Headline::done("acme/web")));
    assert!(
        custom_title_doc.contains("<title>Custom Report — &lt;b&gt;v2&lt;/b&gt;</title>"),
        "{custom_title_doc}"
    );
}

#[test]
fn csp_and_dynamic_css_tokens_match_surco_tokens_and_mockups() {
    let drawn = Html::new().draw(&Doc::new().with(Prose::new("hello")));
    assert!(
        drawn.contains(
            r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'">"#
        ),
        "{drawn}"
    );
    assert!(!drawn.contains("<link "), "{drawn}");
    assert!(!drawn.contains("src=\"http"), "{drawn}");

    // Default adaptive stylesheet contains both light (#fbfaf6) and dark (#15131a) tokens
    for expected in [
        "--s-ground:#fbfaf6;",
        "--s-panel:#ffffff;",
        "--s-ink:#24212b;",
        "--s-ground:#15131a;",
        "--s-panel:#1b1922;",
        "--s-ink:#e7e3dc;",
        "--s-done:#8fce9b;",
        "--s-failed:#ee8b79;",
        "--s-running:#79c6dc;",
        "--s-needs:#dc94ea;",
        "--s-caution:#e8c063;",
        "--s-kw:#93a9d7;",
        "--s-ty:#dcbf8d;",
        "--s-fn:#9fd4ca;",
        "--s-str:#c9b794;",
        "--s-num:#dca37f;",
        "--s-cmt:#6f6a73;",
        "--s-at:#a3a7b3;",
        "--s-ma:#b9c6db;",
        "--s-space-md:12px;",
        "--s-radius-md:6px;",
        "--s-motion-fast:120ms;",
    ] {
        assert!(
            drawn.contains(expected),
            "missing token {expected} in {drawn}"
        );
    }

    let adaptive = adaptive_token_stylesheet();
    assert!(adaptive.contains("@media (prefers-color-scheme:dark)"));

    let custom = Theme::light()
        .with_tone(Tone::NeedsYou, Rgb(17, 34, 51))
        .with_syntax(surco_tokens::Syntax::Keyword, Rgb(68, 85, 102));
    let custom_sheet = token_stylesheet(&custom);
    assert!(custom_sheet.contains("--s-needs:#112233;"));
    assert!(custom_sheet.contains("--s-kw:#445566;"));

    let custom_page = Html::new().with_theme(custom).draw(&Doc::new());
    assert!(custom_page.contains("--s-needs:#112233;"));
    assert!(!custom_page.contains("prefers-color-scheme"));
}

#[test]
fn all_46_block_variants_render_natively_without_fact_loss() {
    let mut commands = BTreeMap::new();
    commands.insert("apply".to_string(), "kndo fix --yes".to_string());

    let survey_list = SurveyList::new("Detected presets").row(SurveyRow::new(
        Mark::Done,
        "rust",
        SurveyValue::Found("edition 2024".to_string()),
    ));

    let doc = Doc::new()
        // 1. Headline
        .with(
            Headline::new(Mark::Caution, "acme/api", "1 warning")
                .fact("14 files")
                .fact_toned(Tone::Done, "1 safe fix")
                .edge("v0.1.0"),
        )
        // 2. SegmentBar
        .with(SegmentBar::ratio(0.75).label("75% resolved"))
        // 3. Gist
        .with(Gist::new("All critical checks passed"))
        // 4. Fields
        .with(
            Fields::new()
                .push_if("scope", "workspace")
                .push_command("cmd", "cargo test"),
        )
        // 5. Labelled
        .with(Labelled::new().row(Line::new().plain("owner"), Some("platform")))
        // 6. Table (with Cell::id + ragged row)
        .with(Table {
            columns: vec![
                Column::new("symbol", Holds::Id),
                Column::new("count", Holds::Figure),
            ],
            rows: vec![
                Row::marked(
                    Mark::Done,
                    vec![
                        surco_core::components::Cell::around("fn ", "main", "()"),
                        surco_core::components::Cell::plain("42"),
                    ],
                ),
                Row::new(vec![surco_core::components::Cell::plain("ragged")]),
            ],
        })
        // 7. Evidence
        .with(
            Evidence::new(vec!["line 1".to_string(), "line 2".to_string()])
                .whole(Whole::Command("cat build.log".to_string())),
        )
        // 8. Said
        .with(Said(vec![
            "raw line A".to_string(),
            "raw line B".to_string(),
        ]))
        // 9. Paths
        .with(Paths {
            heading: "Touched paths".to_string(),
            paths: vec![PathNote {
                path: Path::new("src/lib.rs").to_path_buf(),
                reason: Some("updated".to_string()),
            }],
        })
        // 10. Diffstat
        .with(
            Diffstat::new()
                .file(FileRow::new("src/auth.rs", 12, 4).with_note("removed LegacyClaims"))
                .more(MoreFiles::new(2, 10, 5)),
        )
        // 11. Title
        .with(
            Title::named(Line::new().link(Tone::Strong, "https://example.com", "Release Notes"))
                .fact("2026-12-02"),
        )
        // 12. Heading
        .with(Block::Heading("Subheading".to_string()))
        // 13. Section
        .with(Section::new(Line::new().plain("Nested Section")).with(Prose::new("inside section")))
        // 14. Fold
        .with(Fold::new(
            Section::new(Line::new().plain("Expandable")).with(Prose::new("hidden details")),
        ))
        // 15. Prose
        .with(Prose::new("Prose with `inline_code` and Vec<T>."))
        // 16. Note
        .with(Note::new("Secondary note"))
        // 17. Markdown
        .with(Block::Markdown(
            "## MD Title\n- item one\n```rust\nlet x = 1;\n```".to_string(),
        ))
        // 18. Marked
        .with(Marked::new(Mark::Caution, ["careful now".to_string()]))
        // 19. Findings
        .with(
            FindingList::new(vec![
                FindingRow::new(Mark::Failed, "error", "import cycle")
                    .badged(Mark::Done, "safe fix")
                    .answered("extracted interface"),
            ])
            .pointing_at(0)
            .more("3 more findings"),
        )
        // 20. Problem (with CJK fault width, code, note, wash, so, fix, help)
        .with(
            Problem::tagged(Severity::Error, "dead-code", "unused helper")
                .at(Place::new("src/util.rs", 10, 5)
                    .with_source("let 日本語 = 1;", 3)
                    .with_note("never called")
                    .washed())
                .so("increases binary size")
                .fix(Fix::said("delete function").with_paste(["// removed".to_string()]))
                .help_item("run `kndo fix`"),
        )
        // 21. Refusal
        .with(Refusal::new("cannot proceed\r\nmissing lock").detail("checked Cargo.lock"))
        // 22. Concern
        .with(Concern::new(
            "missing baseline",
            "new warnings fail CI",
            Fix::said("run baseline"),
        ))
        // 23. Checklist
        .with({
            let mut list = Checklist::aligned(vec!["fmt".into(), "test".into()]).folded("healthy");
            list.push(Found::Holds, "fmt", "clean");
            list.push(Found::Problem, "test", "1 failed");
            list
        })
        // 24. Lines
        .with(Block::Lines(vec![Line::new().plain("composed line")]))
        // 25. Rows
        .with(Block::Rows(vec![Line::new().plain("single row")]))
        // 26. Decision (moved to <aside class="decide">)
        .with(
            Decision::here(commands)
                .option(
                    DecisionOption::new("apply")
                        .label("apply safe fix")
                        .tradeoff("edits 1 file")
                        .asks("confirm?"),
                )
                .otherwise("kndo check", "re-run"),
        )
        // 27. Card (with embedded block, badge, and RoundState)
        .with(
            Card::new(
                "Review round?",
                CardBody::Round(vec![
                    RoundRow::answered("Target", "src/lib.rs"),
                    RoundRow::ahead("Confirm"),
                ]),
            )
            .with_block(Prose::new("card embedded context"))
            .verified("tree-sitter 0 errors")
            .legend(Legend::new().key("enter", "confirm")),
        )
        // 28. Desk
        .with(
            Desk::new(
                Pane::new("Pane Title", Doc::new().with(Prose::new("pane body"))),
                DeskFoot::new(
                    "Desk question?",
                    FootRow::Options {
                        named: vec!["yes".into(), "no".into()],
                        more: 1,
                    },
                ),
            )
            .title(["Workspace"])
            .rail_group(RailGroup::new([RailRow::stop("1", "check", true)])),
        )
        // 29. TypedAnswer
        .with(
            TypedAnswer::new(
                Line::new().plain("Branch?"),
                TypedRow::new("> ").before("main"),
            )
            .hint("enter to accept"),
        )
        // 30. ChoiceList
        .with(ChoiceList::new(Choices::new([ChoiceRow::new("fast").said("default")])).filter("fa"))
        // 31. WordChoice
        .with(WordChoice::new(["text".into(), "html".into()]).chosen(1))
        // 32. Form
        .with(
            Form::new()
                .asked(Line::new().plain("Configure"))
                .row(FormRow::new(FormValue::Typed {
                    typed: TypedRow::new("> "),
                    placeholder: Some("default".into()),
                }))
                .focus(0)
                .foot(
                    FormFoot::new(Line::new().plain("steps")).stroke(FormStep::new(
                        "validate",
                        StatusMark::new(Mark::Done, "done"),
                    )),
                ),
        )
        // 33. Survey
        .with(Survey::new(Line::new().plain("enter save")).list(survey_list))
        // 34. Attention
        .with(
            Attention::command("apply fix?", "kndo fix -i")
                .of("auth.ts")
                .with_status(StatusMark::new(Mark::Caution, "review")),
        )
        // 35. Noted
        .with(Noted::new(Mark::Done, "saved config"))
        // 36. Next
        .with(Next::one("kndo fix --dry-run", "preview edits"))
        // 37. SameAtAShell
        .with(SameAtAShell::new(["cargo test".into()]))
        // 38. Legend
        .with(Legend::new().key("q", "quit"))
        // 39. KeyList
        .with(KeyList::with_legend(Legend::new().key("?", "help")).said("shortcuts"))
        // 40. Diagram
        .with(Diagram::chain(["alpha", "beta", "gamma"]).cyclic())
        // 41. Code (Css + start_line + word-diff)
        .with(
            Code::whole(
                "styles/app.css",
                Some("theme rule".into()),
                ".a { color: red; }",
            )
            .start_line(10)
            .against(Some(".a { color: blue; }")),
        )
        // 42. Feed
        .with(
            Feed::new()
                .before(2)
                .row(FeedRow::about("worker", Line::new().plain("finished")))
                .after(1),
        )
        // 43. Meter
        .with(
            Meter::new("120k tokens")
                .bars([1.0, 2.0, f64::NAN, f64::INFINITY])
                .timed("42 ms", "parse")
                .waiting("3s", "confirm"),
        )
        // 44. Wordmark
        .with(
            Wordmark::centered(["█▄▀", "█ █"], "surco")
                .version("0.1.0")
                .tagline("cross-surface design system"),
        )
        // 45. Horizon
        .with(Horizon::new(Tone::Faint))
        // 46. Element
        .with(Element::Text {
            line: Line::new().push(Tone::Done, "element ok"),
            wrap: true,
            align: Align::Center,
        });

    let html = Html::new().draw(&doc);
    assert_clean_html(&html);

    // Check key rendered structures & zero fact loss
    for needle in [
        r#"<nav class="toc""#,
        r#"<main class="doc">"#,
        r#"<aside class="decide""#,
        "acme/api",
        "75% resolved",
        "All critical checks passed",
        "workspace",
        "cargo test",
        "platform",
        "<code>main</code>",
        "cat build.log",
        "raw line A",
        "Touched paths",
        "removed LegacyClaims",
        "Release Notes",
        "Subheading",
        "Nested Section",
        "<details ",
        "hidden details",
        "<code>inline_code</code>",
        "Secondary note",
        "<h2>MD Title</h2>",
        "careful now",
        "import cycle",
        "safe fix",
        "3 more findings",
        "<code>dead-code</code>",
        r#"<pre class="wash">"#,
        "^^^^^^", // "日本語" = 6 cells
        "never called",
        "increases binary size",
        "cannot proceed<br>missing lock",
        "missing baseline",
        "1 failed",
        "composed line",
        "single row",
        "apply safe fix",
        "card embedded context",
        "tree-sitter 0 errors",
        "Workspace",
        "Branch?",
        "Detected presets",
        "validate (done)",
        "kndo fix -i",
        "saved config",
        "kndo fix --dry-run",
        "shortcuts",
        r#"<svg class="flow""#,
        r#"<span class="ln faint">10</span>"#,
        "<ins>",
        "<del>",
        "120k tokens",
        "2 above",
        "1 under",
        "cross-surface design system",
        "element ok",
    ] {
        assert!(html.contains(needle), "missing {needle:?} in {html}");
    }
}

#[test]
fn all_14_element_variants_and_component_render_cleanly() {
    struct SummaryCard;
    impl Component for SummaryCard {
        fn render(&self, _cx: &RenderContext) -> Element {
            panel(vstack([
                hstack([
                    badge(Tone::Done, "verified").mark(Mark::Done),
                    pill(Tone::NeedsYou, "review"),
                ])
                .gap(1),
                divider().label("metrics"),
                Element::Divider {
                    label: None,
                    tone: Tone::Faint,
                    vertical: true,
                },
                Element::Spacer { size: Some(1) },
                spacer_flex(),
                bar(3.0, 4.0).toned(Tone::Running).label("75%"),
                Element::Bar {
                    kind: BarKind::Fine {
                        value: f64::NAN,
                        scale: f64::INFINITY,
                        tone: Tone::Caution,
                    },
                    label: Some("nan-safe".into()),
                    cells: Some(10),
                },
                Element::Bar {
                    kind: BarKind::Segmented {
                        segments: vec![Segment::new(StatusMark::new(Mark::Done, "ok"), 3)],
                        gapped: true,
                    },
                    label: Some("seg".into()),
                    cells: None,
                },
                sparkline([1.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN])
                    .toned(Tone::Running)
                    .label("trend"),
                tree([TreeNode::new("root")
                    .annotation(Line::new().push(Tone::Muted, "2 children"))
                    .child(TreeNode::new("leaf"))]),
                grid(0, [text("g1"), text("g2")]),
                split(text("left"), text("right"))
                    .ratio(SplitRatio::Ratio(0, 0))
                    .rule(true),
                Element::Empty,
            ]))
            .title("Component Panel")
            .subtitle("sub")
            .style(PanelStyle::accent(Tone::NeedsYou))
        }
    }

    let cx = RenderContext::new(Html::new().look());
    let doc = SummaryCard.render_doc(&cx);
    // Also render raw Element directly so no variant is lowered away
    let raw_doc = Doc::new().with_element(SummaryCard.render(&cx));

    for rendered in [Html::new().body(&doc), Html::new().body(&raw_doc)] {
        assert_clean_html(&rendered);
        assert!(!rendered.contains("NaN"), "{rendered}");
        assert!(!rendered.contains("inf"), "{rendered}");
    }

    let raw_html = Html::new().body(&raw_doc);
    for expected in [
        "Component Panel",
        "verified",
        "review",
        "metrics",
        "el-vdivider",
        "el-spacer",
        "75.0%",
        "nan-safe",
        "el-tree",
        "el-grid",
        "el-split ruled",
        "border-accent",
    ] {
        assert!(
            raw_html.contains(expected),
            "missing {expected} in {raw_html}"
        );
    }
}

#[test]
fn screen_layout_renders_regions_tally_meter_and_overlay() {
    let screen = Screen::new(
        Region::new(Doc::new().with(Prose::new("main content")))
            .titled(["Findings", "List"])
            .edge("184 files"),
    )
    .trail(["repo", "src"])
    .tally(
        StatusMark::new(Mark::NeedsYou, "needs you").with_plural("need you"),
        2,
    )
    .about(Doc::new().with(Wordmark::new(["▀▄", "▄▀"], "surco").version("0.1.0")))
    .side(
        Side::left(Region::new(Doc::new().with(Prose::new("side list"))).titled(["Files"]))
            .focused(true),
    )
    .meter(Meter::new("12k").bars([1.0, 3.0]).timed("10 ms", "scan"))
    .attention(Attention::key("approve?", "y", "apply"))
    .legend(Legend::new().key("enter", "open"))
    .anywhere(Legend::new().key("q", "quit"))
    .overlay(
        Overlay::new("Help", Doc::new().with(Prose::new("press q to exit")))
            .legend(Legend::new().key("esc", "close")),
    );

    let html = Html::new().screen(&screen);
    assert_clean_html(&html);
    for needle in [
        r#"<div class="screen">"#,
        r#"<header class="place">"#,
        "2 need you",
        r#"<div class="about">"#,
        r#"<main class="regions">"#,
        r#"<section class="region side""#,
        r#"<section class="region main""#,
        r#"aria-current="true""#,
        r#"<div class="meter">"#,
        r#"<footer class="act">"#,
        r#"<span class="far">"#,
        r#"<dialog open aria-label="Help"><h2>Help</h2>"#,
    ] {
        assert!(html.contains(needle), "missing {needle} in {html}");
    }
}

#[test]
fn xss_injection_and_unsafe_urls_are_neutralized_across_surfaces() {
    let xss = "<script>alert(\"x'&y\")</script>";
    let doc = Doc::new()
        .with(Headline::new(Mark::Failed, xss, xss).edge(xss))
        .with(Title::named(
            Line::new()
                .link(Tone::Strong, "javascript:alert(1)", "bad-js")
                .plain(" ")
                .link(Tone::Plain, "JaVaScRiPt:alert(2)", "bad-case")
                .plain(" ")
                .link(Tone::Plain, "data:text/html,<script>1</script>", "bad-data")
                .plain(" ")
                .link(Tone::Plain, "vbscript:msgbox(1)", "bad-vbs")
                .plain(" ")
                .link(Tone::Plain, "//evil.example/x", "bad-proto-rel")
                .plain(" ")
                .path("local-file.rs", Path::new("/etc/passwd"))
                .plain(" ")
                .link(Tone::Plain, "https://example.com/?a=1&b=2", "good-https"),
        ))
        .with(Prose::new(xss))
        .with(Block::Markdown(format!("# {xss}\n\n> {xss}\n\n`{xss}`")))
        .with(Diagram::chain([xss, "ok"]))
        .with(Next::one(xss, xss));

    let html = Html::new().with_title(xss).draw(&doc);
    assert_clean_html(&html);
    assert!(!html.contains("<script>alert"), "{html}");
    assert!(!html.contains("javascript:"), "{html}");
    assert!(!html.contains("JaVaScRiPt:"), "{html}");
    assert!(!html.contains("vbscript:"), "{html}");
    assert!(!html.contains("data:text/html"), "{html}");
    assert!(!html.contains("href=\"file://"), "{html}");
    assert!(!html.contains("href=\"//evil"), "{html}");
    assert!(html.contains("bad-js"), "{html}");
    assert!(html.contains("local-file.rs"), "{html}");
    assert!(
        html.contains(r#"<a href="https://example.com/?a=1&amp;b=2">good-https</a>"#),
        "{html}"
    );
    assert_eq!(
        sanitize_url("https://ok.test/a"),
        Some("https://ok.test/a".into())
    );
    assert_eq!(sanitize_url("file:///etc/passwd"), None);
}

#[test]
fn svg_diagrams_cover_all_directions_and_edge_cases() {
    for dir in [
        Direction::Right,
        Direction::Left,
        Direction::Down,
        Direction::Up,
    ] {
        let mut chart = Flowchart::new(dir)
            .with_node(Node::new("a", "Input").with_shape(Shape::Box))
            .with_node(Node::new("b", "Valid?").with_shape(Shape::Decision))
            .with_node(Node::new("g", "Sub"))
            .with_node(Node::new("c", "Done").with_shape(Shape::Round))
            .with_group(Group::new(2, vec![3]))
            .with_link(Link::new(0, 1).with_label("check"))
            .with_link(Link::new(1, 3).with_stroke(Stroke::Thick))
            .with_link(
                Link::new(3, 0)
                    .with_stroke(Stroke::Dotted)
                    .with_label("loop"),
            );
        chart.add_link(Link::new(1, 0).with_stroke(Stroke::Open));
        let html = Html::new().body(&Doc::new().with(Diagram::from_flowchart(chart)));
        assert!(html.contains(r#"<svg class="flow""#), "{html}");
        assert!(html.contains("Valid?"), "{html}");
        assert!(html.contains("Sub"), "{html}");
        assert_clean_html(&html);
    }
}

#[test]
fn code_start_line_near_usize_max_saturates_without_panicking() {
    let code = Code::whole("a.rs", None, "fn a() {}\nfn b() {}\nfn c() {}").start_line(usize::MAX);
    let doc = Doc::new().with(code);
    let body = Html::new().body(&doc);
    assert_clean_html(&body);
    let max_str = usize::MAX.to_string();
    let max_gutter = format!(r#"<span class="ln faint">{max_str}</span>"#);
    assert_eq!(
        body.matches(&max_gutter).count(),
        3,
        "expected 3 saturating line numbers {max_str} in gutter: {body}"
    );
    assert!(
        body.contains(r#"<span class="kw">fn</span> <span class="fn">a</span>() {}"#),
        "{body}"
    );
    assert!(
        body.contains(r#"<span class="kw">fn</span> <span class="fn">c</span>() {}"#),
        "{body}"
    );

    let near_max = Code::whole("b.rs", None, "let x = 1;\nlet y = 2;").start_line(usize::MAX - 1);
    let near_body = Html::new().body(&Doc::new().with(near_max));
    assert_clean_html(&near_body);
    assert!(
        near_body.contains(&format!(
            r#"<span class="ln faint">{}</span>"#,
            usize::MAX - 1
        )),
        "{near_body}"
    );
    assert!(near_body.contains(&max_gutter), "{near_body}");
}

#[test]
fn empty_title_with_facts_after_headline_omits_empty_toc_entry() {
    let doc = Doc::new()
        .with(Headline::done("acme/web"))
        .with(Title::named(Line::new()).fact("2026-12-02"))
        .with(Title::named(Line::new().plain("   ")).fact("draft"))
        .with(Section::new(Line::new().plain("Overview")).with(Prose::new("body 1")))
        .with(Section::new(Line::new().plain("Details")).with(Prose::new("body 2")));
    let body = Html::new().body(&doc);
    assert_clean_html(&body);
    assert!(body.contains(r#"<nav class="toc""#), "{body}");
    assert!(body.contains("2026-12-02"), "{body}");
    assert!(body.contains("draft"), "{body}");
    assert!(!body.contains("></a>"), "empty TOC anchor emitted: {body}");
    assert!(
        body.contains(r#"<h2 class="title"> <span class="fact">2026-12-02</span></h2>"#),
        "{body}"
    );
}

#[test]
fn table_cells_render_added_removed_tones_and_avoid_nested_code() {
    use surco_core::components::Cell;

    let mut cmd_around = Cell::around("run ", "kndo check", " now");
    cmd_around.tone = Tone::Command;
    let table = Table::new(vec![
        Column::new("a", Holds::Words),
        Column::new("b", Holds::Id),
    ])
    .row(Row::new(vec![
        Cell::toned(Tone::Added, "+added<script>"),
        Cell::toned(Tone::Removed, "-removed"),
    ]))
    .row(Row::new(vec![
        Cell::toned(Tone::Command, "run `kndo check` now"),
        cmd_around,
    ]))
    .row(Row::new(vec![
        Cell::plain("plain"),
        Cell::around("pkg ", "cli-global", " target"),
    ]));

    let html = Html::new().body(&Doc::new().with(table));
    assert_clean_html(&html);
    assert!(html.contains("<ins>+added&lt;script&gt;</ins>"), "{html}");
    assert!(html.contains("<del>-removed</del>"), "{html}");
    assert!(
        html.contains(r#"<td class="id"><code class="command">run kndo check now</code></td>"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<td class="id">pkg <code>cli-global</code> target</td>"#),
        "{html}"
    );
    assert!(
        !html.contains("<code class=\"command\"><code") && !html.contains("<code><code"),
        "nested <code> tags emitted: {html}"
    );
}
