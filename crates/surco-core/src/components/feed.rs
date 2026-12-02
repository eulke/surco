//! Append-only activity stream window showing visible events and hidden counts
//! before and after the viewport.

use crate::line::Line;

/// Visible window over a growing activity stream, paired with counts of events
/// scrolled out of view `before` and `after` the visible [`Self::rows`].
///
/// Surfaces display non-zero `before`/`after` counts and clip each row rather
/// than wrapping, keeping one event per row.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Feed {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<FeedRow>,
    pub before: usize,
    pub after: usize,
}

impl Feed {
    /// Creates an empty feed window.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a [`FeedRow`] to the visible window.
    #[must_use]
    pub fn row(mut self, row: FeedRow) -> Self {
        self.rows.push(row);
        self
    }

    /// Sets how many older rows sit above the visible window.
    #[must_use]
    pub fn before(mut self, before: usize) -> Self {
        self.before = before;
        self
    }

    /// Sets how many newer rows sit below the visible window.
    #[must_use]
    pub fn after(mut self, after: usize) -> Self {
        self.after = after;
        self
    }

    /// Total number of events across `before`, visible [`Self::rows`], and
    /// `after`.
    #[must_use]
    pub fn whole(&self) -> usize {
        self.before + self.rows.len() + self.after
    }

    /// Returns `true` when no visible or hidden events exist.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.before == 0 && self.after == 0
    }
}

/// One event row in a [`Feed`], optionally tagged with the `subject` it
/// concerns.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FeedRow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    pub line: Line,
}

impl FeedRow {
    /// Creates an untagged feed row from `line`.
    #[must_use]
    pub fn of(line: Line) -> Self {
        Self {
            subject: None,
            line,
        }
    }

    /// Creates a feed row tagged with `subject` before `line`.
    #[must_use]
    pub fn about(subject: impl Into<String>, line: Line) -> Self {
        Self {
            subject: Some(subject.into()),
            line,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn feed_whole_count_builders_and_ascii_fold_work() {
        assert!(Feed::new().is_empty());

        let feed = Feed::new()
            .before(4)
            .row(FeedRow::of(Line::new().plain("parsed 184 files — ok")))
            .row(FeedRow::about("auth.ts", Line::new().plain("1 warning")))
            .after(2);

        assert!(!feed.is_empty());
        assert_eq!(feed.whole(), 8);

        let ascii = feed.in_ascii();
        assert_eq!(ascii.rows[0].line.text(), "parsed 184 files -- ok");
        assert_eq!(ascii.rows[1].subject.as_deref(), Some("auth.ts"));
    }
}
