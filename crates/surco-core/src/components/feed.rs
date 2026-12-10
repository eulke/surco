//! Append-only activity stream window (`Feed`) showing visible events and hidden
//! counts before and after the viewport.

use std::ops::Range;

use surco_tokens::Tone;

use crate::boxes::{Boxes, Element};
use crate::cells::Cells;
use crate::components::scroll::{Laid, Sight};
use crate::glyphs::Glyphs;
use crate::line::{Hidden, Line};
use crate::markup::{self, Markup};
use crate::piece::{LaysRegion, Paned, Piece, Within, find_caret};

const APART: usize = 2;

/// Visible window over a growing activity stream, paired with counts of events
/// scrolled out of view `before` and `after` the visible [`Self::rows`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Feed {
    pub rows: Vec<FeedRow>,
    pub before: usize,
    pub after: usize,
}

impl Feed {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn row(mut self, row: FeedRow) -> Self {
        self.rows.push(row);
        self
    }

    #[must_use]
    pub fn before(mut self, before: usize) -> Self {
        self.before = before;
        self
    }

    #[must_use]
    pub fn after(mut self, after: usize) -> Self {
        self.after = after;
        self
    }

    #[must_use]
    pub fn whole(&self) -> usize {
        self.before + self.rows.len() + self.after
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.before == 0 && self.after == 0
    }

    /// Windows this feed into `rows` terminal rows according to `sight`.
    #[must_use]
    pub fn windowed(&self, to: &Cells, sight: Sight, rows: usize) -> (Vec<Line>, Laid) {
        if rows == 0 {
            return (Vec::new(), Laid::default());
        }
        let total = self.whole();
        let top_req = match sight {
            Sight::From(n) => n,
            Sight::AtTheEnd | Sight::FollowingPointer => total,
        };
        let (first, last, most) = in_sight(total, top_req, rows);
        let held_end = self.before + self.rows.len();
        let first = first.clamp(self.before, held_end);
        let last = last.clamp(first, held_end);
        let glyphs = to.glyphs;
        let shown = subjected(self, first - self.before..last - self.before, to)
            .into_iter()
            .map(|row| to.cut(&row));
        let mut above = Line::hidden(first, Hidden::Above, glyphs);
        let mut under = Line::hidden(total - last, Hidden::Under, glyphs);
        let counted = usize::from(above.is_some()) + usize::from(under.is_some());
        if (last - first) + counted > rows {
            under = None;
        }
        if (last - first) + usize::from(above.is_some()) > rows {
            above = None;
        }
        let out = above
            .into_iter()
            .map(|a| to.cut(&a))
            .chain(shown)
            .chain(under.map(|u| to.cut(&u)))
            .collect();
        let laid = Laid::new(first, rows.saturating_sub(1), most);
        (out, laid)
    }
}

/// One event row in a [`Feed`], optionally tagged with the `subject` it concerns.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FeedRow {
    pub subject: Option<String>,
    pub line: Line,
}

impl FeedRow {
    #[must_use]
    pub fn of(line: Line) -> Self {
        Self {
            subject: None,
            line,
        }
    }

    #[must_use]
    pub fn about(subject: impl Into<String>, line: Line) -> Self {
        Self {
            subject: Some(subject.into()),
            line,
        }
    }
}

impl Piece for Feed {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        Line::hidden(self.before, Hidden::Above, to.glyphs)
            .into_iter()
            .chain(subjected(self, 0..self.rows.len(), to))
            .chain(Line::hidden(self.after, Hidden::Under, to.glyphs))
            .map(|row| to.cut(&row))
            .collect()
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let all: Vec<Line> = Line::hidden(self.before, Hidden::Above, glyphs)
            .into_iter()
            .chain(subjected_plain(self))
            .chain(Line::hidden(self.after, Hidden::Under, glyphs))
            .collect();
        markup::rows(&all)
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let rows = self
            .rows
            .iter()
            .map(|row| {
                let mut line = Line::new();
                if let Some(subj) = &row.subject {
                    line = line.push(Tone::Muted, format!("{subj}  "));
                }
                Element::Text {
                    lines: vec![line.then(row.line.clone())],
                    role: surco_tokens::TypeRole::Code,
                    wrap: true,
                }
            })
            .collect();
        Element::Stream {
            part: to.part("feed"),
            label: String::new(),
            sight: crate::boxes::BoxSight::End,
            rows,
        }
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        Some(self)
    }
}

impl LaysRegion for Feed {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned {
        let above_lines = if within.above.is_empty() {
            Vec::new()
        } else {
            within.above.cells_with_rhythm(to, within.close)
        };
        let under_lines = if within.under.is_empty() {
            Vec::new()
        } else {
            within.under.cells_with_rhythm(to, within.close)
        };
        let sep_above = usize::from(!above_lines.is_empty() && !within.close);
        let sep_under = usize::from(!under_lines.is_empty() && !within.close);
        let budget = within
            .rows
            .saturating_sub(above_lines.len() + sep_above + under_lines.len() + sep_under);
        let (window, laid) = self.windowed(to, within.sight, budget);
        let mut lines = Vec::with_capacity(within.rows);
        lines.extend(above_lines);
        if sep_above > 0 && !window.is_empty() {
            lines.push(Line::new());
        }
        lines.extend(window);
        if sep_under > 0 && !under_lines.is_empty() {
            lines.push(Line::new());
        }
        lines.extend(under_lines);
        let caret = find_caret(&lines);
        Paned { lines, caret, laid }
    }
}

fn subjected(feed: &Feed, held: Range<usize>, to: &Cells) -> Vec<Line> {
    let rows = &feed.rows[held];
    if feed.rows.iter().all(|row| row.subject.is_none()) {
        return rows
            .iter()
            .map(|row| to.normalize(row.line.clone()))
            .collect();
    }
    let widest = rows
        .iter()
        .map(|row| to.measure(row.subject.as_deref().unwrap_or_default()))
        .max()
        .unwrap_or(0);
    let column = widest + APART;
    rows.iter()
        .map(|row| {
            let norm = to.normalize(row.line.clone());
            let tone = norm.spans().first().map_or(Tone::Plain, |span| span.tone);
            let subj = to.text(row.subject.as_deref().unwrap_or_default());
            let pad = column.saturating_sub(to.measure(&subj));
            let opening = format!("{subj}{}", " ".repeat(pad));
            Line::new().push(tone, opening).then(norm)
        })
        .collect()
}

fn subjected_plain(feed: &Feed) -> Vec<Line> {
    let to = Cells {
        glyphs: Glyphs::Unicode,
        width: crate::cells::Width::exact(usize::MAX),
        motion: crate::motion::Motion::Still,
        letters: crate::cells::Letters::AsWritten,
    };
    subjected(feed, 0..feed.rows.len(), &to)
}

fn in_sight(whole: usize, top: usize, rows: usize) -> (usize, usize, usize) {
    if whole <= rows {
        return (0, whole, 0);
    }
    let most = whole - rows.saturating_sub(1).max(1);
    let top = top.min(most);
    if top == most {
        return (top, whole, most);
    }
    let counts = usize::from(top > 0) + 1;
    let in_sight = rows.saturating_sub(counts).max(1);
    (top, top + in_sight, most)
}
