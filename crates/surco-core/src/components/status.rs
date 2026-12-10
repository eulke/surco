//! Domain-neutral status marks and tallies: a glyph's semantics, its progress
//! along a multi-step sequence, and its sorting urgency.

use crate::glyphs::{Mark, Plow};
use crate::line::Tone;

/// Domain-neutral status descriptor pairing a semantic [`Mark`], display label
/// (with optional irregular plural), progress [`Plow`], and merge urgency.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StatusMark {
    pub mark: Mark,
    pub label: String,
    pub plural: Option<String>,
    pub plow: Plow,
    pub urgency: u8,
}

impl StatusMark {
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

    #[must_use]
    pub fn with_plural(mut self, plural: impl Into<String>) -> Self {
        self.plural = Some(plural.into());
        self
    }

    #[must_use]
    pub fn with_plow(mut self, plow: Plow) -> Self {
        self.plow = plow;
        self
    }

    #[must_use]
    pub fn with_urgency(mut self, urgency: u8) -> Self {
        self.urgency = urgency;
        self
    }

    #[must_use]
    pub const fn tone(&self) -> Tone {
        match self.plow {
            Plow::Plowed => self.mark.tone(),
            Plow::Ahead | Plow::Skipped => Tone::Faint,
        }
    }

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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Count {
    pub status: StatusMark,
    pub count: usize,
}

impl Count {
    #[must_use]
    pub fn new(status: StatusMark, count: usize) -> Self {
        Self { status, count }
    }

    #[must_use]
    pub fn said(&self) -> String {
        format!("{} {}", self.count, self.status.word_for(self.count))
    }
}

/// What a summary or screen counts across items, or nothing when uncounted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum Tally {
    #[default]
    Uncounted,
    Counted(Vec<Count>),
}

impl Tally {
    #[must_use]
    pub fn uncounted() -> Self {
        Self::Uncounted
    }

    #[must_use]
    pub fn counted(counts: impl IntoIterator<Item = Count>) -> Self {
        Self::Counted(counts.into_iter().collect())
    }

    #[must_use]
    pub fn with_count(mut self, status: StatusMark, count: usize) -> Self {
        self.push(status, count);
        self
    }

    pub fn push(&mut self, status: StatusMark, count: usize) -> &mut Self {
        let entry = Count::new(status, count);
        match self {
            Self::Uncounted => *self = Self::Counted(vec![entry]),
            Self::Counted(counts) => counts.push(entry),
        }
        self
    }

    #[must_use]
    pub fn is_uncounted(&self) -> bool {
        matches!(self, Self::Uncounted)
    }

    #[must_use]
    pub fn counts(&self) -> &[Count] {
        match self {
            Self::Uncounted => &[],
            Self::Counted(counts) => counts,
        }
    }
}
