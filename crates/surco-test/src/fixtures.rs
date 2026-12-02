//! Domain-neutral reusable fixtures and exhaustive [`Doc`] / [`Element`] /
//! [`Screen`] builders for golden suites and property guards.

use std::collections::BTreeMap;
use std::path::PathBuf;

use surco_core::components::{
    Attention, Card, CardBadge, CardBody, Cell, Check, Checklist, ChoiceList, ChoiceRow, Choices,
    Code, Column, Concern, Decision, DecisionOption, Desk, DeskFoot, Diagram, Diffstat, Evidence,
    Feed, FeedRow, Fields, FileRow, FindingList, FindingRow, Fix, Fold, FootRow, Form, FormFoot,
    FormRow, FormStep, FormValue, Found, Gist, Headline, Holds, Horizon, KeyList, Labelled,
    LabelledRow, Lead, Legend, Marked, Meter, MoreFiles, Next, Note, Noted, Overlay, Pane,
    PathNote, Paths, Place, Problem, Prose, RailGroup, RailRow, Refusal, Region, RoundRow,
    RoundState, Row, Said, SameAtAShell, Screen, Section, Segment, SegmentBar, Severity, Side,
    Sight, StatusMark, Survey, SurveyList, SurveyRow, SurveyValue, Table, Tally, Time, Title,
    TypedAnswer, TypedInPlace, TypedRow, Whole, WordChoice, Wordmark,
};
use surco_core::element::{line, text, text_toned};
use surco_core::{
    Align, Block, Component, Doc, Element, Glyphs, Line, Look, Mark, PanelStyle, RenderContext,
    SplitRatio, Tone, TreeNode, badge, bar, divider, grid, hstack, panel, panel_stack, pill,
    spacer, spacer_flex, sparkline, split, tree, vdivider, vstack,
};

/// Example [`Component`] rendering a compact multi-panel status summary.
#[derive(Debug, Clone)]
pub struct SummaryCard {
    pub title: String,
    pub subtitle: String,
    pub ok_count: usize,
    pub warn_count: usize,
}

impl Component for SummaryCard {
    fn render(&self, _cx: &RenderContext) -> Element {
        panel(vstack([
            hstack([
                badge(Tone::Done, format!("{} passed", self.ok_count)).mark(Mark::Done),
                spacer(2),
                badge(Tone::Caution, format!("{} warnings", self.warn_count)).mark(Mark::Caution),
                spacer_flex(),
                pill(Tone::Strong, "ready"),
            ]),
            divider(),
            bar(
                self.ok_count as f64,
                (self.ok_count + self.warn_count).max(1) as f64,
            )
            .label("check ratio")
            .cells(16),
        ]))
        .title(&self.title)
        .subtitle(&self.subtitle)
    }
}

/// Builds a single [`Element`] tree exercising all 14 [`Element`] variants and
/// an embedded [`Component`].
#[must_use]
pub fn all_14_elements() -> Element {
    let summary = SummaryCard {
        title: "Build Summary".to_string(),
        subtitle: "workspace gate".to_string(),
        ok_count: 12,
        warn_count: 2,
    };
    let cx = RenderContext::new(Look::plain());

    let fine_bar = bar(3.0, 4.0).toned(Tone::Done).label("75%").cells(12);
    let seg_bar = Element::bar_segmented([
        Segment::new(StatusMark::new(Mark::Done, "pass"), 3),
        Segment::new(StatusMark::new(Mark::Failed, "fail"), 1),
    ])
    .gapped(true)
    .label("3/4");
    let ratio_bar = Element::bar_ratio(0.5).label("half").cells(10);

    let spark = sparkline([1.0, 3.0, 2.0, 5.0, 4.0, 6.0])
        .toned(Tone::Running)
        .label("latency")
        .cells(6);

    let deps = tree([
        TreeNode::new("surco-core")
            .badge(Tone::Done, "pure")
            .child(
                TreeNode::line(Line::new().push(Tone::Strong, "element"))
                    .annotation(Line::new().push(Tone::Muted, "14 nodes")),
            )
            .child(TreeNode::new("doc").badge(Tone::Muted, "46 blocks")),
        TreeNode::new("surco-web").badge(Tone::Muted, "html"),
    ]);

    let panels = grid(
        2,
        [
            panel(text("Rounded panel body")).title("Rounded"),
            panel_stack([text("Square panel body")])
                .bordered()
                .title("Square"),
            panel(text("Tinted panel body"))
                .style(PanelStyle::tinted())
                .title("Tinted"),
            panel(text_toned(Tone::NeedsYou, "Accent panel body"))
                .style(PanelStyle::accent(Tone::NeedsYou))
                .title("Accent"),
        ],
    )
    .row_gap(1)
    .col_gap(2);

    let split_pane = split(
        panel(text("Left pane")).bordered(),
        panel(text("Right pane")).rounded(),
    )
    .ratio(SplitRatio::percent(40))
    .gap(1)
    .rule(true);

    vstack([
        Element::Empty,
        text("Element tree header").align(Align::Start),
        line(Line::new().push(Tone::Muted, "aligned centered text")).align(Align::Center),
        divider().label("primitives").toned(Tone::Muted),
        hstack([
            badge(Tone::Done, "ok").mark(Mark::Done),
            spacer(1),
            pill(Tone::NeedsYou, "action"),
            spacer(1),
            vdivider().toned(Tone::Faint),
            spacer_flex(),
            fine_bar,
        ]),
        seg_bar,
        ratio_bar,
        spark,
        deps,
        panels,
        split_pane,
        summary.render(&cx),
    ])
    .gap(1)
}

/// Builds a [`Doc`] holding [`all_14_elements`] plus a [`Component`] via
/// [`Doc::with_component`].
#[must_use]
pub fn elements_doc() -> Doc {
    let summary = SummaryCard {
        title: "Component Direct".to_string(),
        subtitle: "rendered via Doc::with_component".to_string(),
        ok_count: 8,
        warn_count: 1,
    };
    let cx = RenderContext::new(Look::plain());
    Doc::new()
        .with_element(all_14_elements())
        .with_component(&summary, &cx)
}

/// Parameterized Surco centered wordmark with version and tagline.
#[must_use]
pub fn wordmark_surco() -> Wordmark {
    Wordmark::centered(["█▀▀ █ █ █▀█ █▀▀ █▀█", "▄▄█ █▄█ █▀▄ █▄▄ █▄█"], "surco")
        .version("0.1.0")
        .tagline("cross-surface design system")
}

/// Parameterized compact kndo wordmark with version.
#[must_use]
pub fn wordmark_kndo() -> Wordmark {
    Wordmark::new(["█▄▀ █▄ █ █▀▄ █▀█", "█ █ █ ▀█ █▄▀ █▄█"], "kndo").version("0.1.0")
}

/// Evolved diagnostic [`Problem`] examples covering `code`, `so`, `fix`
/// (with paste), `Place::note`, and `Fill::Code` wash.
#[must_use]
pub fn problem_evolved_doc() -> Doc {
    let cycle = Problem::tagged(Severity::Error, "cycle", "import cycle across 3 modules")
        .at(Place::new("src/tax.rs", 14, 9)
            .with_source("use crate::b::x;", 10)
            .with_note("closes cycle")
            .washed())
        .so("prevents dead-code elimination")
        .fix(
            Fix::said("extract shared trait into `src/core.rs`").with_paste(
                ["pub trait Shared {", "    fn id(&self) -> u64;", "}"]
                    .into_iter()
                    .map(str::to_string),
            ),
        )
        .help([
            "run `app trace src/tax.rs`".to_string(),
            "see docs/cycles.md".to_string(),
        ]);

    let unused = Problem::tagged(Severity::Warning, "unused", "unused helper `legacy`")
        .so("increases binary size without callers")
        .fix_said("remove `legacy` or export it from `src/lib.rs`");

    Doc::new().with(cycle).with(unused)
}

/// CSS code snippet with `start_line` and word-diff against an older stylesheet.
#[must_use]
pub fn code_css() -> Code {
    Code::whole(
        "styles/theme.css",
        Some("surface tokens".to_string()),
        "/* dark ground */\n.card {\n  background: #15131a;\n  padding: 12px;\n}\n",
    )
    .start_line(10)
    .against(Some(
        "/* dark ground */\n.card {\n  background: #000000;\n  padding: 8px;\n}\n",
    ))
}

/// HTML code snippet with `start_line`.
#[must_use]
pub fn code_html() -> Code {
    Code::whole(
        "templates/card.html",
        Some("status badge".to_string()),
        "<!-- header -->\n<section class=\"panel\" data-tone=\"done\">\n  <span>ok</span>\n</section>\n",
    )
    .start_line(42)
}

/// Collection of [`SegmentBar`] constructors (`new`, `weighted`, `ratio`, `default`).
#[must_use]
pub fn segment_bar_doc() -> Doc {
    let steps = SegmentBar::new([
        StatusMark::new(Mark::Done, "parse"),
        StatusMark::new(Mark::Done, "graph"),
        StatusMark::new(Mark::Running, "analyze"),
        StatusMark::new(Mark::Caution, "warn"),
        StatusMark::new(Mark::Absent, "emit"),
    ])
    .label("3/5 steps");

    let weighted = SegmentBar::weighted([
        Segment::new(StatusMark::new(Mark::Done, "resolved"), 924),
        Segment::new(StatusMark::new(Mark::Failed, "open"), 76),
    ])
    .label("92.4% resolved");

    let ratio = SegmentBar::ratio(0.75).label("75%");
    let empty = SegmentBar::default();

    Doc::new()
        .with(steps)
        .with(weighted)
        .with(ratio)
        .with(empty)
}

/// Domain-neutral [`Desk`] fixture for a release plan.
#[must_use]
pub fn desk_plan() -> Desk {
    let stop = |lead: &str, name: &str, pointed: bool| RailRow::Stop {
        lead: lead.to_string(),
        name: name.to_string(),
        pointed,
    };
    let rail = vec![
        RailGroup {
            title: None,
            rows: vec![
                stop("", "the change", false),
                stop("1", "T001", true),
                stop("", "T002", false),
            ],
        },
        RailGroup {
            title: Some("what it says".to_string()),
            rows: vec![RailRow::Tally {
                what: "decided for you".to_string(),
                count: 2,
                key: Some('d'),
            }],
        },
        RailGroup {
            title: Some("what weighs on it".to_string()),
            rows: vec![RailRow::Weighs("the suite is red at baseline".to_string())],
        },
    ];
    let pane = Pane {
        title: "proof · T001".to_string(),
        edge: Some("step 1 of 1".to_string()),
        place: None,
        doc: Doc::new().with(Block::Lines(vec![
            Line::new()
                .push(Tone::Muted, "tested by    ")
                .plain("the file exists"),
            Line::new()
                .plain("             ")
                .push(Tone::Strong, "test -f made.txt"),
        ])),
        sight: Sight::default(),
    };
    Desk {
        title: vec![
            "plan".to_string(),
            "PLAN-1".to_string(),
            "review".to_string(),
            "2 tasks".to_string(),
        ],
        edge: Some("pending  review".to_string()),
        gist: Some("Make it".to_string()),
        asked: Some("a file the run is about".to_string()),
        rail,
        pane,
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
}

/// Plan desk with typed feedback active at its foot.
#[must_use]
pub fn desk_saying(before: &str) -> Desk {
    let mut saying = desk_plan();
    saying.foot = DeskFoot {
        question: "Approve the plan: Add explicit per-user global plugin installation alongside \
                   project-level installs?"
            .to_string(),
        row: FootRow::Saying {
            chosen: ChoiceRow {
                name: "adjust".to_string(),
                said: Some(
                    "Back to `plan`: sends what you say, and asks again once it completes"
                        .to_string(),
                ),
                cost: None,
                key: None,
            },
            asks: "what should change?".to_string(),
            typed: TypedRow {
                prompt: "> ".to_string(),
                before: before.to_string(),
                after: String::new(),
            },
            refused: None,
        },
        legend: Legend::new(),
    };
    saying
}

/// Domain-neutral [`TypedAnswer`] with existing default value.
#[must_use]
pub fn typed_answer_named() -> TypedAnswer {
    TypedAnswer {
        asked: Line::new()
            .push(Tone::Strong, "project name")
            .push(Tone::Muted, " (enter keeps `acme`)"),
        typed: TypedRow {
            prompt: "> ".to_string(),
            before: "acme-".to_string(),
            after: "tui".to_string(),
        },
        placeholder: None,
        hint: None,
    }
}

/// Domain-neutral [`TypedAnswer`] with placeholder and hint.
#[must_use]
pub fn typed_answer_requested() -> TypedAnswer {
    TypedAnswer {
        asked: Line::new().push(Tone::Strong, "What do you want to build?"),
        typed: TypedRow::new("> "),
        placeholder: Some("add support for installing a plugin globally".to_string()),
        hint: Some("this becomes the brief; asks before deciding for you".to_string()),
    }
}

/// Domain-neutral [`WordChoice`] (`modes`).
#[must_use]
pub fn word_choice_modes() -> WordChoice {
    WordChoice {
        words: vec![
            "quick".to_string(),
            "standard".to_string(),
            "full".to_string(),
        ],
        chosen: 1,
        focused: true,
    }
}

/// Domain-neutral [`WordChoice`] (`adapters`).
#[must_use]
pub fn word_choice_adapters() -> WordChoice {
    WordChoice {
        words: vec![
            "as configured in settings.yaml".to_string(),
            "assistant-a".to_string(),
            "assistant-b".to_string(),
        ],
        chosen: 0,
        focused: false,
    }
}

/// Domain-neutral [`ChoiceList`] (`shapes`).
#[must_use]
pub fn choice_list_shapes() -> ChoiceList {
    let shape = |name: &str, said: &str| ChoiceRow {
        name: name.to_string(),
        said: Some(said.to_string()),
        cost: None,
        key: None,
    };
    ChoiceList {
        choices: Some(Choices {
            rows: vec![
                shape("one-step", "one command whose exit code is the check"),
                shape("lint-fix", "a check, and a step that fixes what it finds"),
            ],
            at: 1,
        }),
        filter: Some("n".to_string()),
        legend: Legend::new()
            .arrows("choose")
            .key("enter", "answer")
            .key("esc", "take the first"),
    }
}

/// Domain-neutral [`ChoiceList`] (`palette`).
#[must_use]
pub fn choice_list_palette() -> ChoiceList {
    let rows: Vec<ChoiceRow> = [
        "stop it and everything under it",
        "what it cost, and where its time went",
        "draw its graph",
        "the whole page, in a browser",
        "the run's whole chronicle",
        "start a new run",
        "this repository's runs",
        "the workflows you can run",
        "check tools, git, forge, plugins",
        "remove orphaned checkouts",
        "the shape of every document",
    ]
    .into_iter()
    .map(ChoiceRow::new)
    .collect();
    ChoiceList {
        choices: Some(Choices::new(rows)),
        filter: None,
        legend: Legend::new(),
    }
}

/// Domain-neutral [`Form`] (`new-run`).
#[must_use]
pub fn form_new_run() -> Form {
    let workflow = |name: &str, does: &str| ChoiceRow {
        name: name.to_string(),
        said: Some(does.to_string()),
        cost: None,
        key: None,
    };
    let workflows = Choices {
        rows: vec![
            workflow(
                "acme/release",
                "the full cycle: questions, plan, tests, work, review, PR",
            ),
            workflow("lint-fix", "lint and format, with one fix round"),
            workflow("run-tasks", "a tasks document you wrote by hand"),
        ],
        at: 0,
    };
    let pending = StatusMark::new(Mark::Absent, "pending");
    let skipped = StatusMark::new(Mark::Skipped, "skipped");
    let what_runs = FormFoot {
        heading: Line::new().push(Tone::Muted, "what runs"),
        strokes: vec![
            FormStep::new("intake", pending.clone()),
            FormStep::new("plan", pending.clone()),
            FormStep::new("review", skipped),
            FormStep::new("ship", pending),
        ],
        said: vec![
            Line::new().plain("intake plan ship"),
            Line::new().plain("it stops for you at ship"),
        ],
    };
    Form {
        asked: Some(Line::new().push(Tone::Strong, "What do you want to build?")),
        hint: Some(
            "this becomes the brief; release asks only what it cannot decide for you".into(),
        ),
        rows: vec![
            FormRow {
                label: None,
                value: FormValue::Typed {
                    typed: TypedRow::new("> ").before("add support"),
                    placeholder: None,
                },
                description: None,
                refusal: None,
            },
            FormRow {
                label: Some(Line::new().push(Tone::Muted, "workflow")),
                value: FormValue::Listed(workflows),
                description: None,
                refusal: None,
            },
            FormRow {
                label: Some(Line::new().push(Tone::Muted, "mode")),
                value: FormValue::Words(WordChoice::new([
                    "quick".into(),
                    "standard".into(),
                    "full".into(),
                ])),
                description: None,
                refusal: None,
            },
            FormRow {
                label: Some(Line::new().push(Tone::Muted, "adapter")),
                value: FormValue::Words(WordChoice::new([
                    "as configured in settings.yaml".into(),
                    "assistant-a".into(),
                    "assistant-b".into(),
                ])),
                description: None,
                refusal: None,
            },
        ],
        focus: Some(0),
        foot: Some(what_runs),
    }
}

/// Domain-neutral [`Form`] (`an-input`).
#[must_use]
pub fn form_an_input() -> Form {
    let mut form = form_new_run();
    form.rows[2] = FormRow {
        label: Some(Line::new().push(Tone::Muted, "tasks (document, required)")),
        value: FormValue::Typed {
            typed: TypedRow::new("> "),
            placeholder: None,
        },
        description: Some("Tasks document YAML, relative to the repository root.".to_string()),
        refusal: None,
    };
    form.focus = Some(2);
    form
}

/// Domain-neutral [`Survey`] fixture.
#[must_use]
pub fn survey_fixture() -> Survey {
    let changed = SurveyRow::new(
        Mark::Done,
        "executor",
        SurveyValue::Chosen(WordChoice {
            words: vec!["assistant-a".to_string(), "assistant-b".to_string()],
            chosen: 0,
            focused: true,
        }),
    )
    .pointed(true)
    .typed(
        TypedInPlace::new("model", TypedRow::new("> "), 20)
            .hint("enter with none leaves it to the adapter"),
    );

    Survey::new(Line::new().plain("enter write config · esc keep current"))
        .said(Line::new().push(
            Tone::Muted,
            "This repository has no workspace config. Nothing is written until you say so.",
        ))
        .list(
            SurveyList::new("what this repository is")
                .row(SurveyRow::new(
                    Mark::Done,
                    "name",
                    SurveyValue::Found("acme".into()),
                ))
                .row(SurveyRow::new(
                    Mark::Done,
                    "language",
                    SurveyValue::Found("rust".into()),
                ))
                .row(SurveyRow::new(
                    Mark::Done,
                    "suite",
                    SurveyValue::Found("cargo test".into()),
                )),
        )
        .list(
            SurveyList::new("who does the work")
                .row(SurveyRow::new(
                    Mark::Done,
                    "planner",
                    SurveyValue::Composed(Line::new().plain("assistant-a")),
                ))
                .row(changed)
                .row(SurveyRow::new(
                    Mark::Done,
                    "verifier",
                    SurveyValue::Composed(Line::new().plain("assistant-a")),
                )),
        )
}

fn card_option(name: &str, said: &str, cost: Option<&str>) -> ChoiceRow {
    ChoiceRow {
        name: name.to_string(),
        said: Some(said.to_string()),
        cost: cost.map(str::to_string),
        key: None,
    }
}

/// Domain-neutral [`Card`] helper.
#[must_use]
pub fn card_with_body(body: CardBody, legend: Legend) -> Card {
    Card {
        question: "plan `T001` needs a decision".to_string(),
        edge: Some("review-gate · PLAN-1".to_string()),
        about: vec!["the tasks document the planner handed over".to_string()],
        blocks: Vec::new(),
        badge: None,
        body,
        legend,
    }
}

/// Card in choosing state.
#[must_use]
pub fn card_choosing() -> Card {
    card_with_body(
        CardBody::Choosing {
            choices: Choices {
                rows: vec![
                    card_option("approve", "On to `implement`", None),
                    card_option(
                        "adjust",
                        "Back to `plan`: sends what you say",
                        Some("one more planning session"),
                    ),
                    card_option("abort", "Pause here: nothing runs", None),
                ],
                at: 1,
            },
            then: Some("plan, then this gate asks again".to_string()),
        },
        Legend::new()
            .arrows("choose")
            .key("enter", "answer")
            .key("esc", "leave it waiting"),
    )
}

/// Card in saying (inline edit + refusal) state.
#[must_use]
pub fn card_saying() -> Card {
    card_with_body(
        CardBody::Saying {
            choices: Choices {
                rows: vec![
                    card_option("approve", "On to `implement`", None),
                    card_option("adjust", "Back to `plan`: sends what you say", None),
                    card_option("abort", "Pause here: nothing runs", None),
                ],
                at: 1,
            },
            asks: "what should the plan change".to_string(),
            typed: TypedRow {
                prompt: "> ".to_string(),
                before: "split the second task".to_string(),
                after: " in two".to_string(),
            },
            refused: Some("this option needs an answer".to_string()),
        },
        Legend::new().key("enter", "send it").key("esc", "go back"),
    )
}

/// Card in round state, plus embedded block and verification badge.
#[must_use]
pub fn card_round() -> Card {
    Card {
        question: "plan `T001` needs a decision".to_string(),
        edge: Some("review-gate · PLAN-1".to_string()),
        about: vec!["the tasks document the planner handed over".to_string()],
        blocks: vec![Prose::new("verified against workspace constraints").into()],
        badge: Some(CardBadge::verified("tree-sitter 0 errors")),
        body: CardBody::Round(vec![
            RoundRow::answered("What changed?", "one thing"),
            RoundRow {
                asked: "Any risk?".to_string(),
                note: Some("optional, assumes none".to_string()),
                status: None,
                state: RoundState::Typing {
                    typed: TypedRow::new("> ").before("the cache"),
                    refused: vec!["say what it risks".to_string()],
                },
            },
            RoundRow::ahead("How deep?"),
        ]),
        legend: Legend::new()
            .key("enter", "answer")
            .key("esc", "leave it for later"),
    }
}

/// Domain-neutral [`Card`] with 8 options for pane/short-row tests.
#[must_use]
pub fn card_eight_rows() -> Vec<ChoiceRow> {
    ["a", "b", "c", "d", "e", "f", "g", "h"]
        .into_iter()
        .map(|name| card_option(name, "does it", None))
        .collect()
}

/// Domain-neutral scope card for screen-foot goldens.
#[must_use]
pub fn card_scope() -> Card {
    Card {
        question: "It asks to touch crates/cli/src/commands/plugin_audit.rs".to_string(),
        edge: Some("implement".to_string()),
        about: vec![
            "The target-aware vendor_dir and plugins_root APIs are used by project-local plugin \
             audit; this path must retain its existing project behavior and compile after \
             changing the shared helpers."
                .to_string(),
        ],
        blocks: Vec::new(),
        badge: None,
        body: CardBody::Choosing {
            choices: Choices {
                rows: vec![
                    card_option(
                        "grant",
                        "the task may also touch this path, and goes on",
                        None,
                    ),
                    card_option("deny", "the task goes on within the scope it has", None),
                ],
                at: 0,
            },
            then: Some("implement, then review".to_string()),
        },
        legend: Legend::new(),
    }
}

const Q_WHERE: &str = "What does global mean in terms of where a plugin is installed and which \
                       users or projects can access it?";
const Q_HOW: &str = "How should someone request a global installation, and how does that differ \
                     from project-level installation?";
const Q_BESIDE: &str = "How should global installations interact with project-level plugins, \
                        including precedence and conflicts?";
const Q_ASSUMED: &str =
    "optional, assumes Independent stores and locks; each operation affects the selected target";

fn picked_round_row(asked: &str, values: &[&str]) -> RoundRow {
    let rows: Vec<ChoiceRow> = values.iter().map(|name| ChoiceRow::new(*name)).collect();
    RoundRow::picking(asked, Some(Choices::new(rows)))
}

/// Round card asking the first question (`ask`).
#[must_use]
pub fn card_ask() -> Card {
    Card::new(
        "wizard asks",
        CardBody::Round(vec![
            picked_round_row(
                Q_WHERE,
                &[
                    "The current user's platform data directory, shared by that user's projects",
                    "A fixed home-directory path such as ~/.config/acme",
                    "A machine-wide directory shared across users",
                ],
            ),
            RoundRow::ahead(Q_HOW),
            RoundRow::ahead(Q_BESIDE).note(Q_ASSUMED),
        ]),
    )
    .edge("ASK-1")
}

/// Round card after the first question is answered (`ask-answered`).
#[must_use]
pub fn card_ask_answered() -> Card {
    let said = "The current user's platform data directory, shared by that user's projects";
    Card::new(
        "wizard asks",
        CardBody::Round(vec![
            RoundRow::answered(Q_WHERE, said),
            picked_round_row(
                Q_HOW,
                &[
                    "--global on plugin add, update, remove and list",
                    "A separate plugin global command group",
                    "A global-by-default install",
                ],
            ),
            RoundRow::ahead(Q_BESIDE).note(Q_ASSUMED),
        ]),
    )
    .edge("ASK-1")
}

/// Round card with a validation refusal (`ask-refused`).
#[must_use]
pub fn card_ask_refused() -> Card {
    Card::new(
        "ask asks",
        CardBody::Round(vec![
            RoundRow {
                asked: "What is the release called?".to_string(),
                note: None,
                status: None,
                state: RoundState::Typing {
                    typed: TypedRow::new("> ").before("Spring release"),
                    refused: vec!["this question is `required` and nothing answers it".to_string()],
                },
            },
            RoundRow::ahead("Which environment?").note("optional, assumes staging"),
        ]),
    )
    .edge("REF-1")
}

/// Domain-neutral [`FindingList`] (`posted`).
#[must_use]
pub fn finding_list_posted() -> FindingList {
    FindingList::new(vec![
        FindingRow::new(
            Mark::Caution,
            "major",
            "Global plugin paths ignore the configured ACME_HOME",
        ),
        FindingRow::new(
            Mark::Caution,
            "major",
            "Global plugin commands ignore the configured ACME_HOME state root",
        ),
        FindingRow::new(
            Mark::Absent,
            "minor",
            "Plugin audit cannot inspect globally installed plugins",
        ),
        FindingRow::new(
            Mark::Failed,
            "blocking",
            "Plugin target API shapes are defined outside the declared file",
        ),
    ])
    .pointing_at(0)
}

/// Domain-neutral [`FindingList`] (`answered`).
#[must_use]
pub fn finding_list_answered() -> FindingList {
    let mut list = finding_list_posted().pointing_at(1);
    list.rows[0] = list.rows[0].clone().answered(
        "fixed: Global plugin paths now use the shared user_state_root resolver, which honors ACME_HOME.",
    );
    list.rows[3] = list.rows[3].clone().answered(
        "fixed: PluginTarget and its path functions are now defined in crates/cli/src/plugin.rs.",
    );
    list
}

/// Domain-neutral [`Meter`] (`waited-on-you`).
#[must_use]
pub fn meter_waited_on_you() -> Meter {
    let mut bars = vec![220_000.0, 112_000.0, 635_000.0];
    bars.resize(15, 0.0);
    Meter {
        count: "967k tokens".to_string(),
        bars,
        times: vec![
            Time {
                figure: "2m34s".to_string(),
                label: "at work".to_string(),
                by_person: false,
            },
            Time {
                figure: "5m00s".to_string(),
                label: "waiting on you".to_string(),
                by_person: true,
            },
        ],
    }
}

/// Domain-neutral [`Meter`] (`spent-nothing`).
#[must_use]
pub fn meter_spent_nothing() -> Meter {
    Meter {
        count: "0 tokens".to_string(),
        bars: vec![0.0],
        times: vec![Time {
            figure: "45s".to_string(),
            label: "at work".to_string(),
            by_person: false,
        }],
    }
}

/// Domain-neutral [`Feed`] (`scrolled-back`).
#[must_use]
pub fn feed_scrolled_back() -> Feed {
    let rows = [
        "search  global plugin",
        "read    crates/cli/src/plugin.rs",
        "read    crates/cli/src/commands/plugin.rs",
        "read    crates/testkit/src/bin.rs",
        "edit    crates/cli/src/plugin.rs",
        "edit    crates/cli/src/cli/plugin.rs",
        "edit    crates/cli/src/commands/plugin.rs",
        "edit    crates/cli/src/cli/dispatch.rs",
    ];
    Feed {
        rows: rows
            .into_iter()
            .map(|row| Line::new().plain(row))
            .map(FeedRow::of)
            .collect(),
        before: 4,
        after: 4,
    }
}

/// Domain-neutral [`Feed`] (`at-its-end`).
#[must_use]
pub fn feed_at_its_end(glyphs: Glyphs) -> Feed {
    let sep = glyphs.sep();
    let rows = [
        format!(
            "global-plugin-install post: cargo test --workspace {sep} red {sep} 3 of 412 failed in 1m31s"
        ),
        "running: attempt 2".to_string(),
        format!("session opened on model-alpha {sep} fence widened to 1 root"),
        "run     cargo test --workspace --test plugin_global_spec global_plugin_commands_use_the_global_root"
            .to_string(),
    ];
    Feed {
        rows: rows
            .into_iter()
            .map(|row| Line::new().plain(row))
            .chain([Line::new().push(Tone::Strong, "edit    crates/cli/src/plugin.rs")])
            .map(FeedRow::of)
            .collect(),
        before: 3,
        after: 0,
    }
}

/// Domain-neutral [`KeyList`] (`help`).
#[must_use]
pub fn key_list_help() -> KeyList {
    KeyList {
        said: Some("You never have to remember more than this.".to_string()),
        keys: Legend::new()
            .key(
                "/",
                "anything: only what can be done here, with its command",
            )
            .key("n", "start a new run, wherever no prompt stands")
            .key("j k", "move; the footer always says what they move")
            .key("pgup pgdn", "scroll the pane a page at a time")
            .key("enter", "open, answer, confirm")
            .key("esc", "one step back; what it leaves stays waiting")
            .key("a", "go to what needs you")
            .key("f", "follow what the run is doing")
            .key("s g", "what it cost, its graph")
            .key("c", "stop it and everything under it")
            .key("o", "the whole page, in a browser")
            .key("q", "go to the list; it keeps going")
            .key("ctrl-c", "leave: every run keeps going without this window"),
    }
}

/// Domain-neutral `SameAtAShell` (`closing`).
#[must_use]
pub fn same_closing() -> SameAtAShell {
    SameAtAShell(vec!["acme release close REL-1".to_string()])
}

/// Domain-neutral `SameAtAShell` (`installing`).
#[must_use]
pub fn same_installing() -> SameAtAShell {
    SameAtAShell(vec![
        "acme plugin add https://github.com/acme/plugins//packs/starter@v0.1.0".to_string(),
        "acme init".to_string(),
    ])
}

/// Domain-neutral [`Decision`] (resolved locally).
#[must_use]
pub fn decision_here() -> Decision {
    let options = vec![
        DecisionOption::new("approve")
            .label("builds the plan")
            .tradeoff("its tasks run, a step at a time"),
        DecisionOption::new("adjust")
            .label("Back to `plan`")
            .tradeoff("the plan is written again with what you say")
            .asks("what should change?"),
    ];
    let commands = BTreeMap::from([
        (
            "approve".to_string(),
            "acme gate resolve PLAN-1 approve".to_string(),
        ),
        (
            "adjust".to_string(),
            "acme gate resolve PLAN-1 adjust --text \"<answer>\"".to_string(),
        ),
    ]);
    Decision {
        chosen: surco_core::components::Chosen::Here { commands },
        options,
        otherwise: vec![(
            "acme release close REL-1".to_string(),
            "closes it for good".to_string(),
        )],
    }
}

/// Domain-neutral [`Decision`] resolved on a code forge.
#[must_use]
pub fn decision_on_forge() -> Decision {
    Decision {
        chosen: surco_core::components::Chosen::OnTheForge {
            forge: "GitHub".to_string(),
            elsewhere: "on the machine that holds the run".to_string(),
        },
        options: vec![
            DecisionOption::new("approve")
                .label("approve this pull request")
                .tradeoff("the run goes on"),
            DecisionOption::new("close")
                .label("close this pull request")
                .tradeoff("nothing runs; this decision stays open"),
        ],
        otherwise: vec![(
            "acme release resume REL-1".to_string(),
            "reads the answer and acts on it".to_string(),
        )],
    }
}

/// Returns domain-neutral `needs_you` and `stalled` [`StatusMark`] values.
#[must_use]
pub fn status_marks_for_tally() -> (StatusMark, StatusMark) {
    (
        StatusMark::new(Mark::NeedsYou, "needs you").with_plural("need you"),
        StatusMark::new(Mark::Caution, "stalled"),
    )
}

/// Domain-neutral [`Screen`] suite (`run`, `noted`, `far`, `metered`, `quiet`).
#[must_use]
pub fn screen_run() -> Screen {
    let lines = |rows: &[&str]| -> Doc {
        Doc::new().with(
            rows.iter()
                .map(|row| Line::new().plain(*row))
                .collect::<Vec<_>>(),
        )
    };
    let rail = lines(&[
        "intake  36s",
        "brief   22s",
        "plan",
        "spec",
        "approve",
        "implement",
        "review",
        "lint",
        "tests",
        "ship",
        "pr",
    ]);
    let help = lines(&[
        "/      anything: only what can be done here",
        "n      start a new run, from anywhere",
        "esc    one step back; what it leaves stays waiting",
        "q      leave: every run keeps going",
    ]);
    let work = lines(&[
        "what it is doing, 10 calls",
        "read crates/cli/src/commands/plugin.rs",
        "read crates/cli/src/cli/plugin.rs",
        "read crates/engine/src/catalog.rs",
        "",
        "what it hands over",
        "tasks, not yet",
    ]);
    let about = Doc::new()
        .with(
            Headline::new(Mark::Running, "release (standard)", "running")
                .fact("for 7m34s")
                .edge("RUN-1"),
        )
        .with(SegmentBar::new([
            StatusMark::new(Mark::Done, "intake"),
            StatusMark::new(Mark::Done, "brief"),
            StatusMark::new(Mark::Running, "plan"),
            StatusMark::new(Mark::Absent, "implement"),
            StatusMark::new(Mark::Absent, "ship"),
        ]))
        .with(Gist::new("nothing needs you: it is moving"));

    let (needs_you, stalled) = status_marks_for_tally();
    Screen::new(Region::new(work).titled(["plan"]))
        .trail(["acme", "RUN-1", "plan"])
        .tally(needs_you, 13)
        .tally(stalled, 1)
        .about(about)
        .side(Side::left(Region::new(rail).titled(["steps"])))
        .attention(Attention::key("implement asks at its terminal", "a", "go there").of("PLAN-1"))
        .legend(
            Legend::new()
                .arrows("step")
                .key("s", "stats")
                .key("g", "graph")
                .key("q", "overview, it keeps going"),
        )
        .overlay(Overlay::new("keys", help).legend(Legend::new().key("esc", "back")))
}

/// Noted variant of [`screen_run`].
#[must_use]
pub fn screen_noted() -> Screen {
    screen_run().noted(Noted::new(Mark::Done, "Recorded: approve. On to `pr`."))
}

/// Far-keys + title-edge variant of [`screen_run`].
#[must_use]
pub fn screen_far() -> Screen {
    let mut screen = screen_run().anywhere(Legend::new().key("/", "anything").key("?", "keys"));
    screen.main = screen
        .main
        .titled(["plan", "prompt"])
        .edge("planner on assistant/model-alpha");
    screen.overlay = None;
    screen
}

/// Metered variant of [`screen_far`].
#[must_use]
pub fn screen_metered() -> Screen {
    screen_far().meter(meter_waited_on_you())
}

/// Quiet (empty counted tally, no attention/overlay) variant of [`screen_run`].
#[must_use]
pub fn screen_quiet() -> Screen {
    let mut screen = screen_run().with_tally(Tally::Counted(Vec::new()));
    screen.attention = None;
    screen.overlay = None;
    screen
}

/// Returns all 5 domain-neutral [`Screen`] cases for guard and golden checks.
#[must_use]
pub fn screen_cases() -> [(&'static str, Screen); 5] {
    [
        ("screen", screen_run()),
        ("screen-noted", screen_noted()),
        ("screen-far", screen_far()),
        ("screen-meter", screen_metered()),
        ("screen-nothing-needs-you", screen_quiet()),
    ]
}

/// Exhaustive domain-neutral catalog [`Doc`] containing all 46 [`Block`]
/// variants and all 14 [`Element`] variants.
#[must_use]
pub fn catalog() -> Doc {
    let mut opening_checks = Checklist::default();
    opening_checks.push(Found::Holds, "git", "commits as Ada <ada@example.com>");
    opening_checks.push(Found::Caution, "forge", "github acme/web, reachable");
    opening_checks.push(Found::NotApplicable, "review", "no fan-out review");

    let mut readiness = Checklist::default().folded("healthy");
    readiness.push_check(
        Check::new(Found::Holds, "assistant-a", "healthy (2.1.302)").brief("assistant-a 2.1.302"),
    );
    readiness.push(Found::Holds, "git", "commits as Ada <ada@example.com>");
    readiness.push_check(
        Check::new(
            Found::Caution,
            "first run",
            "a new binary's first run takes 469 ms here, its next 2 ms",
        )
        .so("macOS assesses each new executable before its first run")
        .fix(Fix::said(
            "add the terminal under Developer Tools, then open it again",
        )),
    );
    readiness.push_check(
        Check::new(
            Found::Problem,
            "runners",
            "none declared, and `lint-fix` needs one",
        )
        .fix(Fix {
            said: "declare a runner in .acme/config.yaml:".to_string(),
            paste: vec![
                "runners:".to_string(),
                "  implementer:".to_string(),
                "    - { adapter: assistant-a }".to_string(),
            ],
        }),
    );

    let evidence = Evidence {
        tail: (1..=3).map(|n| format!("line {n}")).collect(),
        whole: Some(Whole::Command("acme status PLAN-1 --step lint".to_string())),
        kept: None,
    };

    let diffstat = Diffstat::new()
        .file(FileRow::new("crates/cli/src/plugin.rs", 142, 38))
        .file(FileRow::new("docs/notes.md", 38, 0))
        .more(MoreFiles::new(7, 232, 49));

    let label = |words: &str, tone: Tone| Line::new().plain("  ").push(tone, words);
    let labelled = Labelled {
        rows: vec![
            LabelledRow {
                label: label("tokens per run", Tone::Muted),
                value: Some("2.00M".to_string()),
            },
            LabelledRow {
                label: label("spent", Tone::Muted),
                value: Some("1.94M".to_string()),
            },
            LabelledRow {
                label: label("it wants more to review what it built", Tone::Plain),
                value: None,
            },
        ],
    };

    let table = Table {
        columns: vec![
            Column::new("step", Holds::Words),
            Column::new("task", Holds::Id),
            Column::new("status", Holds::Rest),
        ],
        rows: vec![Row {
            mark: Some(Mark::Running),
            cells: vec![
                Cell::plain("1"),
                Cell::around("pkg ", "cli-global", " target"),
                Cell::plain("Global and project flags"),
            ],
        }],
    };

    let paths = Paths {
        heading: "outside the declared globs:".to_string(),
        paths: vec![
            PathNote {
                path: PathBuf::from("src/main.rs"),
                reason: None,
            },
            PathNote {
                path: PathBuf::from("Cargo.lock"),
                reason: Some("the lock file".to_string()),
            },
        ],
    };

    let installed = {
        let mut checks = Checklist::default().pointing_at("acme/review");
        checks.push(
            Found::Holds,
            "acme/lint",
            "v1.2.0 (3f9c2e1), as its lock records it",
        );
        checks.push(
            Found::Caution,
            "acme/review",
            "v0.4.0 (91ab7d0), modified: its files no longer match its lock",
        );
        checks
    };

    let moved_through = |on: bool| -> Section {
        let (name, does) = if on {
            ("lint-fix", "a check, and an agent that fixes what it finds")
        } else {
            (
                "tasks",
                "a plan of tasks, and an agent that works through them",
            )
        };
        Section::new(
            Line::new()
                .push(Tone::Strong, name)
                .plain(format!(": {does}")),
        )
        .lead(Lead::Pointer { on })
        .with(Fields::new().push_if("run", format!("acme run {name}")))
    };

    let seg_steps = SegmentBar::new([
        StatusMark::new(Mark::Done, "intake"),
        StatusMark::new(Mark::Done, "brief"),
        StatusMark::new(Mark::Running, "plan"),
        StatusMark::new(Mark::Caution, "review"),
        StatusMark::new(Mark::Skipped, "lint"),
        StatusMark::new(Mark::Absent, "ship"),
    ])
    .label("plan 3/6");

    Doc::new()
        .with(
            Title::named(Line::new().push(Tone::Strong, "plan"))
                .fact("4 tasks in 3 steps")
                .fact("2 risks"),
        )
        .with(
            Headline::new(Mark::NeedsYou, "release (standard)", "needs you")
                .fact("for 32m10s")
                .edge("PLAN-1"),
        )
        .with(seg_steps)
        .with(Gist::new(
            "review-gate asks you to approve the plan before anything is built.",
        ))
        .with(Prose::new(
            "Then the run builds the change and checks what it built.",
        ))
        .with(Block::Heading("what it found".to_string()))
        .with(opening_checks)
        .with(Marked::new(
            Mark::Caution,
            ["A name with a newline in it breaks the line it is printed on.".to_string()],
        ))
        .with(Concern {
            fact: "the budget sits under this workflow's usual spend".to_string(),
            so: "the run may stop before it finishes".to_string(),
            fix: Fix::said("raise `limits.max_tokens_per_run`"),
        })
        .with(
            Section::new(
                Line::new()
                    .push(Tone::Strong, "step `lint`")
                    .plain(": exit 101"),
            )
            .lead(Lead::Mark(Mark::Failed))
            .with(evidence)
            .with(Said(vec![
                "error: unused import".to_string(),
                "  --> src/lib.rs:3:5".to_string(),
            ])),
        )
        .with(
            Problem::tagged(Severity::Error, "schema", "step `fix`: unknown key `promt` for a `prompt` step")
                .at(
                    Place::new(".acme/workflows/lint-fix.yaml", 9, 5)
                        .with_source("    promt: \"Fix what lint reported.\"", 5)
                        .with_note("unknown field")
                        .washed(),
                )
                .so("workflow fails validation before execution")
                .fix_said("rename `promt` to `prompt`")
                .help([
                    "did you mean `prompt`?".to_string(),
                    "`acme schema workflow` lists every key".to_string(),
                ]),
        )
        .with(Problem::warning(
            "the program `cargo-nextest` is not on this machine's PATH",
        ))
        .with(
            Refusal::new("no run is called `RUN-99`; did you mean `RUN-1`?")
                .detail("looked in ~/.config/acme/runs"),
        )
        .with(readiness)
        .with(paths)
        .with(Fold::new(
            Section::new(Line::new().push(Tone::Strong, "T001").plain(": Make it"))
                .with(Prose::new("the file exists")),
        ))
        .with(Block::Markdown(
            "A change **in Markdown**, with `code`.\n\n- an item\n\n```rust\nfn main() {}\n```"
                .to_string(),
        ))
        .with(Diagram::of("graph LR\n  plan --> build"))
        .with(Diagram::of(
            "graph TD\n  subgraph checks\n    lint\n    test\n  end\n  build --> checks\n  checks --> ship\n  lint -.-> fix",
        ))
        .with(Code::whole(
            "src/lib.rs",
            Some("the change".to_string()),
            "pub fn greet() {}\n",
        ))
        .with(
            Code::whole(
                "src/greet.rs",
                Some("greets the person by name".to_string()),
                "pub fn hello(name: &str) -> String;",
            )
            .within(["hello"])
            .against(Some("pub fn hello() -> String;")),
        )
        .with(code_css())
        .with(code_html())
        .with(table)
        .with(diffstat)
        .with(Block::Lines(vec![
            Line::new().plain("  a line a page composed itself"),
        ]))
        .with(Block::Rows(vec![
            Line::new()
                .plain("  a row a pointer moves along, cut where it passes the edge it stands at"),
            Line::new().plain("  the next row"),
        ]))
        .with(decision_here())
        .with(decision_on_forge())
        .with(Note::new("the run holds its own state on disk."))
        .with(Fields::new().push_if("tokens", "20.2k spent"))
        .with(labelled)
        .with(Next {
            steps: vec![("acme status PLAN-1".to_string(), "where it stands".to_string())],
        })
        .with(Block::Heading("on a screen".to_string()))
        .with(
            Legend::new()
                .arrows("move")
                .key("enter", "open")
                .key("n", "new run")
                .key("x", "close")
                .key("q", "quit"),
        )
        .with(Attention::command(
            "the plan waits for approval",
            "acme gate resolve PLAN-1 approve",
        ))
        .with(Attention::key("the plan waits for approval", "a", "go there"))
        .with(
            Attention::key(
                "the suite passed at baseline and now exits 101",
                "a",
                "go there",
            )
            .of("RUN-1"),
        )
        .with(Attention::elsewhere("step `implement` asks at its terminal"))
        .with(
            Attention::unkeyed(
                "step `intake` asks 3 questions: nothing is recorded until every one is answered",
            )
            .of("RUN-1"),
        )
        .with(Noted::new(Mark::Done, "Recorded: approve. On to `pr`."))
        .with(card_choosing())
        .with(desk_plan())
        .with(typed_answer_requested())
        .with(word_choice_modes())
        .with(form_new_run())
        .with(survey_fixture())
        .with(same_installing())
        .with(choice_list_shapes())
        .with(key_list_help())
        .with(moved_through(true))
        .with(moved_through(false))
        .with(installed)
        .with(finding_list_answered())
        .with(feed_scrolled_back())
        .with(meter_waited_on_you())
        .with(wordmark_surco())
        .with(Horizon { tone: Tone::Done })
        .with(Block::Element(all_14_elements()))
}
