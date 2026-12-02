//! Aligned list of findings with optional trailing notes and overflow line.

use surco_core::components::{FindingList, FindingNote, FindingRow};
use surco_core::width::{INDENT, cell_width, truncate};
use surco_core::{Glyphs, Line, Look, Tone};

const NOTE_GAP: usize = 2;

pub(super) fn lines(list: &FindingList, look: &Look) -> Vec<Line> {
    let column = list
        .rows
        .iter()
        .map(|row| cell_width(&row.severity))
        .max()
        .unwrap_or(0);
    let mut out: Vec<Line> = list
        .rows
        .iter()
        .enumerate()
        .flat_map(|(at, row)| row_lines(row, list.pointed == Some(at), column, look))
        .collect();
    if let Some(more) = list.more.as_deref().filter(|m| !m.trim().is_empty()) {
        out.push(
            Line::new()
                .plain(INDENT)
                .push(Tone::Muted, format!("{} {more}", look.glyphs.ellipsis()))
                .cut(look.width.cells(), look.glyphs),
        );
    }
    out
}

fn row_lines(row: &FindingRow, pointed: bool, column: usize, look: &Look) -> Vec<Line> {
    let glyphs = look.glyphs;
    let cells = look.width.cells();
    let mark = row.mark();
    let title_tone = match pointed {
        true => Tone::Strong,
        false => Tone::Plain,
    };
    let pad = " ".repeat(column.saturating_sub(cell_width(&row.severity)));
    let lead = Line::pointed(pointed, glyphs)
        .push(mark.tone(), glyphs.mark(mark).to_string())
        .plain(" ")
        .push(Tone::Muted, format!("{}{pad}", row.severity))
        .plain(" ");
    let under = " ".repeat(cell_width(&lead.text()));
    let fill = lead.fill();

    let mut head = match &row.note {
        Some(note) => {
            let note_line = note_spans(note, glyphs);
            let lead_w = cell_width(&lead.text());
            let note_w = cell_width(&note_line.text());
            let title_w = cell_width(&row.title);
            if lead_w + title_w + NOTE_GAP + note_w <= cells {
                lead.push(title_tone, row.title.as_str())
                    .plain("  ")
                    .then(note_line)
            } else if cells > lead_w + NOTE_GAP + note_w + 4 {
                let title_room = cells - lead_w - NOTE_GAP - note_w;
                let cut_title = truncate(&row.title, title_room, glyphs)
                    .trim_end()
                    .to_string();
                lead.push(title_tone, cut_title).plain("  ").then(note_line)
            } else {
                lead.push(title_tone, row.title.as_str())
                    .plain("  ")
                    .then(note_line)
            }
        }
        None => lead.push(title_tone, row.title.as_str()),
    };
    if let Some(f) = fill {
        head = head.filled(f);
    }
    let head = head.cut(cells, glyphs);

    let answer = row.answer.as_deref().map(|answer| {
        let line = Line::new()
            .plain(under.as_str())
            .push(Tone::Muted, answer)
            .cut(cells, glyphs);
        match fill {
            Some(fill) => line.filled(fill),
            None => line,
        }
    });
    std::iter::once(head).chain(answer).collect()
}

fn note_spans(note: &FindingNote, glyphs: Glyphs) -> Line {
    match note.mark {
        Some(mark) => Line::new()
            .push(mark.tone(), glyphs.mark(mark).to_string())
            .plain(" ")
            .push(mark.tone(), note.text.as_str()),
        None => Line::new().push(Tone::Muted, note.text.as_str()),
    }
}
