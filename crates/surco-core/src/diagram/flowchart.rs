//! Flowchart graph model, Mermaid parser, and structural fault checks.

use std::collections::HashSet;

use crate::glyphs::Mark;
pub use crate::glyphs::{EdgeKind, Shape};
use crate::text::one_line;

/// Semantic routing role of an [`Edge`] in a flowchart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum EdgeRole {
    #[default]
    Forward,
    LoopBack,
    Branch,
    SideLane,
}

/// Primary or secondary (standby) layout lane for a [`Group`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Lane {
    #[default]
    Primary,
    Secondary,
}

/// Identifier of an element inside a flowchart or canvas (survives graph edits).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Chosen {
    Node(String),
    Edge(String),
    Group(String),
}

/// Structural fault kind found by [`Flowchart::faults`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FaultKind {
    EndIsNoNode,
    IdTwice,
    GroupToItsMember,
}

/// One structural fault detected in a [`Flowchart`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChartFault {
    pub chosen: Chosen,
    pub kind: FaultKind,
}

/// A flowchart: its flow direction, optional band column cap, nodes, edges, and groups.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Flowchart {
    pub direction: Direction,
    /// Optional maximum layers per horizontal band before wrapping to a new band.
    pub max_columns: Option<usize>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub groups: Vec<Group>,
}

impl Flowchart {
    #[must_use]
    pub fn new(direction: Direction) -> Self {
        Self {
            direction,
            max_columns: None,
            nodes: Vec::new(),
            edges: Vec::new(),
            groups: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_max_columns(mut self, max_columns: usize) -> Self {
        self.max_columns = Some(max_columns.max(1));
        self
    }

    pub fn add_node(&mut self, node: Node) -> usize {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    #[must_use]
    pub fn with_node(mut self, node: Node) -> Self {
        self.add_node(node);
        self
    }

    pub fn add_edge(&mut self, mut edge: Edge) {
        if edge.id.is_empty() {
            let idx = self.edges.len();
            edge.id = match (self.nodes.get(edge.from), self.nodes.get(edge.to)) {
                (Some(from), Some(to)) => format!("{}->{}#{idx}", from.id, to.id),
                _ => format!("e{}_{}#{idx}", edge.from, edge.to),
            };
        }
        self.edges.push(edge);
    }

    #[must_use]
    pub fn with_edge(mut self, edge: Edge) -> Self {
        self.add_edge(edge);
        self
    }

    /// Connects two nodes by id, returning `false` if either id is missing.
    pub fn connect_ids(
        &mut self,
        from: &str,
        to: &str,
        kind: EdgeKind,
        label: Option<String>,
    ) -> bool {
        let Some(from_idx) = self.nodes.iter().position(|n| n.id == from) else {
            return false;
        };
        let Some(to_idx) = self.nodes.iter().position(|n| n.id == to) else {
            return false;
        };
        let id = format!("{from}->{to}#{}", self.edges.len());
        self.edges.push(Edge {
            id,
            from: from_idx,
            to: to_idx,
            label,
            kind,
            role: EdgeRole::Forward,
        });
        true
    }

    pub fn add_group(&mut self, mut group: Group) {
        if let Some(g_node) = self.nodes.get(group.node) {
            if group.id.is_empty() {
                group.id = g_node.id.clone();
            }
            if group.label.is_empty() {
                group.label = g_node.label.clone();
            }
        } else if group.id.is_empty() {
            group.id = format!("g{}", group.node);
        }
        self.groups.push(group);
    }

    #[must_use]
    pub fn with_group(mut self, group: Group) -> Self {
        self.add_group(group);
        self
    }

    /// Checks this chart for structural faults: duplicate node IDs, dangling edge
    /// endpoints, or edges directly connecting a group to one of its own members.
    #[must_use]
    pub fn faults(&self) -> Vec<ChartFault> {
        let mut faults = Vec::new();
        let mut seen_nodes = HashSet::new();
        for node in &self.nodes {
            if !seen_nodes.insert(node.id.as_str()) {
                faults.push(ChartFault {
                    chosen: Chosen::Node(node.id.clone()),
                    kind: FaultKind::IdTwice,
                });
            }
        }
        let n = self.nodes.len();
        for edge in &self.edges {
            if edge.from >= n || edge.to >= n {
                faults.push(ChartFault {
                    chosen: Chosen::Edge(edge.id.clone()),
                    kind: FaultKind::EndIsNoNode,
                });
            }
        }
        // Check direct or transitive membership for group-to-member edges.
        let mut parent = vec![None; n];
        for g in &self.groups {
            if g.node < n {
                for &m in &g.members {
                    if m < n && m != g.node && parent[m].is_none() {
                        parent[m] = Some(g.node);
                    }
                }
            }
        }
        let holds = |ancestor: usize, mut node: usize| -> bool {
            let mut steps = 0;
            while let Some(p) = parent.get(node).copied().flatten() {
                if p == ancestor {
                    return true;
                }
                node = p;
                steps += 1;
                if steps > n {
                    break;
                }
            }
            false
        };
        for edge in &self.edges {
            if edge.from < n
                && edge.to < n
                && (holds(edge.from, edge.to) || holds(edge.to, edge.from))
            {
                faults.push(ChartFault {
                    chosen: Chosen::Edge(edge.id.clone()),
                    kind: FaultKind::GroupToItsMember,
                });
            }
        }
        faults
    }

    /// Formats this flowchart as Mermaid source that [`flowchart`] parses back cleanly.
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
        for edge in &self.edges {
            let (Some(from), Some(to)) = (self.nodes.get(edge.from), self.nodes.get(edge.to))
            else {
                continue;
            };
            out.push_str("\n  ");
            out.push_str(&from.id);
            out.push(' ');
            push_mermaid_edge(&mut out, edge.kind, edge.label.as_deref());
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
    if let Some(note) = &node.note
        && !note.trim().is_empty()
    {
        out.push_str("<br/>");
        out.push_str(&escape_mermaid_text(note));
    }
    out.push_str(close);
}

fn push_mermaid_edge(out: &mut String, kind: EdgeKind, label: Option<&str>) {
    let arrow = match kind {
        EdgeKind::Arrow => "-->",
        EdgeKind::Open => "---",
        EdgeKind::Dotted => "-.->",
        EdgeKind::Thick => "==>",
    };
    out.push_str(arrow);
    if let Some(text) = label {
        out.push('|');
        out.push_str(&escape_mermaid_text(text));
        out.push('|');
    }
}

/// A group of nodes (`subgraph` to `end`) with stable id, label, and layout lane.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Group {
    pub id: String,
    pub label: String,
    pub node: usize,
    pub members: Vec<usize>,
    pub lane: Lane,
}

impl Group {
    #[must_use]
    pub fn new(node: usize, members: Vec<usize>) -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            node,
            members,
            lane: Lane::Primary,
        }
    }

    #[must_use]
    pub fn named(
        id: impl Into<String>,
        label: impl Into<String>,
        node: usize,
        members: Vec<usize>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            node,
            members,
            lane: Lane::Primary,
        }
    }

    #[must_use]
    pub fn with_lane(mut self, lane: Lane) -> Self {
        self.lane = lane;
        self
    }
}

/// The way a flowchart reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Down,
    Up,
    Right,
    Left,
}

impl Direction {
    #[must_use]
    pub const fn across(self) -> bool {
        matches!(self, Direction::Right | Direction::Left)
    }

    #[must_use]
    pub const fn reversed(self) -> bool {
        matches!(self, Direction::Up | Direction::Left)
    }
}

/// One box of the chart.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub shape: Shape,
    /// Optional status mark rendered beside the node label.
    pub mark: Option<Mark>,
    /// Optional secondary line rendered under the node label inside its box.
    pub note: Option<String>,
}

impl Node {
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            shape: Shape::Box,
            mark: None,
            note: None,
        }
    }

    #[must_use]
    pub fn with_shape(mut self, shape: Shape) -> Self {
        self.shape = shape;
        self
    }

    #[must_use]
    pub fn with_mark(mut self, mark: Mark) -> Self {
        self.mark = Some(mark);
        self
    }

    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// A directed or undirected edge between two nodes in a [`Flowchart`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Edge {
    pub id: String,
    pub from: usize,
    pub to: usize,
    pub label: Option<String>,
    pub kind: EdgeKind,
    pub role: EdgeRole,
}

impl Edge {
    #[must_use]
    pub fn new(from: usize, to: usize) -> Self {
        Self {
            id: String::new(),
            from,
            to,
            label: None,
            kind: EdgeKind::Arrow,
            role: EdgeRole::Forward,
        }
    }

    #[must_use]
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = id.into();
        self
    }

    #[must_use]
    pub fn with_kind(mut self, kind: EdgeKind) -> Self {
        self.kind = kind;
        self
    }

    #[must_use]
    pub fn with_role(mut self, role: EdgeRole) -> Self {
        self.role = role;
        self
    }

    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

/// Parses Mermaid flowchart syntax into a [`Flowchart`], or `None` if unsupported.
#[must_use]
pub fn flowchart(source: &str) -> Option<Flowchart> {
    let mut statements = source
        .lines()
        .map(|line| line.split("%%").next().unwrap_or_default())
        .flat_map(statements)
        .map(str::trim)
        .filter(|statement| !statement.is_empty());
    let direction = direction(statements.next()?)?;
    let mut chart = Flowchart::new(direction);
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
    chart.groups.retain(|group| !group.members.is_empty());
    (!chart.nodes.is_empty()).then_some(chart)
}

fn opened(chart: &mut Flowchart, header: &str) -> Option<usize> {
    let mut rest = header;
    let node_idx = node(chart, &mut rest)?;
    let reopened = chart.groups.iter().any(|group| group.node == node_idx);
    if reopened || !rest.trim().is_empty() {
        return None;
    }
    let id = chart.nodes[node_idx].id.clone();
    let label = chart.nodes[node_idx].label.clone();
    chart.groups.push(Group {
        id,
        label,
        node: node_idx,
        members: Vec::new(),
        lane: Lane::Primary,
    });
    Some(chart.groups.len() - 1)
}

fn gathered(chart: &mut Flowchart, within: Option<usize>, named: usize) {
    if let Some(group) = within {
        let new = named..chart.nodes.len();
        chart.groups[group].members.extend(new);
    }
}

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

fn ends_an_entity(before: &str) -> bool {
    before.rfind('#').is_some_and(|hash| {
        let name = &before[hash + 1..];
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric())
    })
}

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

fn chain(chart: &mut Flowchart, statement: &str) -> Option<()> {
    let mut rest = statement;
    let mut before = group(chart, &mut rest)?;
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Some(());
        }
        let (kind, label) = parse_edge(&mut rest)?;
        let after = group(chart, &mut rest)?;
        for &from in &before {
            for &to in &after {
                let from_id = &chart.nodes[from].id;
                let to_id = &chart.nodes[to].id;
                let idx = chart.edges.len();
                let id = format!("{from_id}->{to_id}#{idx}");
                chart.edges.push(Edge {
                    id,
                    from,
                    to,
                    label: label.clone(),
                    kind,
                    role: EdgeRole::Forward,
                });
            }
        }
        before = after;
    }
}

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

fn node(chart: &mut Flowchart, rest: &mut &str) -> Option<usize> {
    let text = rest.trim_start();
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
            chart.nodes.push(Node::new(id, id));
            chart.nodes.len() - 1
        }
    };
    if let Some((label, shape)) = labelled {
        chart.nodes[at].label = label;
        chart.nodes[at].shape = shape;
    }
    Some(at)
}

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

fn parse_edge(rest: &mut &str) -> Option<(EdgeKind, Option<String>)> {
    let text = rest.trim_start();
    for (open, closes) in INSIDE {
        if let Some(inner) = text.strip_prefix(open)
            && inner.starts_with(' ')
        {
            for (close, kind) in *closes {
                if let Some(end) = inner.find(close) {
                    *rest = &inner[end + close.len()..];
                    return Some((*kind, Some(said(inner[..end].trim()))));
                }
            }
        }
    }
    let body = text
        .find(|c: char| !matches!(c, '-' | '=' | '.'))
        .unwrap_or(text.len());
    let points = text[body..].starts_with('>');
    if body < 2 || body < 3 && !points {
        return None;
    }
    let line = &text[..body];
    let kind = if line.contains('.') {
        EdgeKind::Dotted
    } else if line.contains('=') {
        EdgeKind::Thick
    } else if points {
        EdgeKind::Arrow
    } else {
        EdgeKind::Open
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
    Some((kind, label))
}

const INSIDE: &[(&str, &[(&str, EdgeKind)])] = &[
    ("--", &[("-->", EdgeKind::Arrow), ("---", EdgeKind::Open)]),
    ("-.", &[(".->", EdgeKind::Dotted), (".-", EdgeKind::Dotted)]),
    ("==", &[("==>", EdgeKind::Thick), ("===", EdgeKind::Thick)]),
];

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
