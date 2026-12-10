//! Interactive diagram canvas (`Canvas`) with keyboard navigation, selection,
//! edge connection workflow, fault marking, and precomputed layout caching.

use surco_tokens::{Fill, Tone};

use crate::boxes::{Boxes, Element, PlacedDrawing};
use crate::cells::Cells;
use crate::components::legend::Legend;
use crate::diagram::flowchart::{Chosen, Flowchart};
use crate::diagram::{outline, place};
use crate::line::Line;
use crate::markup::{self, Diagrams, Markup};
use crate::piece::Piece;
use crate::prompt::Stroke;
use crate::width::INDENT;
use crate::words;

/// Input event dispatched to a [`Canvas`] from keyboard or pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanvasInput {
    Pick(Option<Chosen>),
    Open(Chosen),
    Connect { from: String, to: String },
    Key(Stroke),
}

/// High-level editing request returned by [`Canvas::take`] for the product to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanvasAsk {
    Chose(Option<Chosen>),
    Open(Chosen),
    Connect { from: String, to: String },
    Remove(Chosen),
    AddAfter(Option<String>),
}

/// Interactive diagram holding a [`Flowchart`], current selection, optional
/// in-progress connection source, product-supplied fault messages, and a cached
/// unitless [`PlacedDrawing`].
#[derive(Debug, Clone, PartialEq)]
pub struct Canvas {
    chart: Flowchart,
    chosen: Option<Chosen>,
    connecting_from: Option<String>,
    faults: Vec<(Chosen, String)>,
    drawing: PlacedDrawing,
}

impl Canvas {
    #[must_use]
    pub fn new(chart: Flowchart) -> Self {
        let drawing = place::in_points(&chart);
        Self {
            chart,
            chosen: None,
            connecting_from: None,
            faults: Vec::new(),
            drawing,
        }
    }

    /// Attaches product-supplied fault messages anchored to [`Chosen`] items.
    #[must_use]
    pub fn marked(mut self, faults: impl IntoIterator<Item = (Chosen, String)>) -> Self {
        self.faults = faults.into_iter().collect();
        self
    }

    /// Replaces the chart while preserving the current selection if its id still exists.
    pub fn set_chart(&mut self, chart: Flowchart) {
        self.drawing = place::in_points(&chart);
        self.chart = chart;
        if let Some(chosen) = &self.chosen
            && !self.contains(chosen)
        {
            self.chosen = None;
        }
        if let Some(from) = &self.connecting_from
            && !self.chart.nodes.iter().any(|n| &n.id == from)
        {
            self.connecting_from = None;
        }
    }

    #[must_use]
    pub fn chart(&self) -> &Flowchart {
        &self.chart
    }

    #[must_use]
    pub fn chosen(&self) -> Option<&Chosen> {
        self.chosen.as_ref()
    }

    #[must_use]
    pub fn connecting_from(&self) -> Option<&str> {
        self.connecting_from.as_deref()
    }

    /// Returns the precomputed vector drawing annotated with selection and faults.
    #[must_use]
    pub fn drawing(&self) -> PlacedDrawing {
        let mut d = self.drawing.clone();
        let structural = self.chart.faults();
        for b in &mut d.boxes {
            let target = if b.group {
                Chosen::Group(b.id.clone())
            } else {
                Chosen::Node(b.id.clone())
            };
            b.selected = self.chosen.as_ref() == Some(&target);
            b.fault = self.fault_message(&target).or_else(|| {
                structural
                    .iter()
                    .find(|f| f.chosen == target)
                    .map(|f| format!("{:?}", f.kind))
            });
        }
        for e in &mut d.edges {
            let target = Chosen::Edge(e.id.clone());
            e.selected = self.chosen.as_ref() == Some(&target);
            e.fault = self.fault_message(&target).or_else(|| {
                structural
                    .iter()
                    .find(|f| f.chosen == target)
                    .map(|f| format!("{:?}", f.kind))
            });
        }
        d
    }

    /// Standard legend for a canvas across all hosts.
    #[must_use]
    pub fn legend(&self) -> Legend {
        let mut legend = Legend::new()
            .arrows(words::MOVE)
            .key(Stroke::Tab, words::NEXT_ITEM)
            .key(
                Stroke::Enter,
                if self.connecting_from.is_some() {
                    words::CONNECT
                } else {
                    words::OPEN
                },
            )
            .key(Stroke::Char('c'), words::CONNECT)
            .key(Stroke::Char('a'), words::ADD)
            .key(Stroke::Delete, words::REMOVE);
        if self.connecting_from.is_some() || self.chosen.is_some() {
            legend = legend.key(Stroke::Decline, words::CLEAR);
        }
        legend
    }

    /// Processes one keyboard or pointer input and returns the resulting product ask, if any.
    pub fn take(&mut self, input: CanvasInput) -> Option<CanvasAsk> {
        match input {
            CanvasInput::Pick(target) => {
                if let (Some(from), Some(Chosen::Node(to))) = (&self.connecting_from, &target) {
                    let from_id = from.clone();
                    let to_id = to.clone();
                    self.connecting_from = None;
                    self.chosen = target;
                    return Some(CanvasAsk::Connect {
                        from: from_id,
                        to: to_id,
                    });
                }
                self.chosen = target.filter(|c| self.contains(c));
                Some(CanvasAsk::Chose(self.chosen.clone()))
            }
            CanvasInput::Open(target) => {
                if self.contains(&target) {
                    self.chosen = Some(target.clone());
                    Some(CanvasAsk::Open(target))
                } else {
                    None
                }
            }
            CanvasInput::Connect { from, to } => {
                self.connecting_from = None;
                Some(CanvasAsk::Connect { from, to })
            }
            CanvasInput::Key(stroke) => self.take_key(stroke),
        }
    }

    fn take_key(&mut self, stroke: Stroke) -> Option<CanvasAsk> {
        match stroke {
            Stroke::Tab => self.cycle_reading_order(1),
            Stroke::BackTab => self.cycle_reading_order(-1),
            Stroke::Right | Stroke::Down => self.move_along_edges(true),
            Stroke::Left | Stroke::Up => self.move_along_edges(false),
            Stroke::Enter => {
                if let (Some(from), Some(Chosen::Node(to))) = (&self.connecting_from, &self.chosen)
                {
                    let ask = CanvasAsk::Connect {
                        from: from.clone(),
                        to: to.clone(),
                    };
                    self.connecting_from = None;
                    Some(ask)
                } else {
                    self.chosen.clone().map(CanvasAsk::Open)
                }
            }
            Stroke::Char('c') => {
                if let Some(Chosen::Node(id)) = &self.chosen {
                    self.connecting_from = Some(id.clone());
                }
                None
            }
            Stroke::Char('a') => {
                let after = match &self.chosen {
                    Some(Chosen::Node(id)) => Some(id.clone()),
                    _ => None,
                };
                Some(CanvasAsk::AddAfter(after))
            }
            Stroke::Delete | Stroke::Backspace => self.chosen.clone().map(CanvasAsk::Remove),
            Stroke::Decline => {
                if self.connecting_from.is_some() {
                    self.connecting_from = None;
                    None
                } else if self.chosen.is_some() {
                    self.chosen = None;
                    Some(CanvasAsk::Chose(None))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// All selectable items in reading order: nodes, groups, then edges.
    fn reading_order(&self) -> Vec<Chosen> {
        let mut items = Vec::with_capacity(
            self.chart.nodes.len() + self.chart.groups.len() + self.chart.edges.len(),
        );
        for node in &self.chart.nodes {
            items.push(Chosen::Node(node.id.clone()));
        }
        for group in &self.chart.groups {
            items.push(Chosen::Group(group.id.clone()));
        }
        for edge in &self.chart.edges {
            items.push(Chosen::Edge(edge.id.clone()));
        }
        items
    }

    fn cycle_reading_order(&mut self, delta: isize) -> Option<CanvasAsk> {
        let items = self.reading_order();
        if items.is_empty() {
            return None;
        }
        let next_idx = match self
            .chosen
            .as_ref()
            .and_then(|c| items.iter().position(|item| item == c))
        {
            Some(cur) => {
                let len = items.len() as isize;
                ((cur as isize + delta).rem_euclid(len)) as usize
            }
            None => {
                if delta >= 0 {
                    0
                } else {
                    items.len() - 1
                }
            }
        };
        self.chosen = Some(items[next_idx].clone());
        Some(CanvasAsk::Chose(self.chosen.clone()))
    }

    fn move_along_edges(&mut self, forward: bool) -> Option<CanvasAsk> {
        let Some(Chosen::Node(cur_id)) = &self.chosen else {
            return self.cycle_reading_order(if forward { 1 } else { -1 });
        };
        let Some(cur_idx) = self.chart.nodes.iter().position(|n| &n.id == cur_id) else {
            return self.cycle_reading_order(1);
        };
        let target_idx = if forward {
            self.chart
                .edges
                .iter()
                .find(|e| e.from == cur_idx && e.to != cur_idx)
                .map(|e| e.to)
        } else {
            self.chart
                .edges
                .iter()
                .find(|e| e.to == cur_idx && e.from != cur_idx)
                .map(|e| e.from)
        };
        if let Some(next) = target_idx.and_then(|i| self.chart.nodes.get(i)) {
            self.chosen = Some(Chosen::Node(next.id.clone()));
            Some(CanvasAsk::Chose(self.chosen.clone()))
        } else {
            self.cycle_reading_order(if forward { 1 } else { -1 })
        }
    }

    fn contains(&self, target: &Chosen) -> bool {
        match target {
            Chosen::Node(id) => self.chart.nodes.iter().any(|n| &n.id == id),
            Chosen::Edge(id) => self.chart.edges.iter().any(|e| &e.id == id),
            Chosen::Group(id) => self.chart.groups.iter().any(|g| &g.id == id),
        }
    }

    fn fault_message(&self, target: &Chosen) -> Option<String> {
        self.faults
            .iter()
            .find(|(c, _)| c == target)
            .map(|(_, msg)| msg.clone())
    }
}

impl Piece for Canvas {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let room_ctx = to.inset(INDENT.len());
        let mut lines: Vec<Line> = if let Some(placed) = place::in_cells(&self.chart, &room_ctx) {
            let chosen_node_rect = match &self.chosen {
                Some(Chosen::Node(id)) => self
                    .chart
                    .nodes
                    .iter()
                    .position(|n| &n.id == id)
                    .and_then(|idx| placed.boxes.get(idx).copied()),
                _ => None,
            };
            placed
                .rows
                .into_iter()
                .enumerate()
                .map(|(y, row)| {
                    if let Some((bx, by, bw, bh)) = chosen_node_rect
                        && y >= by
                        && y < by + bh
                    {
                        highlight_box_slice(&row, bx, bw)
                    } else {
                        Line::new().plain(INDENT).plain(row)
                    }
                })
                .collect()
        } else {
            // Outline fallback: chosen item stands highlighted and same keys act.
            outline::outline(&self.chart, to.glyphs)
                .into_iter()
                .map(|entry| {
                    let is_chosen = match &self.chosen {
                        Some(Chosen::Node(id)) => self
                            .chart
                            .nodes
                            .iter()
                            .find(|n| &n.id == id)
                            .is_some_and(|n| entry.contains(&n.label)),
                        _ => false,
                    };
                    if is_chosen {
                        Line::new()
                            .plain(INDENT)
                            .push_filled(Tone::Strong, Fill::Selection, entry)
                    } else {
                        Line::new().plain(INDENT).push(Tone::Strong, entry)
                    }
                })
                .collect()
        };

        if let Some(from) = &self.connecting_from {
            lines.push(Line::new().plain(INDENT).push(
                Tone::Running,
                format!("{} {from} {}", words::CONNECTING, to.glyphs.arrow()),
            ));
        }

        for (target, msg) in &self.faults {
            let name = match target {
                Chosen::Node(id) | Chosen::Edge(id) | Chosen::Group(id) => id.as_str(),
            };
            lines.push(
                Line::new()
                    .plain(INDENT)
                    .push(
                        Tone::Failed,
                        format!(
                            "{} {} ({name}): ",
                            to.glyphs.mark(crate::glyphs::Mark::Failed),
                            words::FAULT
                        ),
                    )
                    .plain(to.text(msg).into_owned()),
            );
        }
        lines
    }

    fn markup(&self, to: &Markup) -> String {
        let mut out = match to.diagrams {
            Diagrams::Outline => outline::outline(&self.chart, to.glyphs())
                .into_iter()
                .map(|l| format!("- {}", markup::plain_text(&l)))
                .collect::<Vec<_>>()
                .join("\n"),
            Diagrams::Mermaid => {
                let src = self.chart.to_mermaid();
                let fence = markup::fence(&src);
                format!("{fence}mermaid\n{src}\n{fence}")
            }
        };
        if let Some(from) = &self.connecting_from {
            out.push_str(&format!(
                "\n\n{} `{from}` {}",
                words::CONNECTING,
                to.glyphs().arrow()
            ));
        }
        for (target, msg) in &self.faults {
            let name = match target {
                Chosen::Node(id) | Chosen::Edge(id) | Chosen::Group(id) => id.as_str(),
            };
            out.push_str(&format!(
                "\n\n- **{} (`{name}`):** {}",
                words::FAULT,
                markup::plain_text(msg)
            ));
        }
        out
    }

    fn boxes(&self, to: &Boxes) -> Element {
        Element::Canvas {
            part: to.part("canvas"),
            drawing: self.drawing(),
            connecting_from: self.connecting_from.clone(),
        }
    }
}

fn highlight_box_slice(row: &str, bx: usize, bw: usize) -> Line {
    let mut before = String::new();
    let mut inside = String::new();
    let mut after = String::new();
    let mut col = 0;
    for ch in row.chars() {
        let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(1);
        if col < bx {
            before.push(ch);
        } else if col < bx + bw {
            inside.push(ch);
        } else {
            after.push(ch);
        }
        col += cw;
    }
    Line::new()
        .plain(INDENT)
        .plain(before)
        .push_filled(Tone::Strong, Fill::Selection, inside)
        .plain(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::flowchart::{Direction, Edge, Node};

    #[test]
    fn canvas_navigates_connects_and_preserves_selection() {
        let chart = Flowchart::new(Direction::Right)
            .with_node(Node::new("plan", "Plan"))
            .with_node(Node::new("build", "Build"))
            .with_edge(Edge::new(0, 1).with_id("e1"));
        let mut canvas = Canvas::new(chart);
        assert_eq!(
            canvas.take(CanvasInput::Key(Stroke::Tab)),
            Some(CanvasAsk::Chose(Some(Chosen::Node("plan".into()))))
        );
        assert_eq!(
            canvas.take(CanvasInput::Key(Stroke::Right)),
            Some(CanvasAsk::Chose(Some(Chosen::Node("build".into()))))
        );
        // Start edge from build, move to plan, press Enter to connect.
        assert_eq!(canvas.take(CanvasInput::Key(Stroke::Char('c'))), None);
        assert_eq!(canvas.connecting_from(), Some("build"));
        assert_eq!(
            canvas.take(CanvasInput::Key(Stroke::Left)),
            Some(CanvasAsk::Chose(Some(Chosen::Node("plan".into()))))
        );
        assert_eq!(
            canvas.take(CanvasInput::Key(Stroke::Enter)),
            Some(CanvasAsk::Connect {
                from: "build".into(),
                to: "plan".into(),
            })
        );
    }
}
