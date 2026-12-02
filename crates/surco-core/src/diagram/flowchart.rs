//! A Mermaid flowchart read into a graph: which way it reads, the boxes
//! it names, the groups it gathers them in, and the links between them.
//! A group, `subgraph <id>[<label>]` to its `end`, is a node links name by
//! its id, holding each node first named inside it, a group among them.
//! What this does not read — a group's own `direction`, a title it cannot
//! tell an id in, any other kind of diagram, a line it cannot parse — is
//! not guessed at: the source is shown as written instead.

use crate::glyphs::InAscii;
pub use crate::glyphs::{Shape, Stroke};
use crate::text::one_line;

/// A flowchart: the way it reads, its nodes in the order the source
/// first names them, its groups in the order they open, and its links in
/// the order it draws them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Flowchart {
    pub direction: Direction,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    pub groups: Vec<Group>,
}

impl Flowchart {
    /// An empty flowchart reading in `direction`.
    #[must_use]
    pub fn new(direction: Direction) -> Self {
        Self {
            direction,
            nodes: Vec::new(),
            links: Vec::new(),
            groups: Vec::new(),
        }
    }

    /// Appends `node` and returns its index in [`Flowchart::nodes`].
    pub fn add_node(&mut self, node: Node) -> usize {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    /// This flowchart with `node` appended.
    #[must_use]
    pub fn with_node(mut self, node: Node) -> Self {
        self.add_node(node);
        self
    }

    /// Appends `link`.
    pub fn add_link(&mut self, link: Link) {
        self.links.push(link);
    }

    /// This flowchart with `link` appended.
    #[must_use]
    pub fn with_link(mut self, link: Link) -> Self {
        self.add_link(link);
        self
    }

    /// Links the node with id `from` to the node with id `to`, returning `false`
    /// if either id is missing from [`Flowchart::nodes`].
    pub fn link_ids(
        &mut self,
        from: &str,
        to: &str,
        stroke: Stroke,
        label: Option<String>,
    ) -> bool {
        let Some(from_idx) = self.nodes.iter().position(|n| n.id == from) else {
            return false;
        };
        let Some(to_idx) = self.nodes.iter().position(|n| n.id == to) else {
            return false;
        };
        self.links.push(Link {
            from: from_idx,
            to: to_idx,
            label,
            stroke,
        });
        true
    }

    /// Appends `group`.
    pub fn add_group(&mut self, group: Group) {
        self.groups.push(group);
    }

    /// This flowchart with `group` appended.
    #[must_use]
    pub fn with_group(mut self, group: Group) -> Self {
        self.add_group(group);
        self
    }

    /// Formats this flowchart as Mermaid source that [`flowchart`] parses back
    /// cleanly.
    #[must_use]
    pub fn to_mermaid(&self) -> String {
        let dir = match self.direction {
            Direction::Down => "TD",
            Direction::Up => "BT",
            Direction::Right => "LR",
            Direction::Left => "RL",
        };
        let mut out = format!("flowchart {dir}");
        let mut is_member = vec![false; self.nodes.len()];
        let mut group_of_node = vec![None; self.nodes.len()];
        for (g_idx, group) in self.groups.iter().enumerate() {
            if let Some(slot) = group_of_node.get_mut(group.node) {
                *slot = Some(g_idx);
            }
            for &member in &group.members {
                if let Some(slot) = is_member.get_mut(member) {
                    *slot = true;
                }
            }
        }
        let mut emitted = vec![false; self.nodes.len()];
        for idx in 0..self.nodes.len() {
            if is_member[idx] || emitted[idx] {
                continue;
            }
            if let Some(g_idx) = group_of_node[idx] {
                self.emit_mermaid_group(&mut out, g_idx, 2, &group_of_node, &mut emitted);
            } else if let Some(node) = self.nodes.get(idx) {
                emitted[idx] = true;
                out.push_str("\n  ");
                push_mermaid_node(&mut out, node);
            }
        }
        for link in &self.links {
            let (Some(from), Some(to)) = (self.nodes.get(link.from), self.nodes.get(link.to))
            else {
                continue;
            };
            out.push_str("\n  ");
            out.push_str(&from.id);
            out.push(' ');
            push_mermaid_link(&mut out, link.stroke, link.label.as_deref());
            out.push(' ');
            out.push_str(&to.id);
        }
        out
    }

    fn emit_mermaid_group(
        &self,
        out: &mut String,
        group_idx: usize,
        indent: usize,
        group_of_node: &[Option<usize>],
        emitted: &mut [bool],
    ) {
        let Some(group) = self.groups.get(group_idx) else {
            return;
        };
        let Some(g_node) = self.nodes.get(group.node) else {
            return;
        };
        if let Some(slot) = emitted.get_mut(group.node) {
            if *slot {
                return;
            }
            *slot = true;
        }
        let pad = " ".repeat(indent);
        out.push('\n');
        out.push_str(&pad);
        out.push_str("subgraph ");
        out.push_str(&g_node.id);
        out.push_str("[\"");
        out.push_str(&escape_mermaid_text(&g_node.label));
        out.push_str("\"]");
        for &member in &group.members {
            if emitted.get(member).copied().unwrap_or(true) {
                continue;
            }
            if let Some(Some(inner_idx)) = group_of_node.get(member).copied() {
                self.emit_mermaid_group(out, inner_idx, indent + 2, group_of_node, emitted);
            } else if let Some(node) = self.nodes.get(member) {
                emitted[member] = true;
                out.push('\n');
                out.push_str(&pad);
                out.push_str("  ");
                push_mermaid_node(out, node);
            }
        }
        out.push('\n');
        out.push_str(&pad);
        out.push_str("end");
    }
}

fn escape_mermaid_text(text: &str) -> String {
    let line = one_line(text);
    let mut out = String::with_capacity(line.len());
    for ch in line.chars() {
        match ch {
            '#' => out.push_str("#35;"),
            '"' => out.push_str("#quot;"),
            ';' => out.push_str("#59;"),
            '|' => out.push_str("#124;"),
            '<' => out.push_str("#lt;"),
            '>' => out.push_str("#gt;"),
            '&' => out.push_str("#amp;"),
            '%' => out.push_str("#37;"),
            other => out.push(other),
        }
    }
    out
}

fn push_mermaid_node(out: &mut String, node: &Node) {
    let (open, close) = match node.shape {
        Shape::Box => ("[\"", "\"]"),
        Shape::Round => ("(\"", "\")"),
        Shape::Decision => ("{\"", "\"}"),
    };
    out.push_str(&node.id);
    out.push_str(open);
    out.push_str(&escape_mermaid_text(&node.label));
    out.push_str(close);
}

fn push_mermaid_link(out: &mut String, stroke: Stroke, label: Option<&str>) {
    let arrow = match stroke {
        Stroke::Arrow => "-->",
        Stroke::Open => "---",
        Stroke::Dotted => "-.->",
        Stroke::Thick => "==>",
    };
    out.push_str(arrow);
    if let Some(text) = label {
        out.push('|');
        out.push_str(&escape_mermaid_text(text));
        out.push('|');
    }
}

impl InAscii for Flowchart {
    fn in_ascii(&self) -> Self {
        Flowchart {
            direction: self.direction,
            nodes: self.nodes.in_ascii(),
            links: self.links.in_ascii(),
            groups: self.groups.in_ascii(),
        }
    }
}

/// A group of nodes, `subgraph` to `end`: the node it stands as, which a
/// link names by the group's id, and the nodes first named inside it, by
/// their places in the chart, a group's own node among them. Not a node's
/// [`Shape`]: a group holds boxes, and is drawn around them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Group {
    pub node: usize,
    pub members: Vec<usize>,
}

impl Group {
    /// A group standing at `node` and holding `members`.
    #[must_use]
    pub fn new(node: usize, members: Vec<usize>) -> Self {
        Self { node, members }
    }
}

impl InAscii for Group {
    fn in_ascii(&self) -> Self {
        Group {
            node: self.node,
            members: self.members.clone(),
        }
    }
}

/// The way a flowchart reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Direction {
    /// Top to bottom: `TD`, `TB`.
    Down,
    /// Bottom to top: `BT`.
    Up,
    /// Left to right: `LR`.
    Right,
    /// Right to left: `RL`.
    Left,
}

impl Direction {
    /// Whether the flow runs across the page rather than down it.
    #[must_use]
    pub fn across(self) -> bool {
        matches!(self, Direction::Right | Direction::Left)
    }
}

impl InAscii for Direction {
    fn in_ascii(&self) -> Self {
        *self
    }
}

/// One box of the chart.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Node {
    pub id: String,
    /// What the box says: its label, or its id when it has none.
    pub label: String,
    pub shape: Shape,
}

impl Node {
    /// A box node with `id` and `label` and [`Shape::Box`].
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            shape: Shape::Box,
        }
    }

    /// This node with `shape`.
    #[must_use]
    pub fn with_shape(mut self, shape: Shape) -> Self {
        self.shape = shape;
        self
    }
}

impl InAscii for Node {
    fn in_ascii(&self) -> Self {
        Node {
            id: self.id.in_ascii(),
            label: self.label.in_ascii(),
            shape: self.shape,
        }
    }
}

/// A link from one node to another, by their places in the chart.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Link {
    pub from: usize,
    pub to: usize,
    pub label: Option<String>,
    pub stroke: Stroke,
}

impl Link {
    /// An unlabelled [`Stroke::Arrow`] link from `from` to `to`.
    #[must_use]
    pub fn new(from: usize, to: usize) -> Self {
        Self {
            from,
            to,
            label: None,
            stroke: Stroke::Arrow,
        }
    }

    /// This link with `stroke`.
    #[must_use]
    pub fn with_stroke(mut self, stroke: Stroke) -> Self {
        self.stroke = stroke;
        self
    }

    /// This link with `label`.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl InAscii for Link {
    fn in_ascii(&self) -> Self {
        Link {
            from: self.from,
            to: self.to,
            label: self.label.in_ascii(),
            stroke: self.stroke,
        }
    }
}

/// The flowchart `source` writes, or `None` when it is anything else.
#[must_use]
pub fn flowchart(source: &str) -> Option<Flowchart> {
    let mut statements = source
        .lines()
        .map(|line| line.split("%%").next().unwrap_or_default())
        .flat_map(statements)
        .map(str::trim)
        .filter(|statement| !statement.is_empty());
    let direction = direction(statements.next()?)?;
    let mut chart = Flowchart {
        direction,
        nodes: Vec::new(),
        links: Vec::new(),
        groups: Vec::new(),
    };
    // The groups open where a statement stands, the innermost last.
    let mut open: Vec<usize> = Vec::new();
    for statement in statements {
        let word = statement.split_whitespace().next().unwrap_or_default();
        let named = chart.nodes.len();
        match word {
            "style" | "classDef" | "class" | "linkStyle" | "click" => continue,
            "direction" => return None,
            "subgraph" => {
                let group = opened(&mut chart, &statement["subgraph".len()..])?;
                gathered(&mut chart, open.last().copied(), named);
                open.push(group);
                continue;
            }
            "end" => {
                open.pop()?;
                continue;
            }
            _ => chain(&mut chart, statement)?,
        }
        gathered(&mut chart, open.last().copied(), named);
    }
    if !open.is_empty() {
        return None;
    }
    // A group nothing was named in holds nothing: it is the box it names.
    chart.groups.retain(|group| !group.members.is_empty());
    (!chart.nodes.is_empty()).then_some(chart)
}

/// The group `header`, what follows `subgraph`, opens: its id and, when it
/// has one, its label, as a node, which a link may have named already; by its
/// place among the groups. `None` for a header that is no node, or names a
/// group opened already.
fn opened(chart: &mut Flowchart, header: &str) -> Option<usize> {
    let mut rest = header;
    let node = node(chart, &mut rest)?;
    let reopened = chart.groups.iter().any(|group| group.node == node);
    if reopened || !rest.trim().is_empty() {
        return None;
    }
    chart.groups.push(Group {
        node,
        members: Vec::new(),
    });
    Some(chart.groups.len() - 1)
}

/// The nodes named from `named` on, each held by the group `within` where
/// one is open.
fn gathered(chart: &mut Flowchart, within: Option<usize>, named: usize) {
    if let Some(group) = within {
        let new = named..chart.nodes.len();
        chart.groups[group].members.extend(new);
    }
}

/// The statements of `line`: what its `;` separate, where a `;` is not
/// the end of an entity (`#quot;`) or inside a quoted label.
fn statements(line: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (at, ch) in line.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            ';' if !quoted && !ends_an_entity(&line[start..at]) => {
                found.push(&line[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    found.push(&line[start..]);
    found
}

/// Whether `before` ends in the `#name` of an entity a `;` closes.
fn ends_an_entity(before: &str) -> bool {
    before.rfind('#').is_some_and(|hash| {
        let name = &before[hash + 1..];
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric())
    })
}

/// The way the header `graph TD` or `flowchart LR` says the chart reads.
fn direction(header: &str) -> Option<Direction> {
    let mut words = header.split_whitespace();
    if !matches!(words.next()?, "graph" | "flowchart") {
        return None;
    }
    match words.next() {
        None | Some("TD" | "TB") => Some(Direction::Down),
        Some("BT") => Some(Direction::Up),
        Some("LR") => Some(Direction::Right),
        Some("RL") => Some(Direction::Left),
        Some(_) => None,
    }
}

/// One statement: groups of nodes joined by links, `A & B --> C --> D`.
fn chain(chart: &mut Flowchart, statement: &str) -> Option<()> {
    let mut rest = statement;
    let mut before = group(chart, &mut rest)?;
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Some(());
        }
        let (stroke, label) = link(&mut rest)?;
        let after = group(chart, &mut rest)?;
        for from in &before {
            for to in &after {
                chart.links.push(Link {
                    from: *from,
                    to: *to,
                    label: label.clone(),
                    stroke,
                });
            }
        }
        before = after;
    }
}

/// Nodes joined by `&`, each by its place in the chart.
fn group(chart: &mut Flowchart, rest: &mut &str) -> Option<Vec<usize>> {
    let mut nodes = vec![node(chart, rest)?];
    loop {
        let trimmed = rest.trim_start();
        let Some(after) = trimmed.strip_prefix('&') else {
            return Some(nodes);
        };
        *rest = after.trim_start();
        nodes.push(node(chart, rest)?);
    }
}

/// One node — its id and, when it has one, its shape and label — by its
/// place in the chart; a node named again keeps the label it was given.
fn node(chart: &mut Flowchart, rest: &mut &str) -> Option<usize> {
    let text = rest.trim_start();
    // An id is letters, digits, `_` and `-` — a `-` that opens a link
    // ends it.
    let id_end = text
        .char_indices()
        .find(|(at, c)| {
            let opens_a_link = text[*at..].starts_with("--") || text[*at..].starts_with("-.");
            !(c.is_alphanumeric() || *c == '_' || *c == '-' && !opens_a_link)
        })
        .map_or(text.len(), |(at, _)| at);
    let id = &text[..id_end];
    if id.is_empty() {
        return None;
    }
    let mut after = &text[id_end..];
    let mut labelled = None;
    for (open, close, shape) in SHAPES {
        if let Some(inner) = after.strip_prefix(open) {
            let (label, rest) = labelled_until(inner, close)?;
            labelled = Some((label, *shape));
            after = rest;
            break;
        }
    }
    if let Some(class) = after.strip_prefix(":::") {
        let end = class
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-')))
            .unwrap_or(class.len());
        after = &class[end..];
    }
    *rest = after;
    let at = match chart.nodes.iter().position(|node| node.id == id) {
        Some(at) => at,
        None => {
            chart.nodes.push(Node {
                id: id.to_string(),
                label: id.to_string(),
                shape: Shape::Box,
            });
            chart.nodes.len() - 1
        }
    };
    if let Some((label, shape)) = labelled {
        chart.nodes[at].label = label;
        chart.nodes[at].shape = shape;
    }
    Some(at)
}

/// The brackets a node's label sits in, longest first, and the shape each
/// draws.
const SHAPES: &[(&str, &str, Shape)] = &[
    ("([", "])", Shape::Round),
    ("((", "))", Shape::Round),
    ("[[", "]]", Shape::Box),
    ("[(", ")]", Shape::Box),
    ("{{", "}}", Shape::Decision),
    ("[", "]", Shape::Box),
    ("(", ")", Shape::Round),
    ("{", "}", Shape::Decision),
    (">", "]", Shape::Box),
];

/// A label up to `close` — quoted, or as written — with its entities
/// read, and what follows `close`.
fn labelled_until<'a>(text: &'a str, close: &str) -> Option<(String, &'a str)> {
    let text = text.trim_start();
    if let Some(quoted) = text.strip_prefix('"') {
        let end = quoted.find('"')?;
        let after = quoted[end + 1..].trim_start().strip_prefix(close)?;
        return Some((said(&quoted[..end]), after));
    }
    let end = text.find(close)?;
    Some((said(&text[..end]), &text[end + close.len()..]))
}

/// A link, and its label when it has one: `-->`, `---`, `-.->`, `==>`,
/// labelled `-->|label|` or `-- label -->`.
fn link(rest: &mut &str) -> Option<(Stroke, Option<String>)> {
    let text = rest.trim_start();
    // A label written inside the link: `-- yes -->`, `-. maybe .->`,
    // `== sure ==>`.
    for (open, closes) in INSIDE {
        if let Some(inner) = text.strip_prefix(open)
            && inner.starts_with(' ')
        {
            for (close, stroke) in *closes {
                if let Some(end) = inner.find(close) {
                    *rest = &inner[end + close.len()..];
                    return Some((*stroke, Some(said(inner[..end].trim()))));
                }
            }
        }
    }
    // The link as one token: its line, however long, and its arrowhead.
    let body = text
        .find(|c: char| !matches!(c, '-' | '=' | '.'))
        .unwrap_or(text.len());
    let points = text[body..].starts_with('>');
    if body < 2 || body < 3 && !points {
        return None;
    }
    let line = &text[..body];
    let stroke = if line.contains('.') {
        Stroke::Dotted
    } else if line.contains('=') {
        Stroke::Thick
    } else if points {
        Stroke::Arrow
    } else {
        Stroke::Open
    };
    let mut after = &text[body + usize::from(points)..];
    let label = match after.trim_start().strip_prefix('|') {
        Some(labelled) => {
            let end = labelled.find('|')?;
            after = &labelled[end + 1..];
            Some(said(labelled[..end].trim()))
        }
        None => None,
    };
    *rest = after;
    Some((stroke, label))
}

/// The links a label is written inside, by how each opens and closes.
const INSIDE: &[(&str, &[(&str, Stroke)])] = &[
    ("--", &[("-->", Stroke::Arrow), ("---", Stroke::Open)]),
    ("-.", &[(".->", Stroke::Dotted), (".-", Stroke::Dotted)]),
    ("==", &[("==>", Stroke::Thick), ("===", Stroke::Thick)]),
];

/// A label as a reader reads it: its entities read, a line break as a
/// space, and its spaces collapsed.
fn said(label: &str) -> String {
    let mut text = String::with_capacity(label.len());
    let mut rest = label;
    while let Some(ch) = rest.chars().next() {
        if let Some(after) = rest
            .strip_prefix("<br/>")
            .or_else(|| rest.strip_prefix("<br>"))
            .or_else(|| rest.strip_prefix("<br />"))
        {
            text.push(' ');
            rest = after;
            continue;
        }
        if let Some((entity, decoded)) = [
            ("#quot;", '"'),
            ("#amp;", '&'),
            ("#lt;", '<'),
            ("#gt;", '>'),
            ("#nbsp;", ' '),
            ("#124;", '|'),
            ("#37;", '%'),
            ("#35;", '#'),
            ("#59;", ';'),
        ]
        .into_iter()
        .find(|(entity, _)| rest.starts_with(entity))
        {
            text.push(decoded);
            rest = &rest[entity.len()..];
            continue;
        }
        text.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests;
