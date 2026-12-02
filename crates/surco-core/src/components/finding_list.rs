//! A list of findings, one per row, with aligned severity columns, optional
//! trailing status badges/notes, and an optional overflow summary.

use crate::glyphs::Mark;

/// Optional trailing note or status badge on a [`FindingRow`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FindingNote {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
    pub text: String,
}

/// One finding row: its severity mark and word, title, optional resolution
/// answer, and optional trailing status note.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FindingRow {
    pub severity_mark: Mark,
    pub severity: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<FindingNote>,
}

impl FindingRow {
    /// Creates an open finding row with `severity_mark`, `severity`, and `title`.
    #[must_use]
    pub fn new(severity_mark: Mark, severity: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            severity_mark,
            severity: severity.into(),
            title: title.into(),
            answer: None,
            note: None,
        }
    }

    /// Marks this finding as answered with `answer`.
    #[must_use]
    pub fn answered(mut self, answer: impl Into<String>) -> Self {
        self.answer = Some(answer.into());
        self
    }

    /// Attaches a plain trailing note without a leading mark.
    #[must_use]
    pub fn noted(mut self, text: impl Into<String>) -> Self {
        self.note = Some(FindingNote {
            mark: None,
            text: text.into(),
        });
        self
    }

    /// Attaches a trailing badge pairing `mark` and `text` (e.g. `✓ safe fix`).
    #[must_use]
    pub fn badged(mut self, mark: Mark, text: impl Into<String>) -> Self {
        self.note = Some(FindingNote {
            mark: Some(mark),
            text: text.into(),
        });
        self
    }

    /// Leading mark for this row: [`Mark::Done`] once answered, or
    /// [`Self::severity_mark`] while open.
    #[must_use]
    pub const fn mark(&self) -> Mark {
        match self.answer {
            Some(_) => Mark::Done,
            None => self.severity_mark,
        }
    }
}

/// Findings displayed as aligned rows, with optional pointer selection and
/// overflow footer text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FindingList {
    pub rows: Vec<FindingRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointed: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more: Option<String>,
}

impl FindingList {
    /// Creates a finding list with `rows` and no pointer or overflow footer.
    #[must_use]
    pub fn new(rows: Vec<FindingRow>) -> Self {
        Self {
            rows,
            pointed: None,
            more: None,
        }
    }

    /// Sets the selected row index.
    #[must_use]
    pub fn pointing_at(mut self, at: usize) -> Self {
        self.pointed = Some(at);
        self
    }

    /// Sets the truncation/overflow footer line (e.g. `"5 more info findings"`).
    #[must_use]
    pub fn more(mut self, more: impl Into<String>) -> Self {
        self.more = Some(more.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn finding_row_mark_transitions_when_answered_and_folds_to_ascii() {
        let open = FindingRow::new(Mark::Failed, "error", "import cycle — 3 files")
            .badged(Mark::Done, "safe fix");
        assert_eq!(open.mark(), Mark::Failed);

        let closed = open.answered("fixed: broke cycle via shared types");
        assert_eq!(closed.mark(), Mark::Done);

        let list = FindingList::new(vec![
            closed,
            FindingRow::new(Mark::Caution, "major", "diseño check").noted("3-file cycle"),
        ])
        .pointing_at(1)
        .more("5 more findings — run with --full");

        let ascii = list.in_ascii();
        assert_eq!(ascii.rows[0].title, "import cycle -- 3 files");
        assert_eq!(ascii.rows[1].title, "diseno check");
        assert_eq!(
            ascii.more.as_deref(),
            Some("5 more findings -- run with --full")
        );
    }
}
