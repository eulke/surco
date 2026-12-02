//! Every option of a decision, what it costs, and the command that chooses it.

use surco_core::components::{Chosen, Decision, DecisionOption};
use surco_core::width::{INDENT, cell_width, wrap};
use surco_core::{Fill, Line, Look, Tone};

pub(super) fn lines(decision: &Decision, look: &Look) -> Vec<Line> {
    let under = format!("{INDENT}{INDENT}");
    let room = look.width.cells().saturating_sub(cell_width(&under));
    let mut lines = Vec::new();
    for option in &decision.options {
        lines.extend(head(option, &under, room));
        let mut said: Vec<String> = option.tradeoff.iter().cloned().collect();
        said.extend(option.asks.iter().map(|asks| format!("asks: {asks}")));
        for part in said.iter().flat_map(|text| wrap(text, room)) {
            lines.push(Line::new().plain(under.as_str()).push(Tone::Muted, part));
        }
        if let Some(command) = decision.command(option) {
            lines.push(
                Line::new()
                    .plain(under.as_str())
                    .push(Tone::Strong, command),
            );
        }
    }
    if !decision.otherwise.is_empty() {
        lines.push(
            Line::new()
                .plain(INDENT)
                .push(Tone::Muted, otherwise_title(decision)),
        );
        lines.extend(super::next::steps(&decision.otherwise, &under, look));
    }
    let edge = Line::new()
        .push(Tone::NeedsYou, look.glyphs.decision_edge().to_string())
        .plain(" ");
    lines
        .into_iter()
        .map(|line| {
            let rest = line.slice(INDENT.len()..line.text().len());
            edge.clone().then(rest).filled(Fill::Tint)
        })
        .collect()
}

pub(in crate::surface) fn otherwise_title(decision: &Decision) -> &str {
    match &decision.chosen {
        Chosen::Here { .. } => super::OR,
        Chosen::OnTheForge { elsewhere, .. } => elsewhere.as_str(),
    }
}

fn head(option: &DecisionOption, under: &str, room: usize) -> Vec<Line> {
    let id = option.id.as_str();
    let label = option.said_label().map(|label| format!(": {label}"));
    let said = format!("{id}{}", label.unwrap_or_default());
    wrap(&said, room)
        .into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => {
                let rest = part.strip_prefix(id).unwrap_or_default().to_string();
                Line::new().plain(INDENT).push(Tone::Strong, id).plain(rest)
            }
            _ => Line::new().plain(under).plain(part),
        })
        .collect()
}
