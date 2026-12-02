//! Layered SVG box and subgraph placement solver (saturating-arithmetic safe).

mod links;

use std::collections::BTreeMap;

use surco_core::diagram::layer::{Element, Layered};
use surco_core::diagram::{Direction, Flowchart, Node, Shape};
use surco_core::width::cell_width;

use crate::text::esc;

const CELL: usize = 9;
const LINE: usize = 17;
const BASELINE: usize = 12;
const PAD_ALONG: usize = 12;
const PAD_ACROSS: usize = 7;
const DIAMOND: (usize, usize) = (28, 18);
const ROUND: usize = 14;
const SQUARE: usize = 5;
const LAYER_GAP: usize = 96;
const STACK_GAP: usize = 18;
const LANE: usize = 16;
const BACK: usize = 30;
const MARGIN: usize = 2;
const GROUP_PAD: usize = 10;
const TITLE: usize = LINE;

#[derive(Debug, Clone, Copy, Default)]
struct Placed {
    along: usize,
    across: usize,
    long: usize,
    wide: usize,
}

impl Placed {
    fn middle(self) -> usize {
        self.across + self.wide / 2
    }
}

fn size(node: &Node, horizontal: bool) -> (usize, usize) {
    let lines: Vec<&str> = node.label.split('\n').collect();
    let widest = lines
        .iter()
        .map(|line| cell_width(line))
        .max()
        .unwrap_or_default();
    let mut width = widest * CELL + 2 * PAD_ALONG;
    let mut height = lines.len() * LINE + 2 * PAD_ACROSS;
    if matches!(node.shape, Shape::Decision) {
        width += DIAMOND.0;
        height += DIAMOND.1;
    }
    match horizontal {
        true => (width, height),
        false => (height, width),
    }
}

pub(super) struct Layout {
    horizontal: bool,
    onward: bool,
    boxes: Vec<Placed>,
    layer_of: Vec<usize>,
    layers: Vec<(usize, usize)>,
    lanes: BTreeMap<(usize, usize), usize>,
    inside: Vec<Option<Layout>>,
    long: usize,
    wide: usize,
}

impl Layout {
    pub(super) fn of(
        chart: &Flowchart,
        layered: &Layered,
        groups: &[Option<(usize, usize)>],
    ) -> Self {
        let horizontal = matches!(chart.direction, Direction::Right | Direction::Left);
        let onward = matches!(chart.direction, Direction::Right | Direction::Down);
        let sizes: Vec<(usize, usize)> = chart
            .nodes
            .iter()
            .zip(groups)
            .map(|(node, held)| match held {
                Some(held) => group_size(node, *held, horizontal),
                None => size(node, horizontal),
            })
            .collect();
        let stacks: Vec<usize> = layered
            .layers
            .iter()
            .map(|layer| stack(layer, &sizes))
            .collect();
        let wide = stacks.iter().copied().max().unwrap_or_default();
        let (layers, long) = lengths(layered, &sizes, onward);
        let mut layout = Layout {
            horizontal,
            onward,
            boxes: vec![Placed::default(); chart.nodes.len()],
            layer_of: vec![0; chart.nodes.len()],
            layers,
            lanes: BTreeMap::new(),
            inside: Vec::new(),
            long,
            wide,
        };
        for (at, layer) in layered.layers.iter().enumerate() {
            let cross = MARGIN + wide.saturating_sub(stacks[at]) / 2;
            layout.place(at, layer, cross, &sizes);
        }
        layout
    }

    fn place(&mut self, at: usize, layer: &[Element], mut cross: usize, sizes: &[(usize, usize)]) {
        let (start, length) = self.layers[at];
        for element in layer {
            match element {
                Element::Node(node) => {
                    let (long, wide) = sizes[*node];
                    let along = start + length.saturating_sub(long) / 2;
                    self.boxes[*node] = Placed {
                        along,
                        across: cross,
                        long,
                        wide,
                    };
                    self.layer_of[*node] = at;
                    cross += wide + STACK_GAP;
                }
                Element::Through(link) => {
                    self.lanes.insert((at, *link), cross + LANE / 2);
                    cross += LANE + STACK_GAP;
                }
            }
        }
    }

    pub(super) fn hold(&mut self, inside: Vec<Option<Layout>>) {
        self.inside = inside;
    }

    fn origin(&self, at: usize) -> (usize, usize) {
        let place = self.boxes[at];
        match self.horizontal {
            true => (place.along + GROUP_PAD, place.across + GROUP_PAD + TITLE),
            false => (place.along + GROUP_PAD + TITLE, place.across + GROUP_PAD),
        }
    }

    fn end(&self, at: usize, member: Option<usize>) -> Placed {
        let inside = member.zip(self.inside.get(at).and_then(Option::as_ref));
        let Some((member, inside)) = inside else {
            return self.boxes[at];
        };
        let (along, across) = self.origin(at);
        let held = inside.boxes[member];
        Placed {
            along: along + held.along,
            across: across + held.across,
            ..held
        }
    }

    pub(super) fn group(&self, at: usize, node: &Node, held: &str) -> String {
        let place = self.boxes[at];
        let (x, y, width, height) = match self.horizontal {
            true => (place.along, place.across, place.long, place.wide),
            false => (place.across, place.along, place.wide, place.long),
        };
        let (along, across) = self.origin(at);
        let (left, top) = match self.horizontal {
            true => (along, across),
            false => (across, along),
        };
        format!(
            "<rect class=\"group\" x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" rx=\"{SQUARE}\"/><text class=\"title\" x=\"{}\" y=\"{}\">{}</text><g transform=\"translate({left} {top})\">{held}</g>",
            x + GROUP_PAD,
            y + GROUP_PAD + BASELINE,
            esc(&node.label)
        )
    }

    pub(super) fn size(&self, back: usize) -> (usize, usize) {
        let wide = self.wide + BACK * back + 2 * MARGIN;
        match self.horizontal {
            true => (self.long, wide),
            false => (wide, self.long),
        }
    }

    pub(super) fn node(&self, at: usize, node: &Node) -> String {
        let place = self.boxes[at];
        let (x, y, width, height) = match self.horizontal {
            true => (place.along, place.across, place.long, place.wide),
            false => (place.across, place.along, place.wide, place.long),
        };
        let shape = match node.shape {
            Shape::Decision => format!(
                "<polygon class=\"node\" points=\"{},{y} {},{} {},{} {x},{}\"/>",
                x + width / 2,
                x + width,
                y + height / 2,
                x + width / 2,
                y + height,
                y + height / 2,
            ),
            Shape::Round => rect(x, y, width, height, ROUND),
            Shape::Box => rect(x, y, width, height, SQUARE),
        };
        let lines: Vec<&str> = node.label.split('\n').collect();
        let top = y + height.saturating_sub(lines.len() * LINE) / 2;
        let words: String = lines
            .iter()
            .enumerate()
            .map(|(row, line)| {
                format!(
                    "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{}</text>",
                    x + width / 2,
                    top + row * LINE + BASELINE,
                    esc(line)
                )
            })
            .collect();
        format!("{shape}{words}")
    }
}

pub(super) fn side_of(node: &Node, held: (usize, usize), inside: &Layout, member: usize) -> f64 {
    let horizontal = inside.horizontal;
    let (_, wide) = group_size(node, held, horizontal);
    let inset = match horizontal {
        true => GROUP_PAD + TITLE,
        false => GROUP_PAD,
    };
    (inset + inside.boxes[member].middle()) as f64 / wide.max(1) as f64 - 0.5
}

fn group_size(node: &Node, (wide, high): (usize, usize), horizontal: bool) -> (usize, usize) {
    let titled = cell_width(&node.label) * CELL;
    let width = wide.max(titled) + 2 * GROUP_PAD;
    let height = high + 2 * GROUP_PAD + TITLE;
    match horizontal {
        true => (width, height),
        false => (height, width),
    }
}

fn rect(x: usize, y: usize, width: usize, height: usize, curve: usize) -> String {
    format!("<rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" rx=\"{curve}\"/>")
}

fn stack(layer: &[Element], sizes: &[(usize, usize)]) -> usize {
    let taken: usize = layer
        .iter()
        .map(|element| match element {
            Element::Node(node) => sizes[*node].1,
            Element::Through(_) => LANE,
        })
        .sum();
    taken + STACK_GAP * layer.len().saturating_sub(1)
}

fn lengths(
    layered: &Layered,
    sizes: &[(usize, usize)],
    onward: bool,
) -> (Vec<(usize, usize)>, usize) {
    let count = layered.layers.len();
    let mut layers = vec![(0, 0); count];
    let mut along = MARGIN;
    let order: Vec<usize> = match onward {
        true => (0..count).collect(),
        false => (0..count).rev().collect(),
    };
    for at in order {
        let length = layered.layers[at]
            .iter()
            .filter_map(|element| match element {
                Element::Node(node) => Some(sizes[*node].0),
                Element::Through(_) => None,
            })
            .max()
            .unwrap_or_default();
        layers[at] = (along, length);
        along += length + LAYER_GAP;
    }
    (layers, along.saturating_sub(LAYER_GAP) + MARGIN)
}
