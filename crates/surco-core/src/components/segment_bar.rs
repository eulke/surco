//! Proportional or step-wise progress bar composed of [`StatusMark`] segments.

use super::StatusMark;
use crate::glyphs::Mark;

/// Scale denominator used by [`SegmentBar::ratio`] so ratios stay integer-weighted
/// and [`SegmentBar`] remains [`Eq`] and [`Hash`].
const RATIO_SCALE: u32 = 1000;

/// One weighted segment of a [`SegmentBar`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Segment {
    pub status: StatusMark,
    pub weight: u32,
}

impl Segment {
    /// Creates a segment with `status` and relative `weight`.
    #[must_use]
    pub fn new(status: StatusMark, weight: u32) -> Self {
        Self { status, weight }
    }
}

/// A horizontal multi-segment status bar representing discrete steps or
/// proportional ratios.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SegmentBar {
    pub segments: Vec<Segment>,
    /// Optional label rendered beside the bar, e.g. `"92.4% resolved"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Whether consecutive segments are separated by single-cell gaps when room
    /// allows (used for discrete step sequences).
    pub gapped: bool,
}

impl SegmentBar {
    /// Creates a gapped step-wise bar where each status has unit weight (`1`).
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

    /// Creates a continuous weighted bar from explicit [`Segment`] weights.
    #[must_use]
    pub fn weighted(segments: impl IntoIterator<Item = Segment>) -> Self {
        Self {
            segments: segments.into_iter().collect(),
            label: None,
            gapped: false,
        }
    }

    /// Creates a continuous ratio bar clamped to `[0.0, 1.0]` (`NaN` maps to
    /// `0.0`) using integer thousandths out of `1000`.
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
            segments.push(Segment::new(StatusMark::new(Mark::Done, "done"), done));
        }
        if ahead > 0 {
            segments.push(Segment::new(
                StatusMark::new(Mark::Absent, "remaining"),
                ahead,
            ));
        }
        Self {
            segments,
            label: None,
            gapped: false,
        }
    }

    /// Attaches a descriptive label beside the bar.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets whether gaps appear between segments when width allows.
    #[must_use]
    pub fn gapped(mut self, gapped: bool) -> Self {
        self.gapped = gapped;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn segment_bar_constructors_and_ratio_clamping_work() {
        let steps = SegmentBar::new([
            StatusMark::new(Mark::Done, "build"),
            StatusMark::new(Mark::Running, "test"),
        ]);
        assert!(steps.gapped);
        assert_eq!(steps.segments.len(), 2);
        assert!(steps.segments.iter().all(|s| s.weight == 1));

        let bar = SegmentBar::ratio(0.924).label("92.4% resolved");
        assert!(!bar.gapped);
        assert_eq!(bar.label.as_deref(), Some("92.4% resolved"));
        assert_eq!(bar.segments.len(), 2);
        assert_eq!(bar.segments[0].weight, 924);
        assert_eq!(bar.segments[1].weight, 76);

        let full = SegmentBar::ratio(1.5);
        assert_eq!(full.segments.len(), 1);
        assert_eq!(full.segments[0].status.mark, Mark::Done);
        assert_eq!(full.segments[0].weight, 1000);

        for edge in [0.0, -0.5, f64::NAN, f64::NEG_INFINITY] {
            let empty = SegmentBar::ratio(edge);
            assert_eq!(empty.segments.len(), 1);
            assert_eq!(empty.segments[0].status.mark, Mark::Absent);
            assert_eq!(empty.segments[0].weight, 1000);
        }

        let weighted = SegmentBar::weighted([
            Segment::new(StatusMark::new(Mark::Done, "diseño"), 3),
            Segment::new(StatusMark::new(Mark::Failed, "error"), 1),
        ])
        .gapped(true);
        assert!(weighted.gapped);
        assert_eq!(weighted.in_ascii().segments[0].status.label, "diseno");
    }
}
