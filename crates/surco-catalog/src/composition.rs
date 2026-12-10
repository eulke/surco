//! Composition family stories.

use surco_core::boxes::ChartKind;
use surco_core::components::{
    Badge, Bar, Chart, ChartEntry, Cohort, Columns, Divider, Grid, Panel, Pill, Prose, Sparkline,
    Split, SummaryStrip, Tree, TreeNode,
};
use surco_core::{Doc, Line, Mark, Tone};

use crate::story::{Family, Story, StoryKind};

pub fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "composition/layout",
            title: "Columns, Split, Grid, Panel, Tree, Divider",
            family: Family::Composition,
            source: "Split::new(primary, secondary).share(0.55)",
            pieces: &["Columns", "Split", "Grid", "Panel", "Tree", "Divider"],
            exempt_facts: &[],
            kind: StoryKind::Document(layout_doc),
        },
        Story {
            id: "composition/bars-and-tags",
            title: "Bar, Sparkline, Pill, Badge",
            family: Family::Composition,
            source: "Bar::new([...]), Sparkline::new([...]), Pill::new(...), Badge::new(...)",
            pieces: &["Bar", "Sparkline", "Pill", "Badge"],
            exempt_facts: &[],
            kind: StoryKind::Document(bars_tags_doc),
        },
        Story {
            id: "composition/summary-strip-and-chart",
            title: "SummaryStrip and Chart",
            family: Family::Composition,
            source: "SummaryStrip::new(24, \"tasks\", [...]) and Chart::new(ChartKind::HorizontalBars, ...)",
            pieces: &["SummaryStrip", "Chart"],
            exempt_facts: &[],
            kind: StoryKind::Document(editorial_charts_doc),
        },
    ]
}

fn layout_doc() -> Doc {
    let left = Doc::new().with(Prose::new("Primary region content."));
    let right = Doc::new().with(Prose::new("Secondary companion details."));
    let tree = Tree::new(vec![TreeNode::branch(
        Line::new().push(Tone::Strong, "crates"),
        vec![
            TreeNode::leaf(Line::new().plain("surco-tokens")),
            TreeNode::leaf(Line::new().plain("surco-core")),
            TreeNode::leaf(Line::new().plain("surco-tty")),
        ],
    )]);
    Doc::new()
        .with(Columns::new(vec![left.clone(), right.clone()]))
        .with(Divider::labeled("Split and Grid"))
        .with(Split::new(left.clone(), right.clone()))
        .with(Grid::new(
            20,
            vec![
                Panel::new(Doc::new().with(Prose::new("Card A"))).title("First"),
                Panel::new(Doc::new().with(Prose::new("Card B"))).title("Second"),
            ]
            .into_iter()
            .map(|p| Doc::new().with(p)),
        ))
        .with(tree)
}

fn bars_tags_doc() -> Doc {
    Doc::new()
        .with(Bar::new(vec![
            Cohort::new("done", 7, Tone::Done),
            Cohort::new("running", 2, Tone::Running),
            Cohort::new("failed", 1, Tone::Failed),
        ]))
        .with(Sparkline::new(vec![2.0, 4.0, 3.0, 7.0, 5.0, 8.0]))
        .with(Pill::new("ready", Tone::Done))
        .with(Badge::new(Mark::Running, "msrv 1.98"))
}

fn editorial_charts_doc() -> Doc {
    let strip = SummaryStrip::new(
        24,
        "checks",
        vec![
            Cohort::new("passed", 19, Tone::Done).pick("passed"),
            Cohort::new("running", 3, Tone::Running).pick("running"),
            Cohort::new("failed", 2, Tone::Failed).pick("failed"),
        ],
    );
    let chart = Chart::new(
        ChartKind::HorizontalBars,
        "Frame latency",
        "ms",
        vec![
            ChartEntry::new("p50", 1.2, "1.2 ms", Tone::Done).pick("p50"),
            ChartEntry::new("p95", 3.8, "3.8 ms", Tone::Running).pick("p95"),
            ChartEntry::new("p99", 4.6, "4.6 ms", Tone::Caution).pick("p99"),
        ],
    )
    .denominator("500 frames");

    Doc::new().with(strip).with(chart)
}
