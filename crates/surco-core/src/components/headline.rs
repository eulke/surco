//! What a page is about, on its first line.

use super::is_false;
use crate::glyphs::Mark;
use crate::line::Tone;

/// What a page is about, on its first line: the mark that says who moves
/// it, the subject, the status word it stands at, the facts beside it, and
/// what names it at the line's far edge.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Headline {
    pub mark: Mark,
    /// What the page is about: a target, a package, a check, a workflow.
    pub subject: String,
    /// Status word pill, e.g. `"needs you"` or `"finished in 7h41m"`; may be empty.
    pub said: String,
    /// Facts beside the word, each after a separator; a narrow line drops
    /// them from the last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<String>,
    /// Optional per-fact semantic tones parallel to [`Headline::facts`];
    /// omitted or shorter indices default to [`Tone::Muted`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fact_tones: Vec<Tone>,
    /// What names it at the line's far edge, such as a handle or id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<String>,
    /// Whether something else in sight says the edge too, so the edge gives
    /// way first when the line is too narrow for the whole headline.
    #[serde(default, skip_serializing_if = "is_false")]
    pub edge_said_elsewhere: bool,
}

impl Headline {
    /// Creates a headline with `mark`, `subject`, and status phrase `said`.
    #[must_use]
    pub fn new(mark: Mark, subject: impl Into<String>, said: impl Into<String>) -> Self {
        Self {
            mark,
            subject: subject.into(),
            said: said.into(),
            facts: Vec::new(),
            fact_tones: Vec::new(),
            edge: None,
            edge_said_elsewhere: false,
        }
    }

    /// Creates a [`Mark::Done`] headline with an empty status pill.
    #[must_use]
    pub fn done(subject: impl Into<String>) -> Self {
        Self::new(Mark::Done, subject, "")
    }

    /// Creates a [`Mark::Caution`] headline with an empty status pill.
    #[must_use]
    pub fn caution(subject: impl Into<String>) -> Self {
        Self::new(Mark::Caution, subject, "")
    }

    /// Creates a [`Mark::Failed`] headline with an empty status pill.
    #[must_use]
    pub fn failed(subject: impl Into<String>) -> Self {
        Self::new(Mark::Failed, subject, "")
    }

    /// Creates a [`Mark::Running`] headline with an empty status pill.
    #[must_use]
    pub fn running(subject: impl Into<String>) -> Self {
        Self::new(Mark::Running, subject, "")
    }

    /// Creates a [`Mark::NeedsYou`] headline with an empty status pill.
    #[must_use]
    pub fn needs_you(subject: impl Into<String>) -> Self {
        Self::new(Mark::NeedsYou, subject, "")
    }

    /// Appends `fact` beside the word in the default muted tone; blank facts
    /// are ignored.
    #[must_use]
    pub fn fact(mut self, fact: impl Into<String>) -> Self {
        let fact = fact.into();
        if !fact.trim().is_empty() {
            self.facts.push(fact);
            if !self.fact_tones.is_empty() {
                self.fact_tones.push(Tone::Muted);
            }
        }
        self
    }

    /// Appends `fact` painted in `tone`; blank facts are ignored.
    #[must_use]
    pub fn fact_toned(mut self, tone: Tone, fact: impl Into<String>) -> Self {
        let fact = fact.into();
        if !fact.trim().is_empty() {
            while self.fact_tones.len() < self.facts.len() {
                self.fact_tones.push(Tone::Muted);
            }
            self.facts.push(fact);
            self.fact_tones.push(tone);
        }
        self
    }

    /// Returns the semantic [`Tone`] for the fact at `index`, defaulting to
    /// [`Tone::Muted`].
    #[must_use]
    pub fn fact_tone(&self, index: usize) -> Tone {
        self.fact_tones.get(index).copied().unwrap_or(Tone::Muted)
    }

    /// Appends problem and caution counts beside the headline when non-zero.
    #[must_use]
    pub fn tally(self, problems: usize, cautions: usize) -> Self {
        let headline = match problems {
            0 => self,
            problems => self.fact(crate::text::counted(problems, "problem")),
        };
        match cautions {
            0 => headline,
            cautions => headline.fact(format!(
                "{} worth a look",
                crate::text::counted(cautions, "thing")
            )),
        }
    }

    /// Sets `edge` at the line's far edge.
    #[must_use]
    pub fn edge(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    /// Sets `edge` at the line's far edge, marking it as repeated elsewhere so
    /// it drops first on narrow lines.
    #[must_use]
    pub fn edge_said_elsewhere(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self.edge_said_elsewhere = true;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn convenience_constructors_and_fact_tones_work() {
        let headline = Headline::caution("acme/web")
            .fact("184 files")
            .fact_toned(Tone::Failed, "2 errors")
            .fact("   ")
            .fact("3,420 symbols")
            .edge("main");

        assert_eq!(headline.mark, Mark::Caution);
        assert_eq!(headline.subject, "acme/web");
        assert_eq!(headline.said, "");
        assert_eq!(headline.facts, ["184 files", "2 errors", "3,420 symbols"]);
        assert_eq!(headline.fact_tone(0), Tone::Muted);
        assert_eq!(headline.fact_tone(1), Tone::Failed);
        assert_eq!(headline.fact_tone(2), Tone::Muted);
        assert_eq!(headline.fact_tone(99), Tone::Muted);
        assert_eq!(headline.edge.as_deref(), Some("main"));
        assert!(!headline.edge_said_elsewhere);

        assert_eq!(Headline::done("a").mark, Mark::Done);
        assert_eq!(Headline::failed("b").mark, Mark::Failed);
        assert_eq!(Headline::running("c").mark, Mark::Running);
        assert_eq!(Headline::needs_you("d").mark, Mark::NeedsYou);
    }

    #[test]
    fn tally_and_ascii_folding_behave_as_expected() {
        let headline = Headline::new(Mark::Caution, "diseño", "needs you")
            .tally(1, 2)
            .edge_said_elsewhere("H1");
        assert_eq!(headline.facts, ["1 problem", "2 things worth a look"]);
        assert!(headline.fact_tones.is_empty());
        assert!(headline.edge_said_elsewhere);

        let ascii = headline.in_ascii();
        assert_eq!(ascii.subject, "diseno");
        assert_eq!(ascii.facts, ["1 problem", "2 things worth a look"]);
    }
}
