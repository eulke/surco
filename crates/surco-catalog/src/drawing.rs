//! Drawing family stories (Wordmark, Horizon, Diagram variants, and Canvas).

use surco_core::canvas::{Canvas, CanvasInput};
use surco_core::components::{Horizon, Wordmark};
use surco_core::diagram::{
    Chosen, Diagram, Direction, Edge, EdgeKind, EdgeRole, Flowchart, Group, Lane, Node,
};
use surco_core::{Doc, Mark, Stroke};

use crate::story::{Family, Story, StoryKind};

pub fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "drawing/wordmark-and-horizon",
            title: "Wordmark and Horizon",
            family: Family::Drawing,
            source: "Wordmark::new([\"...\", \"...\"], \"surco\") and Horizon::faint()",
            pieces: &["Wordmark", "Horizon"],
            exempt_facts: &["SURCO"],
            kind: StoryKind::Document(wordmark_horizon_doc),
        },
        Story {
            id: "drawing/diagram-directions",
            title: "Diagram directions (Right, Up, Left) with marks and notes",
            family: Family::Drawing,
            source: "Diagram::from(Flowchart::new(Direction::Up)...)",
            pieces: &["Diagram"],
            exempt_facts: &[],
            kind: StoryKind::Document(diagram_directions_doc),
        },
        Story {
            id: "drawing/diagram-advanced",
            title: "Diagram with nested groups, LoopBack cycle, SideLane, and parallel edges",
            family: Family::Drawing,
            source: "Flowchart with Group(Lane::Secondary), EdgeRole::LoopBack, and parallel edges",
            pieces: &["Diagram"],
            exempt_facts: &[],
            kind: StoryKind::Document(diagram_advanced_doc),
        },
        Story {
            id: "drawing/canvas",
            title: "Canvas with chosen node, connecting state, and fault",
            family: Family::Drawing,
            source: "Canvas::new(chart).marked([...])",
            pieces: &["Canvas"],
            exempt_facts: &[],
            kind: StoryKind::Document(canvas_doc),
        },
    ]
}

fn wordmark_horizon_doc() -> Doc {
    let mark = Wordmark::new(["▄▄▄ █ █ █▀▄ ▄▀▀ ▄▀▄", "▀▀█ ▀▄█ █▀▄ ▀▄▄ ▀▄▀"], "surco")
        .version("0.2.0")
        .tagline("deterministic cross-surface design system");
    Doc::new().with(mark).with(Horizon::faint())
}

fn diagram_directions_doc() -> Doc {
    let up = Flowchart::new(Direction::Up)
        .with_node(Node::new("base", "Base").with_mark(Mark::Done))
        .with_node(
            Node::new("top", "Top")
                .with_mark(Mark::Running)
                .with_note("active"),
        )
        .with_edge(Edge::new(0, 1).with_label("feeds"));

    let left = Flowchart::new(Direction::Left)
        .with_node(Node::new("start", "Start"))
        .with_node(Node::new("end", "End"))
        .with_edge(Edge::new(0, 1).with_label("flows"));

    Doc::new().with(Diagram::from(up)).with(Diagram::from(left))
}

fn diagram_advanced_doc() -> Doc {
    let chart = Flowchart::new(Direction::Right)
        .with_node(Node::new("g_main", "Pipeline"))
        .with_node(Node::new("plan", "Plan").with_mark(Mark::Done))
        .with_node(Node::new("run", "Run").with_mark(Mark::Running))
        .with_node(Node::new("check", "Check").with_mark(Mark::NeedsYou))
        .with_node(Node::new("g_side", "Standby"))
        .with_node(Node::new("audit", "Audit").with_note("observer"))
        .with_group(Group::named("g_main", "Pipeline", 0, vec![1, 2, 3]))
        .with_group(Group::named("g_side", "Standby", 4, vec![5]).with_lane(Lane::Secondary))
        .with_edge(Edge::new(1, 2).with_label("spec"))
        .with_edge(Edge::new(2, 3).with_label("artifact"))
        .with_edge(
            Edge::new(2, 3)
                .with_kind(EdgeKind::Dotted)
                .with_label("logs"),
        )
        .with_edge(
            Edge::new(3, 2)
                .with_role(EdgeRole::LoopBack)
                .with_kind(EdgeKind::Dotted)
                .with_label("retry"),
        )
        .with_edge(
            Edge::new(3, 5)
                .with_role(EdgeRole::SideLane)
                .with_label("report"),
        );

    Doc::new().with(Diagram::from(chart))
}

fn canvas_doc() -> Doc {
    let chart = Flowchart::new(Direction::Right)
        .with_node(Node::new("plan", "Plan").with_mark(Mark::Done))
        .with_node(Node::new("build", "Build").with_mark(Mark::Running))
        .with_node(Node::new("ship", "Ship"))
        .with_edge(Edge::new(0, 1).with_label("ok"))
        .with_edge(Edge::new(1, 2));
    let mut canvas = Canvas::new(chart).marked([(
        Chosen::Node("ship".to_string()),
        "missing release sign-off".to_string(),
    )]);
    let _ = canvas.take(CanvasInput::Key(Stroke::Tab));
    let _ = canvas.take(CanvasInput::Key(Stroke::Right));
    let _ = canvas.take(CanvasInput::Key(Stroke::Char('c')));
    Doc::new().with(canvas)
}

/// Generates a 100-node flowchart with groups and a cycle for diagram/canvas
/// performance benchmarks.
#[must_use]
pub fn large_benchmark_chart() -> Flowchart {
    let mut chart = Flowchart::new(Direction::Right).with_max_columns(10);
    for i in 0..100 {
        let mark = match i % 4 {
            0 => Mark::Done,
            1 => Mark::Running,
            2 => Mark::NeedsYou,
            _ => Mark::Absent,
        };
        chart.add_node(
            Node::new(format!("n{i:02}"), format!("Stage {i:02}"))
                .with_mark(mark)
                .with_note(format!("worker-{}", i % 5)),
        );
    }
    for i in 0..99 {
        chart.add_edge(Edge::new(i, i + 1));
    }
    chart.add_edge(
        Edge::new(50, 10)
            .with_role(EdgeRole::LoopBack)
            .with_kind(EdgeKind::Dotted)
            .with_label("retry"),
    );
    chart
}
