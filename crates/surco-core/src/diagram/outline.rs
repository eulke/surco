//! A flowchart as one line per chain: what a terminal says of a diagram
//! it has no room to draw in boxes, which still reads in the order the
//! chart flows, then what each of its groups holds.

use crate::diagram::{Edge, Flowchart, Group};
use crate::glyphs::Glyphs;

/// Each chain of `chart` as a line — its boxes in the order the chart
/// flows, a label on the link it is written on — then each box no link
/// reaches and no group holds, then each group and what it holds.
#[must_use]
pub fn outline(chart: &Flowchart, glyphs: Glyphs) -> Vec<String> {
    let valid = |link: &Edge| link.from < chart.nodes.len() && link.to < chart.nodes.len();
    let mut lines = chains(chart, glyphs);
    let linked = |at: usize| {
        chart
            .edges
            .iter()
            .any(|link| valid(link) && (link.from == at || link.to == at))
    };
    let grouped = |at: usize| {
        chart
            .groups
            .iter()
            .any(|group| group.node == at || group.members.contains(&at))
    };
    for (at, node) in chart.nodes.iter().enumerate() {
        if !linked(at) && !grouped(at) {
            lines.push(node.label.clone());
        }
    }
    lines.extend(chart.groups.iter().filter_map(|group| held(chart, group)));
    lines
}

/// Each chain of `chart` as a line: its boxes in the order the chart flows, a
/// label on the link it is written on.
fn chains(chart: &Flowchart, glyphs: Glyphs) -> Vec<String> {
    let valid = |link: &Edge| link.from < chart.nodes.len() && link.to < chart.nodes.len();
    let incoming = |node: usize| {
        chart
            .edges
            .iter()
            .filter(|link| valid(link) && link.to == node)
            .count()
    };
    let outgoing = |node: usize| {
        chart
            .edges
            .iter()
            .filter(|link| valid(link) && link.from == node)
            .count()
    };
    let mut drawn = vec![false; chart.edges.len()];
    let mut lines = Vec::new();
    for start in 0..chart.edges.len() {
        if drawn[start] || !valid(&chart.edges[start]) {
            continue;
        }
        drawn[start] = true;
        let (Some(from_node), Some(first_step)) = (
            chart.nodes.get(chart.edges[start].from),
            step(&chart.edges[start], chart, glyphs),
        ) else {
            continue;
        };
        let mut line = format!("{}{}", from_node.label, first_step);
        let mut at = chart.edges[start].to;
        // A box one link enters and one leaves goes on the same line.
        while incoming(at) == 1 && outgoing(at) == 1 {
            let Some(next) = (0..chart.edges.len()).find(|link| {
                !drawn[*link] && valid(&chart.edges[*link]) && chart.edges[*link].from == at
            }) else {
                break;
            };
            drawn[next] = true;
            if let Some(next_step) = step(&chart.edges[next], chart, glyphs) {
                line.push_str(&next_step);
            }
            at = chart.edges[next].to;
        }
        lines.push(line);
    }
    lines
}

/// What `group` holds, as a line: its label, then each label it holds.
fn held(chart: &Flowchart, group: &Group) -> Option<String> {
    let group_node = chart.nodes.get(group.node)?;
    let held: Vec<&str> = group
        .members
        .iter()
        .filter_map(|member| chart.nodes.get(*member).map(|node| node.label.as_str()))
        .collect();
    Some(format!("{}: {}", group_node.label, held.join(", ")))
}

/// One link, as it reads after the box it leaves: its arrow, its label
/// in parentheses, and the box it reaches.
fn step(link: &Edge, chart: &Flowchart, glyphs: Glyphs) -> Option<String> {
    let target = chart.nodes.get(link.to)?;
    let arrow = match link.kind.points() {
        true => glyphs.arrow(),
        false => glyphs.joins(),
    };
    let label = link
        .label
        .as_ref()
        .map(|label| format!(" ({label})"))
        .unwrap_or_default();
    Some(format!(" {arrow}{label} {}", target.label))
}
