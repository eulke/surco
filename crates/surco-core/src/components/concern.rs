//! A caution a reader acts on: the observed fact, its consequence, and how to fix it.

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{Boxes, Element, GroupRole};
use crate::cells::Cells;
use crate::components::checklist::{Fix, hangers_cells, hangers_markup};
use crate::components::document::Marked;
use crate::glyphs::Mark;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::width::{INDENT, LABEL_WIDTH};
use crate::words;

/// What stands against a decision or action: the fact, what it means (`so`),
/// and what fixes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Concern {
    pub fact: String,
    pub so: String,
    pub fix: Fix,
}

impl Concern {
    #[must_use]
    pub fn new(fact: impl Into<String>, so: impl Into<String>, fix: Fix) -> Self {
        Self {
            fact: fact.into(),
            so: so.into(),
            fix,
        }
    }
}

impl Piece for Concern {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let mut lines = Marked {
            mark: Mark::Caution,
            items: vec![self.fact.clone()],
        }
        .cells(to);
        let step = to.measure(&to.glyphs.mark(Mark::Caution).to_string()) + 1;
        let label_at = step + to.measure(INDENT);
        lines.extend(hangers_cells(
            (Some(self.so.as_str()), Some(&self.fix)),
            label_at,
            label_at + LABEL_WIDTH + 1,
            false,
            to,
        ));
        lines
    }

    fn markup(&self, to: &Markup) -> String {
        let fact = markup::item(
            &format!("- {} ", to.glyphs().mark(Mark::Caution)),
            "  ",
            &markup::plain_text(&self.fact),
        );
        format!("{fact}{}", hangers_markup(Some(&self.so), Some(&self.fix)))
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Group {
            role: GroupRole::Status,
            label: self.fact.clone(),
            child: Box::new(Element::column(
                Space::Xs,
                vec![
                    Element::Status {
                        mark: Mark::Caution,
                        label: self.fact.clone(),
                    },
                    Element::Text {
                        lines: vec![
                            Line::new()
                                .push(Tone::Muted, format!("{} ", words::SO))
                                .plain(self.so.as_str()),
                        ],
                        role: TypeRole::Caption,
                        wrap: true,
                    },
                    Element::Text {
                        lines: vec![
                            Line::new()
                                .push(Tone::Muted, format!("{} ", words::FIX))
                                .plain(self.fix.said.as_str()),
                        ],
                        role: TypeRole::Caption,
                        wrap: true,
                    },
                ],
            )),
        }
    }
}
