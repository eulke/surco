//! Component Storybook catalog rendering across `surco-cli`, `surco-web`, and `surco-markdown`.

use serde::{Deserialize, Serialize};
use surco_cli::Terminal;
use surco_core::components::{
    Attention, Card, CardBadge, Cell, Checklist, ChoiceList, ChoiceRow, Choices, Code, Column,
    Concern, Diagram, Diffstat, Evidence, Feed, FeedRow, Fields, FileRow, FindingList, FindingRow,
    Fix, Fold, Found, Gist, Headline, Holds, Horizon, KeyList, Labelled, LabelledRow, Legend,
    Marked, Meter, MoreFiles, Next, Note, Noted, PathNote, Paths, Place, Problem, Prose, Refusal,
    Row, Said, SameAtAShell, Section, Segment, SegmentBar, Severity, StatusMark, Table, Title,
    TypedAnswer, TypedRow, Whole, WordChoice, Wordmark,
};
use surco_core::element::{
    badge, bar, divider, grid, hstack, panel, pill, spacer, spacer_flex, sparkline, split, text,
    tree, vstack,
};
use surco_core::{
    Block, Doc, Glyphs, Ground, Layer, Line, Look, Mark, Motion, Paint, PanelStyle, SplitRatio,
    Surface, Theme, Tone, TreeNode, Width,
};
use surco_markdown::Markdown;
use surco_web::Html;

use crate::ansi_html::lines_to_html;

/// A single Storybook component or element entry rendered across all 3 core surfaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorybookEntry {
    pub id: String,
    pub category: String,
    pub title: String,
    pub summary: String,
    pub cli_dark_html: String,
    pub cli_light_html: String,
    pub cli_ansi16_html: String,
    pub cli_ascii_html: String,
    pub web_html: String,
    pub markdown_text: String,
    pub rust_snippet: String,
}

/// Builds the complete Component Storybook catalog across all categories.
#[must_use]
pub fn build_storybook() -> Vec<StorybookEntry> {
    let mut entries = Vec::new();

    entries.push(entry(
        "headline-segment",
        "Diagnostics",
        "Headline + SegmentBar",
        "Primary status line with semantic pill, tabular facts, and weighted progress bar.",
        Doc::new()
            .with(
                Headline::caution("acme/web")
                    .fact("1 warning")
                    .fact("1 safe fix")
                    .edge("CHECK-12"),
            )
            .with(
                SegmentBar::weighted([
                    Segment::new(StatusMark::new(Mark::Done, "resolved"), 924),
                    Segment::new(StatusMark::new(Mark::Failed, "open"), 76),
                ])
                .label("92.4% resolved"),
            )
            .with(Gist::new("All critical invariants hold; 1 unused export can be removed.")),
        "Doc::new()\n    .with(Headline::caution(\"acme/web\").fact(\"1 warning\").edge(\"CHECK-12\"))\n    .with(SegmentBar::ratio(0.924).label(\"92.4% resolved\"))",
    ));

    entries.push(entry(
        "problem-diagnostic",
        "Diagnostics",
        "Problem + Place + Fix",
        "Compiler-style diagnostic with source span underline, Fill::Code wash, impact, and pasteable fix.",
        Doc::new().with(
            Problem::tagged(Severity::Warning, "unused", "verifyLegacy has 0 callers")
                .at(Place::new("src/auth.ts", 42, 1)
                    .with_source("export function verifyLegacy(raw: string) {", 12)
                    .with_note("never referenced")
                    .washed())
                .so("adds dead code to bundle")
                .fix(Fix::said("safe autofix available").with_paste(["kndo fix --apply".to_string()]))
                .help_item("run `kndo impact src/auth.ts`"),
        ),
        "Problem::tagged(Severity::Warning, \"unused\", \"verifyLegacy has 0 callers\")\n    .at(Place::new(\"src/auth.ts\", 42, 1)\n        .with_source(\"export function verifyLegacy(raw: string) {\", 12)\n        .washed())\n    .fix_said(\"safe autofix available\")",
    ));

    let mut checks = Checklist::default().folded("passing");
    checks.push(Found::Holds, "fmt", "rustfmt clean");
    checks.push(Found::Caution, "clippy", "1 pedantic suggestion");
    checks.push(Found::Problem, "tests", "1 integration check failed");
    entries.push(entry(
        "checklist-concern-refusal",
        "Diagnostics",
        "Checklist + Concern + Refusal",
        "Folded verification checks paired with structured cautions and command refusals.",
        Doc::new()
            .with(checks)
            .with(Concern {
                fact: "cache hit rate dropped below 80%".to_string(),
                so: "cold parsing increases check latency".to_string(),
                fix: Fix::said("keep `.kndo/cache/ir-v1.bin` across CI runs"),
            })
            .with(Refusal::new("unknown target `legacy-api`").detail("looked in crates/*/src")),
        "let mut checks = Checklist::default().folded(\"passing\");\nchecks.push(Found::Holds, \"fmt\", \"rustfmt clean\");\nchecks.push(Found::Problem, \"tests\", \"1 integration check failed\");",
    ));

    entries.push(entry(
        "finding-list-evidence",
        "Diagnostics",
        "FindingList + Evidence",
        "Aligned findings list with severity marks and quoted trailing command output.",
        Doc::new()
            .with(
                FindingList::new(vec![
                    FindingRow::new(Mark::Failed, "error", "import cycle across 3 modules"),
                    FindingRow::new(Mark::Caution, "warning", "unused helper `verifyLegacy`")
                        .answered("autofix staged"),
                ])
                .pointing_at(0),
            )
            .with(Evidence {
                tail: vec![
                    "error[cycle]: src/invoice.ts -> src/tax.ts -> src/pricing.ts".to_string(),
                ],
                whole: Some(Whole::Command("kndo trace src/invoice.ts".to_string())),
                kept: None,
            }),
        "FindingList::new(vec![FindingRow::new(Mark::Failed, \"error\", \"import cycle\")])\n    .pointing_at(0)",
    ));

    entries.push(entry(
        "meter-feed-diffstat",
        "Status & Meters",
        "Meter + Feed + Diffstat",
        "Sparkline resource meter, bounded event stream feed, and file-by-file change summary.",
        Doc::new()
            .with(
                Meter::new("967k tokens")
                    .bars([220.0, 112.0, 635.0, 180.0])
                    .timed("2m34s", "at work")
                    .waiting("5m00s", "waiting on you"),
            )
            .with(Feed {
                rows: vec![
                    FeedRow::of(Line::new().plain("parse   184 files in 18ms")),
                    FeedRow::of(Line::new().push(Tone::Strong, "check   0 errors, 1 warning")),
                ],
                before: 2,
                after: 0,
            })
            .with(
                Diffstat::new()
                    .file(FileRow::new("src/auth.ts", 4, 18))
                    .file(FileRow::new("src/main.rs", 12, 3))
                    .more(MoreFiles::new(3, 21, 9)),
            ),
        "Meter::new(\"967k tokens\").bars([220.0, 112.0, 635.0]).timed(\"2m34s\", \"at work\")",
    ));

    entries.push(entry(
        "wordmark-banner",
        "Status & Meters",
        "Wordmark",
        "Parameterized two-row half-block wordmark with automatic ASCII and narrow fallback.",
        Doc::new().with(
            Wordmark::centered(["█▀▀ █ █ █▀█ █▀▀ █▀█", "▄▄█ █▄█ █▀▄ █▄▄ █▄█"], "surco")
                .version("0.1.0")
                .tagline("cross-surface design system"),
        ),
        "Wordmark::centered([\"█▀▀ █ █ █▀█ █▀▀ █▀█\", \"▄▄█ █▄█ █▀▄ █▄▄ █▄█\"], \"surco\")\n    .version(\"0.1.0\")\n    .tagline(\"cross-surface design system\")",
    ));

    entries.push(entry(
        "card-decision",
        "Prompts & Decisions",
        "Card (Decision + Verification Badge)",
        "Accent-edged interactive card with syntax verification badge and choice cursor.",
        Doc::new().with(
            Card::decide("Apply safe fix to `src/auth.ts`?")
                .edge("fix 1 of 4 · safe")
                .badge(CardBadge::verified("tree-sitter 0 errors"))
                .choice("apply", "remove dead fn `verifyLegacy`")
                .choice("skip", "leave untouched")
                .then("verifies workspace build after edit")
                .legend(Legend::new().arrows("choose").key("enter", "confirm").key("q", "quit")),
        ),
        "Card::decide(\"Apply safe fix?\")\n    .verified(\"tree-sitter 0 errors\")\n    .choice(\"apply\", \"remove dead fn\")\n    .choice(\"skip\", \"leave untouched\")",
    ));

    entries.push(entry(
        "prompts-choice-typed-word",
        "Prompts & Decisions",
        "ChoiceList + WordChoice + TypedAnswer",
        "Filterable choice list, inline horizontal word selector, and cursor-bearing text prompt.",
        Doc::new()
            .with(ChoiceList {
                choices: Some(Choices {
                    rows: vec![
                        ChoiceRow::new("quick").said("run fast checks only"),
                        ChoiceRow::new("full").said("run full workspace verification"),
                    ],
                    at: 0,
                }),
                filter: Some("f".to_string()),
                legend: Legend::new().arrows("choose").key("enter", "select"),
            })
            .with(WordChoice {
                words: vec!["dark-24b".into(), "light-24b".into(), "ascii".into()],
                chosen: 0,
                focused: true,
            })
            .with(TypedAnswer {
                asked: Line::new().push(Tone::Strong, "Target module"),
                typed: TypedRow::new("> ").before("src/auth"),
                placeholder: Some("src/lib.rs".into()),
                hint: Some("enter submits path".into()),
            }),
        "WordChoice::new([\"dark-24b\", \"light-24b\", \"ascii\"])",
    ));

    entries.push(entry(
        "code-word-diff",
        "Code & Diagrams",
        "Code (Syntax Lexer & Word-Diff)",
        "Line-numbered syntax highlighting (Rust, TypeScript, CSS, HTML) with inline word-diff.",
        Doc::new().with(
            Code::whole(
                "src/auth.ts",
                Some("proposed replacement".to_string()),
                "pub fn verify_token(raw: &str) -> bool {\n    raw.starts_with(\"v2_\")\n}\n",
            )
            .start_line(40)
            .against(Some(
                "pub fn verify_token(raw: &str) -> bool {\n    raw.starts_with(\"v1_\")\n}\n",
            )),
        ),
        "Code::whole(\"src/auth.rs\", Some(\"proposed\".into()), new_src)\n    .start_line(40)\n    .against(Some(old_src))",
    ));

    entries.push(entry(
        "diagram-flowchart",
        "Code & Diagrams",
        "Diagram (Mermaid AST -> Box/SVG)",
        "Deterministic box-and-arrow layout in Terminal/Markdown and layered SVG in Web.",
        Doc::new()
            .with(Diagram::chain(["invoice", "tax", "pricing"]).cyclic())
            .with(Diagram::of(
                "graph LR\n  parse --> graph --> analyze -->|ok| report",
            )),
        "Diagram::chain([\"invoice\", \"tax\", \"pricing\"]).cyclic()",
    ));

    entries.push(entry(
        "table-fields-labelled",
        "Navigation & Layout",
        "Table + Fields + Labelled + Paths",
        "Typed columns with width roles, aligned key-value fields, and annotated file paths.",
        Doc::new()
            .with(
                Title::named(Line::new().push(Tone::Strong, "Workspace Summary"))
                    .fact("9 crates")
                    .fact("Apache-2.0"),
            )
            .with(
                Fields::new()
                    .push_literal("workspace", "surco")
                    .push_command("check", "cargo test --workspace --locked"),
            )
            .with(Labelled {
                rows: vec![LabelledRow {
                    label: Line::new().push(Tone::Muted, "contrast floor"),
                    value: Some("4.3:1+".to_string()),
                }],
            })
            .with(
                Table::new(vec![
                    Column::new("crate", Holds::Id),
                    Column::new("layer", Holds::Figure),
                    Column::new("role", Holds::Rest),
                ])
                .row(Row::marked(
                    Mark::Done,
                    vec![
                        Cell::plain("surco-tokens"),
                        Cell::plain("0"),
                        Cell::plain("WCAG palette & theme"),
                    ],
                ))
                .row(Row::marked(
                    Mark::Done,
                    vec![
                        Cell::plain("surco-core"),
                        Cell::plain("1"),
                        Cell::plain("Doc, Blocks & Elements"),
                    ],
                )),
            )
            .with(Paths {
                heading: "changed files:".to_string(),
                paths: vec![PathNote {
                    path: "crates/surco-studio/src/lib.rs".into(),
                    reason: Some("studio crate".to_string()),
                }],
            }),
        "Table::new(vec![Column::new(\"crate\", Holds::Id), Column::new(\"role\", Holds::Rest)])",
    ));

    entries.push(entry(
        "sections-notices-next",
        "Navigation & Layout",
        "Section + Fold + Attention + Noted + Next",
        "Structured prose sections, collapsible folds, human-attention banners, and follow-up commands.",
        Doc::new()
            .with(Block::Heading("Follow-up & Notices".to_string()))
            .with(
                Section::new(Line::new().push(Tone::Strong, "Gate summary"))
                    .with(Prose::new("All architectural DAG checks passed."))
                    .with(Note::new("Run `surco studio --web` to inspect visually.")),
            )
            .with(Fold::new(
                Section::new(Line::new().push(Tone::Strong, "Details"))
                    .with(Marked::new(
                        Mark::Done,
                        ["zero unsafe code", "zero unwrap()"]
                            .into_iter()
                            .map(str::to_string),
                    )),
            ))
            .with(Attention::key("Review pending diff", "enter", "inspect"))
            .with(Noted::new(Mark::Done, "Exported static bundle"))
            .with(Next::one("surco studio --export ./dist", "write static bundle"))
            .with(SameAtAShell::new(["cargo test --workspace --locked".to_string()]))
            .with(KeyList {
                said: Some("Quick keys".to_string()),
                keys: Legend::new().key("s", "surface").key("d", "depth").key("q", "quit"),
            })
            .with(Said(vec!["verbatim line 1".to_string()]))
            .with(Horizon { tone: Tone::Done }),
        "Next::one(\"surco studio --export ./dist\", \"write static bundle\")",
    ));

    entries.push(entry(
        "elements-primitives",
        "Elements",
        "Element Tree Primitives (14 nodes)",
        "GPUI-style composable vstack, hstack, grid, panel, split, divider, badge, pill, bar, sparkline, and tree.",
        Doc::new().with_element(
            vstack([
                hstack([
                    badge(Tone::Done, "ok").mark(Mark::Done),
                    spacer(1),
                    pill(Tone::NeedsYou, "action"),
                    spacer_flex(),
                    bar(3.0, 4.0).toned(Tone::Done).label("75%").cells(10),
                ]),
                divider().label("layout").toned(Tone::Muted),
                sparkline([1.0, 3.0, 2.0, 5.0, 4.0])
                    .toned(Tone::Running)
                    .label("throughput")
                    .cells(5),
                grid(
                    2,
                    [
                        panel(text("Rounded")).title("Rounded"),
                        panel(text("Tinted"))
                            .style(PanelStyle::tinted())
                            .title("Tinted"),
                    ],
                )
                .col_gap(2),
                split(
                    panel(tree([TreeNode::new("surco-core")
                        .badge(Tone::Done, "pure")
                        .child(TreeNode::new("element"))]))
                    .bordered(),
                    panel(text("Right pane")).style(PanelStyle::accent(Tone::NeedsYou)),
                )
                .ratio(SplitRatio::percent(55))
                .gap(1)
                .rule(true),
            ])
            .gap(1),
        ),
        "vstack([\n    hstack([badge(Tone::Done, \"ok\"), pill(Tone::NeedsYou, \"action\")]),\n    panel(tree([TreeNode::new(\"surco-core\").child(TreeNode::new(\"element\"))])),\n])",
    ));

    entries
}

fn entry(
    id: &str,
    category: &str,
    title: &str,
    summary: &str,
    doc: Doc,
    rust_snippet: &str,
) -> StorybookEntry {
    let dark_look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: true,
        },
        width: Width::exact(76),
        motion: Motion::Still,
    };
    let light_look = Look {
        paint: Paint::Color {
            layer: Layer::Truecolor(Ground::Light),
            links: true,
        },
        ..dark_look
    };
    let ansi16_look = Look {
        paint: Paint::ANSI16,
        ..dark_look
    };
    let ascii_look = Look {
        glyphs: Glyphs::Ascii,
        paint: Paint::Plain,
        ..dark_look
    };

    let cli_dark_lines = Terminal::on(dark_look)
        .with_theme(Theme::dark())
        .lines(&doc);
    let cli_light_lines = Terminal::on(light_look)
        .with_theme(Theme::light())
        .lines(&doc);
    let cli_ansi16_lines = Terminal::on(ansi16_look).lines(&doc);
    let cli_ascii_lines = Terminal::on(ascii_look).lines(&doc);

    let cli_dark_html = lines_to_html(&cli_dark_lines, dark_look.paint, &Theme::dark());
    let cli_light_html = lines_to_html(&cli_light_lines, light_look.paint, &Theme::light());
    let cli_ansi16_html = lines_to_html(&cli_ansi16_lines, ansi16_look.paint, &Theme::dark());
    let cli_ascii_html = lines_to_html(&cli_ascii_lines, ascii_look.paint, &Theme::dark());

    let web_html = Html::new().body(&doc);
    let markdown_text = Markdown::new().draw(&doc);

    let _ = (Block::Heading(String::new()),);

    StorybookEntry {
        id: id.to_string(),
        category: category.to_string(),
        title: title.to_string(),
        summary: summary.to_string(),
        cli_dark_html,
        cli_light_html,
        cli_ansi16_html,
        cli_ascii_html,
        web_html,
        markdown_text,
        rust_snippet: rust_snippet.to_string(),
    }
}
