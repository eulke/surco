//! Horizontal single-row word selector.

use super::Terminal;
use surco_core::components::WordChoice;
use surco_core::width::cell_width;
use surco_core::{Glyphs, Line, Tone};

impl Terminal {
    /// Draws a horizontal [`WordChoice`] selector bounded to this terminal's
    /// width, returning `None` when `choice.words` is empty.
    #[must_use]
    pub fn word_choice(&self, choice: &WordChoice) -> Option<Line> {
        let count = choice.words.len();
        if count == 0 {
            return None;
        }
        let glyphs = self.look.glyphs;
        let cells = self.look.width.cells();
        let chosen = choice.chosen_word();
        let fits =
            |window: (usize, usize)| cell_width(&row(choice, window, glyphs).text()) <= cells;
        let start = (0..=chosen)
            .find(|&start| fits((start, chosen + 1)))
            .unwrap_or(chosen);
        let end = (chosen + 2..=count)
            .take_while(|&end| fits((start, end)))
            .last()
            .unwrap_or(chosen + 1);
        Some(row(choice, (start, end), glyphs).cut(cells, glyphs))
    }
}

fn row(choice: &WordChoice, (start, end): (usize, usize), glyphs: Glyphs) -> Line {
    let chosen = choice.chosen_word();
    let ellipsis = || Line::new().push(Tone::Muted, glyphs.ellipsis());
    let lost_after = end < choice.words.len();
    let pointer = match choice.focused {
        true => Tone::NeedsYou,
        false => Tone::Muted,
    };
    let mut out = match start {
        0 => Line::new().plain(" "),
        _ => ellipsis(),
    };
    for at in start..end {
        let (slot, tone) = match at == chosen {
            true => (
                Line::new().push(pointer, glyphs.pointer().to_string()),
                Tone::Strong,
            ),
            false => (Line::new().plain(" "), Tone::Muted),
        };
        out = out
            .then(slot)
            .plain(" ")
            .push(tone, choice.words[at].as_str());
        if at + 1 < end || lost_after {
            out = out.plain(" ");
        }
    }
    match lost_after {
        true => out.plain(" ").then(ellipsis()),
        false => out,
    }
}
