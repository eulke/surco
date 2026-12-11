//! Inline horizontal word selector with one chosen option.

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{Align, Axis, Boxes, Element};
use crate::cells::Cells;
use crate::glyphs::Glyphs;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;

/// A single-row list of words with one selected option and focus indicator.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct WordChoice {
    pub words: Vec<String>,
    pub chosen: usize,
    pub focused: bool,
    pub part: Option<String>,
}

impl WordChoice {
    #[must_use]
    pub fn new(words: impl IntoIterator<Item = String>) -> Self {
        Self {
            words: words.into_iter().collect(),
            chosen: 0,
            focused: false,
            part: None,
        }
    }

    #[must_use]
    pub fn chosen(mut self, at: usize) -> Self {
        self.chosen = at;
        self
    }

    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Sets an explicit local [`crate::PartId`] scope segment for this control's
    /// option picks (`w0`, `w1`, ...).
    #[must_use]
    pub fn part(mut self, id: impl Into<String>) -> Self {
        self.part = Some(id.into());
        self
    }

    #[must_use]
    pub fn chosen_word(&self) -> usize {
        self.chosen.min(self.words.len().saturating_sub(1))
    }

    /// Renders this word choice onto a single line fitted to `to`'s width.
    #[must_use]
    pub fn line(&self, to: &Cells) -> Option<Line> {
        let count = self.words.len();
        if count == 0 {
            return None;
        }
        let glyphs = to.glyphs;
        let cells = to.width.cells();
        let chosen = self.chosen_word();
        let fits = |window: (usize, usize)| {
            to.measure(&draw_row(self, window, glyphs, to).text()) <= cells
        };
        let start = (0..=chosen)
            .find(|&start| fits((start, chosen + 1)))
            .unwrap_or(chosen);
        let end = (chosen + 2..=count)
            .take_while(|&end| fits((start, end)))
            .last()
            .unwrap_or(chosen + 1);
        Some(to.cut(&draw_row(self, (start, end), glyphs, to)))
    }
}

impl Piece for WordChoice {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        self.line(to).into_iter().collect()
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let chosen = self.chosen_word();
        self.words
            .iter()
            .enumerate()
            .map(|(at, word)| {
                if at == chosen {
                    format!("{} **{}**", glyphs.pointer(), markup::plain_text(word))
                } else {
                    markup::plain_text(word)
                }
            })
            .collect::<Vec<_>>()
            .join(&glyphs.spaced_sep())
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let chosen = self.chosen_word();
        let scope = match self.part.as_deref().filter(|s| !s.is_empty()) {
            Some(seg) => to.within(seg),
            None => to.clone(),
        };
        let items = self
            .words
            .iter()
            .enumerate()
            .map(|(idx, word)| Element::Pick {
                part: scope.part(&format!("w{idx}")),
                label: word.clone(),
                selected: idx == chosen,
                content: Box::new(Element::Text {
                    role: TypeRole::Label,
                    lines: vec![Line::new().push(
                        if idx == chosen {
                            Tone::Strong
                        } else {
                            Tone::Muted
                        },
                        word.as_str(),
                    )],
                    wrap: false,
                }),
            })
            .collect();
        Element::Stack {
            axis: Axis::Horizontal,
            gap: Space::Sm,
            align: Align::Center,
            wrap: true,
            children: items,
        }
    }
}

fn draw_row(choice: &WordChoice, (start, end): (usize, usize), glyphs: Glyphs, to: &Cells) -> Line {
    let chosen = choice.chosen_word();
    let ellipsis = || Line::new().push(Tone::Muted, glyphs.ellipsis());
    let lost_after = end < choice.words.len();
    let pointer = if choice.focused {
        Tone::NeedsYou
    } else {
        Tone::Muted
    };
    let mut out = match start {
        0 => Line::new().plain(" "),
        _ => ellipsis(),
    };
    for (at, word) in choice.words.iter().enumerate().take(end).skip(start) {
        let (slot, tone) = if at == chosen {
            (
                Line::new().push(pointer, glyphs.pointer().to_string()),
                Tone::Strong,
            )
        } else {
            (Line::new().plain(" "), Tone::Muted)
        };
        out = out
            .then(slot)
            .plain(" ")
            .push(tone, to.text(word).into_owned());
        if at + 1 < end || lost_after {
            out = out.plain(" ");
        }
    }
    if lost_after {
        out.plain(" ").then(ellipsis())
    } else {
        out
    }
}
