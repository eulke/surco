use std::collections::BTreeMap;
use std::path::Path;

use surco_core::components::{
    Attention, Card, CardBody, Check, Checklist, ChoiceList, ChoiceRow, Choices, Code, Column,
    Concern, Decision, DecisionOption, Desk, DeskFoot, Diffstat, Evidence, Feed, FeedRow, Fields,
    FileRow, FindingList, FindingRow, Fix, Fold, FootRow, Form, FormFoot, FormRow, FormStep,
    FormValue, Found, Gist, Headline, Holds, Horizon, KeyList, Labelled, Legend, Marked, Meter,
    MoreFiles, Next, Note, Noted, Overlay, Pane, PathNote, Paths, Place, Problem, Prose, RailGroup,
    RailRow, Refusal, Region, RoundRow, Row, Said, SameAtAShell, Screen, Section, Segment,
    SegmentBar, Severity, Side, StatusMark, Survey, SurveyList, SurveyRow, SurveyValue, Table,
    Tally, Title, TypedAnswer, TypedRow, Whole, WordChoice, Wordmark,
};
use surco_core::{
    Align, BarKind, Block, Component, Diagram, Doc, Element, Glyphs, Line, Mark, Motion, Paint,
    PanelBorder, PanelStyle, RenderContext, SplitRatio, Surface, Tone, TreeNode, Width, badge, bar,
    divider, element::text, grid, hstack, panel, pill, spacer_flex, sparkline, split, tree, vstack,
};
use surco_markdown::{Description, Leaves, Markdown};

fn assert_zero_ansi(rendered: &str) {
    assert!(
        !rendered.contains('\x1b'),
        "markdown output must never contain ANSI escape sequences: {rendered:?}"
    );
    assert!(
        !rendered.contains('\r'),
        "markdown output must never contain raw carriage returns: {rendered:?}"
    );
}

#[test]
fn markdown_and_description_look_contracts_match_medium() {
    let md_look = Markdown.look();
    assert_eq!(md_look.glyphs, Glyphs::Unicode);
    assert_eq!(md_look.paint, Paint::Plain);
    assert_eq!(md_look.width, Width::of(None, None));
    assert_eq!(md_look.motion, Motion::Still);

    let desc = Description::new(Leaves::CodeLines);
    assert_eq!(desc.look(), md_look);
}

#[test]
fn all_46_block_variants_render_cleanly_without_ansi_or_fact_loss() {
    let mut commands = BTreeMap::new();
    commands.insert("apply".to_string(), "kndo fix --yes".to_string());

    let survey_list = SurveyList::new("Detected").row(SurveyRow::new(
        Mark::Done,
        "rust",
        SurveyValue::Found("edition 2024".to_string()),
    ));

    let doc = Doc::new()
        // 1. Headline (with empty said + fact + edge)
        .with(Headline::done("acme/api").fact("14 files").edge("v0.1.0"))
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
        // 6. Table
        .with(Table {
            columns: vec![
                Column::new("symbol", Holds::Id),
                Column::new("count", Holds::Figure),
            ],
            rows: vec![Row::marked(
                Mark::Done,
                vec![
                    surco_core::components::Cell::around("fn ", "main", "()"),
                    surco_core::components::Cell::plain("42"),
                ],
            )],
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
        // 10. Diffstat (with FileRow::note)
        .with(
            Diffstat::new()
                .file(FileRow::new("src/auth.rs", 12, 4).with_note("removed LegacyClaims"))
                .more(MoreFiles::new(2, 10, 5)),
        )
        // 11. Title (preserving link span)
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
        .with(Block::Markdown("```rust\nlet unclosed = 1;".to_string()))
        // 18. Marked
        .with(Marked::new(Mark::Caution, ["careful now".to_string()]))
        // 19. Findings (with note and more)
        .with(
            FindingList::new(vec![
                FindingRow::new(Mark::Failed, "error", "import cycle")
                    .badged(Mark::Done, "safe fix")
                    .answered("extracted interface"),
            ])
            .pointing_at(0)
            .more("3 more findings"),
        )
        // 20. Problem (with code, Place::note, so, fix, help)
        .with(
            Problem::tagged(Severity::Error, "dead-code", "unused helper")
                .at(Place::new("src/util.rs", 10, 4)
                    .with_source("fn helper() {}", 6)
                    .with_note("never called"))
                .so("increases binary size")
                .fix(Fix::said("delete function").with_paste(["// removed".to_string()]))
                .help_item("run `kndo fix`"),
        )
        // 21. Refusal (with \r\n)
        .with(Refusal::new("cannot proceed\r\nmissing lock").detail("checked Cargo.lock"))
        // 22. Concern
        .with(Concern::new(
            "unpinned tool",
            "builds may vary",
            Fix::said("pin version"),
        ))
        // 23. Checklist
        .with(Checklist {
            checks: vec![
                Check::new(Found::Holds, "fmt", "clean"),
                Check::new(Found::Problem, "lint", "1 warning").so("CI fails"),
            ],
            ..Checklist::default()
        })
        // 24. Lines
        .with(Block::Lines(vec![
            Line::new().path("README.md", Path::new("/repo/README.md")),
        ]))
        // 25. Rows
        .with(Block::Rows(vec![Line::new().plain("selectable row")]))
        // 26. Decision
        .with(
            Decision::here(commands)
                .option(
                    DecisionOption::new("apply")
                        .label("Apply edits")
                        .tradeoff("modifies 1 file"),
                )
                .otherwise("kndo baseline", "record baseline"),
        )
        // 27. Card (with embedded block, badge, and RoundState)
        .with(
            Card::new(
                "Review round",
                CardBody::Round(vec![
                    RoundRow::answered("Target", "crates/app"),
                    RoundRow::typing("Tag", TypedRow::new("> ").before("v0.1.0")).note("semver"),
                    RoundRow::ahead("Confirm"),
                ]),
            )
            .with_block(Prose::new("card embedded prose"))
            .verified("tree-sitter: 0 errors")
            .legend(Legend::new().key("enter", "submit")),
        )
        // 28. Desk
        .with(Block::Desk(Box::new(
            Desk::new(
                Pane::new("Main Pane", Doc::new().with(Prose::new("pane body"))).place("1 of 2"),
                DeskFoot::new(
                    "Choose action",
                    FootRow::Options {
                        named: vec!["next".to_string()],
                        more: 0,
                    },
                )
                .legend(Legend::new().key("q", "quit")),
            )
            .title(["Workspace", "Review"])
            .edge("ready")
            .gist("inspect changes")
            .asked("review diff")
            .rail_group(
                RailGroup::new([
                    RailRow::stop("1", "auth.rs", true),
                    RailRow::tally("warnings", 2, Some('w')),
                    RailRow::weighs("low risk"),
                ])
                .title("Files"),
            ),
        )))
        // 29. TypedAnswer
        .with(
            TypedAnswer::new(Line::new().plain("Branch name?"), TypedRow::new("> "))
                .placeholder("main")
                .hint("press enter"),
        )
        // 30. ChoiceList
        .with(
            ChoiceList::new(Choices::new([ChoiceRow::new("alpha").said("first")]))
                .filter("alp")
                .legend(Legend::new().arrows("move")),
        )
        // 31. WordChoice
        .with(WordChoice::new(["text".to_string(), "markdown".to_string()]).chosen(1))
        // 32. Form (with FormStep)
        .with(
            Form::new()
                .asked(Line::new().plain("Configure"))
                .row(FormRow::new(FormValue::Typed {
                    typed: TypedRow::new("> ").before("src"),
                    placeholder: None,
                }))
                .foot(
                    FormFoot::new(Line::new().plain("Pipeline"))
                        .stroke(FormStep::new("parse", StatusMark::new(Mark::Done, "done")))
                        .said(Line::new().plain("ready")),
                ),
        )
        // 33. Survey
        .with(Survey::new(Line::new().plain("Proceed")).list(survey_list))
        // 34. Attention (with custom StatusMark)
        .with(
            Attention::key("Approve patch", "y", "apply")
                .of("src/lib.rs")
                .with_status(StatusMark::new(Mark::Caution, "review")),
        )
        // 35. Noted
        .with(Noted::new(Mark::Done, "Applied 2 edits."))
        // 36. Next
        .with(Next::one("cargo test", "verify suite"))
        // 37. SameAtAShell
        .with(SameAtAShell::new(["cargo check".to_string()]))
        // 38. Legend
        .with(Legend::new().key("?", "help"))
        // 39. KeyList
        .with(KeyList::new().said("Navigation").arrows("scroll"))
        // 40. Diagram
        .with(Diagram::linked(&["cli", "core"], &[(0, 1)]))
        // 41. Code (Css + start_line)
        .with(
            Code::whole(
                "styles/app.css",
                Some("theme tokens".to_string()),
                ".btn { color: red; }",
            )
            .start_line(14),
        )
        // 42. Feed
        .with(
            Feed::new()
                .before(2)
                .row(FeedRow::about("parser", Line::new().plain("18 files")))
                .after(1),
        )
        // 43. Meter
        .with(
            Meter::new("128 files")
                .bars([1.0, 3.0, 2.0])
                .timed("45 ms", "parse")
                .waiting("2s", "review"),
        )
        // 44. Wordmark (with metadata)
        .with(
            Wordmark::new(["█▀", "▄█"], "surco")
                .version("0.1.0")
                .tagline("cross-surface design system"),
        )
        // 45. Horizon (decorative -> empty)
        .with(Horizon::new(Tone::Faint))
        // 46. Element
        .with_element(badge(Tone::Done, "element-badge").mark(Mark::Done));

    assert_eq!(doc.len(), 46);
    let rendered = Markdown.draw(&doc);
    assert_zero_ansi(&rendered);

    // Spot-check evolved fields across all 46 blocks:
    assert!(rendered.contains("# ✓ acme/api · 14 files · v0.1.0\n"));
    assert!(rendered.contains("75% resolved"));
    assert!(rendered.contains("removed LegacyClaims"));
    assert!(rendered.contains("[**Release Notes**](https://example.com)"));
    assert!(rendered.contains("[README.md](file:///repo/README.md)"));
    assert!(rendered.contains("`dead-code`"));
    assert!(rendered.contains("never called"));
    assert!(rendered.contains("- so: increases binary size"));
    assert!(rendered.contains("- fix: delete function"));
    assert!(rendered.contains("cannot proceed  \nmissing lock"));
    assert!(rendered.contains("✓ **syntax verified** (tree-sitter: 0 errors)"));
    assert!(rendered.contains("card embedded prose"));
    assert!(rendered.contains("✓ parse done"));
    assert!(rendered.contains("review: Approve patch"));
    assert!(rendered.contains("```css"));
    assert!(rendered.contains("_1 line · from line 14_"));
    assert!(rendered.contains("2 above"));
    assert!(rendered.contains("1 under"));
    assert!(rendered.contains("**surco** `0.1.0`  \n_cross-surface design system_"));
    assert!(!rendered.contains("█▀"));
    assert!(rendered.contains("✓ element-badge"));
    assert!(rendered.contains("safe fix"));
    assert!(rendered.contains("… 3 more findings"));
}

#[test]
fn all_14_element_variants_and_component_render_as_native_gfm() {
    struct SummaryCard;
    impl Component for SummaryCard {
        fn render(&self, _cx: &RenderContext) -> Element {
            vstack([
                Element::Empty,
                spacer_flex(),
                divider(),
                divider().label("Overview"),
                Element::Divider {
                    label: None,
                    tone: Tone::Faint,
                    vertical: true,
                },
                hstack([
                    badge(Tone::Done, "clean").mark(Mark::Done),
                    pill(Tone::Running, "v0.1.0"),
                ]),
                bar(0.5, 1.0).toned(Tone::Done).label("half"),
                Element::Bar {
                    kind: BarKind::Segmented {
                        segments: vec![Segment::new(StatusMark::new(Mark::Done, "ok"), 3)],
                        gapped: false,
                    },
                    label: Some("seg".to_string()),
                    cells: None,
                },
                sparkline([1.0, 2.0, 4.0])
                    .toned(Tone::Running)
                    .label("trend"),
                tree([TreeNode::new("root")
                    .badge(Tone::Muted, "(2)")
                    .child(TreeNode::new("leaf"))]),
                grid(2, [text("c1"), text("c2"), text("c3"), text("c4")]),
                split(text("left pane"), text("right pane")).ratio(SplitRatio::half()),
                panel(text("inside\r\npanel"))
                    .title("Panel Title")
                    .subtitle("sub")
                    .style(PanelStyle::accent(Tone::NeedsYou).with_border(PanelBorder::AccentEdge)),
            ])
        }
    }

    let cx = RenderContext::new(Markdown.look());
    let doc = Doc::new().with_element(SummaryCard.render(&cx));
    let rendered = Markdown.draw(&doc);
    assert_zero_ansi(&rendered);

    // Native GFM: no terminal box-drawing corners or fixed-width padding
    assert!(!rendered.contains('╭'));
    assert!(!rendered.contains('╰'));
    assert!(!rendered.contains('│'));
    assert!(rendered.contains("---\n"));
    assert!(rendered.contains("--- **Overview** ---"));
    assert!(rendered.contains("✓ clean **v0.1.0**"));
    assert!(rendered.contains("half"));
    assert!(rendered.contains("✓ ok (100%) · seg"));
    assert!(rendered.contains("trend"));
    assert!(rendered.contains("- root (2)\n  - leaf"));
    assert!(rendered.contains("c1 · c2\n\nc3 · c4"));
    assert!(rendered.contains("left pane\n\nright pane"));
    assert!(rendered.contains("> **Panel Title**\n>\n> _sub_\n>\n> inside  \n> panel"));

    // Lowered Component::render_doc also renders cleanly with zero ANSI escapes
    let lowered_rendered = Markdown.draw(&SummaryCard.render_doc(&cx));
    assert_zero_ansi(&lowered_rendered);
    assert!(lowered_rendered.contains("Panel Title"));
}

#[test]
fn screen_rendering_handles_trail_tally_regions_meter_noted_and_overlay() {
    let screen = Screen::new(
        Region::new(Doc::new().with(Prose::new("Main body")))
            .titled(["Findings"])
            .edge("3 open"),
    )
    .trail(["workspace", "crate"])
    .tally(
        StatusMark::new(Mark::Caution, "warning").with_plural("warnings"),
        3,
    )
    .about(Doc::new().with(Gist::new("About summary")))
    .side(Side::left(
        Region::new(Doc::new().with(Prose::new("Side body"))).titled(["Modules"]),
    ))
    .meter(Meter::new("10 files").timed("12 ms", "parse"))
    .noted(Noted::new(Mark::Done, "Saved."))
    .legend(Legend::new().key("enter", "open"))
    .anywhere(Legend::new().key("q", "quit"))
    .overlay(
        Overlay::new("", Doc::new().with(Prose::new("Overlay content")))
            .legend(Legend::new().key("esc", "close")),
    )
    .title("Host Window Title");

    let rendered = Markdown.screen(&screen);
    assert_zero_ansi(&rendered);

    assert!(rendered.contains("**workspace** › crate · ▲ 3 warnings"));
    assert!(rendered.contains("About summary."));
    assert!(rendered.contains("## Modules\n\nSide body"));
    assert!(rendered.contains("## Findings · 3 open\n\nMain body"));
    assert!(rendered.contains("10 files · 12 ms parse"));
    assert!(rendered.contains("✓ Saved."));
    assert!(rendered.contains("`enter` open · `q` quit"));
    assert!(rendered.contains("Overlay content"));
    assert!(rendered.contains("`esc` close"));
    // Screen::title is host-window-only and omitted in Markdown:
    assert!(!rendered.contains("Host Window Title"));
    // Empty overlay title must not emit a dangling `## ` heading:
    assert!(!rendered.contains("## \n"));

    let empty_tally_screen =
        Screen::new(Region::new(Doc::new())).with_tally(Tally::Counted(vec![]));
    assert_eq!(Markdown.screen(&empty_tally_screen), "nothing needs you\n");

    let desc_screen = Description::new(Leaves::Folds).screen(&screen);
    assert_zero_ansi(&desc_screen);
    assert!(desc_screen.contains("## Findings · 3 open"));
}

#[test]
fn edge_cases_empty_doc_ragged_table_links_and_decorative_wordmark() {
    // Empty doc & all-invisible doc return ""
    assert_eq!(Markdown.draw(&Doc::new()), "");
    assert_eq!(
        Markdown.draw(
            &Doc::new()
                .with(Horizon::new(Tone::Faint))
                .with(Wordmark::new(["██", "██"], "surco"))
                .with(Note::new("   "))
                .with(Diagram::of(""))
        ),
        ""
    );

    // Table with 0 columns returns ""
    assert_eq!(Markdown.draw(&Doc::new().with(Table::new(vec![]))), "");

    // Ragged table pads missing cells cleanly
    let ragged = Table {
        columns: vec![
            Column::new("a", Holds::Words),
            Column::new("b", Holds::Words),
            Column::new("c", Holds::Words),
        ],
        rows: vec![Row::marked(
            Mark::Done,
            vec![surco_core::components::Cell::plain("only-one")],
        )],
    };
    assert_eq!(
        Markdown.draw(&Doc::new().with(ragged)),
        "| a | b | c |\n|---|---|---|\n| ✓ only-one |  |  |\n"
    );

    // Link escaping and control-character rejection
    let links_doc = Doc::new().with(Block::Lines(vec![
        Line::new()
            .link(Tone::Plain, "https://example.com/a(b) c", "see [docs]")
            .plain(" and ")
            .link(Tone::Plain, "https://bad\nurl", "safe text"),
    ]));
    assert_eq!(
        Markdown.draw(&links_doc),
        "[see \\[docs\\]](https://example.com/a\\(b\\)%20c) and safe text\n"
    );

    // Code with HTML language and no start_line
    let html = Code::whole("index.html", None, "<div>hi</div>");
    let html_md = Markdown.draw(&Doc::new().with(html));
    assert!(html_md.contains("```html\n<div>hi</div>\n```"));

    // Align enum exercised in Element::Text
    let aligned = Element::Text {
        line: Line::new().plain("centered"),
        wrap: false,
        align: Align::Center,
    };
    assert_eq!(
        Markdown.draw(&Doc::new().with_element(aligned)),
        "centered\n"
    );
}

#[test]
fn crlf_and_bare_cr_are_normalized_across_all_markdown_input_surfaces() {
    let doc = Doc::new()
        .with(Block::Markdown("```rust\r\nlet a = 1;\r\n```".to_string()))
        .with(Block::Markdown("```\rlet b = 2;\r```".to_string()))
        .with(Evidence::new(vec![
            "ev1\r\nev2".to_string(),
            "ev3\rev4".to_string(),
        ]))
        .with(
            Problem::new(Severity::Error, "err\r\nmsg")
                .at(Place::new("a.rs", 1, 1)
                    .with_source("x\r\ny\rz", 1)
                    .with_note("n1\r\nn2"))
                .fix(Fix::said("fix\r\nsaid").with_paste(["a\r\nb\rc".to_string()])),
        )
        .with(Concern::new(
            "c\r\n1",
            "so\r\n2",
            Fix::said("f\r\n3").with_paste(["p1\r\np2\rp3".to_string()]),
        ))
        .with(Checklist {
            checks: vec![Check {
                details: vec!["d1\r\nd2\rd3".to_string()],
                ..Check::new(Found::Problem, "chk", "bad")
                    .fix(Fix::said("fx").with_paste(["k1\rk2".to_string()]))
            }],
            ..Checklist::default()
        })
        .with(Fold::new(
            Section::new(
                Line::new()
                    .plain("f1\r\nf2\rf3 ")
                    .push(Tone::Strong, "s1\rs2")
                    .push(Tone::Command, "c1\r\nc2"),
            )
            .with(Prose::new("inner\r\nbody\rline")),
        ))
        .with(Diagram::of("graph TD;\r\nA-->B;\rB-->C;"))
        .with(Code::whole("a.rs", None, "let x = 1;\r\nlet y = 2;\r"))
        .with_element(text("t1\r\nt2\rt3"));

    let rendered = Markdown.draw(&doc);
    assert_zero_ansi(&rendered);
    assert!(rendered.contains("```rust\nlet a = 1;\n```"));
    assert!(rendered.contains("```\nev1\nev2\nev3\nev4\n```"));
    assert!(rendered.contains("<summary>f1\nf2\nf3 <b>s1\ns2</b><code>c1\nc2</code></summary>"));
    assert!(rendered.contains("  ```\n  a\n  b\n  c\n  ```"));
    assert!(rendered.contains("    ```\n    p1\n    p2\n    p3\n    ```"));
}

#[test]
fn table_id_pipe_escaping_and_link_label_code_spans_preserve_gfm() {
    let table = Table {
        columns: vec![
            Column::new("id_a", Holds::Id),
            Column::new("id_b", Holds::Id),
            Column::new("id_c", Holds::Id),
        ],
        rows: vec![Row {
            mark: None,
            cells: vec![
                surco_core::components::Cell::plain(r"id\|end"),
                surco_core::components::Cell::plain(r"k\\|v"),
                surco_core::components::Cell::around("pre|", r"id\|end", "|post"),
            ],
        }],
    };
    let table_md = Markdown.draw(&Doc::new().with(table));
    assert!(
        table_md.contains(r"| `id\\\|end` | `k\\\\\|v` | pre\| `id\\\|end` \|post |"),
        "{table_md}"
    );
    // Count unescaped '|' per row: each row in a 3-column table has exactly 4 unescaped pipes.
    for row in table_md.lines() {
        let mut unescaped = 0usize;
        let mut backslashes = 0usize;
        for ch in row.chars() {
            match ch {
                '\\' => backslashes += 1,
                '|' => {
                    if backslashes.is_multiple_of(2) {
                        unescaped += 1;
                    }
                    backslashes = 0;
                }
                _ => backslashes = 0,
            }
        }
        assert_eq!(unescaped, 4, "row split GFM columns: {row}");
    }

    let links_doc = Doc::new().with(Block::Lines(vec![
        Line::new().link(Tone::Plain, "https://ex.com/code", "call `foo[0]` now"),
        Line::new().link(Tone::Plain, "https://ex.com/mix", "call `foo[0]` and [bar]"),
        Line::new().link(Tone::Plain, "https://ex.com/open", "unclosed `foo[0]"),
        Line::new().link(Tone::Strong, "https://ex.com/strong", "see `a[0]` [b]"),
    ]));
    let links_md = Markdown.draw(&links_doc);
    assert_eq!(
        links_md,
        concat!(
            "[call `foo[0]` now](https://ex.com/code)  \n",
            "[call `foo[0]` and \\[bar\\]](https://ex.com/mix)  \n",
            "[unclosed \\`foo\\[0\\]](https://ex.com/open)  \n",
            "[**see `a[0]` \\[b\\]**](https://ex.com/strong)\n",
        )
    );
}

#[test]
fn empty_and_whitespace_titles_never_emit_malformed_headings_or_thematic_breaks() {
    let doc = Doc::new()
        .with(Section::new(Line::new()))
        .with(Section::new(Line::new().plain("   ")).with(Prose::new("body under blank")));
    let md = Markdown.draw(&doc);
    assert!(!md.contains("## \n") && !md.contains("##   "), "{md}");
    assert_eq!(md, "body under blank\n");

    let screen = Screen::new(Region::new(Doc::new().with(Prose::new("Main"))).titled(["   "]))
        .side(Side::left(
            Region::new(Doc::new().with(Prose::new("Side"))).titled(["", "  "]),
        ));
    let screen_md = Markdown.screen(&screen);
    assert!(!screen_md.contains("## "), "{screen_md}");
    assert_eq!(screen_md, "Side\n\nMain\n");

    let desc_empty = Description::new(Leaves::Nothing).draw(&Doc::new().with(Headline::done("")));
    assert!(!desc_empty.contains("****"), "{desc_empty}");
    assert_eq!(desc_empty, "✓\n");

    let desc_fact = Description::new(Leaves::Nothing)
        .draw(&Doc::new().with(Headline::done("   ").fact("2 checks")));
    assert!(!desc_fact.contains("****"), "{desc_fact}");
    assert_eq!(desc_fact, "✓ 2 checks\n");
}

#[test]
fn tree_multiline_sparkline_infinity_weighted_segment_bar_and_cjk_fault_width() {
    // 1. Element::Tree multiline indentation
    let tree_el = tree([TreeNode::new("L4\nsecond line")
        .badge(Tone::Muted, "(tag)")
        .child(TreeNode::new("child\nline 2"))]);
    assert_eq!(
        Markdown.draw(&Doc::new().with_element(tree_el)),
        "- L4\n  second line (tag)\n  - child\n    line 2\n"
    );

    // 2. Element::Sparkline non-finite f64 handling
    let sp_inf = Markdown.draw(&Doc::new().with_element(sparkline([1.0, f64::INFINITY])));
    assert_eq!(sp_inf, "`▁█`\n");
    let sp_both =
        Markdown.draw(&Doc::new().with_element(sparkline([f64::NEG_INFINITY, 1.0, f64::INFINITY])));
    assert!(
        sp_both.starts_with("`▁") && sp_both.ends_with("█`\n"),
        "{sp_both}"
    );
    assert!(!sp_both.contains("▁▁"), "{sp_both}");
    let sp_all_inf =
        Markdown.draw(&Doc::new().with_element(sparkline([f64::INFINITY, f64::INFINITY])));
    assert_eq!(sp_all_inf, "`██`\n");
    let meter_inf = Markdown.draw(&Doc::new().with(Meter::new("m").bars([1.0, f64::INFINITY])));
    assert_eq!(meter_inf, "m ▁█\n");

    // 3. SegmentBar::weighted preserves proportional weights; discrete steps omit weights
    let weighted = SegmentBar::weighted([
        Segment::new(StatusMark::new(Mark::Done, "pass"), 90),
        Segment::new(StatusMark::new(Mark::Failed, "fail"), 10),
    ]);
    assert_eq!(
        Markdown.draw(&Doc::new().with(weighted)),
        "✓ pass (90%) · ✗ fail (10%)\n"
    );
    let steps = SegmentBar::new([
        StatusMark::new(Mark::Done, "build"),
        StatusMark::new(Mark::Running, "test"),
    ]);
    assert_eq!(Markdown.draw(&Doc::new().with(steps)), "✓ build · ● test\n");

    // 4. Problem::Place CJK fault underline matches display cell width
    let cjk_fault = Problem::error(
        "wide identifier",
        Some(Place::new("src/cjk.rs", 7, 5).with_source("let 日本語 = 1;", 3)),
    );
    let cjk_md = Markdown.draw(&Doc::new().with(cjk_fault));
    assert!(
        cjk_md.contains("7 │ let 日本語 = 1;\n  │     ^^^^^^"),
        "{cjk_md}"
    );

    let cjk_prefix = Problem::error(
        "after wide",
        Some(Place::new("src/cjk.rs", 8, 11).with_source("let 日本語 = bad;", 3)),
    );
    let prefix_md = Markdown.draw(&Doc::new().with(cjk_prefix));
    assert!(
        prefix_md.contains("8 │ let 日本語 = bad;\n  │              ^^^"),
        "{prefix_md}"
    );
}

#[test]
fn link_sanitization_rejects_unsafe_schemes_and_hardens_labels_and_strong_spans() {
    for bad in [
        "javascript:alert(1)",
        "JAVASCRIPT:alert(1)",
        "  JaVaScRiPt:alert(2) ",
        "data:text/html,<script>alert(1)</script>",
        "vbscript:msgbox(1)",
        "about:blank",
        "//evil.example/path",
        "https:///missing-host",
        "http://",
        "file://",
        "mailto:",
        "relative/path.html",
        "https://example.com/?a=\"onclick=\"alert(1)",
        "https://example.com/?a='x'",
        "https://example.com/<tag>",
        "https://example.com/`code`",
        "https://example.com/a\\b",
        "https://example.com/\tbad",
    ] {
        let md = Markdown.draw(&Doc::new().with(Block::Lines(vec![Line::new().link(
            Tone::Plain,
            bad,
            "click [here]",
        )])));
        assert_eq!(
            md, "click [here]\n",
            "unsafe target {bad:?} leaked into markdown: {md:?}"
        );
        assert!(
            !md.to_ascii_lowercase().contains("javascript:")
                && !md.to_ascii_lowercase().contains("vbscript:")
                && !md.to_ascii_lowercase().contains("data:"),
            "unexpected scheme in {md:?}"
        );
    }

    for (safe, expected_dest) in [
        ("https://example.com/ok", "https://example.com/ok"),
        ("HTTPS://example.com/ok", "HTTPS://example.com/ok"),
        ("http://localhost:8080/p", "http://localhost:8080/p"),
        ("mailto:dev@example.com", "mailto:dev@example.com"),
        ("file:///repo/src/lib.rs", "file:///repo/src/lib.rs"),
        ("#section-1", "#section-1"),
        ("/docs/guide", "/docs/guide"),
        ("./local.md", "./local.md"),
        ("../parent.md", "../parent.md"),
    ] {
        let md = Markdown.draw(&Doc::new().with(Block::Lines(vec![Line::new().link(
            Tone::Plain,
            safe,
            "open",
        )])));
        assert_eq!(md, format!("[open]({expected_dest})\n"));
    }

    // Blank lines / carriage returns inside link labels collapse so the link cannot split paragraphs.
    let multiline_links = Doc::new().with(Block::Lines(vec![
        Line::new().link(Tone::Plain, "https://example.com", "line1\n\nline2"),
        Line::new().link(Tone::Strong, "https://example.com", "bold1\r\n\r\nbold2"),
        Line::new().link(Tone::Command, "https://example.com", "cmd1\n\ncmd2"),
    ]));
    assert_eq!(
        Markdown.draw(&multiline_links),
        concat!(
            "[line1 line2](https://example.com)  \n",
            "[**bold1 bold2**](https://example.com)  \n",
            "[`cmd1 cmd2`](https://example.com)\n",
        )
    );

    // Raw `**` inside Tone::Strong is escaped outside backtick code spans so emphasis never breaks out.
    let strong_doc = Doc::new().with(Block::Lines(vec![
        Line::new().push(Tone::Strong, "**a**b**"),
        Line::new().link(Tone::Strong, "https://example.com", "**a**b**"),
        Line::new().push(Tone::Strong, "**a** `x**y` **b**"),
    ]));
    assert_eq!(
        Markdown.draw(&strong_doc),
        concat!(
            "**\\*\\*a\\*\\*b\\*\\***  \n",
            "[**\\*\\*a\\*\\*b\\*\\***](https://example.com)  \n",
            "**\\*\\*a\\*\\* `x**y` \\*\\*b\\*\\***\n",
        )
    );
}

#[test]
fn ansi_escapes_and_control_characters_are_stripped_across_plain_literal_and_code_spans() {
    let osc8 = "\x1b]8;;javascript:alert(1)\x07click\x1b]8;;\x07";
    let sgr = "\x1b[31mred\x1b[0m";
    let c1 = "\u{9b}31mcsi\u{9c}\x00\x7f";

    let doc = Doc::new()
        .with(Prose::new(format!("{osc8} {sgr} {c1}")))
        .with(
            Fields::new()
                .push_literal("lit", format!("{osc8} {sgr}"))
                .push_command("cmd", format!("{osc8} {sgr}")),
        )
        .with(Block::Lines(vec![
            Line::new()
                .plain(osc8)
                .plain(" ")
                .push(Tone::Strong, sgr)
                .plain(" ")
                .push(Tone::Command, sgr),
        ]))
        .with(Fold::new(
            Section::new(Line::new().plain(osc8).push(Tone::Command, sgr))
                .with(Prose::new("inside")),
        ))
        .with(Code::whole(
            "src/esc.ts",
            None,
            &format!("const s = \"{sgr}\";"),
        ));

    let rendered = Markdown.draw(&doc);
    assert_zero_ansi(&rendered);
    assert!(
        !rendered
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\t')),
        "unexpected control char in markdown: {rendered:?}"
    );
    assert!(rendered.contains("click"), "{rendered}");
    assert!(rendered.contains("red"), "{rendered}");
    assert!(rendered.contains("`[31mred[0m`"), "{rendered}");
    assert!(rendered.contains("const s = \"[31mred[0m\";"), "{rendered}");
}
