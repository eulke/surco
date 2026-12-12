//! Key bindings displayed by interactive components and screen footers.

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{Align, Axis, Boxes, Element, GroupRole};
use crate::cells::{Cells, Width};
use crate::glyphs::Glyphs;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::prompt::{Keys, Stroke};

const APART: usize = 2;

/// Ordered list of key bindings acting on the surrounding component or screen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Legend(pub Vec<Binding>);

/// One key press and the action it performs, e.g. `enter` / `confirm`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Binding {
    pub keys: Keys,
    pub does: String,
}

impl Binding {
    #[must_use]
    pub fn new(keys: Keys, does: impl Into<String>) -> Self {
        Self {
            keys,
            does: does.into(),
        }
    }
}

impl Legend {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends vertical arrow navigation (`↑↓`) doing `does`.
    #[must_use]
    pub fn arrows(mut self, does: impl Into<String>) -> Self {
        self.0
            .push(Binding::new(Keys::Pair(Stroke::Up, Stroke::Down), does));
        self
    }

    /// Appends horizontal arrow navigation (`←→`) doing `does`.
    #[must_use]
    pub fn left_right(mut self, does: impl Into<String>) -> Self {
        self.0
            .push(Binding::new(Keys::Pair(Stroke::Left, Stroke::Right), does));
        self
    }

    /// Appends a single key stroke doing `does`.
    #[must_use]
    pub fn key(mut self, stroke: Stroke, does: impl Into<String>) -> Self {
        self.0.push(Binding::new(Keys::One(stroke), does));
        self
    }

    /// Appends a pair of strokes shown together doing `does`.
    #[must_use]
    pub fn pair(mut self, first: Stroke, second: Stroke, does: impl Into<String>) -> Self {
        self.0.push(Binding::new(Keys::Pair(first, second), does));
        self
    }

    /// Appends a free-form typing indicator doing `does`.
    #[must_use]
    pub fn typing(mut self, does: impl Into<String>) -> Self {
        self.0.push(Binding::new(Keys::Typing, does));
        self
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Draws this legend wrapped to `cells` columns (for prompt footers).
    #[must_use]
    pub fn folded(&self, to: &Cells, cells: usize) -> Vec<Line> {
        let narrow = to.with_width(Width::exact(cells));
        self.cells(&narrow)
    }

    /// Draws a screen footer combining `self` and optional far-right `anywhere` bindings.
    #[must_use]
    pub fn screen_row(&self, anywhere: &Legend, wide: bool, to: &Cells) -> Line {
        let cells = to.width.cells();
        let mut keys: Vec<&Binding> = self.0.iter().collect();
        if !wide || anywhere.is_empty() {
            keys.extend(anywhere.0.last());
            return single_row(&keys, to);
        }
        let far: Vec<&Binding> = anywhere.0.iter().collect();
        let far_line = to.cut(&joined(&far, to));
        let room = cells.saturating_sub(to.measure(&far_line.text()) + APART);
        let left = before_far(&keys, room, to);
        let gap = cells.saturating_sub(to.measure(&left.text()) + to.measure(&far_line.text()));
        left.plain(" ".repeat(gap)).then(far_line)
    }

    /// Draws a single-row legend when text input is active on screen.
    #[must_use]
    pub fn typed_row(&self, to: &Cells) -> Line {
        let keys: Vec<&Binding> = self.0.iter().collect();
        before_far(&keys, to.width.cells(), to)
    }
}

impl Piece for Legend {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let keys: Vec<&Binding> = self.0.iter().collect();
        draw_lines(&keys, to)
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let sep = glyphs.spaced_sep();
        self.0
            .iter()
            .map(|binding| {
                let keys = markup::code_span(&binding.keys.label(glyphs));
                format!("{keys} {}", markup::plain_text(&binding.does))
            })
            .collect::<Vec<_>>()
            .join(&sep)
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let children = self
            .0
            .iter()
            .enumerate()
            .map(|(idx, binding)| {
                let key_label = binding.keys.label(Glyphs::Unicode);
                match binding.keys.primary_stroke() {
                    Some(stroke) => Element::Button {
                        part: to.part(&format!("k{idx}")),
                        stroke,
                        label: if binding.does.trim().is_empty() {
                            key_label
                        } else {
                            binding.does.clone()
                        },
                        primary: false,
                    },
                    None => Element::Text {
                        lines: vec![
                            Line::new()
                                .push(Tone::Strong, key_label)
                                .push(Tone::Muted, format!(" {}", binding.does)),
                        ],
                        role: TypeRole::Caption,
                        wrap: false,
                    },
                }
            })
            .collect();
        Element::Group {
            role: GroupRole::Navigation,
            label: String::new(),
            child: Box::new(Element::Stack {
                axis: Axis::Horizontal,
                gap: Space::Sm,
                align: Align::Center,
                wrap: true,
                children,
            }),
        }
    }
}

fn draw_lines(keys: &[&Binding], to: &Cells) -> Vec<Line> {
    let width = to.width.cells();
    let sep = to.glyphs.spaced_sep();
    let mut out = Vec::new();
    let mut line = Line::new();
    for binding in keys {
        let said = spelled(binding, to);
        let used = to.measure(&line.text());
        if used > 0 && used + to.measure(&sep) + to.measure(&said.text()) > width {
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
    out.into_iter().map(|line| to.cut(&line)).collect()
}

fn single_row(keys: &[&Binding], to: &Cells) -> Line {
    let cells = to.width.cells();
    let mut whole = draw_lines(keys, to).into_iter();
    let first_cut = to.cut(&whole.next().unwrap_or_default());
    if whole.next().is_none() {
        return first_cut;
    }
    let sep = to.glyphs.spaced_sep();
    let Some((last, first)) = keys.split_last() else {
        return Line::new();
    };
    let tail = Line::new()
        .push(Tone::Faint, sep.as_str())
        .push(Tone::Faint, to.glyphs.ellipsis())
        .push(Tone::Faint, sep.as_str())
        .then(spelled(last, to));
    let room = cells.saturating_sub(to.measure(&tail.text()));
    let kept = first_fitting(first, room, to);
    if kept.text().is_empty() {
        first_cut
    } else {
        kept.then(tail)
    }
}

fn before_far(keys: &[&Binding], room: usize, to: &Cells) -> Line {
    let every = joined(keys, to);
    if to.measure(&every.text()) <= room {
        return every;
    }
    let more = Line::new()
        .push(Tone::Faint, to.glyphs.spaced_sep())
        .push(Tone::Faint, to.glyphs.ellipsis());
    let kept = first_fitting(keys, room.saturating_sub(to.measure(&more.text())), to);
    if kept.text().is_empty() {
        to.cut_to(&every, room)
    } else {
        kept.then(more)
    }
}

fn first_fitting(keys: &[&Binding], room: usize, to: &Cells) -> Line {
    let sep = to.glyphs.spaced_sep();
    let mut row = Line::new();
    for binding in keys {
        let said = spelled(binding, to);
        let joined = if row.text().is_empty() {
            said
        } else {
            row.clone().push(Tone::Faint, sep.as_str()).then(said)
        };
        if to.measure(&joined.text()) > room {
            break;
        }
        row = joined;
    }
    row
}

fn joined(keys: &[&Binding], to: &Cells) -> Line {
    let sep = to.glyphs.spaced_sep();
    keys.iter()
        .enumerate()
        .fold(Line::new(), |line, (at, binding)| match at {
            0 => line.then(spelled(binding, to)),
            _ => line
                .push(Tone::Faint, sep.as_str())
                .then(spelled(binding, to)),
        })
}

fn spelled(binding: &Binding, to: &Cells) -> Line {
    Line::new()
        .push(Tone::Strong, binding.keys.label(to.glyphs))
        .push(Tone::Muted, format!(" {}", to.text(&binding.does)))
}
