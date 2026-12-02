//! Surface goldens: `diagram`, `horizon`, `meter`, `feed`, `checklist`,
//! `same_at_a_shell`, `boxed`, `pane`, `screen`, `markdown`, and `html`.

use std::path::Path;

use surco_cli::{PaintExt, Terminal};
use surco_core::components::{
    Attention, Card, CardBody, Checklist, Choices, Desk, DeskFoot, Diagram, Feed, FeedRow, Fields,
    FootRow, Found, Horizon, KeyList, Legend, Overlay, Pane, RailGroup, RailRow, Region,
    SameAtAShell, Sight, StatusMark, Tally,
};
use surco_core::figures::files_moving;
use surco_core::width::cell_width;
use surco_core::{Block, Doc, Glyphs, Line, Look, Mark, Motion, Paint, Surface, Tone, Width};
use surco_markdown::Markdown;
use surco_test::{ALL_ENVIRONMENTS, ENVIRONMENTS, Environment, GoldenSuite, fixtures};
use surco_web::Html;

fn suite() -> GoldenSuite {
    GoldenSuite::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("goldens"))
}

#[test]
fn diagram_goldens_match_across_environments() {
    let lr = "graph LR\n  plan[Write the plan] --> spec[Write its tests] --> gate{Approve?}\n  gate -->|yes| build[Build each task]\n  gate -->|no| plan";
    let decided = "graph TD\n  idea[Read the idea] --> clear{Is it clear?}\n  clear -->|yes| plan(Plan it)\n  clear -.->|no| ask[Ask a question]\n  ask ==> idea";
    let turned = "graph TD\n  run[The run] --> intake[Ask what only a person decides] & brief[Write what was asked for] & plan[Plan the change task by task]";
    let looped = "graph LR\n  add[plugin add --global] --> user[the user's plugins]\n  user --> find{a project looks for a plugin}\n  find -->|its own| project[the project's plugin]\n  find -->|none of its own| user";
    let chained = "graph LR\n  a[Read the idea and its brief] --> b[Plan the change task by task] --> c[Write the tests for the plan] --> d[Approve the plan and its tests]\n  d --> e[Build the store task] & f[Build the command task] & g[Build the docs task] & h[Build the release task]";
    let grouped = "graph TD\n  build --> checks\n  subgraph checks[the checks]\n    lint\n    test\n  end\n  checks --> ship\n  lint -.-> fix";
    let grouped_across = "graph LR\n  subgraph checks[the checks]\n    lint\n    test\n  end\n  build --> lint\n  checks --> ship\n  test -.-> fix";
    let grouped_wide = "graph LR\n  subgraph checks[the checks]\n    lint[Check the code is clean and formatted]\n    test[Run every test the project has]\n    docs[Check every document still holds]\n    size[Measure the binary against its ceiling]\n  end\n  build[Build the whole workspace] --> checks --> ship[Ship what was built] --> tell[Tell everyone what shipped]";

    let diag_suite = suite().subdir("diagram");
    for (name, source) in [
        ("lr", lr),
        ("labels-and-decision", decided),
        ("turned", turned),
        ("looped", looped),
        ("outline", chained),
        ("grouped", grouped),
        ("grouped-across", grouped_across),
        ("grouped-outline", grouped_wide),
    ] {
        let doc = Doc::new().with(Diagram::of(source));
        for env in ENVIRONMENTS {
            let look = env.look();
            let drawn = Terminal::on(look).draw(&doc);
            diag_suite.assert_terminal(&env, name, &drawn);
            let plain = surco_cli::strip_sgr(&drawn);
            assert!(
                plain
                    .lines()
                    .all(|line| cell_width(line) <= look.width.cells()),
                "{name} exceeds width"
            );
            if look.glyphs == Glyphs::Ascii {
                assert!(plain.is_ascii(), "{name} non-ASCII in Ascii mode");
            }
        }
    }
}

#[test]
fn horizon_goldens_match_across_regions() {
    struct HorizonRegion {
        screen: &'static str,
        columns: usize,
        cells: usize,
        rows: usize,
        tone: Tone,
    }
    const REGIONS: [HorizonRegion; 8] = [
        HorizonRegion {
            screen: "receipt",
            columns: 120,
            cells: 84,
            rows: 16,
            tone: Tone::Done,
        },
        HorizonRegion {
            screen: "receipt",
            columns: 80,
            cells: 78,
            rows: 5,
            tone: Tone::Done,
        },
        HorizonRegion {
            screen: "reported",
            columns: 120,
            cells: 84,
            rows: 12,
            tone: Tone::Done,
        },
        HorizonRegion {
            screen: "first-request",
            columns: 120,
            cells: 118,
            rows: 20,
            tone: Tone::Faint,
        },
        HorizonRegion {
            screen: "first-request",
            columns: 80,
            cells: 78,
            rows: 10,
            tone: Tone::Faint,
        },
        HorizonRegion {
            screen: "setup",
            columns: 120,
            cells: 118,
            rows: 8,
            tone: Tone::Faint,
        },
        HorizonRegion {
            screen: "setup-unreachable",
            columns: 120,
            cells: 118,
            rows: 11,
            tone: Tone::Faint,
        },
        HorizonRegion {
            screen: "setup-changing",
            columns: 120,
            cells: 118,
            rows: 4,
            tone: Tone::Faint,
        },
    ];

    let draw_horizon = |r: &HorizonRegion, glyphs: Glyphs, paint: Paint| -> String {
        let look = Look {
            glyphs,
            paint,
            width: Width::exact(r.cells),
            motion: Motion::Moves,
        };
        Terminal::on(look)
            .horizon(&Horizon { tone: r.tone }, r.rows)
            .iter()
            .map(|row| format!("{}\n", paint.line(row)))
            .collect()
    };

    let hz_suite = suite().subdir("horizon");
    for r in &REGIONS {
        hz_suite.assert(
            format!("{}.unicode-{}.txt", r.screen, r.columns),
            &draw_horizon(r, Glyphs::Unicode, Paint::Plain),
        );
        if r.columns == 80 {
            hz_suite.assert(
                format!("{}.unicode-color-{}.txt", r.screen, r.columns),
                &draw_horizon(r, Glyphs::Unicode, Paint::ANSI16),
            );
        }
    }
    hz_suite.assert(
        format!("{}.ascii-{}.txt", REGIONS[0].screen, REGIONS[0].columns),
        &draw_horizon(&REGIONS[0], Glyphs::Ascii, Paint::Plain),
    );
}

#[test]
fn meter_goldens_match_on_every_surface() {
    let meter_suite = suite().subdir("meter");
    for (name, meter) in [
        ("waited-on-you", fixtures::meter_waited_on_you()),
        ("spent-nothing", fixtures::meter_spent_nothing()),
    ] {
        meter_suite.assert_doc_matrix(name, &Doc::new().with(meter), &ENVIRONMENTS);
    }
}

#[test]
fn feed_goldens_match_on_every_surface() {
    type FeedCase = (&'static str, fn(Glyphs) -> Feed);
    let feed_suite = suite().subdir("feed");
    let cases: [FeedCase; 2] = [
        ("scrolled-back", |_| fixtures::feed_scrolled_back()),
        ("at-its-end", fixtures::feed_at_its_end),
    ];
    for (case, builder) in cases {
        let doc = Doc::new().with(builder(Glyphs::Unicode));
        feed_suite.assert(format!("{case}.md"), &Markdown::new().draw(&doc));
        feed_suite.assert(format!("{case}.html"), &Html::new().body(&doc));
        for env in ENVIRONMENTS {
            let look = env.look();
            let drawn = Terminal::on(look).draw(&Doc::new().with(builder(look.glyphs)));
            feed_suite.assert_terminal(&env, case, &drawn);
        }
    }
}

#[test]
fn checklist_goldens_match_across_glyph_sets() {
    let mut receipt = Checklist::default();
    receipt.push(
        Found::Holds,
        "criteria",
        "1 of 1 green, red before the work",
    );
    receipt.push(
        Found::Holds,
        "baseline",
        "cargo test --workspace still passes",
    );
    receipt.push(Found::Holds, "scope", "6 files, 2 of them granted by you");
    receipt.push(Found::Holds, "review", "4 findings, 4 answered");
    receipt.push(Found::Holds, "event chain", "intact");

    let mut reported = Checklist::default();
    reported.push(
        Found::NotApplicable,
        "criteria",
        "none declared, nothing to prove",
    );
    reported.push(
        Found::NotApplicable,
        "baseline",
        "not used by this workflow",
    );
    reported.push(Found::Holds, "scope", "no file touched");
    reported.push(Found::Problem, "review", "1 finding, 0 answered");
    reported.push(Found::Holds, "event chain", "intact");

    let doc = Doc::new().with(receipt).with(reported);
    let cl_suite = suite().subdir("checklist");
    for (name, glyphs) in [
        ("unicode-120", Glyphs::Unicode),
        ("ascii-120", Glyphs::Ascii),
    ] {
        let look = Look {
            glyphs,
            paint: Paint::Plain,
            width: Width::exact(84),
            motion: Motion::Still,
        };
        cl_suite.assert(
            format!("receipt.{name}.txt"),
            &Terminal::on(look).draw(&doc),
        );
    }
}

#[test]
fn same_at_a_shell_goldens_match_on_every_surface() {
    let shell_suite = suite().subdir("same_at_a_shell");
    for (case, same) in [
        ("closing", fixtures::same_closing()),
        ("installing", fixtures::same_installing()),
    ] {
        shell_suite.assert_doc_matrix(case, &Doc::new().with(same), &ALL_ENVIRONMENTS);
    }
}

#[test]
fn boxed_overlay_goldens_match_across_environments() {
    let palette_overlay = || -> Overlay {
        let acts = [
            ("stop it and everything under it", "c", "cancel"),
            ("what it cost, and where its time went", "s", "stats"),
            ("draw its graph", "g", "graph --run"),
            ("the whole page, in a browser", "o", "open"),
            ("the run's whole chronicle", "", "status RUN-1 --follow"),
            ("start a new run", "n", "run <workflow>"),
            ("this repository's runs", "", "list --runs"),
            ("the workflows you can run", "", "list"),
            ("check tools, git, forge, plugins", "", "doctor"),
            ("remove orphaned checkouts", "", "gc"),
            ("the shape of every document", "", "schema"),
        ];
        let of_the_run = ["cancel", "stats", "graph --run", "open"];
        let rows: Vec<_> = acts
            .into_iter()
            .map(|(does, key, cmd)| surco_core::components::ChoiceRow {
                name: does.to_string(),
                said: Some(if of_the_run.contains(&cmd) {
                    format!("acme {cmd} RUN-1")
                } else {
                    format!("acme {cmd}")
                }),
                cost: None,
                key: (!key.is_empty()).then(|| key.to_string()),
            })
            .collect();
        let list = surco_core::components::ChoiceList {
            choices: Some(Choices::new(rows)),
            filter: None,
            legend: Legend::new(),
        };
        Overlay::new("what do you want to do?", Doc::new().with(list))
            .legend(
                Legend::new()
                    .arrows("move")
                    .key("enter", "do it")
                    .key("esc", "back"),
            )
            .in_sight(Sight::following_pointer())
    };

    let help_overlay = || -> Overlay {
        let keys: KeyList = fixtures::key_list_help();
        Overlay::new("keys", Doc::new().with(keys)).legend(Legend::new().key("esc", "back"))
    };

    let closing_overlay = || -> Overlay {
        let does = [Line::new().plain(
            "It closes as cancelled, by you, and stops waiting on a person. Its branch stays; its checkouts go back to the project.",
        )];
        let same = SameAtAShell(vec!["acme release close REL-1".to_string()]);
        Overlay::new("close REL-1?", Doc::new().with(does.to_vec()).with(same))
            .legend(Legend::new().key("enter", "close it").key("esc", "keep it"))
            .confirming()
    };

    let many_overlay = |count: usize, top: usize| -> Overlay {
        let lines: Vec<Line> = (1..=count)
            .map(|at| Line::new().plain(format!("line {at}")))
            .collect();
        Overlay::new("palette", Doc::new().with(lines))
            .legend(Legend::new().key("esc", "back"))
            .in_sight(Sight::from_line(top))
    };

    type OverlayCase = (&'static str, fn() -> Overlay, [(usize, usize); 3]);
    let screens = [118usize, 78, 58];
    let cases: [OverlayCase; 3] = [
        ("palette", palette_overlay, [(84, 15), (76, 15), (56, 9)]),
        ("help", help_overlay, [(70, 19), (70, 19), (56, 9)]),
        ("confirmation", closing_overlay, [(64, 8), (64, 8), (56, 8)]),
    ];

    let boxed_suite = suite().subdir("boxed");
    for env in ENVIRONMENTS {
        for (case, builder, sizes) in cases {
            let drawn: Vec<String> = sizes
                .iter()
                .zip(screens)
                .map(|((cells, rows), screen)| {
                    Terminal::on(env.exact_look(screen))
                        .boxed(&builder(), *cells, *rows)
                        .lines
                        .iter()
                        .map(|line| format!("{}\n", env.paint.line(line)))
                        .collect()
                })
                .collect();
            boxed_suite.assert_terminal(&env, case, &drawn.join("\n"));
        }

        let cells = (env.width - 4).min(60);
        let scrolled: String = Terminal::on(env.exact_look(cells))
            .boxed(&many_overlay(20, 3), cells, 8)
            .lines
            .iter()
            .map(|line| format!("{}\n", env.paint.line(line)))
            .collect();
        boxed_suite.assert_terminal(&env, "scrolled", &scrolled);
    }
}

#[test]
fn pane_goldens_match_across_environments() {
    let page = |count: usize| -> Doc {
        let lines: Vec<Line> = (1..=count)
            .map(|at| Line::new().plain(format!("line {at}")))
            .collect();
        Doc::new().with(lines)
    };
    let handing_over = |glyphs: Glyphs| -> Doc {
        let sep = glyphs.sep();
        let not_yet = format!("{} tasks  not yet", glyphs.mark(Mark::Absent));
        Doc::new()
            .with(Block::Heading("what it hands over".to_string()))
            .with(Block::Rows(vec![Line::new().plain(not_yet)]))
            .with(Block::Heading(format!("what it is doing {sep} 3 calls")))
    };
    let five_moments = |glyphs: Glyphs| -> Feed {
        let sep = glyphs.sep();
        let rows = [
            "running: attempt 1".to_string(),
            format!("session opened on model-alpha {sep} fence widened to 1 root"),
            "read    crates/cli/src/commands/plugin.rs".to_string(),
            "read    crates/cli/src/cli/plugin.rs".to_string(),
        ];
        Feed {
            rows: rows
                .into_iter()
                .map(|row| Line::new().plain(row))
                .chain([Line::new().push(Tone::Strong, "read    crates/engine/src/catalog.rs")])
                .map(FeedRow::of)
                .collect(),
            before: 0,
            after: 0,
        }
    };
    let proving = |glyphs: Glyphs| -> Doc {
        let sep = glyphs.sep();
        let task = format!(
            "global-plugin-install  Add explicit global plugin install target {sep} attempt 1"
        );
        let proof = [
            "proved   red",
            "by      cargo test --workspace --test plugin_global_spec global_plugin_commands_use_the_global_root",
            "keeps   lint, green at the baseline",
        ];
        Doc::new()
            .with(Block::Rows(vec![Line::new().plain(task)]))
            .with(Block::Rows(
                proof.into_iter().map(|r| Line::new().plain(r)).collect(),
            ))
            .with(Block::Heading(format!("what it is doing {sep} 12 calls")))
    };
    let sixteen_moments = |glyphs: Glyphs| -> Feed {
        let sep = glyphs.sep();
        let rows = [
            "running: attempt 1".to_string(),
            format!("session opened on model-alpha {sep} fence widened to 1 root"),
            "search  global plugin".to_string(),
            "read    crates/cli/src/plugin.rs".to_string(),
            "read    crates/cli/src/commands/plugin.rs".to_string(),
            "read    crates/testkit/src/bin.rs".to_string(),
            "read    crates/cli/src/cli/plugin.rs".to_string(),
            "read    crates/cli/src/cli/dispatch.rs".to_string(),
            "edit    crates/cli/src/plugin.rs".to_string(),
            "edit    crates/cli/src/cli/plugin.rs".to_string(),
            "edit    crates/cli/src/commands/plugin.rs".to_string(),
            "edit    crates/cli/src/cli/dispatch.rs".to_string(),
            "run     cargo test --workspace --test plugin_global_spec".to_string(),
            "edit    crates/cli/tests/plugin_cmd.rs".to_string(),
            "run     cargo test --workspace --test plugin_cmd".to_string(),
        ];
        Feed {
            rows: rows
                .into_iter()
                .map(|row| Line::new().plain(row))
                .chain(
                    [Line::new().push(Tone::Strong, "edit    crates/cli/src/commands/plugin.rs")],
                )
                .map(FeedRow::of)
                .collect(),
            before: 0,
            after: 0,
        }
    };

    let pane_desk = || -> Desk {
        let lines: Vec<Line> = (1..=30)
            .map(|at| Line::new().plain(format!("line {at}")))
            .collect();
        let stop = |lead: &str, name: &str, pointed: bool| RailRow::Stop {
            lead: lead.to_string(),
            name: name.to_string(),
            pointed,
        };
        let tally = |what: &str, count: usize, key: Option<char>| RailRow::Tally {
            what: what.to_string(),
            count,
            key,
        };
        Desk {
            title: vec![
                "plan".to_string(),
                "PLAN-1".to_string(),
                "build".to_string(),
                "2 tasks in 2 steps".to_string(),
            ],
            edge: Some("needs you  review-gate".to_string()),
            gist: Some("Install plugins in the state directory.".to_string()),
            asked: Some("add global install".to_string()),
            rail: vec![
                RailGroup {
                    title: None,
                    rows: vec![
                        stop("", "the change", false),
                        stop("1", "storage", true),
                        stop("2", "catalog", false),
                    ],
                },
                RailGroup {
                    title: Some("what it says".to_string()),
                    rows: vec![
                        tally("decided for you", 4, Some('d')),
                        tally("out of scope", 3, None),
                        tally("risks", 2, None),
                    ],
                },
                RailGroup {
                    title: Some("what weighs on it".to_string()),
                    rows: vec![RailRow::Weighs(
                        "the tests fail before the work, as they must".to_string(),
                    )],
                },
            ],
            pane: Pane {
                title: "Store plugins".to_string(),
                edge: Some("step 1 of 2".to_string()),
                place: Some("task 1 of 2".to_string()),
                doc: Doc::new().with(Block::Lines(lines)),
                sight: Sight::default(),
            },
            foot: DeskFoot {
                question: "Plan registered. Approve?".to_string(),
                row: FootRow::Options {
                    named: vec![
                        "approve".to_string(),
                        "adjust".to_string(),
                        "abort".to_string(),
                    ],
                    more: 0,
                },
                legend: Legend::new()
                    .key("tab", "next place")
                    .key("p", "proof")
                    .key("esc", "leave it waiting"),
            },
        }
    };

    let pane_suite = suite().subdir("pane");
    for env in ENVIRONMENTS {
        let terminal = Terminal::on(env.exact_look(env.width));
        let glyphs = env.glyphs();
        let card = Card {
            question: "Plan and its tests registered. Approve?".to_string(),
            edge: Some(format!("review-gate {} PLAN-1", glyphs.sep())),
            about: vec![files_moving("8 files".to_string(), 295, 73, glyphs)],
            blocks: Vec::new(),
            badge: None,
            body: CardBody::Choosing {
                choices: Choices {
                    rows: fixtures::card_eight_rows(),
                    at: 2,
                },
                then: None,
            },
            legend: Legend::new()
                .arrows("choose")
                .key("enter", "answer")
                .key("n", "add a note")
                .key("esc", "leave it for later"),
        };
        let card_doc = Doc::new()
            .with(surco_core::components::Prose::new(
                "The plan the planner handed over.",
            ))
            .with(card);

        let cases = [
            ("held-card", Region::new(card_doc), 10usize),
            ("held-desk", Region::new(Doc::new().with(pane_desk())), 14),
            (
                "scrolled-page",
                Region::new(page(30)).in_sight(Sight::from_line(5)),
                8,
            ),
            (
                "feed-at-its-end",
                Region::new(handing_over(glyphs).with(five_moments(glyphs)))
                    .in_sight(Sight::at_the_end()),
                5,
            ),
            (
                "feed-scrolled-back",
                Region::new(proving(glyphs).with(sixteen_moments(glyphs)))
                    .in_sight(Sight::from_line(8)),
                13,
            ),
        ];

        for (case, region, rows) in cases {
            let drawn: String = terminal
                .pane(&region, rows)
                .lines
                .iter()
                .map(|line| format!("{}\n", env.paint.line(line)))
                .collect();
            pane_suite.assert_terminal(&env, case, &drawn);
        }
    }

    // Pane receipt over horizon
    for (name, glyphs, cells, rows) in [
        ("unicode-80", Glyphs::Unicode, 78usize, 15usize),
        ("ascii-80", Glyphs::Ascii, 78, 15),
        ("unicode-60", Glyphs::Unicode, 58, 6),
        ("ascii-60", Glyphs::Ascii, 58, 6),
    ] {
        let mut checks = Checklist::default();
        checks.push(
            Found::Holds,
            "criteria",
            "1 of 1 green, red before the work",
        );
        checks.push(
            Found::Holds,
            "baseline",
            "cargo test --workspace still passes",
        );
        checks.push(Found::Holds, "scope", "7 files, 2 of them granted by you");
        checks.push(Found::Holds, "review", "4 findings, 4 answered");
        checks.push(Found::Holds, "event chain", "intact");
        let facts = Fields::new()
            .push_if("cost", "27.1M tokens per verified task, 1 reroute")
            .push_if(
                "changed",
                files_moving("7 files".to_string(), 65, 24, glyphs),
            )
            .push_if("pull request", "#31: https://github.com/acme/repo/pull/31");
        let region = Region::new(
            Doc::new()
                .with(checks)
                .with(facts)
                .with(Horizon { tone: Tone::Done }),
        );
        let look = Look {
            glyphs,
            paint: Paint::Plain,
            width: Width::exact(cells),
            motion: Motion::Moves,
        };
        let drawn: String = Terminal::on(look)
            .pane(&region, rows)
            .lines
            .iter()
            .map(|line| format!("{}\n", Paint::Plain.line(line)))
            .collect();
        pane_suite.assert(format!("receipt.{name}.txt"), &drawn);
    }
}

#[test]
fn screen_markdown_and_html_goldens_match_across_surfaces() {
    let root = suite();
    let scr_suite = root.subdir("screen");

    // 1. Attention goldens
    let refused = "step `intake` failed: session `mock` refused the request (its credential was \
                   refused): Not logged in · Please run /login.";
    let asked = "step `intake` asks 3 questions: nothing is recorded until every one is answered";
    let exits = "`cargo test --workspace` passed at baseline but now exits 101";
    let attention_cases = [
        Attention::key(exits, "a", "go there"),
        Attention::key(refused, "a", "go there").of("RUN-1"),
        Attention::unkeyed(asked).of("RUN-1"),
    ];
    let att_doc = attention_cases.iter().cloned().fold(Doc::new(), Doc::with);
    root.assert("markdown/attention.md", &Markdown::new().draw(&att_doc));
    root.assert("html/attention.html", &Html::new().body(&att_doc));
    for env in ENVIRONMENTS {
        let drawn: String = [78usize, 58]
            .into_iter()
            .flat_map(|cells| {
                attention_cases
                    .iter()
                    .map(move |att| Terminal::on(env.exact_look(cells)).attention(att))
            })
            .map(|row| format!("{}\n", env.paint.line(&row)))
            .collect();
        scr_suite.assert_terminal(&env, "attention", &drawn);
    }

    // 2. Tally, rows, noted, legend, title goldens
    let places =
        |names: &[&str]| -> Vec<String> { names.iter().map(|s| (*s).to_string()).collect() };
    let (needs_you, stalled) = fixtures::status_marks_for_tally();
    let tally_full = Tally::Counted(vec![
        surco_core::components::Count::new(needs_you.clone(), 13),
        surco_core::components::Count::new(stalled.clone(), 1),
    ]);
    let needing = || {
        Tally::Counted(vec![
            surco_core::components::Count::new(needs_you.clone(), 5),
            surco_core::components::Count::new(stalled.clone(), 1),
        ])
    };
    let painted = |env: &Environment, lines: Vec<Line>| -> String {
        lines
            .iter()
            .map(|line| format!("{}\n", env.paint.line(line)))
            .collect()
    };
    let titled = |parts: &[&str]| Region::new(Doc::new()).titled(parts.iter().copied());

    for env in ENVIRONMENTS {
        let tally_rows: Vec<Line> = [78usize, 58]
            .into_iter()
            .flat_map(|cells| {
                [
                    (
                        places(&["acme", "/home/set-up"]),
                        Tally::Counted(Vec::new()),
                    ),
                    (places(&["acme", "workflows"]), Tally::Counted(Vec::new())),
                    (places(&["acme"]), Tally::Uncounted),
                    (places(&["acme", "/cut/worktree"]), needing()),
                ]
                .into_iter()
                .map(move |(trail, tally)| {
                    Terminal::on(env.exact_look(cells)).trail(&trail, &tally)
                })
            })
            .collect();
        scr_suite.assert_terminal(&env, "tally", &painted(&env, tally_rows));

        let notes = [
            "Recorded: approve. On to `pr`.",
            "Nothing to resume: this one waits on a decision. Enter reads it.",
            "Nothing recorded. The run stays waiting on these questions.",
            "RUN-2 resumed, driving forward independently.",
        ];
        let noted_rows: Vec<Line> = [78usize, 58]
            .into_iter()
            .flat_map(|cells| {
                notes.into_iter().map(move |said| {
                    Terminal::on(env.exact_look(cells))
                        .noted(&surco_core::components::Noted::new(Mark::Done, said))
                })
            })
            .collect();
        scr_suite.assert_terminal(&env, "noted", &painted(&env, noted_rows));

        let inner = env.width - 2;
        let att = Attention::key("implement asks at its terminal", "a", "go there").of("PLAN-1");
        let legend = Legend::new()
            .arrows("step")
            .key("s", "stats")
            .key("g", "graph")
            .key("q", "overview, it keeps going");
        let rows = vec![
            Terminal::on(env.exact_look(inner))
                .trail(&places(&["acme", "RUN-1", "plan"]), &tally_full),
            Terminal::on(env.exact_look(env.width)).rule(),
            Terminal::on(env.exact_look(22)).title(&titled(&["steps"]), false),
            Terminal::on(env.exact_look(env.width)).edge(),
            Terminal::on(env.exact_look(inner)).title(&titled(&["plan"]), true),
            Terminal::on(env.exact_look(inner)).attention(&att),
            Terminal::on(env.exact_look(inner)).legend(&legend, &Legend::new()),
        ];
        scr_suite.assert_terminal(&env, "rows", &painted(&env, rows));

        let anywhere = Legend::new().key("/", "anything").key("?", "keys");
        let at_work = Legend::new()
            .key("j k", "step")
            .key("s", "stats")
            .key("g", "graph")
            .key("q", "overview, it keeps going");
        let deciding = Legend::new()
            .key("1 2 3", "answer")
            .key("tab", "next place")
            .arrows("scroll")
            .key("p", "proof")
            .key("d", "decided for you")
            .key("esc", "leave it waiting");
        let legend_rows: Vec<Line> = [118usize, 78, 58]
            .into_iter()
            .flat_map(|cells| {
                let anywhere = &anywhere;
                [at_work.clone(), deciding.clone()]
                    .into_iter()
                    .map(move |l| Terminal::on(env.exact_look(cells)).legend(&l, anywhere))
            })
            .collect();
        scr_suite.assert_terminal(&env, "legend", &painted(&env, legend_rows));

        let titles: [(&[&str], Option<&str>, bool); 5] = [
            (
                &["plan", "prompt"],
                Some("planner on assistant/model-alpha"),
                true,
            ),
            (
                &["implement", "loop"],
                Some("executor on assistant/model-alpha"),
                false,
            ),
            (&["tests", "check"], Some("baseline_compare"), true),
            (&["ship", "gate"], Some("assignee lead"), true),
            (&["build", "bash"], None, true),
        ];
        let title_rows: Vec<Line> = [84usize, 78, 58]
            .into_iter()
            .flat_map(|cells| {
                titles.into_iter().map(move |(parts, edge, focused)| {
                    let region = edge
                        .into_iter()
                        .fold(titled(parts), |region, e| region.edge(e));
                    Terminal::on(env.exact_look(cells)).title(&region, focused)
                })
            })
            .collect();
        scr_suite.assert_terminal(&env, "title", &painted(&env, title_rows));
    }

    // 3. Full screen Markdown & HTML goldens
    for (case, screen) in fixtures::screen_cases() {
        root.assert(
            format!("markdown/{case}.md"),
            &Markdown::new().screen(&screen),
        );
        root.assert(format!("html/{case}.html"), &Html::new().screen(&screen));
    }

    // Keep ALL_ENVIRONMENTS imported/exercised
    let _ = ALL_ENVIRONMENTS.len();
    let _ = StatusMark::new(Mark::Done, "ok");
}
