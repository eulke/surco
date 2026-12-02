//! Domain-neutral status marks and tallies: a glyph's semantics, its progress
//! along a multi-step sequence, and its sorting urgency.

use crate::glyphs::{Mark, Plow};
use crate::line::Tone;

/// Domain-neutral status descriptor pairing a semantic [`Mark`], display label
/// (with optional irregular plural), progress [`Plow`], and merge urgency.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct StatusMark {
    pub mark: Mark,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plural: Option<String>,
    pub plow: Plow,
    pub urgency: u8,
}

impl StatusMark {
    /// Creates a status mark from a semantic [`Mark`] and singular `label`,
    /// deriving sensible defaults for [`Plow`] and sorting urgency.
    #[must_use]
    pub fn new(mark: Mark, label: impl Into<String>) -> Self {
        let plow = match mark {
            Mark::Skipped => Plow::Skipped,
            Mark::Absent => Plow::Ahead,
            _ => Plow::Plowed,
        };
        let urgency = match mark {
            Mark::NeedsYou => 8,
            Mark::Failed => 7,
            Mark::Caution => 6,
            Mark::Reroute => 5,
            Mark::Running => 4,
            Mark::Stopped => 3,
            Mark::Done => 2,
            Mark::Skipped => 1,
            Mark::Absent => 0,
        };
        Self {
            mark,
            label: label.into(),
            plural: None,
            plow,
            urgency,
        }
    }

    /// Sets an irregular plural form used when `count != 1`.
    #[must_use]
    pub fn with_plural(mut self, plural: impl Into<String>) -> Self {
        self.plural = Some(plural.into());
        self
    }

    /// Overrides the progress [`Plow`] state of this status.
    #[must_use]
    pub fn with_plow(mut self, plow: Plow) -> Self {
        self.plow = plow;
        self
    }

    /// Overrides the sorting urgency used when merging adjacent segments.
    #[must_use]
    pub fn with_urgency(mut self, urgency: u8) -> Self {
        self.urgency = urgency;
        self
    }

    /// The semantic [`Tone`] for painting this status mark.
    #[must_use]
    pub const fn tone(&self) -> Tone {
        match self.plow {
            Plow::Plowed => self.mark.tone(),
            Plow::Ahead | Plow::Skipped => Tone::Faint,
        }
    }

    /// The singular or plural word agreeing with `count`.
    #[must_use]
    pub fn word_for(&self, count: usize) -> &str {
        if count == 1 {
            &self.label
        } else {
            self.plural.as_deref().unwrap_or(&self.label)
        }
    }
}

/// How many items stand at one [`StatusMark`], e.g. `13 need you`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Count {
    pub status: StatusMark,
    pub count: usize,
}

impl Count {
    /// Creates a count for `status`.
    #[must_use]
    pub fn new(status: StatusMark, count: usize) -> Self {
        Self { status, count }
    }

    /// The count and its agreeing word, e.g. `"1 needs you"` or `"13 need you"`.
    #[must_use]
    pub fn said(&self) -> String {
        format!("{} {}", self.count, self.status.word_for(self.count))
    }
}

/// What a summary or screen counts across items, or nothing when uncounted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Tally {
    /// No counts are tracked for this view.
    #[default]
    Uncounted,
    /// Counts grouped by [`StatusMark`], omitting statuses with zero items.
    Counted(Vec<Count>),
}

impl Tally {
    /// An uncounted tally.
    #[must_use]
    pub fn uncounted() -> Self {
        Self::Uncounted
    }

    /// A counted tally holding `counts`.
    #[must_use]
    pub fn counted(counts: impl IntoIterator<Item = Count>) -> Self {
        Self::Counted(counts.into_iter().collect())
    }

    /// Appends a [`Count`] to this tally, promoting [`Tally::Uncounted`] to
    /// [`Tally::Counted`].
    #[must_use]
    pub fn with_count(mut self, status: StatusMark, count: usize) -> Self {
        self.push(status, count);
        self
    }

    /// Mutably appends a [`Count`] to this tally, promoting [`Tally::Uncounted`]
    /// to [`Tally::Counted`].
    pub fn push(&mut self, status: StatusMark, count: usize) -> &mut Self {
        let entry = Count::new(status, count);
        match self {
            Self::Uncounted => *self = Self::Counted(vec![entry]),
            Self::Counted(counts) => counts.push(entry),
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn status_mark_defaults_and_overrides_behave_consistently() {
        let needs_you = StatusMark::new(Mark::NeedsYou, "needs you")
            .with_plural("need you")
            .with_urgency(13);
        assert_eq!(needs_you.plow, Plow::Plowed);
        assert_eq!(needs_you.tone(), Tone::NeedsYou);
        assert_eq!(needs_you.urgency, 13);
        assert_eq!(needs_you.word_for(1), "needs you");
        assert_eq!(needs_you.word_for(0), "need you");
        assert_eq!(needs_you.word_for(3), "need you");

        let ahead = StatusMark::new(Mark::Absent, "pending");
        assert_eq!(ahead.plow, Plow::Ahead);
        assert_eq!(ahead.tone(), Tone::Faint);
        assert_eq!(ahead.urgency, 0);

        let skipped = StatusMark::new(Mark::Skipped, "skipped");
        assert_eq!(skipped.plow, Plow::Skipped);
        assert_eq!(skipped.tone(), Tone::Faint);
        assert_eq!(skipped.urgency, 1);

        let custom = StatusMark::new(Mark::Done, "done").with_plow(Plow::Ahead);
        assert_eq!(custom.plow, Plow::Ahead);
        assert_eq!(custom.tone(), Tone::Faint);
    }

    #[test]
    fn count_and_tally_format_and_fold_to_ascii() {
        let status = StatusMark::new(Mark::NeedsYou, "needs you").with_plural("need you");
        assert_eq!(Count::new(status.clone(), 1).said(), "1 needs you");
        assert_eq!(Count::new(status.clone(), 13).said(), "13 need you");

        let blocked = StatusMark::new(Mark::Caution, "diseño");
        let tally = Tally::uncounted()
            .with_count(status, 2)
            .with_count(blocked, 1);
        let Tally::Counted(ref counts) = tally else {
            assert!(matches!(tally, Tally::Counted(_)));
            return;
        };
        assert_eq!(counts.len(), 2);

        let ascii = tally.in_ascii();
        let Tally::Counted(ascii_counts) = ascii else {
            assert!(matches!(ascii, Tally::Counted(_)));
            return;
        };
        assert_eq!(ascii_counts[1].status.label, "diseno");
        assert_eq!(Tally::uncounted().in_ascii(), Tally::Uncounted);
    }
}
