//! Domain-neutral Studio presets, `Doc` builder, and compiling Rust snippet generator.

use std::collections::BTreeSet;

use surco_core::components::{
    Card, Cell, Checklist, Code, Column, Diagram, Diffstat, Evidence, Fields, FileRow, Fix, Found,
    Gist, Headline, Holds, Next, Place, Problem, Row, Segment, SegmentBar, Severity, StatusMark,
    Table, Whole,
};
use surco_core::element::{
    badge, bar, divider, hstack, panel, pill, spacer, spacer_flex, sparkline, split, text, tree,
    vstack,
};
use surco_core::{Block, Depth, Doc, Line, Mark, PanelStyle, SplitRatio, Tone, TreeNode};

use crate::model::{BlockToggle, ComposerConfig, PresetKind};

/// Builds a [`Doc`] from `config` (active preset, toggled blocks, and depth layers).
#[must_use]
pub fn build_doc(
    config: &ComposerConfig,
    extra_text: Option<&str>,
    extra_link: Option<&str>,
) -> Doc {
    let mut doc = Doc::new();
    let has = |blk: BlockToggle| config.blocks.contains(&blk);

    if has(BlockToggle::Headline) {
        let headline = match config.preset {
            PresetKind::KndoFix => Headline::caution("acme/web")
                .fact("1 warning")
                .fact("1 safe fix"),
            PresetKind::Cycle => Headline::failed("acme/billing")
                .fact("1 import cycle")
                .edge("GRAPH-2"),
            PresetKind::GenericRun => Headline::running("release/pipeline")
                .fact("step 3 of 6")
                .edge("RUN-42"),
            PresetKind::ElementsGallery => Headline::done("surco/elements")
                .fact("14 primitives")
                .fact("WCAG 4.3:1+"),
        };
        doc.push(headline);
        if config.preset == PresetKind::GenericRun {
            doc.push_at(
                Depth::Full,
                Gist::new("Pipeline paused for review before deploying release/pipeline."),
            );
        }
    }

    if has(BlockToggle::SegmentBar) {
        let bar = match config.preset {
            PresetKind::GenericRun => SegmentBar::new([
                StatusMark::new(Mark::Done, "parse"),
                StatusMark::new(Mark::Done, "graph"),
                StatusMark::new(Mark::Running, "analyze"),
                StatusMark::new(Mark::Caution, "review"),
                StatusMark::new(Mark::Absent, "ship"),
            ])
            .label("3/5 stages"),
            _ => SegmentBar::weighted([
                Segment::new(StatusMark::new(Mark::Done, "resolved"), 924),
                Segment::new(StatusMark::new(Mark::Failed, "open"), 76),
            ])
            .label("92.4% resolved"),
        };
        doc.push(bar);
    }

    if has(BlockToggle::Problem) {
        let prob = match config.preset {
            PresetKind::Cycle => Problem::tagged(
                Severity::Error,
                "cycle",
                "import cycle across 3 billing modules",
            )
            .at(Place::new("src/invoice.ts", 14, 9)
                .with_source("import { taxRate } from './tax';", 7)
                .with_note("closes cycle")
                .washed())
            .so("prevents dead-code elimination and deterministic tree-shaking")
            .fix_said("extract shared types into src/pricing_types.ts"),
            _ => Problem::tagged(Severity::Warning, "unused", "verifyLegacy has 0 callers")
                .at(Place::new("src/auth.ts", 42, 1)
                    .with_source("export function verifyLegacy(raw: string) {", 12)
                    .with_note("never referenced")
                    .washed())
                .so("adds dead code to bundle")
                .fix(
                    Fix::said("safe autofix available")
                        .with_paste(["kndo fix --apply".to_string()]),
                ),
        };
        doc.push(prob);
    }

    if has(BlockToggle::Card) {
        let card = match config.preset {
            PresetKind::GenericRun => Card::decide("Approve pipeline stage 4?")
                .edge("RUN-42 · gate")
                .verified("checks: 18 passed")
                .choice("approve", "promote build to staging")
                .choice("hold", "pause here and keep workspace")
                .then("runs deployment checks once approved"),
            _ => Card::decide("Apply safe fix?")
                .edge("fix 1 of 1 · safe")
                .verified("tree-sitter 0 errors")
                .choice("apply", "remove dead fn in src/auth.ts")
                .choice("skip", "leave untouched"),
        };
        doc.push(card);
    }

    if has(BlockToggle::Diagram) {
        let diagram = match config.preset {
            PresetKind::GenericRun => {
                Diagram::of("graph LR\n  parse --> graph --> analyze -->|ok| ship")
            }
            _ => Diagram::chain(["invoice", "tax", "pricing"]).cyclic(),
        };
        doc.push(diagram);
    }

    if has(BlockToggle::Elements) {
        let summary_panel = panel(vstack([
            hstack([
                badge(Tone::Done, "14 elements").mark(Mark::Done),
                spacer(1),
                pill(Tone::Running, "studio"),
                spacer_flex(),
                bar(92.4, 100.0).toned(Tone::Done).label("92%").cells(12),
            ]),
            divider().label("metrics").toned(Tone::Muted),
            sparkline([2.0, 4.0, 3.0, 6.0, 5.0, 7.0])
                .toned(Tone::Running)
                .label("render ms")
                .cells(6),
            split(
                panel(tree([TreeNode::new("surco-core")
                    .badge(Tone::Done, "pure")
                    .child(TreeNode::new("element").badge(Tone::Muted, "14"))]))
                .style(PanelStyle::tinted())
                .title("AST"),
                panel(text("WCAG 4.3:1+"))
                    .style(PanelStyle::accent(Tone::NeedsYou))
                    .title("Tokens"),
            )
            .ratio(SplitRatio::percent(55))
            .gap(1)
            .rule(true),
        ]))
        .title("Element Gallery")
        .subtitle("panel · split · tree · badge");
        doc.push(Block::Element(summary_panel));
    }

    if has(BlockToggle::Table) {
        let table = Table::new(vec![
            Column::new("step", Holds::Words),
            Column::new("target", Holds::Id),
            Column::new("status", Holds::Rest),
        ])
        .row(Row::marked(
            Mark::Done,
            vec![
                Cell::plain("1"),
                Cell::plain("parse"),
                Cell::toned(Tone::Done, "184 files indexed"),
            ],
        ))
        .row(Row::marked(
            Mark::Running,
            vec![
                Cell::plain("2"),
                Cell::plain("analyze"),
                Cell::toned(Tone::Running, "checking dead exports"),
            ],
        ));
        doc.push(table);
    }

    if has(BlockToggle::Code) {
        let snippet = Code::whole(
            "src/auth.ts",
            Some("proposed autofix".to_string()),
            "export function verifyToken(raw: string): boolean {\n  return raw.startsWith(\"v2_\");\n}\n",
        )
        .start_line(40)
        .against(Some(
            "export function verifyLegacy(raw: string) {}\nexport function verifyToken(raw: string): boolean {\n  return raw.startsWith(\"v1_\");\n}\n",
        ));
        doc.push(snippet);
    }

    if has(BlockToggle::Checklist) {
        let mut checks = Checklist::default().folded("passing");
        checks.push(Found::Holds, "syntax", "0 parse errors");
        checks.push(Found::Caution, "exports", "1 unused helper in src/auth.ts");
        doc.push(checks);
    }

    if has(BlockToggle::Next) {
        let next = match config.preset {
            PresetKind::Cycle => Next::one("kndo trace src/invoice.ts", "inspect cycle edges"),
            PresetKind::ElementsGallery => {
                Next::one("surco studio --web", "open browser workbench")
            }
            _ => Next::one("kndo fix --dry-run", "preview safe edits"),
        };
        doc.push(next);
    }

    // Extra depth layers (`Full` and `Dig`) so depth switching visibly enriches the output.
    doc.push_at(
        Depth::Full,
        Fields::new()
            .push_literal("preset", config.preset.label())
            .push_literal("surface", config.surface.id())
            .push_literal("target width", format!("{} cells", config.width)),
    );
    doc.push_at(
        Depth::Full,
        Diffstat::new()
            .file(FileRow::new("src/auth.ts", 2, 14).with_note("dead fn removed"))
            .file(FileRow::new("src/index.ts", 0, 1)),
    );
    doc.push_at(
        Depth::Dig,
        Evidence {
            tail: vec![
                "graph: 184 files, 3,420 symbols resolved in 42ms".to_string(),
                "cache: ir-v1.bin warm hit (byte-identical)".to_string(),
            ],
            whole: Some(Whole::Command("kndo check . --dig".to_string())),
            kept: None,
        },
    );

    if let Some(sample) = extra_text.filter(|s| !s.is_empty()) {
        let mut line = Line::new().push(Tone::Strong, "custom: ");
        if let Some(href) = extra_link.filter(|s| !s.is_empty()) {
            line = line.link(Tone::Command, href, sample);
        } else {
            line = line.plain(sample);
        }
        doc.push(Block::Lines(vec![line]));
    }

    doc
}

/// Generates an idiomatic compiling Rust builder snippet matching `config`.
#[must_use]
pub fn build_rust_snippet(config: &ComposerConfig) -> String {
    let has = |blk: BlockToggle| config.blocks.contains(&blk);

    let mut comp_imports: BTreeSet<&'static str> = BTreeSet::new();
    let mut elem_imports: BTreeSet<&'static str> = BTreeSet::new();
    let mut core_imports: BTreeSet<&'static str> = ["Depth", "Doc"].into_iter().collect();
    let mut body_lines: Vec<String> = vec!["let doc = Doc::new()".to_string()];

    if has(BlockToggle::Headline) {
        comp_imports.insert("Headline");
        let call = match config.preset {
            PresetKind::Cycle => {
                "    .with(Headline::failed(\"acme/billing\").fact(\"1 import cycle\").edge(\"GRAPH-2\"))"
            }
            PresetKind::GenericRun => {
                "    .with(Headline::running(\"release/pipeline\").fact(\"step 3 of 6\").edge(\"RUN-42\"))"
            }
            PresetKind::ElementsGallery => {
                "    .with(Headline::done(\"surco/elements\").fact(\"14 primitives\").fact(\"WCAG 4.3:1+\"))"
            }
            PresetKind::KndoFix => {
                "    .with(Headline::caution(\"acme/web\").fact(\"1 warning\").fact(\"1 safe fix\"))"
            }
        };
        body_lines.push(call.to_string());
    }
    if has(BlockToggle::SegmentBar) {
        comp_imports.insert("SegmentBar");
        body_lines
            .push("    .with(SegmentBar::ratio(0.924).label(\"92.4% resolved\"))".to_string());
    }
    if has(BlockToggle::Problem) {
        comp_imports.extend(["Place", "Problem", "Severity"]);
        body_lines.push(
            "    .with(\n        Problem::tagged(Severity::Warning, \"unused\", \"verifyLegacy has 0 callers\")\n            .at(Place::new(\"src/auth.ts\", 42, 1)\n                .with_source(\"export function verifyLegacy(raw: string) {\", 12)\n                .with_note(\"never referenced\")\n                .washed())\n            .fix_said(\"safe autofix available\"),\n    )"
                .to_string(),
        );
    }
    if has(BlockToggle::Card) {
        comp_imports.insert("Card");
        body_lines.push(
            "    .with(\n        Card::decide(\"Apply safe fix?\")\n            .verified(\"tree-sitter 0 errors\")\n            .choice(\"apply\", \"remove dead fn in src/auth.ts\")\n            .choice(\"skip\", \"leave untouched\"),\n    )"
                .to_string(),
        );
    }
    if has(BlockToggle::Diagram) {
        comp_imports.insert("Diagram");
        body_lines.push(
            "    .with(Diagram::chain([\"invoice\", \"tax\", \"pricing\"]).cyclic())".to_string(),
        );
    }
    if has(BlockToggle::Elements) {
        elem_imports.extend(["badge", "panel"]);
        core_imports.extend(["Mark", "Tone"]);
        body_lines.push(
            "    .with_element(panel(badge(Tone::Done, \"14 elements\").mark(Mark::Done)).title(\"Element Gallery\"))"
                .to_string(),
        );
    }
    if has(BlockToggle::Table) {
        comp_imports.extend(["Column", "Holds", "Row", "Table"]);
        core_imports.insert("Mark");
        body_lines.push(
            "    .with(Table::new(vec![Column::new(\"step\", Holds::Words)]).row(Row::marked(Mark::Done, vec![])))"
                .to_string(),
        );
    }
    if has(BlockToggle::Code) {
        comp_imports.insert("Code");
        body_lines.push(
            "    .with(Code::whole(\"src/auth.ts\", Some(\"proposed autofix\".into()), \"pub fn verify() {}\").start_line(40))"
                .to_string(),
        );
    }
    if has(BlockToggle::Checklist) {
        comp_imports.insert("Checklist");
        body_lines.push("    .with(Checklist::default().folded(\"passing\"))".to_string());
    }
    if has(BlockToggle::Next) {
        comp_imports.insert("Next");
        body_lines.push(
            "    .with(Next::one(\"kndo fix --dry-run\", \"preview safe edits\"))".to_string(),
        );
    }

    let depth_expr = match config.depth {
        Depth::Glance => "Depth::Glance",
        Depth::Full => "Depth::Full",
        Depth::Dig => "Depth::Dig",
    };
    body_lines.push(format!("    .at_depth({depth_expr});"));

    let mut lines = Vec::new();
    if !comp_imports.is_empty() {
        let joined: Vec<&str> = comp_imports.into_iter().collect();
        if joined.len() == 1 {
            lines.push(format!("use surco_core::components::{};", joined[0]));
        } else {
            lines.push(format!(
                "use surco_core::components::{{{}}};",
                joined.join(", ")
            ));
        }
    }
    if !elem_imports.is_empty() {
        let joined: Vec<&str> = elem_imports.into_iter().collect();
        lines.push(format!(
            "use surco_core::element::{{{}}};",
            joined.join(", ")
        ));
    }
    let core_joined: Vec<&str> = core_imports.into_iter().collect();
    lines.push(format!("use surco_core::{{{}}};", core_joined.join(", ")));
    lines.push(String::new());
    lines.extend(body_lines);

    lines.join("\n")
}
