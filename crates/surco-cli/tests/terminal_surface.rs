use std::collections::BTreeMap;
use std::path::PathBuf;

use surco_cli::{
    BoxSize, Glyphs, Ground, Layer, Look, Motion, Paint, Placed, Surface, Terminal, Theme, Tone,
    Width, strip_sgr,
};
use surco_core::components::{
    Attention, Card, Cell, Check, Checklist, ChoiceList, ChoiceRow, Choices, Code, Column, Concern,
    Decision, DecisionOption, Desk, DeskFoot, Diagram, Diffstat, Evidence, Feed, FeedRow, Fields,
    FileRow, FindingList, FindingRow, Fix, Fold, FootRow, Form, FormFoot, FormRow, FormStep,
    FormValue, Found, Gist, Headline, Holds, Horizon, KeyList, Labelled, Lead, Legend, Marked,
    Meter, MoreFiles, Next, Note, Noted, Overlay, Pane, PathNote, Paths, Place, Problem, Prose,
    RailGroup, RailRow, Refusal, Region, RoundRow, Row, Said, SameAtAShell, Screen, Section,
    Segment, SegmentBar, Severity, StatusMark, Survey, SurveyList, SurveyRow, SurveyValue, Table,
    Title, TypedAnswer, TypedInPlace, TypedRow, Whole, WordChoice, Wordmark,
};
use surco_core::element::{
    TreeNode, badge, bar, divider, grid, hstack, panel, pill, sparkline, split, tree, vstack,
};
use surco_core::glyphs::{InAscii, Mark};
use surco_core::width::cell_width;
use surco_core::{Block, Doc, Fill, Line, Rgb};

fn all_46_blocks_doc() -> Doc {
    let desk = Desk::new(
        Pane::new("diff", Doc::new().with(Prose::new("proposed edit — safe")))
            .edge("1 of 2")
            .place("src/lib.rs"),
        DeskFoot::new(
            "Apply?",
            FootRow::Options {
                named: vec!["apply".into(), "skip".into()],
                more: 1,
            },
        )
        .legend(Legend::new().key("enter", "confirm")),
    )
    .title(["kndo", "fix"])
    .edge("safe")
    .gist("Review safe edits")
    .asked("remove unused helper")
    .rail_group(
        RailGroup::new([
            RailRow::stop("1", "unused", true),
            RailRow::tally("warnings", 2, Some('w')),
            RailRow::weighs("no external callers"),
        ])
        .title("findings"),
    );

    Doc::new()
        .with(
            Headline::caution("acme/web")
                .fact("184 files")
                .fact_toned(Tone::Failed, "2 errors")
                .edge("main"),
        )
        .with(
            SegmentBar::weighted([
                Segment::new(StatusMark::new(Mark::Done, "resolved"), 9),
                Segment::new(StatusMark::new(Mark::Failed, "error"), 1),
            ])
            .label("90% resolved"),
        )
        .with(Gist::new("Two import cycles block tree-shaking."))
        .with(
            Fields::new()
                .push_if("files", "184")
                .push_literal("root", "src/index.ts")
                .push_command("check", "kndo check .")
                .push_marked("state", Mark::Caution, "2 errors"),
        )
        .with(
            Labelled::new()
                .row(Line::new().plain("  precision"), Some("94.2%"))
                .row(Line::new().plain("  unannotated row"), None::<&str>),
        )
        .with(
            Table::new(vec![
                Column::new("state", Holds::State).with_min_width(9),
                Column::new("id", Holds::Id),
                Column::new("count", Holds::Figure),
                Column::new("note", Holds::Rest),
            ])
            .row(Row::marked(
                Mark::Done,
                vec![
                    Cell::toned(Tone::Done, "done"),
                    Cell::around("fn ", "main", " (entry)"),
                    Cell::plain("12"),
                    Cell::plain("clean"),
                ],
            )),
        )
        .with(
            Evidence::new(vec!["line 1".into(), "line 2".into(), "line 3".into()])
                .kept(2)
                .whole(Whole::Command("kndo check --dig".into())),
        )
        .with(Said::new(vec![
            "verbatim line 1".into(),
            "verbatim line 2".into(),
        ]))
        .with(Paths::new(
            "touched files",
            vec![PathNote::new(PathBuf::from("src/lib.rs")).with_reason("entrypoint")],
        ))
        .with(
            Diffstat::new()
                .file(FileRow::new("src/auth.rs", 12, 4).with_note("removed LegacyClaims"))
                .more(MoreFiles::new(2, 10, 3)),
        )
        .with(Title::named(Line::new().plain("Report")).fact("184 files"))
        .with(Block::Heading("Findings".into()))
        .with(
            Section::new(Line::new().plain("Cycle details"))
                .lead(Lead::Ordinal(1))
                .with(Prose::new("A depends on B and B depends on A.")),
        )
        .with(Fold::new(
            Section::new(Line::new().plain("Collapsed notes")).with(Note::new("hidden by default")),
        ))
        .with(Prose::new("Run kndo fix to apply verified edits."))
        .with(Note::new("Checked 3,420 symbols."))
        .with(Block::Markdown(
            "Use **kndo** with `kndo check`.\n\n```css\n.card { color: #15131a; }\n```".into(),
        ))
        .with(Marked::new(Mark::Caution, ["unused export".into()]))
        .with(
            FindingList::new(vec![
                FindingRow::new(Mark::Failed, "error", "import cycle")
                    .badged(Mark::Done, "safe fix")
                    .answered("extracted shared.ts"),
                FindingRow::new(Mark::Caution, "warn", "unused helper").noted("0 callers"),
            ])
            .pointing_at(1)
            .more("3 more info findings"),
        )
        .with(
            Problem::tagged(Severity::Error, "cycle", "import cycle across 2 modules")
                .at(Place::new("src/tax.ts", 14, 1)
                    .with_source("import { x } from './b';", 6)
                    .with_note("closes cycle")
                    .washed())
                .so("prevents tree-shaking")
                .fix_said("extract shared interface")
                .help_item("run `kndo trace`"),
        )
        .with(Refusal::new("cannot read manifest").detail("missing kndo.toml"))
        .with(Concern::new(
            "dynamic require skips static edges",
            "results may miss runtime loads",
            Fix::said("replace with static import").with_paste(["import x from './x';".into()]),
        ))
        .with(
            Checklist::aligned(vec!["fmt".into(), "tests".into()])
                .folded("healthy")
                .pointing_at("tests")
                .with_check_for_test(),
        )
        .with(vec![Line::new().push(Tone::Done, "composed line")])
        .with(Block::Rows(vec![
            Line::pointed(true, Glyphs::Unicode).plain("selected row"),
        ]))
        .with({
            let mut cmds = BTreeMap::new();
            cmds.insert("apply".into(), "kndo fix".into());
            Decision::here(cmds)
                .option(
                    DecisionOption::new("apply")
                        .label("apply safe fixes")
                        .tradeoff("edits 2 files"),
                )
                .otherwise("kndo baseline", "record findings")
        })
        .with(
            Card::decide("Apply safe fix?")
                .edge("1 of 2")
                .about_line("src/lib.rs:10")
                .with_block(Code::whole("src/lib.rs", None, "fn unused() {}").start_line(10))
                .verified("tree-sitter: 0 errors")
                .choice_row(ChoiceRow::new("apply").said("write edit").key("y"))
                .choice("skip", "leave untouched")
                .legend(Legend::new().arrows("choose").key("enter", "confirm")),
        )
        .with(desk)
        .with(
            TypedAnswer::new(
                Line::new().plain("Target path?"),
                TypedRow::new("> ").before("src/"),
            )
            .placeholder("path")
            .hint("relative to workspace root"),
        )
        .with(
            ChoiceList::new(Choices::new([ChoiceRow::new("check")
                .said("run checks")
                .key("c")]))
            .legend(Legend::new().arrows("move")),
        )
        .with(WordChoice::new(["text".into(), "json".into()]).focused(true))
        .with(
            Form::new()
                .asked(Line::new().plain("Configure"))
                .row(
                    FormRow::new(FormValue::Words(WordChoice::new(["fast".into()])))
                        .label(Line::new().plain("mode")),
                )
                .foot(
                    FormFoot::new(Line::new().plain("steps"))
                        .stroke(FormStep::new("scan", StatusMark::new(Mark::Done, "done"))),
                ),
        )
        .with(
            Survey::new(Line::new().plain("enter save"))
                .said(Line::new().plain("Detected packs"))
                .list(
                    SurveyList::new("packs").row(
                        SurveyRow::new(Mark::Done, "rust", SurveyValue::Found("Cargo.toml".into()))
                            .pointed(true)
                            .typed(TypedInPlace::new(
                                "name",
                                TypedRow::new("").before("core"),
                                20,
                            )),
                    ),
                ),
        )
        .with(
            Attention::command("1 fix ready", "kndo fix -i")
                .of("src/lib.rs")
                .with_status(StatusMark::new(Mark::Caution, "review")),
        )
        .with(Noted::new(Mark::Done, "baseline updated"))
        .with(Next::one("kndo check", "verify clean"))
        .with(SameAtAShell::new(["cargo test --workspace".into()]))
        .with(Legend::new().arrows("move").key("q", "quit"))
        .with(KeyList::new().said("keys").key("enter", "open"))
        .with(Diagram::chain(["a", "b"]).cyclic())
        .with(
            Code::whole(
                "src/app.html",
                Some("template".into()),
                "<div class=\"card\">ok</div>\n<span>hi</span>",
            )
            .start_line(42)
            .against(Some("<div class=\"card\">old</div>\n<span>hi</span>")),
        )
        .with(
            Feed::new()
                .before(2)
                .row(FeedRow::about("src/lib.rs", Line::new().plain("scan")))
                .after(1),
        )
        .with(
            Meter::new("100 files")
                .bars([1.0, 3.0, 2.0])
                .timed("12ms", "parse"),
        )
        .with(
            Wordmark::new(["█▄▀ █▄ █ █▀▄ █▀█", "█ █ █ ▀█ █▄▀ █▄█"], "kndo")
                .version("0.1.0")
                .tagline("code graph & dead-code analyzer")
                .with_centered(true),
        )
        .with(Horizon::faint())
        .with_element(
            panel(vstack([
                hstack([badge(Tone::Done, "ok"), pill(Tone::Running, "live")]).gap(1),
                split(
                    bar(3.0, 4.0).toned(Tone::Done).label("75%"),
                    sparkline([1.0, 2.0, 4.0]).toned(Tone::Running),
                ),
                divider(),
                grid(2, [badge(Tone::Muted, "a"), badge(Tone::Muted, "b")]),
                tree([TreeNode::new("src").child(TreeNode::new("lib.rs"))]),
            ]))
            .title("element"),
        )
}

trait ChecklistTestExt {
    fn with_check_for_test(self) -> Self;
}

impl ChecklistTestExt for Checklist {
    fn with_check_for_test(mut self) -> Self {
        self.push_check(Check::new(Found::Holds, "fmt", "clean"));
        self.push_check(
            Check::new(Found::Problem, "tests", "1 failed")
                .so("blocks release")
                .fix(Fix::said("fix test")),
        );
        self
    }
}

fn render_with_surface<S: Surface<Output = String>>(surface: &S, doc: &Doc) -> String {
    surface.draw(doc)
}

#[test]
fn all_46_blocks_render_cleanly_across_five_terminal_environments() {
    let doc = all_46_blocks_doc();
    assert_eq!(doc.len(), 46);

    let envs = [
        Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::Color {
                layer: Layer::Truecolor(Ground::Dark),
                links: true,
            },
            width: Width::exact(100),
            motion: Motion::Moves,
        },
        Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::Color {
                layer: Layer::Truecolor(Ground::Light),
                links: false,
            },
            width: Width::exact(100),
            motion: Motion::Moves,
        },
        Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::ANSI16,
            width: Width::exact(80),
            motion: Motion::Still,
        },
        Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::Plain,
            width: Width::exact(80),
            motion: Motion::Still,
        },
        Look {
            glyphs: Glyphs::Ascii,
            paint: Paint::Plain,
            width: Width::exact(60),
            motion: Motion::Still,
        },
    ];

    for look in envs {
        let input = match look.glyphs {
            Glyphs::Ascii => doc.in_ascii(),
            Glyphs::Unicode => doc.clone(),
        };
        let term = Terminal::on(look);
        let output = render_with_surface(&term, &input);
        assert!(!output.is_empty());

        for line in output.lines() {
            let visible = strip_sgr(line);
            assert!(
                cell_width(&visible) <= look.width.cells(),
                "line exceeded {} cells ({:?}): {:?}",
                look.width.cells(),
                look.glyphs,
                visible
            );
            if look.glyphs == Glyphs::Ascii {
                assert!(visible.is_ascii(), "non-ASCII output: {visible:?}");
            }
        }

        // Verify key evolved content appears across all modes.
        let visible_all = strip_sgr(&output);
        assert!(visible_all.contains("acme/web"));
        assert!(visible_all.contains("90% resolved"));
        assert!(visible_all.contains("error"));
        assert!(visible_all.contains("cycle"));
        assert!(visible_all.contains("closes cycle"));
        assert!(visible_all.contains("prevents tree-shaking"));
        assert!(visible_all.contains("42"));
        assert!(visible_all.contains("tree-sitter: 0 errors"));
        assert!(visible_all.contains("3 more info findings"));
        if look.width.cells() >= 80 {
            assert!(visible_all.contains("removed LegacyClaims"));
        } else {
            assert!(visible_all.contains("removed"));
        }
        assert!(visible_all.contains("kndo"));
        assert!(visible_all.contains("element"));
    }
}

#[test]
fn problem_wash_code_start_line_and_headline_fact_tones_emit_expected_styles() {
    let dark = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: false,
        },
        width: Width::exact(80),
        motion: Motion::Still,
    };
    let term = Terminal::on(dark).with_theme(Theme::dark());

    let problem = Problem::tagged(Severity::Warning, "unused", "unused fn `helper`")
        .at(Place::new("src/lib.rs", 10, 4)
            .with_source("fn helper() {}", 6)
            .with_note("never called")
            .washed())
        .so("dead code")
        .fix_said("remove it");
    let lines = term.block(&Block::Problem(problem));
    assert!(
        lines[0]
            .text()
            .contains("warning  unused  unused fn `helper`")
    );
    // Snippet lines (lines 2..5) have Fill::Code, while path line (1) does not.
    assert_eq!(lines[1].fill(), None);
    assert_eq!(lines[2].fill(), Some(surco_core::Fill::Code));
    assert_eq!(lines[3].fill(), Some(surco_core::Fill::Code));
    assert_eq!(lines[4].fill(), Some(surco_core::Fill::Code));
    assert!(lines[4].text().contains("never called"));

    let code = Code::whole("src/lib.rs", None, "fn a() {}\nfn b() {}").start_line(9);
    let code_lines = term.block(&Block::Code(code));
    assert_eq!(code_lines[1].text(), "     9 │ fn a() {}");
    assert_eq!(code_lines[2].text(), "    10 │ fn b() {}");

    let headline = Headline::done("repo").fact_toned(Tone::Failed, "2 errors");
    let hl_lines = term.block(&Block::Headline(headline));
    assert!(
        hl_lines[0]
            .spans()
            .iter()
            .any(|s| s.text == "2 errors" && s.tone == Tone::Failed)
    );
}

#[test]
fn screen_pane_overlay_and_prompt_helpers_respect_bounds() {
    let look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Plain,
        width: Width::exact(80),
        motion: Motion::Still,
    };
    let term = Terminal::on(look);

    let findings = FindingList::new(vec![
        FindingRow::new(Mark::Failed, "error", "cycle 1"),
        FindingRow::new(Mark::Caution, "warn", "unused 2"),
        FindingRow::new(Mark::Caution, "warn", "unused 3"),
    ])
    .pointing_at(2);

    let region = Region::new(
        Doc::new()
            .with(Block::Heading("findings".into()))
            .with(findings),
    )
    .titled(["explore", "findings"])
    .edge("3 total")
    .listing_items();

    let paned = term.pane(&region, 4);
    assert!(paned.lines.len() <= 4);
    assert!(paned.lines.iter().any(|l| l.text().contains("unused 3")));

    let paned_short = term.pane_short_of_rows(&region, 3);
    assert!(paned_short.lines.len() <= 3);

    let fallback = vec![Block::Prose(Prose::new("side fallback"))];
    let holding = term.pane_holding(
        &Region::new(Doc::new().with(Prose::new("main"))).listing_items(),
        &fallback,
        6,
        false,
    );
    assert!(
        holding
            .lines
            .iter()
            .any(|l| l.text().contains("side fallback"))
    );

    let overlay = Overlay::new(
        "commands",
        Doc::new().with(
            ChoiceList::new(Choices::new([ChoiceRow::new("quit")
                .said("exit explore")
                .key("q")]))
            .legend(Legend::new().key("esc", "close")),
        ),
    );
    let size: BoxSize = term.box_size(&overlay, 60);
    assert!(size.cells <= 60 && size.rows >= 3);
    let boxed = term.boxed(&overlay, size.cells, size.rows);
    assert_eq!(boxed.lines.len(), size.rows);
    for line in &boxed.lines {
        assert_eq!(cell_width(&line.text()), size.cells);
    }

    let screen = Screen::new(region)
        .trail(["kndo", "src"])
        .tally(
            StatusMark::new(Mark::Failed, "error").with_plural("errors"),
            2,
        )
        .title("kndo — explore");
    assert_eq!(
        term.window_title(&screen).as_deref(),
        Some("kndo — explore")
    );
    let ascii_term = Terminal::on(Look::plain());
    assert_eq!(
        ascii_term.window_title(&screen).as_deref(),
        Some("kndo -- explore")
    );

    let trail = term.trail(&screen.trail, &screen.tally);
    assert!(cell_width(&trail.text()) <= 80);
    assert!(trail.text().contains("2 errors"));
    assert_eq!(cell_width(&term.rule().text()), 80);
    assert_eq!(cell_width(&term.edge().text()), 3);

    let card = Card::decide("Apply?")
        .choice("yes", "apply")
        .choice("no", "skip");
    assert!(term.card_whole(&card) >= term.card_least(&card));
    let placed = term.draw_card(&card, 10);
    assert!(!placed.lines.is_empty());

    let mut round_answer = String::new();
    for line in surco_cli::said_whole("Name", "acme", &look) {
        round_answer.push_str(&line.text());
    }
    assert!(round_answer.contains("acme"));

    let desk = Desk::new(
        Pane::new("p", Doc::new()),
        DeskFoot::new(
            "q?",
            FootRow::Options {
                named: vec!["ok".into()],
                more: 0,
            },
        ),
    );
    assert!(!term.draw_desk(&desk, 12).lines.is_empty());
    assert!(
        !term
            .draw_typed_answer(&TypedAnswer::new(
                Line::new().plain("q?"),
                TypedRow::new("> ")
            ))
            .lines
            .is_empty()
    );
    assert!(
        !term
            .draw_choice_list(&ChoiceList::empty(), 5)
            .lines
            .is_empty()
    );
    assert!(term.keeps_its_title(
        &Region::new(Doc::new().with(card)).titled(["title"]),
        12,
        false
    ));
    assert!(
        !term
            .pane_in_place_of_its_title(
                &Region::new(Doc::new().with(Prose::new("x"))).titled(["t"]),
                4,
                false
            )
            .lines
            .is_empty()
    );
    assert_eq!(
        term.across(
            &Doc::new().with(Prose::new("top")).with(Prose::new("bot")),
            1
        )
        .len(),
        1
    );
    assert!(
        term.legend(
            &Legend::new().key("q", "quit"),
            &Legend::new().key("?", "help")
        )
        .text()
        .contains("quit")
    );
    assert!(
        term.typed_legend(&Legend::new().key("enter", "submit"))
            .text()
            .contains("submit")
    );
    assert!(
        term.attention(&Attention::elsewhere("wait"))
            .fill()
            .is_some()
    );
    assert!(
        term.noted(&Noted::new(Mark::Done, "saved"))
            .text()
            .contains("saved")
    );
    assert!(
        term.meter_figures(&Meter::new("10").bars([1.0]).timed("1ms", "t"))
            .text()
            .contains("10")
    );
    assert!(
        !term
            .held(&Block::Prose(Prose::new("hi")), 80, 10)
            .lines
            .is_empty()
    );
}

fn assert_placed_bounds(placed: &Placed, max_width: usize, max_rows: usize, label: &str) {
    assert!(
        placed.lines.len() <= max_rows,
        "{label}: {} lines > {max_rows}",
        placed.lines.len()
    );
    for (idx, line) in placed.lines.iter().enumerate() {
        let text = line.text();
        let w = cell_width(&text);
        assert!(
            w <= max_width,
            "{label} row {idx} width {w} > {max_width}: {text:?}"
        );
    }
    if let Some((r, c)) = placed.cursor {
        assert!(
            r < placed.lines.len() && c < max_width,
            "{label}: OOB cursor ({r}, {c}) for {}x{max_width}",
            placed.lines.len()
        );
    }
}

#[test]
fn boxed_and_choice_list_respect_narrow_widths_and_cursor_bounds() {
    let choice_overlay = Overlay::new(
        "commands",
        Doc::new().with(
            ChoiceList::new(Choices::new([
                ChoiceRow::new("check").said("run checks").key("c"),
                ChoiceRow::new("quit").said("exit").key("q"),
            ]))
            .legend(Legend::new().key("esc", "close")),
        ),
    );
    let empty_filter_overlay = Overlay::new(
        "filter",
        Doc::new().with(
            ChoiceList::empty()
                .filter("nothing_here")
                .legend(Legend::new().key("esc", "close")),
        ),
    );
    let confirm_overlay = Overlay::new(
        "confirm",
        Doc::new().with(
            ChoiceList::new(Choices::new([ChoiceRow::new("apply").said("write edit")]))
                .legend(Legend::new().key("enter", "confirm")),
        ),
    )
    .confirming();
    let plain_list = ChoiceList::new(Choices::new([
        ChoiceRow::new("alpha").said("first"),
        ChoiceRow::new("beta").said("second"),
        ChoiceRow::new("gamma").said("third"),
    ]))
    .legend(Legend::new().key("esc", "close"));

    for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
        for w in 0..=20 {
            let term = Terminal::on(Look {
                glyphs,
                paint: Paint::Plain,
                width: Width::exact(w),
                motion: Motion::Still,
            });
            for h in 0..=8 {
                for (name, overlay) in [
                    ("choice", &choice_overlay),
                    ("empty_filter", &empty_filter_overlay),
                    ("confirm", &confirm_overlay),
                ] {
                    let boxed = term.boxed(overlay, w, h);
                    assert!(
                        boxed.lines.len() <= h,
                        "{name} w={w} h={h}: {} > {h}",
                        boxed.lines.len()
                    );
                    if w < 2 || h == 0 {
                        assert!(boxed.lines.is_empty());
                        assert!(boxed.cursor.is_none());
                    } else {
                        for line in &boxed.lines {
                            assert_eq!(
                                cell_width(&line.text()),
                                w,
                                "{name} ({glyphs:?}) w={w} h={h}: {:?}",
                                line.text()
                            );
                        }
                    }
                    if let Some((r, c)) = boxed.cursor {
                        assert!(
                            r < boxed.lines.len() && c < w,
                            "{name} ({glyphs:?}) w={w} h={h}: OOB cursor ({r}, {c})"
                        );
                    }
                }
            }
            for h in 0..=6 {
                let placed = term.draw_choice_list(&plain_list, h);
                assert_placed_bounds(
                    &placed,
                    w,
                    h,
                    &format!("choice_list {glyphs:?} w={w} h={h}"),
                );
                let empty_placed = term.draw_choice_list(&ChoiceList::empty(), h);
                assert_placed_bounds(
                    &empty_placed,
                    w,
                    h,
                    &format!("empty_choice_list {glyphs:?} w={w} h={h}"),
                );
            }
        }
    }
}

#[test]
fn typed_answer_preserves_zwj_and_skin_tone_grapheme_clusters() {
    let samples = [
        TypedAnswer::new(
            Line::new().plain("Emoji:"),
            TypedRow::new("").before("👍🏽👩🏽\u{200d}🚀"),
        ),
        TypedAnswer::new(
            Line::new().plain("Flag:"),
            TypedRow::new("").before("🇺🇸👍🏽").after("👩🏽\u{200d}🚀"),
        ),
    ];

    for answer in &samples {
        for w in 6..=14 {
            let term = Terminal::on(Look {
                glyphs: Glyphs::Unicode,
                paint: Paint::Plain,
                width: Width::exact(w),
                motion: Motion::Still,
            });
            let placed = term.draw_typed_answer(answer);
            assert_placed_bounds(&placed, w, usize::MAX, &format!("emoji w={w}"));
            for line in &placed.lines {
                let text = line.text();
                let cleaned = text.replace("👩🏽\u{200d}🚀", "");
                assert!(
                    !cleaned.contains('\u{200d}'),
                    "orphan ZWJ at w={w} in {text:?}"
                );
                assert!(
                    !cleaned.contains('🚀'),
                    "rocket split from ZWJ sequence at w={w} in {text:?}"
                );
                let without_thumbs = cleaned.replace("👍🏽", "");
                assert!(
                    !without_thumbs.contains('🏽'),
                    "orphan skin tone modifier at w={w} in {text:?}"
                );
                let without_flag = without_thumbs.replace("🇺🇸", "");
                assert!(
                    !without_flag.contains('🇺') && !without_flag.contains('🇸'),
                    "split regional indicator flag at w={w} in {text:?}"
                );
            }
        }
    }
}

#[test]
fn typed_answer_form_and_survey_respect_narrow_widths_and_cursor_bounds() {
    let answer = TypedAnswer::new(
        Line::new().plain("Input?"),
        TypedRow::new("abc").before("abc").after("def"),
    )
    .placeholder("enter")
    .hint("short hint");

    let form = Form::new()
        .asked(Line::new().plain("Configure"))
        .hint("help text")
        .row(
            FormRow::new(FormValue::Typed {
                typed: TypedRow::new("").before("hello"),
                placeholder: Some("type".into()),
            })
            .label(Line::new().plain("name"))
            .description("enter a short name"),
        )
        .focus(0);

    let survey = Survey::new(Line::new().plain("enter save"))
        .said(Line::new().plain("Detected packs"))
        .list(
            SurveyList::new("packs").row(
                SurveyRow::new(Mark::Done, "rust", SurveyValue::Found("Cargo.toml".into()))
                    .pointed(true)
                    .typed(
                        TypedInPlace::new("name", TypedRow::new("").before("core"), 12)
                            .focused(true)
                            .hint("crate name"),
                    ),
            ),
        );

    for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
        for w in 0..=10 {
            let term = Terminal::on(Look {
                glyphs,
                paint: Paint::Plain,
                width: Width::exact(w),
                motion: Motion::Still,
            });
            let placed = term.draw_typed_answer(&answer);
            assert_placed_bounds(&placed, w, usize::MAX, &format!("typed {glyphs:?} w={w}"));
            if w <= 4 {
                assert!(
                    placed.cursor.is_none(),
                    "expected cursor None at w={w}, got {:?}",
                    placed.cursor
                );
            }
            for rows in 0..=4 {
                let form_placed = term.held_in(&Block::Form(form.clone()), w, rows);
                assert_placed_bounds(
                    &form_placed,
                    w,
                    rows,
                    &format!("form {glyphs:?} w={w} rows={rows}"),
                );
            }
        }
        for w in 0..=20 {
            let term = Terminal::on(Look {
                glyphs,
                paint: Paint::Plain,
                width: Width::exact(w),
                motion: Motion::Still,
            });
            for rows in 0..=4 {
                let survey_placed = term.held_in(&Block::Survey(survey.clone()), w, rows);
                assert_placed_bounds(
                    &survey_placed,
                    w,
                    rows,
                    &format!("survey {glyphs:?} w={w} rows={rows}"),
                );
            }
        }
    }
}

#[test]
fn draw_card_respects_row_budget_and_cursor_bounds() {
    use surco_core::components::CardBody;

    let round_card = Card::new(
        "Configure target",
        CardBody::Round(vec![
            RoundRow::answered("Language", "Rust"),
            RoundRow::picking(
                "Target",
                Some(Choices::new([
                    ChoiceRow::new("lib").said("library crate"),
                    ChoiceRow::new("bin").said("binary crate"),
                ])),
            ),
        ]),
    )
    .legend(Legend::new().arrows("move").key("enter", "confirm"));

    let choosing_card = Card::decide("Apply?")
        .about_line("src/lib.rs:10")
        .choice("yes", "apply edit")
        .choice("no", "skip edit")
        .legend(Legend::new().key("enter", "confirm"));

    let saying_card = Card::new(
        "Adjust edit?",
        CardBody::Saying {
            choices: Choices::new([ChoiceRow::new("adjust").said("provide note")]),
            asks: "reason".into(),
            typed: TypedRow::new("").before("fix"),
            refused: None,
        },
    );

    for w in [0, 40] {
        let term = Terminal::on(Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::Plain,
            width: Width::exact(w),
            motion: Motion::Still,
        });
        for rows in 0..=6 {
            for (name, card) in [
                ("round", &round_card),
                ("choosing", &choosing_card),
                ("saying", &saying_card),
            ] {
                let placed = term.draw_card(card, rows);
                assert!(
                    placed.lines.len() <= rows,
                    "{name} w={w} rows={rows}: {} > {rows}",
                    placed.lines.len()
                );
                if rows == 0 || w == 0 {
                    assert!(placed.lines.is_empty());
                    assert!(placed.cursor.is_none());
                }
                if let Some((r, c)) = placed.cursor {
                    assert!(
                        r < placed.lines.len() && c < w,
                        "{name} w={w} rows={rows}: OOB cursor ({r}, {c})"
                    );
                }
            }
        }
    }
}

#[test]
fn stream_mode_structured_layouts_stay_within_width() {
    for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
        let term = Terminal::on(Look {
            glyphs,
            paint: Paint::Plain,
            width: Width::of(Some(60), None),
            motion: Motion::Still,
        });

        let headline = Headline::new(
            Mark::Caution,
            "my-repository-name",
            "long_status_pill_text_that_is_very_wide_indeed_and_more",
        )
        .edge("feature/very-long-branch-name-that-exceeds-sixty-characters-wide");
        for line in term.block(&Block::Headline(headline)) {
            assert!(
                cell_width(&line.text()) <= 60,
                "headline ({glyphs:?}) exceeded 60: {:?}",
                line.text()
            );
        }

        let wide_table = Table::new(vec![
            Column::new("state", Holds::State).with_min_width(15),
            Column::new("identifier", Holds::Id).with_min_width(25),
            Column::new("very_wide_figure_header", Holds::Figure).with_min_width(25),
        ])
        .row(Row::marked(
            Mark::Done,
            vec![
                Cell::plain("completed_status"),
                Cell::plain("very_long_identifier_value_exceeding_width"),
                Cell::plain("12345678901234567890"),
            ],
        ));
        for line in term.block(&Block::Table(wide_table)) {
            assert!(
                cell_width(&line.text()) <= 60,
                "table ({glyphs:?}) exceeded 60: {:?}",
                line.text()
            );
        }

        // Holds::Prose preserves multi-line wrapping at stream width.
        let prose_table = Table::new(vec![
            Column::new("id", Holds::Id),
            Column::new("prose", Holds::Prose),
        ])
        .row(Row::new(vec![
            Cell::plain("k1"),
            Cell::plain(
                "one two three four five six seven eight nine ten eleven twelve thirteen fourteen",
            ),
        ]));
        let prose_lines = term.block(&Block::Table(prose_table));
        assert!(
            prose_lines.len() > 1,
            "Holds::Prose should wrap onto multiple lines"
        );

        let indented_code =
            "                                                        let x = 1234567890;";
        let code_block = Code::whole("src/lib.rs", None, &format!("{indented_code}\nlet y = 2;"))
            .cut(
                1,
                "see src/lib.rs with plenty of extra detail words that wrap cleanly",
            );
        for line in term.block(&Block::Code(code_block)) {
            assert!(
                cell_width(&line.text()) <= 60,
                "code ({glyphs:?}) exceeded 60: {:?}",
                line.text()
            );
        }

        let md_block = format!("```rust\n{indented_code}\n```");
        for line in term.block(&Block::Markdown(md_block)) {
            assert!(
                cell_width(&line.text()) <= 60,
                "markdown ({glyphs:?}) exceeded 60: {:?}",
                line.text()
            );
        }

        let long_legend = Legend::new().key(
            "ctrl+shift+alt+super",
            "perform a very long diagnostic action that exceeds sixty cells",
        );
        for line in term.block(&Block::Legend(long_legend)) {
            assert!(
                cell_width(&line.text()) <= 60,
                "legend ({glyphs:?}) exceeded 60: {:?}",
                line.text()
            );
        }

        let wide_survey = Survey::new(Line::new().plain("enter")).list(
            SurveyList::new("items").row(SurveyRow::new(
                Mark::Done,
                "very_long_label_that_pushes_value_past_sixty_cells_wide_limit",
                SurveyValue::Found("found_value_that_should_wrap_and_stay_within_60_cells".into()),
            )),
        );
        for line in term.block(&Block::Survey(wide_survey)) {
            assert!(
                cell_width(&line.text()) <= 60,
                "survey ({glyphs:?}) exceeded 60: {:?}",
                line.text()
            );
        }
    }
}

#[test]
fn segment_bar_and_statuses_respect_tiny_widths() {
    let labelled = SegmentBar::weighted([
        Segment::new(StatusMark::new(Mark::Done, "ok"), 3),
        Segment::new(StatusMark::new(Mark::Failed, "err"), 1),
    ])
    .label("90% ok");
    let unlabelled_empty = SegmentBar::default();
    let statuses = [
        StatusMark::new(Mark::Done, "ok"),
        StatusMark::new(Mark::Failed, "err"),
        StatusMark::new(Mark::Caution, "warn"),
    ];

    for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
        for w in 0..=5 {
            let term = Terminal::on(Look {
                glyphs,
                paint: Paint::Plain,
                width: Width::exact(w),
                motion: Motion::Still,
            });
            let bar_line = term.segment_bar(&labelled, w);
            assert!(
                cell_width(&bar_line.text()) <= w,
                "segment_bar ({glyphs:?}) w={w}: {:?}",
                bar_line.text()
            );
            if w == 0 {
                assert_eq!(bar_line.text(), "");
            } else if glyphs == Glyphs::Ascii && w <= 3 {
                assert_eq!(bar_line.text(), ".".repeat(w));
            } else if glyphs == Glyphs::Unicode && w == 1 {
                assert_eq!(bar_line.text(), "…");
            }

            let status_line = term.statuses(&statuses, w);
            assert!(
                cell_width(&status_line.text()) <= w,
                "statuses ({glyphs:?}) w={w}: {:?}",
                status_line.text()
            );

            for line in term.block(&Block::SegmentBar(unlabelled_empty.clone())) {
                assert!(
                    cell_width(&line.text()) <= w,
                    "unlabelled SegmentBar ({glyphs:?}) w={w}: {:?}",
                    line.text()
                );
            }
        }
    }
}

#[test]
fn surface_draw_honors_light_theme_and_custom_theme_rgb_overrides() {
    let doc = Doc::new()
        .with(Headline::new(Mark::Done, "acme/web", "ready"))
        .with(Block::Lines(vec![
            Line::new()
                .filled(Fill::Tint)
                .push(Tone::Failed, "err")
                .plain(" ")
                .push(Tone::Done, "ok"),
        ]))
        .with(Code::whole("src/lib.rs", None, "fn main() {}"));

    let light_look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Color {
            layer: Layer::Truecolor(Ground::Light),
            links: false,
        },
        width: Width::exact(80),
        motion: Motion::Still,
    };

    let drawn = Terminal::on(light_look)
        .with_theme(Theme::light())
        .draw(&doc);
    assert!(drawn.contains("\x1b[48;2;246;233;243m")); // Theme::light().fills.tint
    assert!(drawn.contains("\x1b[48;2;244;242;238m")); // Theme::light().fills.code
    assert!(drawn.contains("38;2;194;65;47")); // Theme::light().tones.failed
    assert!(drawn.contains("38;2;45;134;73")); // Theme::light().tones.done
    assert!(drawn.contains("38;2;255;255;255")); // Theme::light().fills.pill_ink

    let plain_drawn = Terminal::on(Look {
        paint: Paint::Plain,
        ..light_look
    })
    .draw(&doc);
    assert_eq!(strip_sgr(&drawn), plain_drawn);

    let custom_theme = Theme::light().with_fill(Fill::Tint, Rgb(12, 34, 56));
    let custom_drawn = Terminal::on(light_look).with_theme(custom_theme).draw(&doc);
    assert!(custom_drawn.contains("\x1b[48;2;12;34;56m"));
}

#[test]
fn draw_card_narrow_widths_never_overflow_or_leak_oob_cursor() {
    use surco_core::components::CardBody;

    let choosing_card = Card::decide("Apply?")
        .about_line("src/lib.rs:10")
        .choice("alpha", "first choice")
        .choice("beta", "second choice")
        .choice("gamma", "third choice")
        .choice("delta", "fourth choice")
        .choice("epsilon", "fifth choice")
        .legend(Legend::new().key("enter", "confirm"));

    let round_card = Card::new(
        "Configure target",
        CardBody::Round(vec![
            RoundRow::answered("Language", "Rust"),
            RoundRow::picking(
                "Target",
                Some(Choices::new([
                    ChoiceRow::new("lib").said("library crate"),
                    ChoiceRow::new("bin").said("binary crate"),
                ])),
            ),
            RoundRow::ahead("Edition"),
        ]),
    )
    .legend(Legend::new().arrows("move").key("enter", "confirm"));

    let saying_card = Card::new(
        "Adjust edit?",
        CardBody::Saying {
            choices: Choices::new([ChoiceRow::new("adjust").said("provide note")]),
            asks: "reason".into(),
            typed: TypedRow::new("").before("fix"),
            refused: Some("invalid".into()),
        },
    );

    let empty_question_edge = Card::decide("")
        .edge("very_long_edge_label_exceeding_width")
        .choice("yes", "apply edit")
        .choice("no", "skip edit");

    for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
        for w in 0..=20 {
            let term = Terminal::on(Look {
                glyphs,
                paint: Paint::Plain,
                width: Width::exact(w),
                motion: Motion::Still,
            });
            for (name, card) in [
                ("choosing", &choosing_card),
                ("round", &round_card),
                ("saying", &saying_card),
                ("empty_question_edge", &empty_question_edge),
            ] {
                assert!(term.card_whole(card) >= term.card_least(card));
                let block_lines = term.block(&Block::Card(card.clone()));
                if w < 2 {
                    assert!(
                        block_lines.is_empty(),
                        "{name} ({glyphs:?}) w={w}: expected empty Block::Card"
                    );
                }
                for line in &block_lines {
                    assert!(
                        cell_width(&line.text()) <= w,
                        "{name} Block::Card ({glyphs:?}) w={w}: {:?}",
                        line.text()
                    );
                }

                for rows in 0..=6 {
                    let placed = term.draw_card(card, rows);
                    assert_placed_bounds(
                        &placed,
                        w,
                        rows,
                        &format!("{name} ({glyphs:?}) w={w} rows={rows}"),
                    );
                    if rows == 0 || w < 2 {
                        assert!(
                            placed.lines.is_empty(),
                            "{name} ({glyphs:?}) w={w} rows={rows}: expected empty lines"
                        );
                        assert!(placed.cursor.is_none());
                    }
                }
            }
        }
    }
}

#[test]
fn form_and_survey_at_zero_and_narrow_widths_never_overflow() {
    let form = Form::new()
        .asked(Line::new().plain("Configure workspace"))
        .hint("help text")
        .row(
            FormRow::new(FormValue::Typed {
                typed: TypedRow::new("").before("hello"),
                placeholder: Some("type".into()),
            })
            .label(Line::new().plain("name"))
            .description("enter a short name")
            .refusal("long"),
        )
        .row(
            FormRow::new(FormValue::Words(WordChoice::new([
                "fast".into(),
                "full".into(),
            ])))
            .label(Line::new().plain("mode")),
        )
        .row(
            FormRow::new(FormValue::Words(WordChoice::new(["yes".into()])))
                .label(Line::new().plain("extra")),
        )
        .foot(
            FormFoot::new(Line::new().plain("steps"))
                .said(Line::new().plain("long footer explanation"))
                .stroke(FormStep::new("scan", StatusMark::new(Mark::Done, "done"))),
        )
        .focus(0);

    let survey = Survey::new(Line::new().plain("enter save"))
        .said(Line::new().plain("Very long survey summary line"))
        .list(SurveyList::new("packs").row(SurveyRow::new(
            Mark::Done,
            "rust",
            SurveyValue::Found("Cargo.toml".into()),
        )));

    for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
        let zero_term = Terminal::on(Look {
            glyphs,
            paint: Paint::Plain,
            width: Width::exact(0),
            motion: Motion::Still,
        });
        assert!(zero_term.block(&Block::Form(form.clone())).is_empty());
        assert!(zero_term.block(&Block::Survey(survey.clone())).is_empty());

        for w in 0..=15 {
            let term = Terminal::on(Look {
                glyphs,
                paint: Paint::Plain,
                width: Width::exact(w),
                motion: Motion::Still,
            });
            for line in term.block(&Block::Form(form.clone())) {
                assert!(
                    cell_width(&line.text()) <= w,
                    "Form block ({glyphs:?}) w={w}: {:?}",
                    line.text()
                );
            }
            for line in term.block(&Block::Survey(survey.clone())) {
                assert!(
                    cell_width(&line.text()) <= w,
                    "Survey block ({glyphs:?}) w={w}: {:?}",
                    line.text()
                );
            }
            for rows in 0..=6 {
                let form_placed = term.held_in(&Block::Form(form.clone()), w, rows);
                assert_placed_bounds(
                    &form_placed,
                    w,
                    rows,
                    &format!("Form held ({glyphs:?}) w={w} rows={rows}"),
                );
                let survey_placed = term.held_in(&Block::Survey(survey.clone()), w, rows);
                assert_placed_bounds(
                    &survey_placed,
                    w,
                    rows,
                    &format!("Survey held ({glyphs:?}) w={w} rows={rows}"),
                );
                if w == 0 {
                    assert!(form_placed.lines.is_empty());
                    assert!(form_placed.cursor.is_none());
                    assert!(survey_placed.lines.is_empty());
                    assert!(survey_placed.cursor.is_none());
                }
            }
        }
    }
}

#[test]
fn code_with_start_line_stays_within_narrow_row_width_and_keeps_stream_output() {
    let single = Code::whole("a.rs", None, "let x = 1;").start_line(10);
    let multi = Code::whole("a.rs", None, "let x = 1;\n\nlet y = 2;").start_line(10);
    let large_start = Code::whole("a.rs", None, "let x = 1;").start_line(100);
    let no_line_no = Code::whole("a.rs", None, "let x = 1;");

    for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
        // Exact Challenger R3 repro: single-line Code with start_line(10) at Width::row(8, None).
        let term_8 = Terminal::on(Look {
            glyphs,
            paint: Paint::Plain,
            width: Width::row(8, None),
            motion: Motion::Still,
        });
        for (name, block) in [
            ("single_10", &single),
            ("large_100", &large_start),
            ("no_line_no", &no_line_no),
        ] {
            for line in term_8.block(&Block::Code(block.clone())) {
                assert!(
                    cell_width(&line.text()) <= 8,
                    "{name} ({glyphs:?}) Width::row(8): {:?}",
                    line.text()
                );
            }
        }

        for w in [4, 5, 8, 12, 20] {
            let term = Terminal::on(Look {
                glyphs,
                paint: Paint::Plain,
                width: Width::row(w, None),
                motion: Motion::Still,
            });
            for (name, block) in [
                ("single_10", &single),
                ("multi_10", &multi),
                ("large_100", &large_start),
                ("no_line_no", &no_line_no),
            ] {
                let lines = term.block(&Block::Code(block.clone()));
                let code_rows: Vec<_> = lines
                    .iter()
                    .filter(|line| line.fill() == Some(Fill::Code))
                    .collect();
                if w <= 4 {
                    assert!(
                        code_rows.is_empty(),
                        "{name} ({glyphs:?}) Width::row({w}) expected no code_quoted rows: {code_rows:?}"
                    );
                } else {
                    assert!(
                        !code_rows.is_empty(),
                        "{name} ({glyphs:?}) Width::row({w}) expected code_quoted rows"
                    );
                    for line in code_rows {
                        assert!(
                            cell_width(&line.text()) <= w,
                            "{name} ({glyphs:?}) Width::row({w}) code row: {:?}",
                            line.text()
                        );
                    }
                }
            }
        }

        // Normal stream floor (60) preserves full numbered lines.
        let stream_term = Terminal::on(Look {
            glyphs,
            paint: Paint::Plain,
            width: Width::of(Some(60), None),
            motion: Motion::Still,
        });
        let rendered: Vec<String> = stream_term
            .block(&Block::Code(multi.clone()))
            .into_iter()
            .map(|line| line.text())
            .collect();
        let gutter = glyphs.gutter();
        assert!(
            rendered
                .iter()
                .any(|line| line == &format!("    10 {gutter} let x = 1;")),
            "expected full numbered line in stream mode ({glyphs:?}): {rendered:?}"
        );

        // Edge::Wraps keeps single unbroken title/footer tokens intact.
        let long_path_code = Code::whole(
            "very_long_single_token_file_name.rs",
            None,
            "let x = 1;\nlet y = 2;",
        )
        .start_line(10)
        .cut(1, "https://example.com/unbroken_footer_token");
        let narrow_term = Terminal::on(Look {
            glyphs,
            paint: Paint::Plain,
            width: Width::row(8, None),
            motion: Motion::Still,
        });
        let narrow_rendered: Vec<String> = narrow_term
            .block(&Block::Code(long_path_code))
            .into_iter()
            .map(|line| line.text())
            .collect();
        assert!(
            narrow_rendered
                .iter()
                .any(|line| line.contains("very_long_single_token_file_name.rs")),
            "title token should stay unbroken in Edge::Wraps: {narrow_rendered:?}"
        );
        assert!(
            narrow_rendered
                .iter()
                .any(|line| line.contains("https://example.com/unbroken_footer_token")),
            "footer token should stay unbroken in Edge::Wraps: {narrow_rendered:?}"
        );
    }
}
