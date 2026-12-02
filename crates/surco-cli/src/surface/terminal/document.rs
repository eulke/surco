//! Prose, marked items, code, a title, and verbatim messages.

use surco_core::components::{Code, Marked, Note, Paths, Prose, Said, Title};
use surco_core::width::{INDENT, cell_width, indent, joined, wrap, wrap_unbroken};
use surco_core::{Fill, Line, Look, Tone};

pub(super) fn title_lines(title: &Title, look: &Look) -> Vec<Line> {
    let width = look.width.cells();
    if title.facts.is_empty() {
        return title.name.wrap(width);
    }
    let lead = cell_width(&title.name.text()) + cell_width(": ");
    let facts: Vec<&str> = title.facts.iter().map(String::as_str).collect();
    let mut pieces = joined(&facts, ",", width.saturating_sub(lead)).into_iter();
    let first = pieces.next().unwrap_or_default();
    let hang = " ".repeat(lead);
    let mut lines = vec![title.name.clone().plain(": ").plain(first)];
    lines.extend(pieces.map(|piece| Line::new().plain(hang.as_str()).plain(piece)));
    lines
}

pub(super) fn prose_lines(prose: &Prose, look: &Look) -> Vec<Line> {
    paragraph(&prose.0, Tone::Plain, look)
}

pub(super) fn note_lines(note: &Note, look: &Look) -> Vec<Line> {
    paragraph(&note.0, Tone::Muted, look)
}

fn paragraph(text: &str, tone: Tone, look: &Look) -> Vec<Line> {
    let room = look.width.cells().saturating_sub(cell_width(INDENT));
    wrap_unbroken(text, room)
        .into_iter()
        .map(|part| Line::new().plain(INDENT).push(tone, part))
        .collect()
}

pub(super) fn marked_lines(marked: &Marked, look: &Look) -> Vec<Line> {
    let glyph = look.glyphs.mark(marked.mark).to_string();
    let under = format!("{INDENT}{}", " ".repeat(cell_width(&glyph) + 1));
    let room = look.width.cells().saturating_sub(cell_width(&under));
    let mut lines = Vec::new();
    for item in &marked.items {
        for (at, part) in wrap_unbroken(item, room).into_iter().enumerate() {
            lines.push(match at {
                0 => Line::new()
                    .plain(INDENT)
                    .push(marked.mark.tone(), glyph.as_str())
                    .plain(" ")
                    .plain(part),
                _ => Line::new().plain(under.as_str()).plain(part),
            });
        }
    }
    lines
}

fn code_titled(code: &Code, look: &Look) -> Vec<Line> {
    let room = look.width.cells();
    let under = format!("{INDENT}{INDENT}");
    let margin = |at: usize| match at {
        0 => INDENT,
        _ => under.as_str(),
    };
    let mut parts = crate::surface::code_title(code, look.glyphs).into_iter();
    let mut rows: Vec<String> = parts.next().into_iter().collect();
    for part in parts {
        let at = rows.len() - 1;
        let row = &mut rows[at];
        match cell_width(margin(at)) + cell_width(row) + 1 + cell_width(&part) <= room {
            true => {
                row.push(' ');
                row.push_str(&part);
            }
            false => rows.push(part),
        }
    }
    rows.into_iter()
        .enumerate()
        .map(|(at, row)| Line::new().plain(margin(at)).push(Tone::Strong, row))
        .collect()
}

pub(super) fn code_lines(code: &Code, look: &Look) -> Vec<Line> {
    let under = format!("{INDENT}{INDENT}");
    let room = look.width.cells().saturating_sub(cell_width(&under));
    let mut lines = code_titled(code, look);
    if let Some(what) = &code.what {
        lines.extend(
            wrap(what, room)
                .into_iter()
                .map(|part| Line::new().plain(under.as_str()).plain(part)),
        );
    }
    lines.extend(
        code_quoted(code, room, look)
            .into_iter()
            .map(|line| line.under(&under)),
    );
    let footer = code.footer().join(&look.glyphs.spaced_sep());
    let rest = code.rest.as_ref().map(|rest| {
        let hidden = surco_core::text::counted(code.whole.saturating_sub(code.lines.len()), "line");
        format!("{hidden} more: {rest}")
    });
    let said = (!footer.is_empty())
        .then_some(footer)
        .into_iter()
        .chain(rest);
    lines.extend(said.flat_map(|said| {
        wrap_unbroken(&said, room)
            .into_iter()
            .map(|part| Line::new().plain(under.as_str()).push(Tone::Muted, part))
    }));
    lines
}

fn code_quoted(code: &Code, room: usize, look: &Look) -> Vec<Line> {
    if room == 0 {
        return Vec::new();
    }
    let diffed = crate::surface::diff::lines(code, look.glyphs);
    match code.start_line {
        None => {
            let gutter = format!("{} ", look.glyphs.gutter());
            let body_room = room.saturating_sub(cell_width(&gutter));
            diffed
                .iter()
                .flat_map(|line| match line.text().is_empty() {
                    true => vec![Line::new().push(Tone::Muted, gutter.trim_end())],
                    false => super::markdown::continued(line, body_room, look.glyphs)
                        .into_iter()
                        .map(|piece| Line::new().push(Tone::Muted, gutter.as_str()).then(piece))
                        .collect(),
                })
                .map(|line| as_code(line).cut(room, look.glyphs))
                .collect()
        }
        Some(start) => {
            let max_line = start.saturating_add(code.lines.len().saturating_sub(1));
            let num_w = cell_width(&max_line.to_string());
            let blank_num = " ".repeat(num_w);
            let gutter_char = look.glyphs.gutter();
            let prefix_w = num_w + 3; // "{num} {gutter} "
            let body_room = room.saturating_sub(prefix_w);
            diffed
                .iter()
                .enumerate()
                .flat_map(|(idx, line)| {
                    let line_no = start + idx;
                    let numbered = format!("{line_no:>num_w$} {gutter_char} ");
                    let continued = format!("{blank_num} {gutter_char} ");
                    match line.text().is_empty() {
                        true => vec![Line::new().push(Tone::Muted, numbered.trim_end())],
                        false => super::markdown::continued(line, body_room, look.glyphs)
                            .into_iter()
                            .enumerate()
                            .map(|(piece_idx, piece)| {
                                let prefix = if piece_idx == 0 {
                                    numbered.as_str()
                                } else {
                                    continued.as_str()
                                };
                                Line::new().push(Tone::Muted, prefix).then(piece)
                            })
                            .collect(),
                    }
                })
                .map(|line| as_code(line).cut(room, look.glyphs))
                .collect()
        }
    }
}

/// Applies `Fill::Code` across `line` while filling added/removed word-diff
/// spans with `Fill::Added`/`Fill::Removed`.
pub(super) fn as_code(line: Line) -> Line {
    line.filled(Fill::Code)
        .fill_tone(Tone::Added, Fill::Added)
        .fill_tone(Tone::Removed, Fill::Removed)
}

pub(super) fn said_lines(said: &Said, _look: &Look) -> Vec<Line> {
    said.0
        .iter()
        .map(|s| Line::new().plain(INDENT).plain(s.as_str()))
        .collect()
}

pub(super) fn paths_lines(paths: &Paths, _look: &Look) -> Vec<Line> {
    std::iter::once(Line::new().plain(INDENT).plain(paths.heading.as_str()))
        .chain(paths.paths.iter().map(|note| {
            let line = Line::new()
                .plain(indent(2))
                .plain(note.path.display().to_string());
            match &note.reason {
                Some(reason) => line.plain(format!(" ({reason})")),
                None => line,
            }
        }))
        .collect()
}
