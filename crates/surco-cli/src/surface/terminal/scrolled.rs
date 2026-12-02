//! Scrollable document windowing with pointer tracking.

use super::Terminal;
use surco_core::components::{Laid, Sight};
use surco_core::doc::Doc;
use surco_core::text::counted;
use surco_core::{Fill, Glyphs, Line, Tone};

impl Terminal {
    /// Renders `doc` in at most `rows` rows starting from `sight`, returning the
    /// visible lines and scroll metadata.
    #[must_use]
    pub fn scrolled(&self, doc: &Doc, sight: Sight, rows: usize) -> (Vec<Line>, Laid) {
        self.scrolled_lines(&self.lines(doc), sight, rows)
    }

    pub(super) fn scrolled_lines(
        &self,
        lines: &[Line],
        sight: Sight,
        rows: usize,
    ) -> (Vec<Line>, Laid) {
        let glyphs = self.look.glyphs;
        let most = lines.len().saturating_sub(rows);
        let pointed = sight
            .follows_pointer
            .then(|| pointed_line(lines, glyphs))
            .flatten();
        let laid = Laid {
            top: first_shown(sight.top, pointed, most, rows),
            page: rows,
            most,
        };
        (shown(lines, laid, self.look.width.reach(), glyphs), laid)
    }
}

fn pointed_line(lines: &[Line], glyphs: Glyphs) -> Option<usize> {
    lines
        .iter()
        .position(|line| line.fill() == Some(Fill::Selection))
        .or_else(|| {
            lines
                .iter()
                .position(|line| line.text().trim_start().starts_with(glyphs.pointer()))
        })
}

fn first_shown(top: usize, pointed: Option<usize>, most: usize, page: usize) -> usize {
    let top = top.min(most);
    let Some(row) = pointed else {
        return top;
    };
    let in_sight = if top == most {
        page
    } else {
        page.saturating_sub(1)
    };
    if row < top || row >= top + in_sight {
        row.min(most)
    } else {
        top
    }
}

fn shown(lines: &[Line], laid: Laid, cells: usize, glyphs: Glyphs) -> Vec<Line> {
    let Laid { top, page, most } = laid;
    if top == most {
        return lines[top..]
            .iter()
            .map(|line| line.cut(cells, glyphs))
            .collect();
    }
    if page == 0 {
        return Vec::new();
    }
    let end = top + page - 1;
    let more = format!(
        "{} {}",
        glyphs.ellipsis(),
        counted(lines.len() - end, "more line")
    );
    let mut body: Vec<Line> = lines[top..end]
        .iter()
        .map(|line| line.cut(cells, glyphs))
        .collect();
    body.push(Line::new().push(Tone::Muted, more).cut(cells, glyphs));
    body
}
