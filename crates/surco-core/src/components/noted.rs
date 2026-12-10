//! Transient outcome notice pairing a [`Mark`] with a short confirmation sentence.

use crate::boxes::{Boxes, Element, GroupRole};
use crate::cells::Cells;
use crate::glyphs::{Glyphs, Mark};
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;

/// A short outcome notice (`✓ Applied 4 fixes.`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Noted {
    pub mark: Mark,
    pub said: String,
}

impl Noted {
    #[must_use]
    pub fn new(mark: Mark, said: impl Into<String>) -> Self {
        Self {
            mark,
            said: said.into(),
        }
    }

    #[must_use]
    pub fn said(&self, glyphs: Glyphs) -> Line {
        Line::new()
            .push(self.mark.tone(), glyphs.mark(self.mark).to_string())
            .plain(format!(" {}", self.said))
    }
}

impl Piece for Noted {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let line = Line::new()
            .push(self.mark.tone(), to.glyphs.mark(self.mark).to_string())
            .plain(format!(" {}", to.text(&self.said)));
        vec![to.cut(&line)]
    }

    fn markup(&self, to: &Markup) -> String {
        markup::rows(&[self.said(to.glyphs())])
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Group {
            role: GroupRole::Status,
            label: String::new(),
            child: Box::new(Element::Status {
                mark: self.mark,
                label: self.said.clone(),
            }),
        }
    }
}
