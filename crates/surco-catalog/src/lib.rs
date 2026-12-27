//! Canonical token and portable document specimen catalog for Surco.
//!
//! Shared by `surco-test`, `surco-studio`, and downstream consumers. Pure and
//! platform-independent: compiles for native targets and
//! `wasm32-unknown-unknown` with zero IO or host dependencies.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable, clippy::expect_used))]

use std::path::PathBuf;

use surco_core::bars::{Bars, BarsPart, BarsRow};
use surco_core::doc::{
    Axis, AxisSpec, BLOCK_VARIANT_COUNT, Badge, BadgeVariant, BarMode, BarSegment, Block,
    ChartHeight, ChartKind, ChartPoint, ChartSeries, ChartSpec, CodeLine, ColumnAlign, ColumnWidth,
    CurveStyle, Document, KeyValueRow, ListItem, ProgressKind, SeriesTone, TableColumn, TableRow,
};
use surco_core::graph::{
    EdgeKind, EdgeRole, GraphDirection, GraphEdge, GraphGroup, GraphLane, GraphNode, GraphSpec,
};
use surco_core::icon::IconKind;
use surco_core::link::Link;
use surco_core::markdown;
use surco_core::meter::{Certainty, Meter, MeterBar, MeterLevel};
use surco_core::text::{CodeLineRole, Depth, DiffMark, HeadingLevel, RichText, TextRun, WrapMode};
use surco_tokens::{
    MotionScale, MotionToken, Radius, RadiusStep, Space, Spacing, Syntax, Theme, Tone, TypeRole,
    TypeScale, contrast, oklch_lightness_delta,
};

/// High-level grouping for catalog specimens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    Tokens,
    Documents,
    CodeAndDiff,
    Charts,
    Graphs,
}

impl Section {
    /// Human-readable heading label for this section.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Tokens => "Tokens",
            Self::Documents => "Documents",
            Self::CodeAndDiff => "Code & Diff",
            Self::Charts => "Charts",
            Self::Graphs => "Graphs",
        }
    }
}

/// A deterministic portable document specimen in the Surco catalog.
#[derive(Clone, Copy)]
pub struct Specimen {
    /// Stable slash-delimited identifier (e.g. `"documents/receipt"`).
    pub id: &'static str,
    /// Section grouping for navigation and static export.
    pub section: Section,
    /// Concise display title.
    pub title: &'static str,
    /// One-line summary of what this specimen demonstrates.
    pub summary: &'static str,
    /// Names of [`Block`] variants exercised by this specimen.
    pub blocks: &'static [&'static str],
    /// Pure builder returning the specimen's [`Document`].
    pub build: fn() -> Document,
}

/// Returns all canonical Surco specimens in deterministic order.
#[must_use]
pub fn catalog() -> Vec<Specimen> {
    vec![
        Specimen {
            id: "tokens/palette",
            section: Section::Tokens,
            title: "Perceptual OKLCH Tokens & WCAG Matrix",
            summary: "Four WCAG-verified OKLCH presets, all seven typography roles, and semantic badges.",
            blocks: &[
                "Section",
                "Paragraph",
                "KeyValue",
                "Table",
                "BadgeRow",
                "Divider",
            ],
            build: build_tokens_palette,
        },
        Specimen {
            id: "tokens/scales",
            section: Section::Tokens,
            title: "Spacing, Radius, Motion, Syntax & Dataviz Scales",
            summary: "Unitless geometric scales, cubic-Bezier motion tokens, 8-role syntax, and 8-series dataviz.",
            blocks: &["Section", "Table", "CodeBlock", "KeyValue"],
            build: build_tokens_scales,
        },
        Specimen {
            id: "documents/receipt",
            section: Section::Documents,
            title: "Release Verification Receipt",
            summary: "Structured receipt combining checklists, callouts, progress bars, disclosures, and depth filtering.",
            blocks: &[
                "Empty",
                "Section",
                "Paragraph",
                "List",
                "KeyValue",
                "Callout",
                "BadgeRow",
                "Progress",
                "Divider",
                "Disclosure",
                "AtDepth",
            ],
            build: build_release_receipt,
        },
        Specimen {
            id: "documents/table-and-markdown",
            section: Section::Documents,
            title: "Responsive Tables & Parsed Markdown",
            summary: "Column alignment, link targets with strict file degradation, and GFM parsing.",
            blocks: &["Section", "Paragraph", "Table", "List", "Callout"],
            build: build_table_and_markdown,
        },
        Specimen {
            id: "documents/meters",
            section: Section::Documents,
            title: "Meters",
            summary: "One figure against its limit: three levels, four certainties, and words alone when nothing limits it.",
            blocks: &["Section", "Meter"],
            build: build_meters,
        },
        Specimen {
            id: "documents/bars",
            section: Section::Documents,
            title: "Bars",
            summary: "Rows compared at one scale, whole and split into named parts.",
            blocks: &["Bars"],
            build: build_bars,
        },
        Specimen {
            id: "code/diff-review",
            section: Section::CodeAndDiff,
            title: "Dual-Gutter Diff & Syntax Highlighting",
            summary: "Unified code review hunk with syntax tokens, diff markers, and inline annotations.",
            blocks: &["Section", "CodeBlock", "Callout", "BadgeRow"],
            build: build_diff_review,
        },
        Specimen {
            id: "charts/telemetry",
            section: Section::Charts,
            title: "Static Data Visualizations",
            summary: "Horizontal bars, area trends, and inline sparklines.",
            blocks: &["Section", "Paragraph", "Chart", "Divider", "KeyValue"],
            build: build_charts_telemetry,
        },
        Specimen {
            id: "graphs/pipeline",
            section: Section::Graphs,
            title: "Layered Build & Release Graph",
            summary: "Static directed DAG with primary and secondary lanes, loop-back edges, and pill labels.",
            blocks: &["Section", "Paragraph", "Graph", "Callout"],
            build: build_graphs_pipeline,
        },
    ]
}

/// Finds a specimen by its stable identifier (e.g. `"documents/receipt"`).
#[must_use]
pub fn find(id: &str) -> Option<Specimen> {
    catalog().into_iter().find(|s| s.id == id)
}

/// Builds a 100-node layered DAG used by performance benchmarks and layout stress tests.
#[must_use]
pub fn large_benchmark_graph() -> GraphSpec {
    let mut graph = GraphSpec::new().direction(GraphDirection::Right);
    let layers = 10usize;
    let per_layer = 10usize;

    for layer in 0..layers {
        let mut group_nodes = Vec::with_capacity(per_layer);
        for row in 0..per_layer {
            let idx = layer * per_layer + row;
            let id = format!("n{idx:02}");
            let label = format!("Stage {layer}.{row}");
            let tone = match (layer + row) % 4 {
                0 => Tone::Accent,
                1 => Tone::Info,
                2 => Tone::Success,
                _ => Tone::Default,
            };
            graph = graph.node(GraphNode::new(id.clone(), label).tone(tone));
            group_nodes.push(id);
        }
        if layer % 3 == 0 {
            graph = graph.group(
                GraphGroup::new(
                    format!("stage_{layer}"),
                    format!("Stage {layer}"),
                    group_nodes,
                )
                .lane(if layer == 9 {
                    GraphLane::Secondary
                } else {
                    GraphLane::Primary
                }),
            );
        }
    }

    for layer in 0..(layers - 1) {
        for row in 0..per_layer {
            let from = format!("n{:02}", layer * per_layer + row);
            let straight = format!("n{:02}", (layer + 1) * per_layer + row);
            let mut edge = GraphEdge::new(from.clone(), straight);
            if row == 0 {
                edge = edge.label(format!("L{layer}"));
            }
            graph = graph.edge(edge);

            if row + 1 < per_layer && (layer + row) % 3 == 0 {
                let diag = format!("n{:02}", (layer + 1) * per_layer + row + 1);
                graph = graph.edge(
                    GraphEdge::new(from, diag)
                        .role(EdgeRole::Branch)
                        .kind(EdgeKind::Open),
                );
            }
        }
    }

    graph = graph
        .edge(
            GraphEdge::new("n40", "n20")
                .role(EdgeRole::LoopBack)
                .kind(EdgeKind::Dotted)
                .label("retry"),
        )
        .edge(
            GraphEdge::new("n85", "n65")
                .role(EdgeRole::LoopBack)
                .kind(EdgeKind::Dotted),
        );

    graph
}

fn code_text(text: &str) -> RichText {
    let mut rt = RichText::new();
    rt.runs.push(TextRun::plain(text).code());
    rt
}

fn build_tokens_palette() -> Document {
    let presets = [
        ("Dark", Theme::dark()),
        ("Light", Theme::light()),
        ("High-Contrast Dark", Theme::high_contrast_dark()),
        ("High-Contrast Light", Theme::high_contrast_light()),
    ];

    let rows: Vec<TableRow> = presets
        .iter()
        .map(|(name, theme)| {
            let primary = contrast(theme.ink.primary, theme.surfaces.base);
            let body = contrast(theme.ink.body, theme.surfaces.base);
            let muted = contrast(theme.ink.muted, theme.surfaces.base);
            let focus = contrast(theme.borders.focus, theme.surfaces.base);
            let viz = theme
                .dataviz
                .series
                .iter()
                .map(|&c| contrast(c, theme.surfaces.base))
                .fold(f64::INFINITY, f64::min);
            let sel_dl = oklch_lightness_delta(theme.controls.selected, theme.surfaces.base);
            TableRow::new(vec![
                RichText::plain(*name),
                RichText::plain(format!("{primary:.2}:1")),
                RichText::plain(format!("{body:.2}:1")),
                RichText::plain(format!("{muted:.2}:1")),
                RichText::plain(format!("{focus:.2}:1")),
                RichText::plain(format!("{viz:.2}:1")),
                RichText::plain(format!("{sel_dl:.4}")),
            ])
        })
        .collect();

    Document::new()
        .title("Perceptual OKLCH Tokens & WCAG Matrix")
        .subtitle(RichText::plain(
            "Zero-dependency design tokens verified against nine automated WCAG invariants.",
        ))
        .meta(KeyValueRow::new(
            "Color Space",
            RichText::plain("OKLCH -> sRGB"),
        ))
        .meta(KeyValueRow::new(
            "Exporters",
            RichText::plain("CSS Custom Properties, Tailwind v4, W3C DTCG 2025.10, TypeScript"),
        ))
        .with(Block::BadgeRow {
            badges: vec![
                Badge::new("Accent")
                    .tone(Tone::Accent)
                    .variant(BadgeVariant::Solid),
                Badge::new("Info")
                    .tone(Tone::Info)
                    .variant(BadgeVariant::Soft),
                Badge::new("Success")
                    .tone(Tone::Success)
                    .variant(BadgeVariant::Soft),
                Badge::new("Warning")
                    .tone(Tone::Warning)
                    .variant(BadgeVariant::Soft),
                Badge::new("Danger")
                    .tone(Tone::Danger)
                    .variant(BadgeVariant::Outline),
            ],
        })
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Contrast Verification Matrix"),
            subtitle: Some(RichText::plain(
                "Minimum measured WCAG 2.1 contrast ratios and OKLCH selection lightness delta against surface.base.",
            )),
            children: vec![Block::Table {
                caption: Some("Built-in OKLCH Theme Presets".to_string()),
                columns: vec![
                    TableColumn::new("Preset").width(ColumnWidth::Grow(2)),
                    TableColumn::new("Primary").align(ColumnAlign::Right),
                    TableColumn::new("Body").align(ColumnAlign::Right),
                    TableColumn::new("Muted").align(ColumnAlign::Right),
                    TableColumn::new("Focus").align(ColumnAlign::Right),
                    TableColumn::new("Dataviz Min").align(ColumnAlign::Right),
                    TableColumn::new("Sel dL").align(ColumnAlign::Right),
                ],
                rows,
                empty: None,
            }],
        })
        .with(Block::KeyValue {
            rows: vec![
                KeyValueRow::new("Theme Presets", RichText::plain("4 built-in OKLCH themes")),
                KeyValueRow::new("WCAG Floor", RichText::plain("AA / AAA enforced in CI")),
            ],
        })
        .with(Block::Divider {
            label: Some("All Seven Typography Roles".to_string()),
        })
        .with(Block::Paragraph {
            role: TypeRole::Title1,
            wrap: WrapMode::Wrap,
            content: RichText::plain("Title1 - primary document and section display heading"),
        })
        .with(Block::Paragraph {
            role: TypeRole::Title2,
            wrap: WrapMode::Wrap,
            content: RichText::plain("Title2 - major subsystem and panel heading"),
        })
        .with(Block::Paragraph {
            role: TypeRole::Title3,
            wrap: WrapMode::Wrap,
            content: RichText::plain("Title3 - compact card or subsection heading"),
        })
        .with(Block::Paragraph {
            role: TypeRole::Body,
            wrap: WrapMode::Wrap,
            content: RichText::plain(
                "Body - comfortable reading cadence across ANSI terminals, Markdown, and static HTML.",
            ),
        })
        .with(Block::Paragraph {
            role: TypeRole::Label,
            wrap: WrapMode::Wrap,
            content: RichText::plain("Label - crisp UI metadata keys and table column headers"),
        })
        .with(Block::Paragraph {
            role: TypeRole::Caption,
            wrap: WrapMode::Wrap,
            content: RichText::plain("Caption - secondary notes, timestamps, and chart axes."),
        })
        .with(Block::Paragraph {
            role: TypeRole::Code,
            wrap: WrapMode::Wrap,
            content: RichText::plain("Code - monospace identifiers, diffs, and tabular figures."),
        })
}

fn build_tokens_scales() -> Document {
    let spacing = Spacing::DEFAULT;
    let radius = Radius::DEFAULT;
    let motion = MotionScale::DEFAULT;
    let types = TypeScale::DEFAULT;
    let dark = Theme::dark();
    let light = Theme::light();

    let space_rows: Vec<TableRow> = [
        ("xxs", Space::Xxs),
        ("xs", Space::Xs),
        ("sm", Space::Sm),
        ("md", Space::Md),
        ("lg", Space::Lg),
        ("xl", Space::Xl),
        ("xxl", Space::Xxl),
    ]
    .into_iter()
    .map(|(name, step)| {
        let u = spacing.units(step);
        TableRow::new(vec![
            code_text(&format!("--s-space-{name}")),
            RichText::plain(format!("{u}x")),
            RichText::plain(format!("{:.3}rem", spacing.resolve(step, 0.125))),
            RichText::plain(format!("{:.0}px", spacing.resolve(step, 2.0))),
        ])
    })
    .collect();

    let radius_rows: Vec<TableRow> = [
        ("none", RadiusStep::None),
        ("xs", RadiusStep::Xs),
        ("sm", RadiusStep::Sm),
        ("md", RadiusStep::Md),
        ("lg", RadiusStep::Lg),
        ("full", RadiusStep::Full),
    ]
    .into_iter()
    .map(|(name, step)| {
        let u = radius.units(step);
        let web_css = match step {
            RadiusStep::None => "0px".to_string(),
            RadiusStep::Full => format!("{u}px"),
            _ => {
                let raw = format!("{:.4}", radius.resolve(step, 0.0625));
                format!("{}rem", raw.trim_end_matches('0').trim_end_matches('.'))
            }
        };
        let desktop_px = format!("{u}px");
        TableRow::new(vec![
            code_text(&format!("--s-radius-{name}")),
            RichText::plain(format!("{u}")),
            RichText::plain(web_css),
            RichText::plain(desktop_px),
        ])
    })
    .collect();

    let fmt_bezier = |c: surco_tokens::CubicBezier| {
        let [x1, y1, x2, y2] = c.as_f32s();
        format!("cubic-bezier({x1:.1}, {y1:.1}, {x2:.1}, {y2:.1})")
    };
    let fmt_shadow = |sh: surco_tokens::ElevationShadow| {
        let [a, b] = sh.layers;
        format!(
            "0 {}px {}px {}px (a={}) / 0 {}px {}px {}px (a={})",
            a.offset_y, a.blur, a.spread, a.color.3, b.offset_y, b.blur, b.spread, b.color.3
        )
    };

    let dataviz_rows: Vec<TableRow> = (0..8)
        .map(|i| {
            let d = dark.dataviz.series[i];
            let l = light.dataviz.series[i];
            TableRow::new(vec![
                code_text(&format!("--s-dataviz-{i}")),
                code_text(&format!("{d}")),
                RichText::plain(format!("{:.2}:1", contrast(d, dark.surfaces.base))),
                code_text(&format!("{l}")),
                RichText::plain(format!("{:.2}:1", contrast(l, light.surfaces.base))),
            ])
        })
        .collect();

    let mut syn_line1 = RichText::new();
    syn_line1
        .runs
        .push(TextRun::plain("#[must_use]").syntax(Syntax::Attribute));
    let mut syn_line2 = RichText::new();
    syn_line2
        .runs
        .push(TextRun::plain("pub fn ").syntax(Syntax::Keyword));
    syn_line2
        .runs
        .push(TextRun::plain("audit").syntax(Syntax::Function));
    syn_line2.runs.push(TextRun::plain("(theme: &"));
    syn_line2
        .runs
        .push(TextRun::plain("Theme").syntax(Syntax::Type));
    syn_line2.runs.push(TextRun::plain(") -> "));
    syn_line2
        .runs
        .push(TextRun::plain("f64").syntax(Syntax::Type));
    syn_line2.runs.push(TextRun::plain(" {"));
    let mut syn_line3 = RichText::new();
    syn_line3
        .runs
        .push(TextRun::plain("    // Verify WCAG AA contrast floor").syntax(Syntax::Comment));
    let mut syn_line4 = RichText::new();
    syn_line4
        .runs
        .push(TextRun::plain("    assert!").syntax(Syntax::Macro));
    syn_line4.runs.push(TextRun::plain("("));
    syn_line4
        .runs
        .push(TextRun::plain("4.5").syntax(Syntax::Number));
    syn_line4.runs.push(TextRun::plain(" <= ratio, "));
    syn_line4
        .runs
        .push(TextRun::plain("\"contrast floor\"").syntax(Syntax::String));
    syn_line4.runs.push(TextRun::plain(");"));

    Document::new()
        .title("Spacing, Radius, Motion, Syntax & Dataviz Scales")
        .subtitle(RichText::plain(
            "Unitless geometric primitives and categorical palettes exported identically to CSS, DTCG JSON, and TypeScript.",
        ))
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Spacing Scale (2px / 0.125rem grid)"),
            subtitle: None,
            children: vec![Block::Table {
                caption: None,
                columns: vec![
                    TableColumn::new("Token").width(ColumnWidth::Grow(2)),
                    TableColumn::new("Units").align(ColumnAlign::Right),
                    TableColumn::new("Web").align(ColumnAlign::Right),
                    TableColumn::new("Desktop").align(ColumnAlign::Right),
                ],
                rows: space_rows,
                empty: None,
            }],
        })
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Corner Radius, Elevation Shadows & Motion Timing"),
            subtitle: None,
            children: vec![
                Block::Table {
                    caption: None,
                    columns: vec![
                        TableColumn::new("Token").width(ColumnWidth::Grow(2)),
                        TableColumn::new("Step").align(ColumnAlign::Right),
                        TableColumn::new("Web CSS").align(ColumnAlign::Right),
                        TableColumn::new("Desktop").align(ColumnAlign::Right),
                    ],
                    rows: radius_rows,
                    empty: None,
                },
                Block::KeyValue {
                    rows: vec![
                        KeyValueRow::new(
                            "Motion Durations",
                            RichText::plain(format!(
                                "instant {}ms, fast {}ms, normal {}ms, slow {}ms",
                                motion.duration_ms(MotionToken::Instant),
                                motion.duration_ms(MotionToken::Fast),
                                motion.duration_ms(MotionToken::Normal),
                                motion.duration_ms(MotionToken::Slow),
                            )),
                        ),
                        KeyValueRow::new(
                            "Motion Easings",
                            RichText::plain(format!(
                                "standard {}, enter {}, exit {}",
                                fmt_bezier(motion.standard),
                                fmt_bezier(motion.enter),
                                fmt_bezier(motion.exit),
                            )),
                        ),
                        KeyValueRow::new(
                            "Elevation Shadows (Dark)",
                            RichText::plain(format!(
                                "sm: {}; md: {}; lg: {}",
                                fmt_shadow(dark.shadows.sm),
                                fmt_shadow(dark.shadows.md),
                                fmt_shadow(dark.shadows.lg),
                            )),
                        ),
                        KeyValueRow::new(
                            "Elevation Shadows (Light)",
                            RichText::plain(format!(
                                "sm: {}; md: {}; lg: {}",
                                fmt_shadow(light.shadows.sm),
                                fmt_shadow(light.shadows.md),
                                fmt_shadow(light.shadows.lg),
                            )),
                        ),
                        KeyValueRow::new(
                            "Type Ratios",
                            RichText::plain(format!(
                                "title1 {:.2}x, body {:.2}x, code {:.2}x",
                                types.title1.size_from(1.0),
                                types.body.size_from(1.0),
                                types.code.size_from(1.0),
                            )),
                        ),
                    ],
                },
            ],
        })
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Eight-Role Syntax Palette"),
            subtitle: None,
            children: vec![Block::CodeBlock {
                title: Some("syntax-palette.rs".to_string()),
                caption: Some(
                    "Keyword, Type, Function, String, Number, Comment, Attribute, and Macro roles."
                        .to_string(),
                ),
                language: Some("rust".to_string()),
                lines: vec![
                    CodeLine::new(syn_line1).number(1),
                    CodeLine::new(syn_line2).number(2),
                    CodeLine::new(syn_line3).number(3),
                    CodeLine::new(syn_line4).number(4),
                    CodeLine::new(RichText::plain("    ratio")).number(5),
                    CodeLine::new(RichText::plain("}")).number(6),
                ],
            }],
        })
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Eight-Series Categorical Dataviz Palette"),
            subtitle: Some(RichText::plain(
                "Every series satisfies >= 3.0:1 graphical contrast against surface.base across all themes.",
            )),
            children: vec![Block::Table {
                caption: None,
                columns: vec![
                    TableColumn::new("Series").width(ColumnWidth::Grow(2)),
                    TableColumn::new("Dark Hex").align(ColumnAlign::Right),
                    TableColumn::new("Dark Ratio").align(ColumnAlign::Right),
                    TableColumn::new("Light Hex").align(ColumnAlign::Right),
                    TableColumn::new("Light Ratio").align(ColumnAlign::Right),
                ],
                rows: dataviz_rows,
                empty: None,
            }],
        })
}

fn build_release_receipt() -> Document {
    Document::new()
        .title("Release Verification Receipt")
        .subtitle(RichText::plain(
            "Artifact checksums, build gates, and rollout status.",
        ))
        .meta(KeyValueRow::new("Version", RichText::plain("1.0.0")).tone(Tone::Accent))
        .meta(KeyValueRow::new(
            "Target",
            RichText::plain("x86_64-unknown-linux-musl"),
        ))
        .with(Block::Empty)
        .with(Block::BadgeRow {
            badges: vec![
                Badge::new("Verified")
                    .tone(Tone::Success)
                    .icon(IconKind::Success)
                    .variant(BadgeVariant::Solid),
                Badge::new("Zero Unsafe")
                    .tone(Tone::Info)
                    .icon(IconKind::Lock)
                    .variant(BadgeVariant::Soft),
                Badge::new("WASM Clean")
                    .tone(Tone::Accent)
                    .icon(IconKind::Layers)
                    .variant(BadgeVariant::Outline),
            ],
        })
        .with(Block::Callout {
            tone: Tone::Success,
            icon: Some(IconKind::Success),
            title: Some(RichText::plain("All quality gates passed")),
            body: vec![Block::paragraph(RichText::plain(
                "Unit tests, golden snapshots, cross-surface guards, and performance budgets succeeded.",
            ))],
        })
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Verification Checklist"),
            subtitle: None,
            children: vec![Block::List {
                ordered: false,
                items: vec![
                    ListItem::new(RichText::plain("Token contrast invariants verified"))
                        .checked(true)
                        .tone(Tone::Success),
                    ListItem::new(RichText::plain("Portable document golden snapshots clean"))
                        .checked(true)
                        .tone(Tone::Success),
                    ListItem::new(RichText::plain("Publish release notes after tag push"))
                        .checked(false)
                        .tone(Tone::Warning)
                        .child(Block::paragraph(RichText::plain(
                            "Attach static site archive to GitHub release.",
                        ))),
                ],
            }],
        })
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Pipeline Progress"),
            subtitle: None,
            children: vec![
                Block::Progress {
                    kind: ProgressKind::Bar {
                        value: Some(0.85),
                        label: "Suite completion".to_string(),
                        tone: Tone::Accent,
                    },
                },
                Block::Progress {
                    kind: ProgressKind::Segmented {
                        label: "Check breakdown".to_string(),
                        denominator: 20,
                        segments: vec![
                            BarSegment::new("Passed", 17, Tone::Success),
                            BarSegment::new("Running", 2, Tone::Info),
                            BarSegment::new("Queued", 1, Tone::Muted),
                        ],
                        show_legend: true,
                    },
                },
            ],
        })
        .with(Block::Divider {
            label: Some("Details".to_string()),
        })
        .with(Block::KeyValue {
            rows: vec![
                KeyValueRow::new("Commit", code_text("a1b2c3d")).hint("signed tag candidate"),
                KeyValueRow::new("Duration", RichText::plain("42.8s")).tone(Tone::Info),
            ],
        })
        .with(Block::Disclosure {
            summary: RichText::plain("Expanded build diagnostics"),
            open: true,
            body: vec![Block::paragraph(RichText::plain(
                "All pure crates compiled cleanly for wasm32-unknown-unknown with zero warnings.",
            ))],
        })
        .with(Block::AtDepth {
            depth: Depth::Dig,
            child: Box::new(Block::Callout {
                tone: Tone::Info,
                icon: Some(IconKind::Info),
                title: Some(RichText::plain("Deep trace metadata")),
                body: vec![Block::paragraph(RichText::plain(
                    "Visible at Depth::Dig and omitted cleanly at Depth::Glance.",
                ))],
            }),
        })
}

fn build_table_and_markdown() -> Document {
    let mut linked = RichText::new();
    linked.runs.push(TextRun::plain("Inspect "));
    if let Some(web) = Link::parse("https://example.com/surco") {
        linked
            .runs
            .push(TextRun::plain("project docs").link(web).tone(Tone::Accent));
    }
    linked.runs.push(TextRun::plain(", jump to "));
    if let Some(anchor) = Link::parse("#parsed-gfm") {
        linked.runs.push(TextRun::plain("parsed GFM").link(anchor));
    }
    linked.runs.push(TextRun::plain(", or open local file "));
    linked.runs.push(
        TextRun::plain("crates/surco-core/src/doc.rs")
            .link(Link::file(PathBuf::from("crates/surco-core/src/doc.rs")))
            .code(),
    );
    linked.runs.push(TextRun::plain("."));

    let parsed = markdown::parse(
        "### Parsed GFM Excerpt\n\n> [!NOTE]\n> Parsed deterministically in linear time.\n\n1. Zero catastrophic backtracking\n2. Safe link scheme filtering\n",
    );

    let mut doc = Document::new()
        .title("Responsive Tables & Parsed Markdown")
        .with(Block::paragraph(linked))
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Surface Output Matrix"),
            subtitle: None,
            children: vec![Block::Table {
                caption: Some("Supported Renderers".to_string()),
                columns: vec![
                    TableColumn::new("Crate").width(ColumnWidth::Grow(2)),
                    TableColumn::new("Target").align(ColumnAlign::Left),
                    TableColumn::new("WASM").align(ColumnAlign::Center),
                    TableColumn::new("Escapes").align(ColumnAlign::Right),
                ],
                rows: vec![
                    TableRow::new(vec![
                        code_text("surco-term"),
                        RichText::plain("CellGrid"),
                        RichText::plain("Yes"),
                        RichText::plain("0"),
                    ]),
                    TableRow::new(vec![
                        code_text("surco-markdown"),
                        RichText::plain("GFM + Chat"),
                        RichText::plain("Yes"),
                        RichText::plain("0"),
                    ]),
                    TableRow::new(vec![
                        code_text("surco-html"),
                        RichText::plain("HTML5 + SVG"),
                        RichText::plain("Yes"),
                        RichText::plain("0"),
                    ]),
                    TableRow::new(vec![
                        code_text("surco-tty"),
                        RichText::plain("ANSI + OSC 8"),
                        RichText::plain("Native"),
                        RichText::plain("Sole owner"),
                    ]),
                ],
                empty: Some("No renderers registered".to_string()),
            }],
        });

    for block in parsed.blocks {
        doc = doc.with(block);
    }
    doc
}

fn build_meters() -> Document {
    let section = |title: &str, subtitle: &str, meters: Vec<Meter>| Block::Section {
        level: Some(HeadingLevel::H2),
        title: RichText::plain(title),
        subtitle: Some(RichText::plain(subtitle)),
        children: meters.into_iter().map(Block::Meter).collect(),
    };
    Document::new()
        .title("Meters")
        .subtitle(RichText::plain(
            "A figure against a limit, with a bar that keeps what is certain apart from what is not.",
        ))
        .with(section(
            "Levels",
            "Far from the limit, close to it, and past it.",
            vec![
                Meter::new("Build minutes", "1,240 of 3,000")
                    .note("1,760 left")
                    .description("1,240 of 3,000 build minutes, 1,760 left")
                    .bar(MeterBar::new(3_000).part(Certainty::Settled, 1_240)),
                Meter::new("Disk", "44.6 of 50 GB")
                    .note("5.4 GB left")
                    .description(
                        "44.6 of 50 gigabytes of disk, 11.1 of them being written, 5.4 left",
                    )
                    .level(MeterLevel::Near)
                    .bar(
                        MeterBar::new(500)
                            .part(Certainty::Settled, 335)
                            .part(Certainty::InProgress, 111),
                    ),
                Meter::new("Requests", "6,300 of 5,000")
                    .note("1,300 over")
                    .description("6,300 of 5,000 requests, 1,300 over the limit")
                    .level(MeterLevel::Reached)
                    .bar(MeterBar::new(5_000).part(Certainty::Settled, 6_300)),
            ],
        ))
        .with(section(
            "Certainties",
            "Settled, in progress, reserved for later, and only expected.",
            vec![
                Meter::new("Runner hours", "46 of 100")
                    .note("34 free, 20 more kept")
                    .description(
                        "46 of 100 runner hours, 16 of them in progress, 20 kept for the release, about 15 more to come",
                    )
                    .bar(
                        MeterBar::new(100)
                            .part(Certainty::Settled, 30)
                            .part(Certainty::InProgress, 16)
                            .part(Certainty::Reserved, 20)
                            .part(Certainty::Expected, 15),
                    ),
            ],
        ))
        .with(section(
            "Without a limit",
            "Nothing to measure against, so the words are all of it.",
            vec![Meter::new("Artifacts", "18 files, 212 MB")],
        ))
}

fn build_bars() -> Document {
    let named =
        |amount: u64, label: &str, tone: Tone| BarsPart::new(amount).label(label).tone(tone);
    let runner = |name: &str, value: &str, [restored, rebuilt, fetched]: [u64; 3]| {
        BarsRow::new(name, value)
            .part(named(restored, "restored", Tone::Success))
            .part(named(rebuilt, "rebuilt", Tone::Accent))
            .part(named(fetched, "fetched", Tone::Warning))
    };
    let step = |name: &str, value: &str, seconds: u64| {
        BarsRow::new(name, value).part(BarsPart::new(seconds))
    };
    Document::new()
        .title("Bars")
        .subtitle(RichText::plain(
            "Rows against one scale: a bar twice as long is twice as much.",
        ))
        .with(Block::Bars(
            Bars::new(742)
                .title("Time by step")
                .row(step("compile", "12m 22s", 742))
                .row(step("tests", "4m 41s", 281))
                .row(step("lints", "1m 09s", 69))
                .row(step("format", "2s", 2)),
        ))
        .with(Block::Bars(
            Bars::new(910)
                .title("Crates by runner")
                .row(runner("linux", "910", [610, 210, 90]))
                .row(runner("macos", "874", [402, 412, 60]))
                .row(runner("windows", "655", [0, 540, 115])),
        ))
}

fn build_diff_review() -> Document {
    let mut added_line = RichText::new();
    added_line
        .runs
        .push(TextRun::plain("pub fn ").syntax(Syntax::Keyword));
    added_line
        .runs
        .push(TextRun::plain("render_document").syntax(Syntax::Function));
    added_line.runs.push(TextRun::plain("(doc: &"));
    added_line
        .runs
        .push(TextRun::plain("Document").syntax(Syntax::Type));
    added_line.runs.push(TextRun::plain(", width: "));
    added_line
        .runs
        .push(TextRun::plain("u16").syntax(Syntax::Type));
    added_line.runs.push(TextRun::plain(") -> "));
    added_line
        .runs
        .push(TextRun::plain("CellGrid").syntax(Syntax::Type));
    added_line.runs.push(TextRun::plain(" {"));

    let mut removed_line = RichText::new();
    removed_line
        .runs
        .push(TextRun::plain("pub fn ").syntax(Syntax::Keyword));
    removed_line
        .runs
        .push(TextRun::plain("render_clamped").syntax(Syntax::Function));
    removed_line
        .runs
        .push(TextRun::plain("(doc: &").diff_mark(DiffMark::Removed));
    removed_line
        .runs
        .push(TextRun::plain("Document").syntax(Syntax::Type));
    removed_line.runs.push(TextRun::plain(") -> "));
    removed_line
        .runs
        .push(TextRun::plain("CellGrid").syntax(Syntax::Type));
    removed_line.runs.push(TextRun::plain(" {"));

    Document::new()
        .title("Dual-Gutter Diff & Syntax Highlighting")
        .with(Block::BadgeRow {
            badges: vec![
                Badge::new("+1")
                    .tone(Tone::Success)
                    .variant(BadgeVariant::Soft),
                Badge::new("-1")
                    .tone(Tone::Danger)
                    .variant(BadgeVariant::Soft),
                Badge::new("Rust")
                    .tone(Tone::Muted)
                    .variant(BadgeVariant::Outline),
            ],
        })
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Unclamped Terminal Width Patch"),
            subtitle: None,
            children: vec![Block::CodeBlock {
                title: Some("crates/surco-term/src/render.rs".to_string()),
                caption: Some(
                    "Respect exact caller terminal width without [60, 120] clamping.".to_string(),
                ),
                language: Some("rust".to_string()),
                lines: vec![
                    CodeLine::new(RichText::plain("// Render portable document at exact width"))
                        .diff_numbers(Some(38), Some(38))
                        .role(CodeLineRole::Context),
                    CodeLine::new(removed_line)
                        .diff_numbers(Some(39), None)
                        .role(CodeLineRole::Removed),
                    CodeLine::new(added_line)
                        .diff_numbers(None, Some(39))
                        .role(CodeLineRole::Added)
                        .marked()
                        .note(RichText::plain(
                            "Exact u16 width preserves narrow 45-col and wide 160-col terminals.",
                        )),
                    CodeLine::new(RichText::plain("    render_blocks(&doc.blocks, width)"))
                        .diff_numbers(Some(40), Some(40))
                        .role(CodeLineRole::Context),
                    CodeLine::new(RichText::plain("}"))
                        .diff_numbers(Some(41), Some(41))
                        .role(CodeLineRole::Context),
                ],
            }],
        })
        .with(Block::Callout {
            tone: Tone::Warning,
            icon: Some(IconKind::Warning),
            title: Some(RichText::plain("Escaping guarantee")),
            body: vec![Block::paragraph(RichText::plain(
                "Code lines remain pure semantic text in CellGrid; ANSI SGR codes are emitted exclusively by surco-tty.",
            ))],
        })
}

fn build_charts_telemetry() -> Document {
    let latency_bars = ChartSpec::new(ChartKind::Bar {
        orientation: Axis::Horizontal,
        mode: BarMode::Grouped,
    })
    .title("Renderer p95 Latency")
    .subtitle("Lower is faster (milliseconds)")
    .y_axis(AxisSpec {
        label: Some("Latency".to_string()),
        unit: Some("ms".to_string()),
        min: Some(0.0),
        max: None,
    })
    .height(ChartHeight::Standard)
    .series(
        ChartSeries::new(
            "p95",
            "p95 latency",
            vec![
                ChartPoint::new("surco-tokens", 0.4),
                ChartPoint::new("surco-core", 1.8),
                ChartPoint::new("surco-term", 3.2),
                ChartPoint::new("surco-html", 2.9),
                ChartPoint::new("surco-markdown", 1.1),
            ],
        )
        .tone(SeriesTone::Palette(0)),
    );

    let area_trend = ChartSpec::new(ChartKind::Area {
        curve: CurveStyle::Smooth,
        stacked: false,
    })
    .title("Render Budget Over Releases")
    .y_axis(AxisSpec {
        label: Some("Frame time".to_string()),
        unit: Some("ms".to_string()),
        min: Some(0.0),
        max: None,
    })
    .height(ChartHeight::Compact)
    .series(
        ChartSeries::new(
            "term",
            "Terminal",
            vec![
                ChartPoint::new("v0.2", 18.0),
                ChartPoint::new("v0.3", 12.0),
                ChartPoint::new("v0.4", 6.5),
                ChartPoint::new("v1.0", 3.2),
            ],
        )
        .tone(SeriesTone::Palette(1)),
    )
    .series(
        ChartSeries::new(
            "html",
            "HTML+SVG",
            vec![
                ChartPoint::new("v0.2", 22.0),
                ChartPoint::new("v0.3", 14.0),
                ChartPoint::new("v0.4", 7.1),
                ChartPoint::new("v1.0", 2.9),
            ],
        )
        .tone(SeriesTone::Palette(2)),
    );

    let sparkline = ChartSpec::new(ChartKind::Sparkline {
        include_zero: false,
        show_area: true,
        show_endpoint: true,
    })
    .title("Throughput Sparkline")
    .height(ChartHeight::Compact)
    .series(
        ChartSeries::new(
            "throughput",
            "Throughput",
            vec![
                ChartPoint::new("t1", 42.0),
                ChartPoint::new("t2", 58.0),
                ChartPoint::new("t3", 54.0),
                ChartPoint::new("t4", 71.0),
                ChartPoint::new("t5", 88.0),
                ChartPoint::new("t6", 96.0),
            ],
        )
        .tone(SeriesTone::Palette(3)),
    );

    Document::new()
        .title("Static Data Visualizations")
        .subtitle(RichText::plain(
            "Purely static charts rendered as Unicode/ASCII bars, accessible GFM tables, and scoped inline SVG.",
        ))
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Latency Breakdown"),
            subtitle: None,
            children: vec![
                Block::paragraph(RichText::plain(
                    "Each renderer executes deterministically with zero external layout engines.",
                )),
                Block::Chart(Box::new(latency_bars)),
            ],
        })
        .with(Block::Divider {
            label: Some("Trend & Sparkline".to_string()),
        })
        .with(Block::Chart(Box::new(area_trend)))
        .with(Block::Chart(Box::new(sparkline)))
        .with(Block::KeyValue {
            rows: vec![
                KeyValueRow::new(
                    "Series Palette",
                    RichText::plain("8 WCAG-checked categorical colors"),
                ),
                KeyValueRow::new(
                    "NaN / Inf Handling",
                    RichText::plain("Sanitized deterministically"),
                ),
            ],
        })
}

fn build_graphs_pipeline() -> Document {
    let spec = GraphSpec::new()
        .direction(GraphDirection::Right)
        .node(
            GraphNode::new("tokens", "Tokens")
                .note("OKLCH + WCAG")
                .tone(Tone::Accent),
        )
        .node(
            GraphNode::new("ir", "Document IR")
                .note(format!("{BLOCK_VARIANT_COUNT} blocks"))
                .tone(Tone::Info),
        )
        .node(
            GraphNode::new("term", "Terminal")
                .note("CellGrid")
                .tone(Tone::Success),
        )
        .node(
            GraphNode::new("md", "Markdown")
                .note("GFM + Chat")
                .tone(Tone::Success),
        )
        .node(
            GraphNode::new("html", "HTML5 + SVG")
                .note("Zero WASM")
                .tone(Tone::Success),
        )
        .node(
            GraphNode::new("audit", "WCAG Audit")
                .note("9 invariants")
                .tone(Tone::Warning),
        )
        .group(GraphGroup::new("core", "Pure Core", vec!["tokens", "ir"]).lane(GraphLane::Primary))
        .group(
            GraphGroup::new("renderers", "Output Targets", vec!["term", "md", "html"])
                .lane(GraphLane::Primary),
        )
        .group(GraphGroup::new("quality", "Quality Gate", vec!["audit"]).lane(GraphLane::Secondary))
        .edge(
            GraphEdge::new("tokens", "ir")
                .kind(EdgeKind::Thick)
                .label("palette"),
        )
        .edge(GraphEdge::new("ir", "term").label("cells"))
        .edge(
            GraphEdge::new("ir", "md")
                .role(EdgeRole::Branch)
                .kind(EdgeKind::Open)
                .label("gfm"),
        )
        .edge(
            GraphEdge::new("ir", "html")
                .role(EdgeRole::Branch)
                .label("svg"),
        )
        .edge(
            GraphEdge::new("tokens", "audit")
                .role(EdgeRole::SideLane)
                .kind(EdgeKind::Dotted)
                .label("verify"),
        )
        .edge(
            GraphEdge::new("audit", "tokens")
                .role(EdgeRole::LoopBack)
                .kind(EdgeKind::Dotted)
                .label("tune"),
        );

    Document::new()
        .title("Layered Build & Release Graph")
        .subtitle(RichText::plain(
            "Sugiyama layered layout rendered as box-drawing ASCII/Unicode, Mermaid fences, and inline SVG.",
        ))
        .with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Surco Rendering Architecture"),
            subtitle: None,
            children: vec![Block::Graph(Box::new(spec))],
        })
        .with(Block::Callout {
            tone: Tone::Info,
            icon: Some(IconKind::Info),
            title: Some(RichText::plain("Deterministic layout")),
            body: vec![Block::paragraph(RichText::plain(
                "Identical node ordering, port assignment, and waypoint routing on native targets and wasm32.",
            ))],
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn collect_block_kinds(blocks: &[Block], out: &mut BTreeSet<&'static str>) {
        for block in blocks {
            let name = match block {
                Block::Empty => "Empty",
                Block::Section { children, .. } => {
                    collect_block_kinds(children, out);
                    "Section"
                }
                Block::Paragraph { .. } => "Paragraph",
                Block::List { items, .. } => {
                    for item in items {
                        collect_block_kinds(&item.children, out);
                    }
                    "List"
                }
                Block::KeyValue { .. } => "KeyValue",
                Block::Table { .. } => "Table",
                Block::CodeBlock { .. } => "CodeBlock",
                Block::Callout { body, .. } => {
                    collect_block_kinds(body, out);
                    "Callout"
                }
                Block::BadgeRow { .. } => "BadgeRow",
                Block::Progress { .. } => "Progress",
                Block::Meter(_) => "Meter",
                Block::Bars(_) => "Bars",
                Block::Divider { .. } => "Divider",
                Block::Disclosure { body, .. } => {
                    collect_block_kinds(body, out);
                    "Disclosure"
                }
                Block::Chart(_) => "Chart",
                Block::Graph(_) => "Graph",
                Block::AtDepth { child, .. } => {
                    collect_block_kinds(std::slice::from_ref(child.as_ref()), out);
                    "AtDepth"
                }
            };
            out.insert(name);
        }
    }

    #[test]
    fn catalog_covers_every_block_with_unique_ids() {
        let specimens = catalog();
        assert!(!specimens.is_empty());
        let mut seen_ids = BTreeSet::new();
        let mut instantiated = BTreeSet::new();
        for s in &specimens {
            assert!(seen_ids.insert(s.id), "duplicate specimen id: {}", s.id);
            let doc = (s.build)();
            let mut local = BTreeSet::new();
            collect_block_kinds(&doc.blocks, &mut local);
            for &declared in s.blocks {
                assert!(
                    local.contains(declared),
                    "specimen {} declared `{declared}` but did not instantiate it",
                    s.id
                );
            }
            instantiated.extend(local);
        }
        assert_eq!(
            instantiated.len(),
            BLOCK_VARIANT_COUNT,
            "catalog must instantiate all {BLOCK_VARIANT_COUNT} Block variants; got {instantiated:?}"
        );
    }

    #[test]
    fn large_benchmark_graph_builds_100_nodes() {
        let g = large_benchmark_graph();
        assert_eq!(g.nodes.len(), 100);
        let layout = surco_core::graph::layout_graph(
            &g,
            &surco_core::graph::DefaultProportionalMetrics::default(),
        );
        assert_eq!(layout.nodes.len(), 100);
    }
}
