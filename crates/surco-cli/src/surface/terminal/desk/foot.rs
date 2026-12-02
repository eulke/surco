//! Interactive decision footer inside a [`Desk`].

use super::super::card::options::choice_row_text;
use super::super::{APART, at_ends};
use surco_core::components::{Desk, FootRow};
use surco_core::text::counted;
use surco_core::width::cell_width;
use surco_core::{Line, Look, Mark, Tone};

pub(super) fn foot_lines(
    desk: &Desk,
    look: &Look,
    measure: usize,
) -> (Vec<Line>, Option<(usize, usize)>) {
    let glyphs = look.glyphs;
    let question = Line::new()
        .push(Tone::NeedsYou, glyphs.mark(Mark::NeedsYou).to_string())
        .plain(" ")
        .push(Tone::Strong, desk.foot.question.as_str())
        .cut(measure, glyphs);
    let mut lines = vec![Line::new(), question];
    let ans = answers(desk);
    let ks = keys(desk, look, measure);
    match ks.as_slice() {
        [] => lines.push(ans.cut(measure, glyphs)),
        [one] if cell_width(&ans.text()) + APART + cell_width(&one.text()) <= measure => {
            lines.push(at_ends(ans, Some(one.clone()), measure));
        }
        _ => {
            lines.push(ans.cut(measure, glyphs));
            lines.extend(ks);
        }
    }
    let FootRow::Saying {
        asks,
        typed,
        refused,
        ..
    } = &desk.foot.row
    else {
        return (lines, None);
    };
    let boxed = super::super::typed::drawn(typed, measure, glyphs, Some(asks));
    let field_at = lines.len();
    let cursor = boxed.cursor.map(|(row, cell)| (field_at + row, cell));
    lines.extend(boxed.lines);
    lines.extend(refused.as_deref().map(|refused| {
        Line::new()
            .push(Mark::Failed.tone(), glyphs.mark(Mark::Failed).to_string())
            .plain(" ")
            .plain(refused)
            .cut(measure, glyphs)
    }));
    (lines, cursor)
}

fn keys(desk: &Desk, look: &Look, measure: usize) -> Vec<Line> {
    let mut ks = super::super::legend::folded(&desk.foot.legend, look, measure);
    let Some(more) = more_on_the_card(desk) else {
        return ks;
    };
    let sep = look.glyphs.spaced_sep();
    let beside = ks
        .last()
        .map_or(0, |last| cell_width(&last.text()) + cell_width(&sep));
    match ks.last_mut() {
        Some(last) if beside + cell_width(&more) <= measure => {
            *last = std::mem::take(last)
                .push(Tone::Faint, sep)
                .push(Tone::Muted, more);
        }
        _ => ks.push(Line::new().push(Tone::Muted, more)),
    }
    ks
}

fn more_on_the_card(desk: &Desk) -> Option<String> {
    match &desk.foot.row {
        FootRow::Options { more, .. } if *more > 0 => {
            Some(format!("{} on the card", counted(*more, "more option")))
        }
        _ => None,
    }
}

fn answers(desk: &Desk) -> Line {
    match &desk.foot.row {
        FootRow::Options { named, .. } => {
            named
                .iter()
                .enumerate()
                .fold(Line::new(), |line, (at, name)| {
                    let gap = if at == 0 { "" } else { "   " };
                    line.plain(gap)
                        .push(Tone::Strong, (at + 1).to_string())
                        .push(Tone::Plain, format!(" {name}"))
                })
        }
        FootRow::Confirming(option) | FootRow::Saying { chosen: option, .. } => Line::new()
            .push(Tone::Strong, option.name.as_str())
            .plain("  ")
            .then(choice_row_text(option)),
    }
}
