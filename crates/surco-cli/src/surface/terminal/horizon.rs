//! Perspective braille horizon field.

use surco_core::components::Horizon;
use surco_core::{Line, Look};

pub(super) const LEAST: usize = 3;
const ASIDE: i32 = 9;
const APART_AT_THE_HORIZON: f64 = 0.035;
const APART_AT_THE_FOOT: f64 = 0.25;
const DOTS_ACROSS: usize = 2;
const DOTS_DOWN: usize = 4;

pub(super) fn draw(horizon: &Horizon, rows: usize, look: &Look) -> Vec<Line> {
    let cells = look.width.cells();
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
    let glyphs = look.glyphs;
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
                    .push(horizon.tone, furrows),
            )
        })
        .collect::<Option<Vec<Line>>>()
        .unwrap_or_default()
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
        let foot = match foot.0.abs() > 1.0 {
            true => {
                let side = foot.0.signum();
                let met = foot.1 + (side - foot.0) * (top.1 - foot.1) / (top.0 - foot.0);
                (side, met)
            }
            false => foot,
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
