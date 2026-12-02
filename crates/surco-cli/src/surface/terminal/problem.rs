//! Diagnostic problems, source places, and command refusals.

use super::Values;
use surco_core::code::{Language, highlighted, painted};
use surco_core::components::{Place, Problem, Refusal};
use surco_core::width::{INDENT, cell_width, packed, wrap_unbroken};
use surco_core::{Line, Look, Tone};

pub(in crate::surface) const REFUSED: &str = "error:";
pub(in crate::surface) const HELP: &str = "help:";

pub(super) fn lines(problem: &Problem, look: &Look) -> Vec<Line> {
    let tone = problem.severity.tone();
    let word = problem.severity.word();
    let code = problem.code.as_deref().filter(|c| !c.is_empty());
    let prefix_w = match code {
        Some(code) => cell_width(INDENT) + cell_width(word) + 2 + cell_width(code) + 2,
        None => cell_width(INDENT) + cell_width(word) + 2,
    };
    let clamped_under = prefix_w.min(look.width.cells() / 2);
    let under = " ".repeat(clamped_under);
    let room = look.width.cells().saturating_sub(clamped_under);

    let mut lines: Vec<Line> = wrap_unbroken(&problem.said, room)
        .into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => {
                let head = Line::new().plain(INDENT).push(tone, word).plain("  ");
                let head = match code {
                    Some(code) => head.push(Tone::Strong, code).plain("  "),
                    None => head,
                };
                head.plain(part)
            }
            _ => Line::new().plain(under.as_str()).plain(part),
        })
        .collect();

    if let Some(place) = &problem.at {
        lines.extend(place_lines(place, tone, look));
    }

    let label_at = match &problem.at {
        Some(place) => cell_width(INDENT) + cell_width(&place.pad()) + 1,
        None => cell_width(INDENT) * 2,
    };
    let text_at = label_at + cell_width(HELP) + 1;
    if problem.so.is_some() || problem.fix.is_some() {
        lines.extend(super::checklist::hangers(
            (problem.so.as_deref(), problem.fix.as_ref()),
            label_at,
            text_at,
            (look, Values::Wrapped),
        ));
    }
    lines.extend(helped(problem, look));
    lines
}

fn helped(problem: &Problem, look: &Look) -> Vec<Line> {
    if problem.help.is_empty() {
        return Vec::new();
    }
    let lead = match &problem.at {
        Some(place) => format!("{INDENT}{} ", place.pad()),
        None => format!("{INDENT}{INDENT}"),
    };
    let under = format!("{lead}{}", " ".repeat(cell_width(HELP) + 1));
    let room = look.width.cells().saturating_sub(cell_width(&under));
    let items: Vec<&str> = problem.help.iter().map(String::as_str).collect();
    packed(&items, look.glyphs.sep(), room)
        .into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => Line::new()
                .plain(lead.as_str())
                .push(Tone::Strong, HELP)
                .plain(" ")
                .plain(part),
            _ => Line::new().plain(under.as_str()).plain(part),
        })
        .collect()
}

fn place_lines(place: &Place, tone: Tone, look: &Look) -> Vec<Line> {
    let number = place.line.to_string();
    let pad = place.pad();
    let gutter = format!(" {} ", look.glyphs.gutter());
    let mut lines = vec![
        Line::new()
            .plain(INDENT)
            .plain(pad.as_str())
            .push(Tone::Muted, look.glyphs.points_at())
            .plain(" ")
            .plain(place.named()),
    ];
    let Some((source, before, len)) = place.fault() else {
        return lines;
    };
    let marks = look.glyphs.fault().to_string().repeat(len);
    let indent = " ".repeat(cell_width(&before));

    let mut fault_line = Line::new()
        .plain(INDENT)
        .plain(pad.as_str())
        .push(Tone::Muted, gutter.as_str())
        .plain(indent)
        .push(tone, marks);
    if let Some(note) = place.note.as_deref().filter(|n| !n.trim().is_empty()) {
        fault_line = fault_line.plain(" ").push(Tone::Muted, note);
    }

    let snippet = [
        Line::new()
            .plain(INDENT)
            .plain(pad.as_str())
            .push(Tone::Muted, gutter.trim_end()),
        Line::new()
            .plain(INDENT)
            .push(Tone::Muted, number)
            .push(Tone::Muted, gutter.as_str())
            .then(painted(
                &source,
                0..source.len(),
                &highlighted(&source, Language::of(&place.path)),
            )),
        fault_line,
    ];
    if place.wash {
        lines.extend(snippet.into_iter().map(super::document::as_code));
    } else {
        lines.extend(snippet);
    }
    lines
}

pub(super) fn refusal_lines(refusal: &Refusal, look: &Look) -> Vec<Line> {
    let mut written = refusal.said.lines();
    let first = written.next().unwrap_or_default();
    let room = look.width.cells().saturating_sub(cell_width(REFUSED) + 1);
    let mut lines: Vec<Line> = wrap_unbroken(first, room)
        .into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => Line::new()
                .push(Tone::Failed, REFUSED)
                .plain(" ")
                .plain(part),
            _ => Line::new().plain(INDENT).plain(part),
        })
        .collect();
    lines.extend(written.map(|line| Line::new().plain(line)));
    if let Some(detail) = &refusal.detail {
        lines.push(Line::new().plain(INDENT).push(Tone::Muted, detail.as_str()));
    }
    lines
}
