//! Single-row resource usage meter pairing a headline count, sparkline bars,
//! and labelled durations.

use surco_tokens::{Space, Tone, TypeRole};

use crate::bars::sparkline;
use crate::boxes::{Align, Axis, Boxes, Element};
use crate::cells::Cells;
use crate::glyphs::Glyphs;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;

/// A compact telemetry row showing a primary `count`, proportional sparkline
/// `bars`, and labelled [`Time`] breakdown.
#[derive(Debug, Clone, Default)]
pub struct Meter {
    pub count: String,
    pub bars: Vec<f64>,
    pub times: Vec<Time>,
}

impl PartialEq for Meter {
    fn eq(&self, other: &Self) -> bool {
        self.count == other.count
            && self.bars.len() == other.bars.len()
            && self.bars.iter().zip(&other.bars).all(|(a, b)| {
                a.to_bits() == b.to_bits() || (*a == 0.0 && *b == 0.0) || (a.is_nan() && b.is_nan())
            })
            && self.times == other.times
    }
}

impl Eq for Meter {}

impl Meter {
    #[must_use]
    pub fn new(count: impl Into<String>) -> Self {
        Self {
            count: count.into(),
            bars: Vec::new(),
            times: Vec::new(),
        }
    }

    #[must_use]
    pub fn bars(mut self, bars: impl IntoIterator<Item = f64>) -> Self {
        self.bars = bars.into_iter().collect();
        self
    }

    #[must_use]
    pub fn time(mut self, time: Time) -> Self {
        self.times.push(time);
        self
    }

    #[must_use]
    pub fn timed(self, figure: impl Into<String>, label: impl Into<String>) -> Self {
        self.time(Time::new(figure, label))
    }

    #[must_use]
    pub fn waiting(self, figure: impl Into<String>, label: impl Into<String>) -> Self {
        self.time(Time::new(figure, label).by_person(true))
    }

    /// Full meter row (count + sparkline + all times), fitting or falling back to figures.
    #[must_use]
    pub fn line(&self, to: &Cells) -> Line {
        let whole = self.row_line(to, true, self.times.len());
        if to.measure(&whole.text()) <= to.width.cells() {
            whole
        } else {
            self.figures_line(to)
        }
    }

    /// Compact meter row omitting sparkline bars when space is tight.
    #[must_use]
    pub fn figures_line(&self, to: &Cells) -> Line {
        let cells = to.width.cells();
        (0..=self.times.len())
            .rev()
            .map(|times| self.row_line(to, false, times))
            .find(|line| to.measure(&line.text()) <= cells)
            .unwrap_or_else(|| to.cut(&self.row_line(to, false, 0)))
    }

    fn row_line(&self, to: &Cells, show_bars: bool, times: usize) -> Line {
        let glyphs = to.glyphs;
        let mut out = Line::new().plain(to.text(&self.count).into_owned());
        if show_bars && !self.bars.is_empty() {
            out = out
                .plain(" ")
                .push(Tone::Running, bars_str(&self.bars, glyphs));
        }
        let sep = glyphs.spaced_sep();
        for time in self.times.iter().take(times) {
            let tone = if time.by_person {
                Tone::NeedsYou
            } else {
                Tone::Plain
            };
            out = out
                .push(Tone::Faint, sep.as_str())
                .push(tone, to.text(&time.figure).into_owned())
                .push(Tone::Muted, format!(" {}", to.text(&time.label)));
        }
        out
    }
}

/// Labelled duration inside a [`Meter`], e.g. `142 ms elapsed` or `12s waiting`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Time {
    pub figure: String,
    pub label: String,
    pub by_person: bool,
}

impl Time {
    #[must_use]
    pub fn new(figure: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            figure: figure.into(),
            label: label.into(),
            by_person: false,
        }
    }

    #[must_use]
    pub fn by_person(mut self, by_person: bool) -> Self {
        self.by_person = by_person;
        self
    }
}

impl Piece for Meter {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        vec![self.line(to)]
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let mut out = Line::new().plain(self.count.as_str());
        if !self.bars.is_empty() {
            out = out
                .plain(" ")
                .push(Tone::Running, bars_str(&self.bars, glyphs));
        }
        let sep = glyphs.spaced_sep();
        for time in &self.times {
            let tone = if time.by_person {
                Tone::NeedsYou
            } else {
                Tone::Plain
            };
            out = out
                .push(Tone::Faint, sep.as_str())
                .push(tone, time.figure.as_str())
                .push(Tone::Muted, format!(" {}", time.label));
        }
        markup::rows(&[out])
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let mut children = vec![Element::Text {
            lines: vec![Line::new().plain(self.count.as_str())],
            role: TypeRole::Caption,
            wrap: false,
        }];
        if !self.bars.is_empty() {
            children.push(Element::Spark {
                label: self.count.clone(),
                values: self.bars.clone(),
                tone: Tone::Running,
            });
        }
        for time in &self.times {
            let tone = if time.by_person {
                Tone::NeedsYou
            } else {
                Tone::Plain
            };
            children.push(Element::Text {
                lines: vec![
                    Line::new()
                        .push(tone, time.figure.as_str())
                        .push(Tone::Muted, format!(" {}", time.label)),
                ],
                role: TypeRole::Caption,
                wrap: false,
            });
        }
        Element::Stack {
            axis: Axis::Horizontal,
            gap: Space::Sm,
            align: Align::Center,
            wrap: true,
            children,
        }
    }
}

fn bars_str(bars: &[f64], glyphs: Glyphs) -> String {
    let finite_pos = bars.iter().any(|b| b.is_finite() && *b > 0.0);
    if finite_pos {
        let safe: Vec<f64> = bars
            .iter()
            .map(|b| if b.is_finite() && *b > 0.0 { *b } else { 0.0 })
            .collect();
        sparkline(&safe, safe.len(), glyphs)
    } else {
        glyphs.ramp()[0].to_string().repeat(bars.len())
    }
}
