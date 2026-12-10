//! Decorative perspective horizon filling remaining vertical space in a
//! pane without carrying semantic text.

use crate::boxes::{Boxes, Element};
use crate::cells::Cells;
use crate::components::scroll::Laid;
use crate::line::{Line, Tone};
use crate::markup::Markup;
use crate::piece::{LaysRegion, Paned, Piece, Within, find_caret};

pub const LEAST: usize = 3;
const ASIDE: i32 = 9;
const APART_AT_THE_HORIZON: f64 = 0.035;
const APART_AT_THE_FOOT: f64 = 0.25;
const DOTS_ACROSS: usize = 2;
const DOTS_DOWN: usize = 4;

/// Decorative perspective field filling remaining pane rows beneath content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Horizon {
    pub tone: Tone,
}

impl Default for Horizon {
    fn default() -> Self {
        Self { tone: Tone::Faint }
    }
}

impl Horizon {
    #[must_use]
    pub const fn new(tone: Tone) -> Self {
        Self { tone }
    }

    #[must_use]
    pub const fn faint() -> Self {
        Self::new(Tone::Faint)
    }

    #[must_use]
    pub const fn done() -> Self {
        Self::new(Tone::Done)
    }

    /// Draws the perspective braille field across `rows` rows at `to`'s width.
    #[must_use]
    pub fn draw(&self, rows: usize, to: &Cells) -> Vec<Line> {
        let cells = to.width.cells();
        if rows < LEAST || cells == 0 {
            return Vec::new();
        }
        let mut field = Dots::new(cells, rows);
        for furrow in -ASIDE..=ASIDE {
            let at = f64::from(furrow);
            field.furrow(
                (at * APART_AT_THE_HORIZON, 1.0),
                (at * APART_AT_THE_FOOT, 0.0),
            );
        }
        let glyphs = to.glyphs;
        field
            .lit
            .chunks(cells)
            .map(|row| {
                let drawn = row
                    .iter()
                    .map(|lit| match lit {
                        0 => Some(' '),
                        lit => glyphs.dots(*lit),
                    })
                    .collect::<Option<String>>()?;
                let furrows = drawn.trim();
                let ground = drawn.len() - drawn.trim_start().len();
                Some(
                    Line::new()
                        .plain(" ".repeat(ground))
                        .push(self.tone, furrows),
                )
            })
            .collect::<Option<Vec<Line>>>()
            .unwrap_or_default()
    }
}

impl Piece for Horizon {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        self.draw(LEAST, to)
    }

    fn markup(&self, _to: &Markup) -> String {
        String::new()
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::column(surco_tokens::Space::Xs, Vec::new())
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        Some(self)
    }
}

impl LaysRegion for Horizon {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned {
        let above = if within.above.is_empty() {
            Vec::new()
        } else {
            within.above.cells_with_rhythm(to, within.close)
        };
        let under = if within.under.is_empty() {
            Vec::new()
        } else {
            within.under.cells_with_rhythm(to, within.close)
        };
        let sep_above = usize::from(!above.is_empty() && !within.close);
        let sep_under = usize::from(!under.is_empty() && !within.close);
        let taken = above.len() + sep_above + under.len() + sep_under;
        let spare = within.rows.saturating_sub(taken);
        let field = self.draw(spare, to);

        let mut lines = Vec::with_capacity(within.rows);
        lines.extend(above);
        if sep_above > 0 && !field.is_empty() {
            lines.push(Line::new());
        }
        lines.extend(field);
        if sep_under > 0 && !under.is_empty() {
            lines.push(Line::new());
        }
        lines.extend(under);
        let caret = find_caret(&lines);
        Paned {
            lines,
            caret,
            laid: Laid::default(),
        }
    }
}

struct Dots {
    cells: usize,
    lit: Vec<u8>,
}

impl Dots {
    fn new(cells: usize, rows: usize) -> Self {
        Dots {
            cells,
            lit: vec![0; cells * rows],
        }
    }

    fn dot(&self, (x, y): (f64, f64)) -> (usize, usize) {
        let across = (self.cells * DOTS_ACROSS) as f64;
        let down = (self.lit.len() / self.cells * DOTS_DOWN) as f64;
        (
            ((x + 1.0) * (across - 1.0) / 2.0).round() as usize,
            ((1.0 - y) * (down - 1.0)).round() as usize,
        )
    }

    fn furrow(&mut self, top: (f64, f64), foot: (f64, f64)) {
        let foot = if foot.0.abs() > 1.0 {
            let side = foot.0.signum();
            let met = foot.1 + (side - foot.0) * (top.1 - foot.1) / (top.0 - foot.0);
            (side, met)
        } else {
            foot
        };
        let (from, to) = (self.dot(top), self.dot(foot));
        each_dot(from, to, |across, down| self.light(across, down));
    }

    fn light(&mut self, across: usize, down: usize) {
        let cell = down / DOTS_DOWN * self.cells + across / DOTS_ACROSS;
        if let Some(lit) = self.lit.get_mut(cell) {
            *lit |= 1 << (across % DOTS_ACROSS + DOTS_ACROSS * (down % DOTS_DOWN));
        }
    }
}

fn each_dot(from: (usize, usize), to: (usize, usize), mut light: impl FnMut(usize, usize)) {
    let steep = to.1.abs_diff(from.1) >= to.0.abs_diff(from.0);
    let along = |(across, down): (usize, usize)| match steep {
        true => (down, across),
        false => (across, down),
    };
    let (start, end) = match along(from).0 <= along(to).0 {
        true => (along(from), along(to)),
        false => (along(to), along(from)),
    };
    let long = (end.0 - start.0) as isize;
    let short = end.1.abs_diff(start.1) as isize;
    let mut past = 2 * short - long;
    let mut aside = start.1;
    for step in start.0..=end.0 {
        match steep {
            true => light(aside, step),
            false => light(step, aside),
        }
        if past > 0 {
            aside = match start.1 > end.1 {
                true => aside.saturating_sub(1),
                false => aside + 1,
            };
            past -= 2 * long;
        }
        past += 2 * short;
    }
}
