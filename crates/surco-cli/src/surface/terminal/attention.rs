//! Attention banner requesting human action and how to answer it.

use super::APART;
use surco_core::components::{Answer, Attention};
use surco_core::width::{cell_width, truncate};
use surco_core::{Line, Look, Tone};

pub(super) fn lines(attention: &Attention, look: &Look) -> Vec<Line> {
    if attention.asks.trim().is_empty() {
        return Vec::new();
    }
    let glyphs = look.glyphs;
    let width = look.width.cells();
    let row = match &attention.answer {
        Answer::Command(command) => head(attention, look)
            .push(Tone::Strong, command.as_str())
            .push(Tone::Muted, format!(" ({})", attention.asks)),
        Answer::Key(binding) => {
            let head = head(attention, look);
            let tail = Line::new()
                .push(
                    Tone::Faint,
                    format!("{}{} ", " ".repeat(APART), glyphs.sep()),
                )
                .push(Tone::Strong, binding.keys.spelled(glyphs))
                .push(Tone::Muted, format!(" {}", binding.does));
            let room = width.saturating_sub(cell_width(&head.text()) + cell_width(&tail.text()));
            let asks = match cell_width(&attention.asks) <= room {
                true => attention.asks.clone(),
                false => truncate(&attention.asks, room, glyphs),
            };
            head.plain(asks).then(tail)
        }
        Answer::Elsewhere | Answer::Unkeyed => head(attention, look).plain(attention.asks.as_str()),
    };
    vec![row.cut(width, glyphs)]
}

fn head(attention: &Attention, look: &Look) -> Line {
    let status = attention.resolved_status();
    let mark = look.glyphs.mark(status.mark);
    let tone = status.tone();
    let word = status.label;
    let head = match &attention.subject {
        None => Line::new().push(tone, format!("{mark} {word}")),
        Some(subject) => Line::new()
            .push(tone, mark.to_string())
            .plain(" ")
            .push(Tone::Strong, subject.as_str())
            .push(tone, format!(" {word}")),
    };
    head.plain(": ")
}
