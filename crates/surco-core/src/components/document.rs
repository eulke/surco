//! Document-level structural and prose blocks: titles, sections, collapsible
//! folds, paragraphs, notes, and marked item lists.

pub use crate::code::{Against, Marks, Part};
use crate::doc::Block;
use crate::glyphs::Mark;
use crate::line::Line;

/// What a whole document is, before anything it says: its name and the facts
/// stated beside it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Title {
    pub name: Line,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<String>,
}

impl Title {
    /// A title holding `name` alone.
    #[must_use]
    pub fn named(name: Line) -> Self {
        Self {
            name,
            facts: Vec::new(),
        }
    }

    /// Appends one fact beside the title.
    #[must_use]
    pub fn fact(mut self, fact: impl Into<String>) -> Self {
        self.facts.push(fact.into());
        self
    }

    /// Appends multiple facts beside the title.
    #[must_use]
    pub fn facts(mut self, facts: impl IntoIterator<Item = String>) -> Self {
        self.facts.extend(facts);
        self
    }
}

/// What leads a [`Section`]'s title: a status mark, a list ordinal, or a
/// movable selection pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Lead {
    Mark(Mark),
    Ordinal(usize),
    Pointer { on: bool },
}

/// A titled section containing nested [`Block`]s.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Section {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<Lead>,
    pub title: Line,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
}

impl Section {
    /// Creates an empty section with `title`.
    #[must_use]
    pub fn new(title: Line) -> Self {
        Self {
            lead: None,
            title,
            blocks: Vec::new(),
        }
    }

    /// Sets the leading indicator before the section title.
    #[must_use]
    pub fn lead(mut self, lead: Lead) -> Self {
        self.lead = Some(lead);
        self
    }

    /// Appends a nested block to this section.
    #[must_use]
    pub fn with(mut self, block: impl Into<Block>) -> Self {
        self.blocks.push(block.into());
        self
    }

    /// Appends multiple nested blocks to this section.
    #[must_use]
    pub fn with_all(mut self, blocks: impl IntoIterator<Item = Block>) -> Self {
        self.blocks.extend(blocks);
        self
    }
}

/// A collapsible section that interactive surfaces may render folded under its
/// title, while static surfaces draw as a normal [`Section`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Fold(pub Section);

impl Fold {
    /// Wraps `section` as a collapsible fold.
    #[must_use]
    pub fn new(section: Section) -> Self {
        Self(section)
    }
}

/// A paragraph of prose wrapped to the surface width.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Prose(pub String);

impl Prose {
    /// Creates a prose paragraph.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

/// A secondary remark set in a muted or parenthetical style.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Note(pub String);

impl Note {
    /// Creates a secondary note.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

/// A list of items sharing a single leading [`Mark`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Marked {
    pub mark: Mark,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
}

impl Marked {
    /// Creates a marked list with `mark` and initial `items`.
    #[must_use]
    pub fn new(mark: Mark, items: impl IntoIterator<Item = String>) -> Self {
        Self {
            mark,
            items: items.into_iter().collect(),
        }
    }

    /// Appends an item to this marked list.
    #[must_use]
    pub fn item(mut self, item: impl Into<String>) -> Self {
        self.items.push(item.into());
        self
    }
}

/// Source code snippet with file context, optional symbol path (`within`),
/// truncation metadata, word-diff comparison (`against`), and optional starting
/// line number for numbered hunks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Code {
    /// File path containing the code.
    pub at: String,
    /// Enclosing items from outermost to innermost (for example type then method).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub within: Vec<String>,
    /// Short prose summary describing why this code is shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what: Option<String>,
    /// Lines currently shown, as written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// Total line count of the full file or snippet when truncated.
    pub whole: usize,
    /// Where the untruncated source can be read when lines were omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<String>,
    /// Word-diff status compared against existing code at [`Self::at`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against: Option<Against>,
    /// Optional 1-based starting line number for numbered hunk display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_line: Option<usize>,
}

impl Code {
    /// Builds a [`Code`] block holding all lines of `code` from `at`.
    #[must_use]
    pub fn whole(at: impl Into<String>, what: Option<String>, code: &str) -> Self {
        let lines: Vec<String> = code.trim_end().lines().map(str::to_string).collect();
        let whole = lines.len();
        Self {
            at: at.into(),
            within: Vec::new(),
            what,
            lines,
            whole,
            rest: None,
            against: None,
            start_line: None,
        }
    }

    /// Compares this code word-by-word against `today` in the file's detected
    /// language (`None` marks all lines as [`Against::New`]).
    #[must_use]
    pub fn against(mut self, today: Option<&str>) -> Self {
        self.against = Some(match today {
            None => Against::New,
            Some(today) => crate::code::compared(&self.at, &self.lines.join("\n"), today),
        });
        self
    }

    /// Marks this code as [`Against::Uncompared`] when existing code is not
    /// compared word-by-word.
    #[must_use]
    pub fn uncompared(mut self) -> Self {
        self.against = Some(Against::Uncompared);
        self
    }

    /// Footer metadata parts displayed beneath the snippet (`against` status and
    /// total line count).
    #[must_use]
    pub fn footer(&self) -> Vec<String> {
        let against = self
            .against
            .as_ref()
            .map(|against| against.word().to_string());
        let size = (self.whole > 0).then(|| crate::text::counted(self.whole, "line"));
        against.into_iter().chain(size).collect()
    }

    /// Sets the enclosing item path inside [`Self::at`].
    #[must_use]
    pub fn within(mut self, within: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.within = within.into_iter().map(Into::into).collect();
        self
    }

    /// Builds a review-folded [`Code`] block capped at `shown` lines while
    /// preserving the original [`Self::whole`] line count.
    #[must_use]
    pub fn reviewed(
        at: impl Into<String>,
        what: Option<String>,
        code: &str,
        shown: usize,
        whole_at: impl Into<String>,
    ) -> Self {
        let at = at.into();
        let whole_at = whole_at.into();
        let folded = crate::code::folded(&at, code);
        let mut reviewed = Self::whole(at, what, &folded).cut(shown, whole_at.clone());
        reviewed.whole = code.trim_end().lines().count();
        if reviewed.whole > reviewed.lines.len() {
            reviewed.rest.get_or_insert(whole_at);
        }
        reviewed
    }

    /// Truncates [`Self::lines`] to at most `shown` lines, recording `rest` as
    /// where the remainder can be inspected.
    #[must_use]
    pub fn cut(mut self, shown: usize, rest: impl Into<String>) -> Self {
        if self.lines.len() > shown {
            self.lines.truncate(shown);
            self.rest = Some(rest.into());
        }
        self
    }

    /// Code-fence language name inferred from [`Self::at`].
    #[must_use]
    pub fn language(&self) -> &str {
        crate::code::fence(&self.at)
    }

    /// Sets the 1-based starting line number for numbered hunk rendering.
    #[must_use]
    pub fn start_line(mut self, line: usize) -> Self {
        self.start_line = Some(line);
        self
    }

    /// 1-based line number of the first displayed line (`1` when unset).
    #[must_use]
    pub fn first_line(&self) -> usize {
        self.start_line.unwrap_or(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn document_blocks_build_and_fold_to_ascii() {
        let title = Title::named(Line::new().plain("diseño"))
            .fact("184 files")
            .facts(["2 warnings".into()]);
        assert_eq!(title.in_ascii().name.text(), "diseno");

        let section = Section::new(Line::new().plain("Findings — open"))
            .lead(Lead::Pointer { on: true })
            .with(Prose::new("first — detail"))
            .with_all([Note::new("aside — note").into()]);
        let fold = Fold::new(section.clone());
        assert_eq!(fold.in_ascii().0.title.text(), "Findings -- open");

        let marked = Marked::new(Mark::Caution, ["first — risk".into()]).item("second — risk");
        assert_eq!(marked.in_ascii().items, ["first -- risk", "second -- risk"]);
        assert_eq!(Lead::Ordinal(2).in_ascii(), Lead::Ordinal(2));
    }

    #[test]
    fn code_block_builders_diff_fold_and_ascii_work() {
        let modified = Code::whole(
            "src/calc.ts",
            Some("round helper".into()),
            "export function roundCents() {}\n// end",
        )
        .within(["calc"])
        .start_line(19)
        .against(Some("function roundCents() {}\n// end"));
        assert_eq!(modified.first_line(), 19);
        assert_eq!(modified.language(), "typescript");
        assert_eq!(modified.footer(), ["modified", "2 lines"]);
        assert!(matches!(modified.against, Some(Against::Modified(Some(_)))));

        let new_code = Code::whole("src/lib.rs", None, "pub fn hi() {}").against(None);
        assert_eq!(new_code.first_line(), 1);
        assert_eq!(new_code.language(), "rust");
        assert_eq!(new_code.footer(), ["new", "1 line"]);

        let uncompared = Code::whole("src/lib.rs", None, "fn a() {}\nfn b() {}\nfn c() {}")
            .cut(2, "src/lib.rs")
            .uncompared();
        assert_eq!(uncompared.lines.len(), 2);
        assert_eq!(uncompared.whole, 3);
        assert_eq!(uncompared.rest.as_deref(), Some("src/lib.rs"));
        assert_eq!(uncompared.footer(), ["exists, not compared", "3 lines"]);

        let reviewed = Code::reviewed(
            "src/greet.rs",
            Some("rápido — test".into()),
            "#[test]\nfn ok() {\n    let a = 1;\n    assert_eq!(a, 1);\n}\n",
            2,
            "full/src/greet.rs",
        );
        assert_eq!(reviewed.whole, 5);
        assert_eq!(reviewed.lines.len(), 2);
        assert_eq!(reviewed.rest.as_deref(), Some("full/src/greet.rs"));
        assert_eq!(reviewed.in_ascii().what.as_deref(), Some("rapido -- test"));
    }
}
