//! Interactive decision [`Card`] rendering including embedded blocks,
//! [`CardBadge`], choices, typed input, and [`RoundState`] rounds.

use surco_core::Mark;
use surco_core::components::{
    Card, CardBadge, CardBody, ChoiceRow, Choices, RoundRow, RoundState, TypedRow,
};

use super::GLYPHS;
use super::blocks::{Reader, draw_all};
use super::screen;
use super::text::{esc, mark, words};

/// Renders a [`Card`] with its header, context, embedded blocks, badge, body, and legend.
pub(super) fn card(reader: &mut Reader, card: &Card, depth: usize) -> String {
    let mut parts = vec![head(card)];
    parts.extend(
        card.about
            .iter()
            .filter(|about| !about.is_empty())
            .map(|about| format!("<p>{}</p>", words(about))),
    );
    let embedded = draw_all(reader, &card.blocks, depth);
    if !embedded.is_empty() {
        parts.push(embedded);
    }
    if let Some(badge) = &card.badge {
        parts.push(badge_line(badge));
    }
    parts.extend(body(&card.body));
    let keys = screen::legend(&card.legend);
    if !keys.is_empty() {
        parts.push(keys);
    }
    format!(r#"<div class="card">{}</div>"#, parts.join(""))
}

fn head(card: &Card) -> String {
    let edge = card
        .edge
        .as_deref()
        .map(|edge| format!(r#" <span class="muted">{}</span>"#, words(edge)))
        .unwrap_or_default();
    format!(
        r#"<p class="attention">{} <b>{}</b>{edge}</p>"#,
        mark(Mark::NeedsYou),
        words(&card.question)
    )
}

fn badge_line(badge: &CardBadge) -> String {
    let detail = badge
        .detail
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| format!(r#" <span class="muted">({})</span>"#, words(d)))
        .unwrap_or_default();
    format!(
        r#"<p class="card-badge">{} <b>{}</b>{detail}</p>"#,
        mark(badge.mark),
        words(&badge.label)
    )
}

fn body(body: &CardBody) -> Vec<String> {
    match body {
        CardBody::Choosing { choices, then } => {
            let mut parts = vec![listed(choices)];
            if let Some(then) = then.as_deref().filter(|then| !then.is_empty()) {
                parts.push(format!(
                    r#"<p><span class="muted">then</span> {}</p>"#,
                    words(then)
                ));
            }
            parts
        }
        CardBody::Saying {
            choices,
            asks,
            typed,
            refused,
        } => {
            let mut parts = vec![
                listed(choices),
                format!("<p><b>{}</b></p>", words(asks)),
                format!("<p>{}</p>", typed_line(typed)),
            ];
            if let Some(refused) = refused {
                parts.push(format!("<p>{} {}</p>", mark(Mark::Failed), words(refused)));
            }
            parts
        }
        CardBody::Round(rows) => vec![round(rows)],
    }
}

pub(super) fn listed(choices: &Choices) -> String {
    choices
        .rows
        .iter()
        .enumerate()
        .map(|(at, row)| option(row, at == choices.at))
        .collect()
}

fn option(row: &ChoiceRow, pointed: bool) -> String {
    let pointer = match pointed {
        true => format!("{} ", GLYPHS.pointer()),
        false => String::new(),
    };
    let mut drawn = format!(r#"<div class="opt"><b>{pointer}{}</b>"#, esc(&row.name));
    if let Some(key) = &row.key {
        drawn.push_str(&format!(r#" <span class="key">{}</span>"#, esc(key)));
    }
    if let Some(said) = &row.said {
        drawn.push_str(&format!(r#" <span class="does">{}</span>"#, words(said)));
    }
    if let Some(cost) = &row.cost {
        drawn.push_str(&format!(r#" <span class="costs">{}</span>"#, words(cost)));
    }
    drawn.push_str("</div>");
    drawn
}

pub(super) fn typed_line(typed: &TypedRow) -> String {
    let sep = if !typed.prompt.is_empty()
        && !typed.prompt.ends_with(char::is_whitespace)
        && !typed.is_empty()
    {
        " "
    } else {
        ""
    };
    format!(
        r#"<span class="muted">{}</span>{sep}<code>{}{}</code>"#,
        esc(&typed.prompt),
        esc(&typed.before),
        esc(&typed.after)
    )
}

fn round(rows: &[RoundRow]) -> String {
    let items: String = rows.iter().map(question).collect();
    format!("<ul>{items}</ul>")
}

fn question(row: &RoundRow) -> String {
    let asked = match &row.note {
        Some(note) => format!(
            r#"{} <span class="muted">{}</span>"#,
            words(&row.asked),
            words(note)
        ),
        None => words(&row.asked),
    };
    let status_mark = mark(row.resolved_status().mark);
    let inner = match &row.state {
        RoundState::Answered(said) => {
            format!("{status_mark} {asked} <b>{}</b>", words(said))
        }
        RoundState::Ahead => format!("{status_mark} {asked}"),
        RoundState::Typing { typed, refused } => format!(
            "{status_mark} <b>{asked}</b><br>{}{}",
            typed_line(typed),
            refusals(refused)
        ),
        RoundState::Picking {
            choices,
            filter,
            refused,
        } => {
            let filter = filter
                .as_deref()
                .map(|filter| {
                    format!(
                        r#"<br><span class="muted">filter</span> <b>{}</b>"#,
                        words(filter)
                    )
                })
                .unwrap_or_default();
            let listed = match choices {
                Some(choices) => listed(choices),
                None => r#"<p class="muted">nothing matches</p>"#.to_string(),
            };
            format!(
                "{status_mark} <b>{asked}</b>{filter}{listed}{}",
                refusals(refused)
            )
        }
    };
    format!("<li>{inner}</li>")
}

fn refusals(refused: &[String]) -> String {
    refused
        .iter()
        .map(|said| format!("<br>{} {}", mark(Mark::Failed), words(said)))
        .collect()
}
