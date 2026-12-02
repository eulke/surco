//! Verification checklists: check outcomes, folded summary rows, and structured fixes.

use super::{Prose, Said};
use crate::doc::Block;
use crate::glyphs::Mark;

/// Outcome of a single [`Check`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Found {
    /// The check holds.
    Holds,
    /// Worth attention; does not block.
    Caution,
    /// Blocks completion or readiness.
    Problem,
    /// Nothing to check in this configuration.
    NotApplicable,
}

impl Found {
    /// The semantic [`Mark`] for this check outcome.
    #[must_use]
    pub const fn mark(self) -> Mark {
        match self {
            Found::Holds => Mark::Done,
            Found::Caution => Mark::Caution,
            Found::Problem => Mark::Failed,
            Found::NotApplicable => Mark::Absent,
        }
    }
}

/// How to resolve a finding or concern: an explanation and optional lines to paste.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Fix {
    pub said: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paste: Vec<String>,
}

impl Fix {
    /// Creates a fix described solely by `said`.
    #[must_use]
    pub fn said(said: impl Into<String>) -> Self {
        Self {
            said: said.into(),
            paste: Vec::new(),
        }
    }

    /// Attaches copyable command or snippet lines to paste.
    #[must_use]
    pub fn with_paste(mut self, paste: impl IntoIterator<Item = String>) -> Self {
        self.paste = paste.into_iter().collect();
        self
    }

    /// Renders this fix as standalone [`Block`]s: a [`Prose`] paragraph when no
    /// paste lines exist, or a heading followed by a [`Said`] block.
    #[must_use]
    pub fn blocks(&self) -> Vec<Block> {
        match self.paste.is_empty() {
            true => vec![Prose(self.said.clone()).into()],
            false => vec![
                Block::Heading(self.said.clone()),
                Said(self.paste.clone()).into(),
            ],
        }
    }
}

/// One check entry in a [`Checklist`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Check {
    pub found: Found,
    pub subject: String,
    pub said: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub so: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
}

impl Check {
    /// Creates a check with `found`, `subject`, and summary `said`.
    #[must_use]
    pub fn new(found: Found, subject: impl Into<String>, said: impl Into<String>) -> Self {
        Self {
            found,
            subject: subject.into(),
            said: said.into(),
            so: None,
            fix: None,
            brief: None,
            details: Vec::new(),
        }
    }

    /// Whether this check holds (everything except [`Found::Problem`]).
    #[must_use]
    pub const fn holds(&self) -> bool {
        !matches!(self.found, Found::Problem)
    }

    /// Sets the impact explanation (`so`).
    #[must_use]
    pub fn so(mut self, so: impl Into<String>) -> Self {
        self.so = Some(so.into());
        self
    }

    /// Sets the [`Fix`] remediation.
    #[must_use]
    pub fn fix(mut self, fix: Fix) -> Self {
        self.fix = Some(fix);
        self
    }

    /// Sets the short label used when holding checks fold into one summary row.
    #[must_use]
    pub fn brief(mut self, brief: impl Into<String>) -> Self {
        self.brief = Some(brief.into());
        self
    }

    /// Sets extra detail lines displayed beneath this check.
    #[must_use]
    pub fn details(mut self, details: Vec<String>) -> Self {
        self.details = details;
        self
    }
}

/// Summary row produced when holding checks in a [`Checklist`] fold together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistFold<'a> {
    pub subject: String,
    pub names: Vec<&'a str>,
}

/// Ordered verification checks with optional column alignment and folding of
/// passing checks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Checklist {
    pub checks: Vec<Check>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aligned: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointed: Option<String>,
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub close_under_its_fold: bool,
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub on_their_rows: bool,
}

impl Checklist {
    /// Creates an empty checklist whose subject column aligns to `subjects`.
    #[must_use]
    pub fn aligned(subjects: Vec<String>) -> Self {
        Self {
            aligned: subjects,
            ..Self::default()
        }
    }

    /// Marks the row matching `subject` as pointed.
    #[must_use]
    pub fn pointing_at(mut self, subject: impl Into<String>) -> Self {
        self.pointed = Some(subject.into());
        self
    }

    /// Whether the pointer stands on `check`'s row.
    #[must_use]
    pub fn points_at(&self, check: &Check) -> bool {
        self.pointed.as_deref() == Some(check.subject.as_str())
    }

    /// Folds holding checks into one summary row with `word` (e.g. `"healthy"`).
    #[must_use]
    pub fn folded(mut self, word: impl Into<String>) -> Self {
        self.folded = Some(word.into());
        self
    }

    /// Places non-holding checks directly under the folded row with no blank line.
    #[must_use]
    pub fn close_under_its_fold(mut self) -> Self {
        self.close_under_its_fold = true;
        self
    }

    /// Cuts wide check descriptions on their single row rather than wrapping.
    #[must_use]
    pub fn on_their_rows(mut self) -> Self {
        self.on_their_rows = true;
        self
    }

    /// Whether holding checks fold into a single summary row.
    #[must_use]
    pub fn folds(&self) -> bool {
        self.folded.is_some() && self.checks.iter().any(|check| check.found == Found::Holds)
    }

    /// Computes the folded summary row when [`Self::folds`] is true.
    #[must_use]
    pub fn fold(&self) -> Option<ChecklistFold<'_>> {
        let word = self.folded.as_deref().filter(|_| self.folds())?;
        let names: Vec<&str> = self
            .checks
            .iter()
            .filter(|check| check.found == Found::Holds)
            .map(|check| check.brief.as_deref().unwrap_or(&check.subject))
            .collect();
        Some(ChecklistFold {
            subject: format!("{} {word}", names.len()),
            names,
        })
    }

    /// Iterates over checks that receive their own individual row.
    pub fn unfolded(&self) -> impl Iterator<Item = &Check> {
        let folds = self.folds();
        self.checks
            .iter()
            .filter(move |check| !folds || check.found != Found::Holds)
    }

    /// Appends a check built from `found`, `subject`, and `said`.
    pub fn push(&mut self, found: Found, subject: impl Into<String>, said: impl Into<String>) {
        self.checks.push(Check::new(found, subject, said));
    }

    /// Appends a prebuilt [`Check`].
    pub fn push_check(&mut self, check: Check) {
        self.checks.push(check);
    }

    /// Appends multiple [`Check`]s in order.
    pub fn extend(&mut self, checks: impl IntoIterator<Item = Check>) {
        self.checks.extend(checks);
    }

    /// Iterates over all checks in insertion order.
    pub fn checks(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter()
    }

    /// Counts how many checks have outcome `found`.
    #[must_use]
    pub fn count(&self, found: Found) -> usize {
        self.checks
            .iter()
            .filter(|check| check.found == found)
            .count()
    }

    /// Whether every check on the list holds (no [`Found::Problem`]).
    #[must_use]
    pub fn holds(&self) -> bool {
        self.checks.iter().all(Check::holds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn found_marks_and_fix_blocks_follow_contract() {
        assert_eq!(Found::Holds.mark(), Mark::Done);
        assert_eq!(Found::Caution.mark(), Mark::Caution);
        assert_eq!(Found::Problem.mark(), Mark::Failed);
        assert_eq!(Found::NotApplicable.mark(), Mark::Absent);

        let prose_fix = Fix::said("update config");
        assert_eq!(
            prose_fix.blocks(),
            [Block::Prose(Prose::new("update config"))]
        );

        let paste_fix = Fix::said("run formatter").with_paste(["cargo fmt --all".into()]);
        assert_eq!(
            paste_fix.blocks(),
            [
                Block::Heading("run formatter".into()),
                Block::Said(Said::new(vec!["cargo fmt --all".into()])),
            ]
        );
    }

    #[test]
    fn checklist_folding_pointing_and_ascii_work() {
        let mut list = Checklist::aligned(vec!["lint".into(), "tests".into(), "docs".into()])
            .folded("healthy")
            .pointing_at("tests")
            .close_under_its_fold()
            .on_their_rows();

        list.push_check(Check::new(Found::Holds, "lint", "clean").brief("fmt+clippy"));
        list.push(Found::Holds, "docs", "built");
        list.push_check(
            Check::new(Found::Problem, "tests", "1 failed — auth")
                .so("release blocked")
                .fix(Fix::said("repair token check"))
                .details(vec!["test_expiry failed".into()]),
        );

        assert!(list.folds());
        assert!(!list.holds());
        assert_eq!(list.count(Found::Holds), 2);
        assert_eq!(list.count(Found::Problem), 1);

        let Some(fold) = list.fold() else {
            assert!(list.fold().is_some());
            return;
        };
        assert_eq!(fold.subject, "2 healthy");
        assert_eq!(fold.names, ["fmt+clippy", "docs"]);

        let unfolded: Vec<&str> = list.unfolded().map(|c| c.subject.as_str()).collect();
        assert_eq!(unfolded, ["tests"]);

        let ascii = list.in_ascii();
        assert_eq!(ascii.checks[2].said, "1 failed -- auth");
        assert!(ascii.points_at(&ascii.checks[2]));
    }
}
