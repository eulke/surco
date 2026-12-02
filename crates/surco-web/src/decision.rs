//! Pending decisions rendered in the `.decide` aside column.

use surco_core::components::{Chosen, Decision, DecisionOption};

use super::text;

/// Renders a [`Decision`] with its option cards and fallback steps.
pub(super) fn decision(decision: &Decision) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !decision.options.is_empty() {
        parts.extend(forge_line(&decision.chosen));
        parts.extend(
            decision
                .options
                .iter()
                .map(|option| option_card(decision, option)),
        );
    }
    if !decision.otherwise.is_empty() {
        parts.push(format!(
            r#"<p class="otherwise">{}</p>{}"#,
            text::words(otherwise_title(&decision.chosen)),
            text::steps(&decision.otherwise)
        ));
    }
    parts.join("\n")
}

fn otherwise_title(chosen: &Chosen) -> &str {
    match chosen {
        Chosen::Here { .. } => "or",
        Chosen::OnTheForge { elsewhere, .. } => elsewhere.as_str(),
    }
}

fn forge_line(chosen: &Chosen) -> Option<String> {
    match chosen {
        Chosen::OnTheForge { forge, .. } => Some(format!(
            r#"<p class="otherwise">on {}</p>"#,
            text::words(forge)
        )),
        Chosen::Here { .. } => None,
    }
}

fn option_card(decision: &Decision, option: &DecisionOption) -> String {
    let mut card = format!(r#"<div class="opt"><b>{}</b>"#, text::esc(&option.id));
    if let Some(label) = option.said_label() {
        card.push_str(&format!(
            r#" <span class="does">{}</span>"#,
            text::words(label)
        ));
    }
    if let Some(tradeoff) = &option.tradeoff {
        card.push_str(&format!(
            r#" <span class="costs">{}</span>"#,
            text::words(tradeoff)
        ));
    }
    if let Some(asks) = &option.asks {
        card.push_str(&format!(
            r#" <span class="costs">asks: {}</span>"#,
            text::words(asks)
        ));
    }
    if let Some(command) = decision.command(option) {
        card.push_str(&text::command(&command));
    }
    card.push_str("</div>");
    card
}
