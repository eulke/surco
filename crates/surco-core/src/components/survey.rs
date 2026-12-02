//! Interactive survey of detected facts and editable settings under section
//! headings, paired with a confirmation action footer.

use super::{TypedRow, WordChoice};
use crate::doc::{Block, Prompt};
use crate::glyphs::{Glyphs, Mark};
use crate::line::{Line, Tone};

/// A multi-section survey of detected facts and editable choices with a footer
/// action row.
///
/// Unlike [`Form`](super::Form), where every row is an input field, `Survey`
/// groups status-marked rows under headings and supports inline in-place text
/// editing via [`TypedInPlace`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Survey {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<Line>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lists: Vec<SurveyList>,
    pub foot: Line,
}

impl Survey {
    /// Creates a survey ending with `foot`.
    #[must_use]
    pub fn new(foot: Line) -> Self {
        Self {
            said: None,
            lists: Vec::new(),
            foot,
        }
    }

    /// Sets the intro sentence displayed above the survey lists.
    #[must_use]
    pub fn said(mut self, said: Line) -> Self {
        self.said = Some(said);
        self
    }

    /// Appends a [`SurveyList`] section.
    #[must_use]
    pub fn list(mut self, list: SurveyList) -> Self {
        self.lists.push(list);
        self
    }

    /// Returns `true` when any row currently holds a focused [`TypedInPlace`]
    /// editor.
    #[must_use]
    pub fn typing(&self) -> bool {
        self.lists
            .iter()
            .flat_map(|list| &list.rows)
            .any(|row| row.typed.as_ref().is_some_and(|typed| typed.focused))
    }

    /// Converts this survey into flat [`Block`]s for non-interactive surfaces
    /// (such as Markdown or HTML).
    #[must_use]
    pub fn blocks(&self, glyphs: Glyphs) -> Vec<Block> {
        let said = self
            .said
            .iter()
            .map(|said| Block::Lines(vec![said.clone()]));
        let lists = self.lists.iter().flat_map(|list| {
            let rows = list.rows.iter().flat_map(|row| row.said(glyphs)).collect();
            [Block::Heading(list.heading.clone()), Block::Rows(rows)]
        });
        said.chain(lists)
            .chain([Block::Rows(vec![self.foot.clone()])])
            .collect()
    }
}

impl Prompt for Survey {
    fn kind(&self) -> &'static str {
        "survey"
    }
}

/// One titled section of rows within a [`Survey`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SurveyList {
    pub heading: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<SurveyRow>,
}

impl SurveyList {
    /// Creates a survey list with `heading`.
    #[must_use]
    pub fn new(heading: impl Into<String>) -> Self {
        Self {
            heading: heading.into(),
            rows: Vec::new(),
        }
    }

    /// Appends a [`SurveyRow`] to this list.
    #[must_use]
    pub fn row(mut self, row: SurveyRow) -> Self {
        self.rows.push(row);
        self
    }
}

/// One status-marked row inside a [`SurveyList`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SurveyRow {
    pub mark: Mark,
    pub label: String,
    pub value: SurveyValue,
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub pointed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typed: Option<TypedInPlace>,
}

impl SurveyRow {
    /// Creates an unpointed survey row with `mark`, `label`, and `value`.
    #[must_use]
    pub fn new(mark: Mark, label: impl Into<String>, value: SurveyValue) -> Self {
        Self {
            mark,
            label: label.into(),
            value,
            pointed: false,
            typed: None,
        }
    }

    /// Sets whether the selection pointer rests on this row.
    #[must_use]
    pub fn pointed(mut self, pointed: bool) -> Self {
        self.pointed = pointed;
        self
    }

    /// Attaches an inline [`TypedInPlace`] editor beneath this row.
    #[must_use]
    pub fn typed(mut self, typed: TypedInPlace) -> Self {
        self.typed = Some(typed);
        self
    }

    fn said(&self, glyphs: Glyphs) -> Vec<Line> {
        let pointer = match self.pointed {
            true => format!("{} ", glyphs.pointer()),
            false => String::new(),
        };
        let value = match &self.value {
            SurveyValue::Found(found) => Line::new().plain(found.as_str()),
            SurveyValue::Composed(line) => line.clone(),
            SurveyValue::Chosen(choice) => {
                let words: Vec<String> = choice
                    .words
                    .iter()
                    .enumerate()
                    .map(|(at, word)| match at == choice.chosen_word() {
                        true => format!("{} {word}", glyphs.pointer()),
                        false => word.clone(),
                    })
                    .collect();
                Line::new().plain(words.join("  "))
            }
        };
        let row = Line::new()
            .plain(pointer)
            .push(self.mark.tone(), glyphs.mark(self.mark).to_string())
            .plain(" ")
            .push(Tone::Strong, self.label.as_str())
            .plain(" ")
            .then(value);
        let typed = self.typed.iter().flat_map(|typed| {
            let (before, after) = (&typed.typed.before, &typed.typed.after);
            let line = Line::new()
                .push(Tone::Muted, format!("{}: ", typed.label))
                .push(Tone::Strong, format!("{before}{after}"));
            let hint = typed
                .hint
                .iter()
                .map(|hint| Line::new().push(Tone::Muted, hint));
            std::iter::once(line).chain(hint)
        });
        std::iter::once(row).chain(typed).collect()
    }
}

/// Value displayed on a [`SurveyRow`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SurveyValue {
    /// Detected plain string value.
    Found(String),
    /// Caller-composed styled [`Line`].
    Composed(Line),
    /// Inline selectable [`WordChoice`].
    Chosen(WordChoice),
}

/// Inline text field opened beneath a [`SurveyRow`] while editing a setting.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TypedInPlace {
    pub label: String,
    pub typed: TypedRow,
    pub cells: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub focused: bool,
}

impl TypedInPlace {
    /// Creates an unfocused inline typed editor.
    #[must_use]
    pub fn new(label: impl Into<String>, typed: TypedRow, cells: usize) -> Self {
        Self {
            label: label.into(),
            typed,
            cells,
            hint: None,
            focused: false,
        }
    }

    /// Sets muted helper text beneath the inline input box.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Sets whether keyboard focus is inside this inline input box.
    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn survey_typing_blocks_and_ascii_fold_work() {
        let mut survey = Survey::new(Line::new().plain("enter write config"))
            .said(Line::new().plain("Detected presets — acme/web"))
            .list(
                SurveyList::new("detected rule packs")
                    .row(
                        SurveyRow::new(Mark::Done, "nextjs", SurveyValue::Found("app/".into()))
                            .pointed(true),
                    )
                    .row(SurveyRow::new(
                        Mark::Absent,
                        "mode",
                        SurveyValue::Chosen(WordChoice::new(["fast".into(), "deep".into()])),
                    ))
                    .row(
                        SurveyRow::new(
                            Mark::Caution,
                            "cache",
                            SurveyValue::Composed(Line::new().plain("custom")),
                        )
                        .typed(
                            TypedInPlace::new("dir", TypedRow::new("").before(".kndo"), 24)
                                .hint("relative path")
                                .focused(true),
                        ),
                    ),
            );

        assert_eq!(survey.kind(), "survey");
        assert!(survey.is_interactive());
        assert!(survey.typing());

        let blocks = survey.blocks(Glyphs::Unicode);
        assert_eq!(blocks.len(), 4);
        assert!(matches!(&blocks[0], Block::Lines(_)));
        assert!(matches!(&blocks[1], Block::Heading(h) if h == "detected rule packs"));
        let Block::Rows(rows) = &blocks[2] else {
            assert!(matches!(&blocks[2], Block::Rows(_)));
            return;
        };
        assert!(rows[0].text().starts_with("▸ ✓ nextjs app/"));
        assert!(rows[1].text().contains("▸ fast"));
        assert_eq!(rows[3].text(), "dir: .kndo");

        let ascii_blocks = survey.blocks(Glyphs::Ascii);
        let Block::Rows(ascii_rows) = &ascii_blocks[2] else {
            assert!(matches!(&ascii_blocks[2], Block::Rows(_)));
            return;
        };
        assert!(ascii_rows[0].text().starts_with("* + nextjs app/"));

        if let Some(typed) = &mut survey.lists[0].rows[2].typed {
            typed.focused = false;
        }
        assert!(!survey.typing());

        let ascii = survey.in_ascii();
        assert_eq!(
            ascii.said.as_ref().map(Line::text).as_deref(),
            Some("Detected presets -- acme/web")
        );
    }
}
