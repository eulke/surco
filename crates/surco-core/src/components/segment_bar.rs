//! Proportional or step-wise progress bar composed of [`StatusMark`] segments.

use surco_tokens::{Space, Tone, TypeRole};

use crate::bars;
use crate::boxes::{Align, Axis, BarSegment, Boxes, Element};
use crate::cells::Cells;
use crate::components::status::StatusMark;
use crate::glyphs::{Mark, Plow};
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::{Piece, Stands};
use crate::words;

const RATIO_SCALE: u32 = 1000;
const LABEL_GAP: usize = 2;

/// One weighted segment of a [`SegmentBar`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Segment {
    pub status: StatusMark,
    pub weight: u32,
}

impl Segment {
    #[must_use]
    pub fn new(status: StatusMark, weight: u32) -> Self {
        Self { status, weight }
    }
}

/// A horizontal multi-segment status bar representing discrete steps or
/// proportional ratios.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct SegmentBar {
    pub segments: Vec<Segment>,
    pub label: Option<String>,
    pub gapped: bool,
}

impl SegmentBar {
    #[must_use]
    pub fn new(statuses: impl IntoIterator<Item = StatusMark>) -> Self {
        Self {
            segments: statuses
                .into_iter()
                .map(|status| Segment::new(status, 1))
                .collect(),
            label: None,
            gapped: true,
        }
    }

    #[must_use]
    pub fn weighted(segments: impl IntoIterator<Item = Segment>) -> Self {
        Self {
            segments: segments.into_iter().collect(),
            label: None,
            gapped: false,
        }
    }

    #[must_use]
    pub fn ratio(ratio: f64) -> Self {
        let clamped = if ratio.is_nan() {
            0.0
        } else {
            ratio.clamp(0.0, 1.0)
        };
        let done = (clamped * f64::from(RATIO_SCALE)).round() as u32;
        let ahead = RATIO_SCALE.saturating_sub(done);
        let mut segments = Vec::with_capacity(2);
        if done > 0 {
            segments.push(Segment::new(StatusMark::new(Mark::Done, words::DONE), done));
        }
        if ahead > 0 {
            segments.push(Segment::new(
                StatusMark::new(Mark::Absent, words::REMAINING),
                ahead,
            ));
        }
        Self {
            segments,
            label: None,
            gapped: false,
        }
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    #[must_use]
    pub fn gapped(mut self, gapped: bool) -> Self {
        self.gapped = gapped;
        self
    }

    /// Renders this bar within an explicit `room` cell budget.
    #[must_use]
    pub fn line_in(&self, room: usize, to: &Cells) -> Line {
        let glyphs = to.glyphs;
        let label = self.label.as_deref().filter(|l| !l.trim().is_empty());
        let label_text = label.map(|l| to.text(l).into_owned());
        let bar_room = match label_text.as_deref() {
            Some(lbl) => room.saturating_sub(to.measure(lbl) + LABEL_GAP),
            None => room,
        };

        let mut line = if self.segments.is_empty() {
            if bar_room > 0 {
                let stroke = glyphs.furrow(Plow::Ahead);
                Line::new().push(Tone::Faint, stroke.to_string().repeat(bar_room))
            } else {
                Line::new()
            }
        } else {
            draw_segments(&self.segments, bar_room, self.gapped, to)
        };

        if let Some(lbl) = label_text {
            if bar_room > 0 {
                line = line.plain("  ");
            }
            line = line.push(Tone::Plain, lbl);
        }

        if to.measure(&line.text()) > room {
            to.cut_to(&line, room)
        } else {
            line
        }
    }
}

impl Piece for SegmentBar {
    fn stands(&self) -> Stands {
        Stands::Under
    }

    fn cells(&self, to: &Cells) -> Vec<Line> {
        let width = to.width.cells();
        if self.segments.is_empty() && self.label.is_none() {
            let stroke = to.glyphs.furrow(Plow::Ahead);
            return vec![Line::new().push(Tone::Faint, stroke.to_string().repeat(width))];
        }
        vec![self.line_in(width, to)]
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let sep = glyphs.spaced_sep();
        let label = self.label.as_deref().filter(|l| !l.trim().is_empty());
        if self.segments.is_empty() {
            return label.map(markup::plain_text).unwrap_or_default();
        }
        let total: u64 = self.segments.iter().map(|seg| u64::from(seg.weight)).sum();
        let show_weights = total > 0
            && (self.segments.iter().any(|seg| seg.weight > 1)
                || (!self.gapped && self.segments.len() > 1));
        let parts: Vec<String> = self
            .segments
            .iter()
            .map(|seg| {
                let base = format!(
                    "{} {}",
                    glyphs.mark(seg.status.mark),
                    markup::plain_text(&seg.status.label)
                );
                if show_weights && seg.weight > 0 {
                    let pct = ((seg.weight as f64 / total as f64) * 100.0).round() as u32;
                    format!("{base} ({pct}%)")
                } else {
                    base
                }
            })
            .collect();
        let mut out = parts.join(&sep);
        if let Some(lbl) = label {
            out.push_str(&format!("{sep}{}", markup::plain_text(lbl)));
        }
        out
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let bar = Element::Bar {
            label: self.label.clone().unwrap_or_default(),
            segments: self
                .segments
                .iter()
                .map(|seg| BarSegment {
                    label: seg.status.label.clone(),
                    count: u64::from(seg.weight),
                    tone: seg.status.tone(),
                    part: None,
                })
                .collect(),
        };
        if let Some(lbl) = &self.label {
            Element::Stack {
                axis: Axis::Horizontal,
                gap: Space::Sm,
                align: Align::Center,
                wrap: false,
                children: vec![
                    bar,
                    Element::Text {
                        lines: vec![Line::new().plain(lbl.as_str())],
                        role: TypeRole::Caption,
                        wrap: false,
                    },
                ],
            }
        } else {
            bar
        }
    }
}

fn draw_segments(segments: &[Segment], room: usize, gapped: bool, to: &Cells) -> Line {
    if segments.is_empty() || room == 0 {
        return Line::new();
    }
    let count = segments.len();
    let glyphs = to.glyphs;

    if count > room {
        let mut line = Line::new();
        for cell in 0..room {
            let start = cell * count / room;
            let end = (cell + 1) * count / room;
            if let Some(most) = segments
                .get(start..end)
                .unwrap_or_default()
                .iter()
                .max_by_key(|seg| seg.status.urgency)
            {
                line = line.push(
                    most.status.tone(),
                    glyphs.furrow(most.status.plow).to_string(),
                );
            }
        }
        return line;
    }

    let gap_cells = if gapped && count > 1 && room >= count.saturating_mul(2).saturating_sub(1) {
        count - 1
    } else {
        0
    };
    let track_w = room.saturating_sub(gap_cells);
    let weights: Vec<f64> = segments.iter().map(|s| f64::from(s.weight)).collect();
    let counts = bars::parts(&weights, track_w);

    let mut line = Line::new();
    for (idx, (seg, takes)) in segments.iter().zip(counts).enumerate() {
        if idx > 0 && gap_cells > 0 {
            line = line.plain(" ");
        }
        if takes > 0 {
            let ch = glyphs.furrow(seg.status.plow);
            line = line.push(seg.status.tone(), ch.to_string().repeat(takes));
        }
    }
    line
}
