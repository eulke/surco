//! Flowchart diagrams drawn across cells, Markdown, and unitless vector boxes.

mod across;
mod down;
pub mod flowchart;
mod grid;
pub mod layer;
pub mod nest;
pub mod outline;
pub mod place;
pub mod points;
pub mod split;

pub use flowchart::{
    ChartFault, Chosen, Direction, Edge, EdgeKind, EdgeRole, FaultKind, Flowchart, Group, Lane,
    Node, Shape, flowchart,
};

use surco_tokens::{Tone, TypeRole};

use crate::boxes::{Boxes, Element};
use crate::cells::Cells;
use crate::components::code_piece::Code;
use crate::line::Line;
use crate::markup::{self, Diagrams, Markup};
use crate::piece::Piece;
use crate::width::INDENT;

/// A diagram built from a [`Flowchart`] or parsed from Mermaid source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Diagram {
    pub source: String,
    pub chart: Option<Flowchart>,
}

impl From<Flowchart> for Diagram {
    fn from(chart: Flowchart) -> Self {
        Self::from_flowchart(chart)
    }
}

impl Diagram {
    #[must_use]
    pub fn of(source: &str) -> Self {
        Diagram {
            source: source.to_string(),
            chart: flowchart(source),
        }
    }

    #[must_use]
    pub fn linked(labels: &[&str], links: &[(usize, usize)]) -> Self {
        let mut source = String::from("flowchart LR");
        for (at, label) in labels.iter().enumerate() {
            source.push_str(&format!("\n  n{at}[\"{}\"]", label.replace('"', "#quot;")));
        }
        for (from, to) in links {
            source.push_str(&format!("\n  n{from} --> n{to}"));
        }
        Diagram::of(&source)
    }

    #[must_use]
    pub fn from_flowchart(chart: Flowchart) -> Self {
        Diagram {
            source: chart.to_mermaid(),
            chart: Some(chart),
        }
    }

    #[must_use]
    pub fn chain(labels: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let mut chart = Flowchart::new(Direction::Right);
        for (idx, label) in labels.into_iter().enumerate() {
            chart.add_node(Node::new(format!("n{idx}"), label));
            if idx > 0 {
                chart.add_edge(Edge::new(idx - 1, idx));
            }
        }
        if chart.nodes.is_empty() {
            Diagram {
                source: String::new(),
                chart: None,
            }
        } else {
            Diagram::from_flowchart(chart)
        }
    }

    #[must_use]
    pub fn cyclic(mut self) -> Self {
        if let Some(chart) = &mut self.chart
            && let Some(last) = chart.nodes.len().checked_sub(1)
        {
            let already_linked = chart
                .edges
                .iter()
                .any(|edge| edge.from == last && edge.to == 0);
            if !already_linked {
                chart.add_edge(Edge::new(last, 0).with_role(EdgeRole::LoopBack));
                self.source = chart.to_mermaid();
            }
        }
        self
    }
}

impl Piece for Diagram {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let Some(chart) = &self.chart else {
            return Code::whole(
                "diagram",
                Some(
                    "a diagram this terminal does not draw; it is drawn where Markdown is read"
                        .to_string(),
                ),
                &self.source,
            )
            .cells(to);
        };
        let room_ctx = to.inset(INDENT.len());
        match place::in_cells(chart, &room_ctx) {
            Some(placed) => placed
                .rows
                .into_iter()
                .map(|row| Line::new().plain(INDENT).plain(row))
                .collect(),
            None => chains_cells(chart, to),
        }
    }

    fn markup(&self, to: &Markup) -> String {
        match to.diagrams {
            Diagrams::Outline => {
                if let Some(chart) = &self.chart {
                    return outline::outline(chart, to.glyphs())
                        .into_iter()
                        .map(|line| format!("- {}", markup::plain_text(&line)))
                        .collect::<Vec<_>>()
                        .join("\n");
                }
                if self.source.trim().is_empty() {
                    return String::new();
                }
                let normalized = markup::normalize_newlines(&self.source);
                let fence = markup::fence(&normalized);
                format!("{fence}text\n{normalized}\n{fence}")
            }
            Diagrams::Mermaid => {
                if self.source.trim().is_empty() {
                    return String::new();
                }
                let normalized = markup::normalize_newlines(&self.source);
                let fence = markup::fence(&normalized);
                format!("{fence}mermaid\n{normalized}\n{fence}")
            }
        }
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        if let Some(chart) = &self.chart {
            Element::Drawing {
                drawing: place::in_points(chart),
            }
        } else {
            Element::Text {
                role: TypeRole::Code,
                lines: self.source.lines().map(|l| Line::new().plain(l)).collect(),
                wrap: false,
            }
        }
    }
}

fn chains_cells(chart: &Flowchart, to: &Cells) -> Vec<Line> {
    let under = format!("{INDENT}  ");
    let room = to.width.cells().saturating_sub(under.len());
    outline::outline(chart, to.glyphs)
        .iter()
        .flat_map(|chain| {
            to.wrap_text(chain, room)
                .into_iter()
                .enumerate()
                .map(|(at, part)| match at {
                    0 => Line::new().plain(INDENT).push(Tone::Strong, part),
                    _ => Line::new().plain(under.as_str()).push(Tone::Strong, part),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}
