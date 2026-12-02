//! Single-row resource usage meter pairing a headline count, sparkline bars,
//! and labelled durations.

/// A compact telemetry row showing a primary `count`, proportional sparkline
/// `bars`, and labelled [`Time`] breakdown.
///
/// Unlike [`SegmentBar`](super::SegmentBar), which displays status proportions
/// or discrete step progress, `Meter` summarizes continuous resource usage and
/// elapsed durations.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Meter {
    pub count: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bars: Vec<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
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
    /// Creates a meter displaying headline `count`.
    #[must_use]
    pub fn new(count: impl Into<String>) -> Self {
        Self {
            count: count.into(),
            bars: Vec::new(),
            times: Vec::new(),
        }
    }

    /// Sets the sparkline bar values.
    #[must_use]
    pub fn bars(mut self, bars: impl IntoIterator<Item = f64>) -> Self {
        self.bars = bars.into_iter().collect();
        self
    }

    /// Appends a [`Time`] entry to this meter.
    #[must_use]
    pub fn time(mut self, time: Time) -> Self {
        self.times.push(time);
        self
    }

    /// Appends a non-interactive elapsed duration (`by_person = false`).
    #[must_use]
    pub fn timed(self, figure: impl Into<String>, label: impl Into<String>) -> Self {
        self.time(Time::new(figure, label))
    }

    /// Appends a human-wait duration (`by_person = true`).
    #[must_use]
    pub fn waiting(self, figure: impl Into<String>, label: impl Into<String>) -> Self {
        self.time(Time::new(figure, label).by_person(true))
    }
}

/// Labelled duration inside a [`Meter`], e.g. `142 ms elapsed` or `12s waiting`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Time {
    pub figure: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub by_person: bool,
}

impl Time {
    /// Creates a duration entry with `by_person = false`.
    #[must_use]
    pub fn new(figure: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            figure: figure.into(),
            label: label.into(),
            by_person: false,
        }
    }

    /// Marks whether this time was spent waiting on human input.
    #[must_use]
    pub fn by_person(mut self, by_person: bool) -> Self {
        self.by_person = by_person;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn meter_equality_handles_floats_and_folds_to_ascii() {
        let a = Meter::new("967k tokens — total")
            .bars([0.0, 1.5, f64::NAN])
            .timed("142 ms", "analysis")
            .waiting("12s", "waiting on you");
        let b = Meter::new("967k tokens — total")
            .bars([-0.0, 1.5, f64::NAN])
            .timed("142 ms", "analysis")
            .waiting("12s", "waiting on you");
        assert_eq!(a, b);
        assert!(a.times[1].by_person);

        let c = Meter::new("967k tokens — total").bars([0.0, 2.0, f64::NAN]);
        assert_ne!(a, c);

        let ascii = a.in_ascii();
        assert_eq!(ascii.count, "967k tokens -- total");
        assert_eq!(ascii.bars.len(), 3);
    }
}
