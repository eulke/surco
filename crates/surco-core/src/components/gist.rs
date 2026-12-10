//! A single-sentence summary under a page's headline.

use surco_tokens::{Tone, TypeRole};

use crate::boxes::{Boxes, Element};
use crate::cells::Cells;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::{Piece, Stands};
use crate::width::INDENT;

/// The gist of a page, in the sentence under its headline: what it asks of its
/// reader, what holds what it is about, or what was just done.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Gist {
    pub said: String,
    /// Whether it stands on a single row (cut at the edge with no closing
    /// period) rather than wrapping whole as prose.
    pub on_one_row: bool,
}

impl Gist {
    /// Creates a page gist, appending a period unless `said` already ends in
    /// sentence punctuation (`.`, `?`, or `!`).
    #[must_use]
    pub fn new(said: impl Into<String>) -> Self {
        let mut said: String = said.into();
        let ended = said.trim_end().ends_with(['.', '?', '!']);
        if !ended {
            said.truncate(said.trim_end().len());
            said.push('.');
        }
        Self {
            said,
            on_one_row: false,
        }
    }

    /// Marks this gist as single-row and strips a trailing period.
    #[must_use]
    pub fn on_one_row(self) -> Self {
        let said = self.said.strip_suffix('.').unwrap_or(&self.said);
        Self {
            said: said.to_string(),
            on_one_row: true,
        }
    }
}

impl Piece for Gist {
    fn stands(&self) -> Stands {
        Stands::Under
    }

    fn cells(&self, to: &Cells) -> Vec<Line> {
        let room = to.width.cells().saturating_sub(to.measure(INDENT));
        if self.on_one_row {
            let row = Line::new()
                .plain(INDENT)
                .plain(to.text(&self.said).into_owned());
            return vec![to.cut(&row)];
        }
        to.wrap_unbroken(&self.said, room)
            .into_iter()
            .flat_map(|part| parted_after_a_slash(part, room, to))
            .map(|part| Line::new().plain(INDENT).plain(part))
            .collect()
    }

    fn markup(&self, _to: &Markup) -> String {
        markup::plain_text(&self.said)
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Text {
            lines: vec![Line::new().push(Tone::Muted, self.said.as_str())],
            role: TypeRole::Body,
            wrap: !self.on_one_row,
        }
    }
}

fn parted_after_a_slash(mut row: String, room: usize, to: &Cells) -> Vec<String> {
    let mut parts = Vec::new();
    while to.measure(&row) > room {
        let within = row
            .char_indices()
            .rev()
            .find(|(at, slash)| *slash == '/' && to.measure(&row[..=*at]) <= room)
            .map(|(at, _)| at);
        let Some(at) = within.filter(|at| at + 1 < row.len()) else {
            break;
        };
        let rest = row.split_off(at + 1);
        parts.push(std::mem::replace(&mut row, rest));
    }
    parts.push(row);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gist_normalizes_sentence_endings_and_single_row_mode() {
        assert_eq!(Gist::new("All checks passed").said, "All checks passed.");
        assert_eq!(Gist::new("Ready?  ").said, "Ready?  ");
        assert_eq!(Gist::new("Watch out!").said, "Watch out!");
        assert_eq!(Gist::new("Done.").said, "Done.");

        let single = Gist::new("Building release").on_one_row();
        assert_eq!(single.said, "Building release");
        assert!(single.on_one_row);
        assert_eq!(single.stands(), Stands::Under);
    }
}
