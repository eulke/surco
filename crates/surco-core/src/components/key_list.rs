//! Vertical list of key bindings with bounded-height windowing.

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{Boxes, Element};
use crate::cells::Cells;
use crate::components::legend::Legend;
use crate::components::scroll::{Laid, Sight};
use crate::line::{Hidden, Line};
use crate::markup::{self, Markup};
use crate::piece::{LaysRegion, Paned, Piece, Within, find_caret};
use crate::prompt::Stroke;

const KEY_COLUMN: usize = 7;
const KEY_GAP: usize = 2;
const FOOT: usize = 2;

/// A vertical key-binding list rendered one binding per row under an optional
/// heading sentence (`said`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct KeyList {
    pub said: Option<String>,
    pub keys: Legend,
}

impl KeyList {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_legend(keys: Legend) -> Self {
        Self { said: None, keys }
    }

    #[must_use]
    pub fn said(mut self, said: impl Into<String>) -> Self {
        self.said = Some(said.into());
        self
    }

    #[must_use]
    pub fn arrows(mut self, does: impl Into<String>) -> Self {
        self.keys = self.keys.arrows(does);
        self
    }

    #[must_use]
    pub fn left_right(mut self, does: impl Into<String>) -> Self {
        self.keys = self.keys.left_right(does);
        self
    }

    #[must_use]
    pub fn key(mut self, stroke: Stroke, does: impl Into<String>) -> Self {
        self.keys = self.keys.key(stroke, does);
        self
    }

    #[must_use]
    pub fn typing(mut self, does: impl Into<String>) -> Self {
        self.keys = self.keys.typing(does);
        self
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.said.is_none() && self.keys.is_empty()
    }

    /// Windows this key list into `height` terminal rows according to `sight`.
    #[must_use]
    pub fn held(&self, to: &Cells, sight: Sight, height: usize) -> (Vec<Line>, Laid) {
        let said: Vec<Line> = said_line(self, to).into_iter().collect();
        let keys = key_rows(self, to);
        let whole = said.len() + keys.len();
        if whole <= height {
            let spare = height - whole;
            let under = said.len().min(spare);
            let foot = FOOT.min(spare - under);
            let blank = |count: usize| std::iter::repeat_n(Line::new(), count);
            let laid = Laid::new(0, keys.len(), 0);
            let out = said
                .into_iter()
                .chain(blank(under))
                .chain(keys)
                .chain(blank(foot))
                .collect();
            return (out, laid);
        }
        let top = match sight {
            Sight::From(n) => n,
            Sight::AtTheEnd => keys.len(),
            Sight::FollowingPointer => 0,
        };
        let (window, laid) = windowed(keys, top, height.saturating_sub(said.len()), to);
        (said.into_iter().chain(window).take(height).collect(), laid)
    }
}

impl Piece for KeyList {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let said = said_line(self, to);
        let blank = said.as_ref().map(|_| Line::new());
        said.into_iter()
            .chain(blank)
            .chain(key_rows(self, to))
            .collect()
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let keys: Vec<String> = self
            .keys
            .0
            .iter()
            .map(|binding| {
                let k = markup::code_span(&binding.keys.label(glyphs));
                format!("- {k} {}", markup::plain_text(&binding.does))
            })
            .collect();
        self.said
            .as_deref()
            .map(|said| format!("_{}_", markup::plain_text(said)))
            .into_iter()
            .chain((!keys.is_empty()).then(|| keys.join("\n")))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let mut children = Vec::new();
        if let Some(said) = &self.said {
            children.push(Element::Text {
                lines: vec![Line::new().push(Tone::Muted, said.as_str())],
                role: TypeRole::Caption,
                wrap: true,
            });
        }
        children.push(self.keys.boxes(&to.within("keys")));
        Element::column(Space::Sm, children)
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        Some(self)
    }
}

impl LaysRegion for KeyList {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned {
        let (lines, laid) = self.held(to, within.sight, within.rows);
        let caret = find_caret(&lines);
        Paned { lines, caret, laid }
    }
}

fn said_line(list: &KeyList, to: &Cells) -> Option<Line> {
    let said = list.said.as_deref()?;
    Some(to.cut(&Line::new().push(Tone::Muted, to.text(said).into_owned())))
}

fn key_rows(list: &KeyList, to: &Cells) -> Vec<Line> {
    let spelled: Vec<String> = list
        .keys
        .0
        .iter()
        .map(|binding| binding.keys.label(to.glyphs))
        .collect();
    let widest = spelled.iter().map(|k| to.measure(k)).max().unwrap_or(0);
    let column = if widest < KEY_COLUMN {
        KEY_COLUMN
    } else {
        widest + KEY_GAP
    };
    spelled
        .iter()
        .zip(&list.keys.0)
        .map(|(key, binding)| {
            let pad = " ".repeat(column.saturating_sub(to.measure(key)));
            to.cut(
                &Line::new()
                    .push(Tone::Strong, format!("{key}{pad}"))
                    .plain(to.text(&binding.does).into_owned()),
            )
        })
        .collect()
}

fn windowed(keys: Vec<Line>, top: usize, budget: usize, to: &Cells) -> (Vec<Line>, Laid) {
    let len = keys.len();
    let most = (len + 1).saturating_sub(budget);
    let top = top.min(most);
    let laid = Laid::new(top, budget, most);
    if budget < 2 {
        return (keys.into_iter().skip(top).take(budget).collect(), laid);
    }
    let above = Line::hidden(top, Hidden::Above, to.glyphs);
    let room = budget - usize::from(above.is_some());
    let end = if top + room >= len {
        len
    } else {
        top + room - 1
    };
    let under = Line::hidden(len - end, Hidden::Under, to.glyphs);
    let window = above
        .into_iter()
        .chain(keys.into_iter().take(end).skip(top))
        .chain(under)
        .collect();
    (window, laid)
}
