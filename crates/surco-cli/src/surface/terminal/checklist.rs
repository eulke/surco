//! Verification checklists and `so`/`fix` hangers.

use super::Values;
use surco_core::components::{Check, Checklist, Fix, Found};
use surco_core::width::{INDENT, cell_width, packed, wrap, wrap_unbroken};
use surco_core::{Line, Look, Tone};

pub(in crate::surface) const SO: &str = "so";
pub(in crate::surface) const FIX: &str = "fix";

struct Layout {
    column: usize,
    under: String,
    room: usize,
}

pub(super) fn lines(checklist: &Checklist, look: &Look, values: Values) -> Vec<Line> {
    let values = match checklist.on_their_rows {
        true => Values::OnTheirRow,
        false => values,
    };
    let fold = checklist.fold();
    let rest: Vec<&Check> = checklist.unfolded().collect();
    let subjects = fold.iter().map(|f| f.subject.as_str());
    let layout = layout(checklist, subjects, &rest, look);
    let mut out = Vec::new();
    if let Some(fold) = &fold {
        let mark = Found::Holds.mark();
        let head = Line::new()
            .plain(INDENT)
            .push(mark.tone(), look.glyphs.mark(mark).to_string())
            .plain(" ")
            .push(Tone::Strong, fold.subject.as_str());
        let room = match values {
            Values::Wrapped => layout.room,
            Values::OnTheirRow => usize::MAX,
        };
        let names = packed(&fold.names, look.glyphs.sep(), room);
        out.extend(beside(head, &fold.subject, names, &layout));
        if !rest.is_empty() && !checklist.close_under_its_fold {
            out.push(Line::new());
        }
    }
    for check in rest {
        out.extend(row(
            check,
            checklist.points_at(check),
            &layout,
            (look, values),
        ));
    }
    match values {
        Values::Wrapped => out,
        Values::OnTheirRow => out
            .into_iter()
            .map(|line| line.cut(look.width.cells(), look.glyphs))
            .collect(),
    }
}

fn layout<'a>(
    checklist: &Checklist,
    fold: impl Iterator<Item = &'a str>,
    rows: &[&'a Check],
    look: &Look,
) -> Layout {
    let lead = cell_width(INDENT) + 2;
    let half = look.width.cells() / 2;
    let labels = rows.iter().flat_map(|check| {
        [
            Some(check.subject.as_str()),
            check.so.as_ref().map(|_| SO),
            check.fix.as_ref().map(|_| FIX),
        ]
    });
    let column = fold
        .chain(labels.flatten())
        .map(cell_width)
        .chain(checklist.aligned.iter().map(|s| cell_width(s)))
        .filter(|width| *width <= half)
        .max()
        .unwrap_or(0);
    let under = " ".repeat(lead + column + 2);
    let room = look.width.cells().saturating_sub(cell_width(&under));
    Layout {
        column,
        under,
        room,
    }
}

fn row(
    check: &Check,
    pointed: bool,
    layout: &Layout,
    (look, values): (&Look, Values),
) -> Vec<Line> {
    let mark = check.found.mark();
    let margin = Line::read_along(pointed, look.glyphs);
    let head = margin
        .push(mark.tone(), look.glyphs.mark(mark).to_string())
        .plain(" ")
        .push(Tone::Strong, check.subject.as_str());
    let said = match values {
        Values::Wrapped => wrap(&check.said, layout.room),
        Values::OnTheirRow => vec![check.said.clone()],
    };
    let mut lines = beside(head, &check.subject, said, layout);
    lines.extend(hangers(
        (check.so.as_deref(), check.fix.as_ref()),
        cell_width(INDENT) * 2,
        cell_width(&layout.under),
        (look, values),
    ));
    let hang = " ".repeat(cell_width(INDENT) * 2 + 2);
    lines.extend(
        check
            .details
            .iter()
            .flat_map(|detail| detail.lines())
            .map(|detail| Line::new().plain(hang.as_str()).plain(detail)),
    );
    lines
}

pub(in crate::surface) fn hangers(
    (so, fix): (Option<&str>, Option<&Fix>),
    label_at: usize,
    text_at: usize,
    (look, values): (&Look, Values),
) -> Vec<Line> {
    let column = text_at.saturating_sub(label_at + 2);
    let layout = Layout {
        column,
        under: " ".repeat(text_at),
        room: look.width.cells().saturating_sub(text_at),
    };
    let label = |word: &str| {
        Line::new()
            .plain(" ".repeat(label_at))
            .push(Tone::Muted, word)
    };
    let mut lines = Vec::new();
    let said = |words: &str| match values {
        Values::Wrapped => wrap_unbroken(words, layout.room),
        Values::OnTheirRow => vec![words.to_string()],
    };
    if let Some(so) = so {
        lines.extend(beside(label(SO), SO, said(so), &layout));
    }
    let Some(fix) = fix else {
        return lines;
    };
    let said = said(&fix.said);
    lines.extend(beside(label(FIX), FIX, said, &layout));
    let deep = text_at + cell_width(INDENT);
    let fits = fix
        .paste
        .iter()
        .all(|line| deep + cell_width(line) <= look.width.cells());
    let margin = " ".repeat(match fits {
        true => deep,
        false => label_at + cell_width(INDENT),
    });
    lines.extend(
        fix.paste
            .iter()
            .map(|line| Line::new().plain(margin.as_str()).plain(line.as_str())),
    );
    lines
}

fn beside(head: Line, subject: &str, said: Vec<String>, layout: &Layout) -> Vec<Line> {
    let mut said = said.into_iter();
    let mut lines = Vec::new();
    match (cell_width(subject) <= layout.column, said.next()) {
        (true, Some(first)) => {
            let gap = " ".repeat(layout.column - cell_width(subject) + 2);
            lines.push(head.plain(gap).plain(first));
        }
        (false, Some(first)) => {
            lines.push(head);
            lines.push(Line::new().plain(layout.under.as_str()).plain(first));
        }
        (_, None) => lines.push(head),
    }
    lines.extend(said.map(|part| Line::new().plain(layout.under.as_str()).plain(part)));
    lines
}
