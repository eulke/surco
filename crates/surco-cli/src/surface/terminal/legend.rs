//! Key-binding legend rows and folded prompt footers.

use super::APART;
use surco_core::components::{Binding, Legend};
use surco_core::width::cell_width;
use surco_core::{Glyphs, Line, Look, Tone, Width};

pub(super) fn lines(legend: &Legend, look: &Look) -> Vec<Line> {
    draw_lines(&legend.0.iter().collect::<Vec<_>>(), look)
}

pub(super) fn folded(legend: &Legend, look: &Look, cells: usize) -> Vec<Line> {
    lines(
        legend,
        &Look {
            width: Width::exact(cells),
            ..*look
        },
    )
}

pub(super) fn screen_legend(legend: &Legend, anywhere: &Legend, wide: bool, look: &Look) -> Line {
    let cells = look.width.cells();
    let mut keys: Vec<&Binding> = legend.0.iter().collect();
    if !wide || anywhere.is_empty() {
        keys.extend(anywhere.0.last());
        return row(&keys, look);
    }
    let far: Vec<&Binding> = anywhere.0.iter().collect();
    let far = joined(&far, look).cut(cells, look.glyphs);
    let room = cells.saturating_sub(cell_width(&far.text()) + APART);
    super::at_ends(before_far(&keys, room, look), Some(far), cells)
}

pub(super) fn typed_legend(legend: &Legend, look: &Look) -> Line {
    let keys: Vec<&Binding> = legend.0.iter().collect();
    before_far(&keys, look.width.cells(), look)
}

fn draw_lines(keys: &[&Binding], look: &Look) -> Vec<Line> {
    let width = look.width.cells();
    let sep = look.glyphs.spaced_sep();
    let mut out = Vec::new();
    let mut line = Line::new();
    for binding in keys {
        let said = spelled(binding, look);
        let used = cell_width(&line.text());
        if used > 0 && used + cell_width(&sep) + cell_width(&said.text()) > width {
            out.push(std::mem::take(&mut line));
        }
        if !line.text().is_empty() {
            line = line.push(Tone::Faint, sep.as_str());
        }
        line = line.then(said);
    }
    if !line.text().is_empty() {
        out.push(line);
    }
    out.into_iter()
        .map(|line| line.cut(width, look.glyphs))
        .collect()
}

fn row(keys: &[&Binding], look: &Look) -> Line {
    let cells = look.width.cells();
    let mut whole = draw_lines(keys, look).into_iter();
    let first_cut = whole.next().unwrap_or_default().cut(cells, look.glyphs);
    if whole.next().is_none() {
        return first_cut;
    }
    let sep = look.glyphs.spaced_sep();
    let Some((last, first)) = keys.split_last() else {
        return Line::new();
    };
    let tail = Line::new()
        .push(Tone::Faint, sep.as_str())
        .push(Tone::Faint, look.glyphs.ellipsis())
        .push(Tone::Faint, sep.as_str())
        .then(spelled(last, look));
    let room = cells.saturating_sub(cell_width(&tail.text()));
    let kept = first_fitting(first, room, look);
    match kept.text().is_empty() {
        true => first_cut,
        false => kept.then(tail),
    }
}

fn before_far(keys: &[&Binding], room: usize, look: &Look) -> Line {
    let every = joined(keys, look);
    if cell_width(&every.text()) <= room {
        return every;
    }
    let more = Line::new()
        .push(Tone::Faint, look.glyphs.spaced_sep())
        .push(Tone::Faint, look.glyphs.ellipsis());
    let kept = first_fitting(keys, room.saturating_sub(cell_width(&more.text())), look);
    match kept.text().is_empty() {
        true => every.cut(room, look.glyphs),
        false => kept.then(more),
    }
}

fn first_fitting(keys: &[&Binding], room: usize, look: &Look) -> Line {
    let sep = look.glyphs.spaced_sep();
    let mut row = Line::new();
    for binding in keys {
        let said = spelled(binding, look);
        let joined = match row.text().is_empty() {
            true => said,
            false => row.clone().push(Tone::Faint, sep.as_str()).then(said),
        };
        if cell_width(&joined.text()) > room {
            break;
        }
        row = joined;
    }
    row
}

fn joined(keys: &[&Binding], look: &Look) -> Line {
    let sep = look.glyphs.spaced_sep();
    keys.iter()
        .enumerate()
        .fold(Line::new(), |line, (at, binding)| match at {
            0 => line.then(spelled(binding, look)),
            _ => line
                .push(Tone::Faint, sep.as_str())
                .then(spelled(binding, look)),
        })
}

fn spelled(binding: &Binding, look: &Look) -> Line {
    spelled_in(binding, look.glyphs)
}

fn spelled_in(binding: &Binding, glyphs: Glyphs) -> Line {
    Line::new()
        .push(Tone::Strong, binding.keys.spelled(glyphs))
        .push(Tone::Muted, format!(" {}", binding.does))
}
