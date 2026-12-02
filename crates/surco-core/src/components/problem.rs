//! Compiler-style diagnostic problems, source locations, and command refusals.

use super::{Fix, is_false};
use crate::line::Tone;

/// How grave a problem is: an error stops what was asked, and a warning is
/// worth hearing before continuing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    /// The lowercase severity label (`"error"` or `"warning"`).
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }

    /// The semantic [`Tone`] associated with this severity.
    #[must_use]
    pub const fn tone(self) -> Tone {
        match self {
            Severity::Error => Tone::Failed,
            Severity::Warning => Tone::Caution,
        }
    }
}

/// One diagnostic problem: severity, optional rule/check tag, summary message,
/// optional source [`Place`], optional impact (`so`) and remediation ([`Fix`]),
/// and optional help items.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Problem {
    pub severity: Severity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub said: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub so: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub help: Vec<String>,
}

impl Problem {
    /// Creates a problem with `severity` and message `said`.
    #[must_use]
    pub fn new(severity: Severity, said: impl Into<String>) -> Self {
        Self {
            severity,
            code: None,
            said: said.into(),
            at: None,
            so: None,
            fix: None,
            help: Vec::new(),
        }
    }

    /// Creates a problem with `severity`, rule/check `code` tag, and `said`.
    #[must_use]
    pub fn tagged(severity: Severity, code: impl Into<String>, said: impl Into<String>) -> Self {
        Self::new(severity, said).code(code)
    }

    /// Creates an error saying `said` at optional source `at`.
    #[must_use]
    pub fn error(said: impl Into<String>, at: Option<Place>) -> Self {
        Self {
            severity: Severity::Error,
            code: None,
            said: said.into(),
            at,
            so: None,
            fix: None,
            help: Vec::new(),
        }
    }

    /// Creates a warning saying `said` with no place.
    #[must_use]
    pub fn warning(said: impl Into<String>) -> Self {
        Self::new(Severity::Warning, said)
    }

    /// Sets the rule or check tag (e.g. `"cycle"`, `"unused"`).
    #[must_use]
    pub fn code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// Attaches a source [`Place`] to this problem.
    #[must_use]
    pub fn at(mut self, place: Place) -> Self {
        self.at = Some(place);
        self
    }

    /// Sets the impact explanation (`so`).
    #[must_use]
    pub fn so(mut self, so: impl Into<String>) -> Self {
        self.so = Some(so.into());
        self
    }

    /// Sets the structured [`Fix`] remediation.
    #[must_use]
    pub fn fix(mut self, fix: Fix) -> Self {
        self.fix = Some(fix);
        self
    }

    /// Sets a sentence-only [`Fix`] remediation.
    #[must_use]
    pub fn fix_said(mut self, said: impl Into<String>) -> Self {
        self.fix = Some(Fix::said(said));
        self
    }

    /// Appends help hints under this problem.
    #[must_use]
    pub fn help(mut self, help: impl IntoIterator<Item = String>) -> Self {
        self.help.extend(help);
        self
    }

    /// Appends a single help hint under this problem.
    #[must_use]
    pub fn help_item(mut self, item: impl Into<String>) -> Self {
        self.help.push(item.into());
        self
    }

    /// Enables the `Fill::Code` snippet background wash on the attached [`Place`],
    /// if one is present.
    #[must_use]
    pub fn washed(mut self) -> Self {
        if let Some(place) = &mut self.at {
            place.wash = true;
        }
        self
    }
}

/// Source location of a problem: 1-based line and column, optional quoted line,
/// fault span length, optional inline annotation, and optional snippet wash flag.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Place {
    pub path: String,
    pub line: usize,
    /// 1-based column as reported by an editor.
    pub col: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub len: usize,
    /// Character offset and length within tab-expanded `source` after ASCII
    /// folding when character counts shift.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marked: Option<(usize, usize)>,
    /// Optional inline annotation rendered right after the `^^^` underline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Whether surfaces render the snippet with a `Fill::Code` wash (opt-in so
    /// bare compiler-style quotes stay wash-free).
    #[serde(default, skip_serializing_if = "is_false")]
    pub wash: bool,
}

impl Place {
    /// Creates a source place at 1-based `line` and `col` with `len = 1` and
    /// `wash = false`.
    #[must_use]
    pub fn new(path: impl Into<String>, line: usize, col: usize) -> Self {
        Self {
            path: path.into(),
            line,
            col,
            source: None,
            len: 1,
            marked: None,
            note: None,
            wash: false,
        }
    }

    /// Attaches quoted `source` and fault character length `len`.
    #[must_use]
    pub fn with_source(mut self, source: impl Into<String>, len: usize) -> Self {
        self.source = Some(source.into());
        self.len = len;
        self
    }

    /// Attaches an inline note shown after the fault underline.
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Marks the snippet to render with a `Fill::Code` background wash.
    #[must_use]
    pub fn washed(mut self) -> Self {
        self.wash = true;
        self
    }

    /// Formats `path:line:col` as opened in an editor.
    #[must_use]
    pub fn named(&self) -> String {
        format!("{}:{}:{}", self.path, self.line, self.col)
    }

    /// Spaces matching the display width of [`Self::line`] for gutter alignment.
    #[must_use]
    pub fn pad(&self) -> String {
        " ".repeat(crate::width::cell_width(&self.line.to_string()))
    }

    /// Returns tab-expanded source line, prefix before the fault, and clamped
    /// fault character length (`>= 1`).
    #[must_use]
    pub fn fault(&self) -> Option<(String, String, usize)> {
        let source = self.source.as_ref()?.replace('\t', "    ");
        let (at, len) = self
            .marked
            .unwrap_or((self.col.saturating_sub(1), self.len));
        let before: String = source.chars().take(at).collect();
        let rest = source
            .chars()
            .count()
            .saturating_sub(before.chars().count());
        let len = len.clamp(1, rest.max(1));
        Some((source, before, len))
    }
}

/// What a command refused to do, paired with optional context on where it looked.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Refusal {
    pub said: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl Refusal {
    /// Creates a refusal stating `said`.
    #[must_use]
    pub fn new(said: impl Into<String>) -> Self {
        Self {
            said: said.into(),
            detail: None,
        }
    }

    /// Attaches further detail explaining where or why the refusal occurred.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn severity_word_and_tone_match_contract() {
        assert_eq!(Severity::Error.word(), "error");
        assert_eq!(Severity::Error.tone(), Tone::Failed);
        assert_eq!(Severity::Warning.word(), "warning");
        assert_eq!(Severity::Warning.tone(), Tone::Caution);
    }

    #[test]
    fn place_fault_expands_tabs_clamps_len_and_folds_marked_in_ascii() {
        let empty = Place::new("src/lib.rs", 10, 1);
        assert_eq!(empty.fault(), None);
        assert_eq!(empty.named(), "src/lib.rs:10:1");
        assert_eq!(empty.pad(), "  ");
        assert!(!empty.wash);

        let tabbed = Place::new("config/workflow.yaml", 4, 2).with_source("\tbad", 99);
        assert_eq!(tabbed.fault(), Some(("    bad".into(), " ".into(), 6)));

        let place = Place::new("w.yaml", 3, 8)
            .with_source("a — b: bad", 3)
            .with_note("never referenced — drop it")
            .washed();
        assert!(place.wash);
        let ascii = place.in_ascii();
        assert_eq!(ascii.named(), "w.yaml:3:8");
        assert!(ascii.wash);
        assert_eq!(ascii.note.as_deref(), Some("never referenced -- drop it"));
        let Some((line, before, len)) = ascii.fault() else {
            assert!(ascii.fault().is_some());
            return;
        };
        assert_eq!(line, "a -- b: bad");
        assert_eq!(before, "a -- b: ");
        assert_eq!(len, 3);
    }

    #[test]
    fn problem_and_refusal_builders_compose_cleanly() {
        let place = Place::new("src/tax.ts", 14, 9).with_source("import { x }", 1);
        let problem = Problem::tagged(Severity::Error, "cycle", "import cycle of 3 modules")
            .at(place)
            .so("prevents tree-shaking")
            .fix_said("extract shared interface")
            .help_item("run `app trace`")
            .washed();

        assert_eq!(problem.code.as_deref(), Some("cycle"));
        assert_eq!(problem.so.as_deref(), Some("prevents tree-shaking"));
        assert_eq!(
            problem.fix.as_ref().map(|f| f.said.as_str()),
            Some("extract shared interface")
        );
        assert_eq!(problem.help, ["run `app trace`"]);
        assert!(problem.at.as_ref().is_some_and(|p| p.wash));

        let refusal = Refusal::new("cannot open manifest — missing").detail("checked config/");
        let ascii = refusal.in_ascii();
        assert_eq!(ascii.said, "cannot open manifest -- missing");
        assert_eq!(ascii.detail.as_deref(), Some("checked config/"));
    }
}
