//! Interactive survey of detected facts and editable settings under section
//! headings, paired with a confirmation action footer.

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{Boxes, Element};
use crate::cells::Cells;
use crate::components::card::TypedRow;
use crate::components::document::{Heading, Lines, Rows};
use crate::components::typed_answer::draw_typed_box_titled;
use crate::components::word_choice::WordChoice;
use crate::doc::Doc;
use crate::glyphs::{Glyphs, Mark};
use crate::line::Line;
use crate::markup::Markup;
use crate::piece::{LaysRegion, Paned, Piece, Within, find_caret};
use crate::prompt::Selection;
use crate::width::INDENT;

const GAP: usize = 2;
const MARK: usize = 2;

/// A multi-section survey of detected facts and editable choices with a footer action row.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Survey {
    pub said: Option<Line>,
    pub lists: Vec<SurveyList>,
    pub foot: Line,
}

impl Survey {
    #[must_use]
    pub fn new(foot: Line) -> Self {
        Self {
            said: None,
            lists: Vec::new(),
            foot,
        }
    }

    #[must_use]
    pub fn said(mut self, said: Line) -> Self {
        self.said = Some(said);
        self
    }

    #[must_use]
    pub fn list(mut self, list: SurveyList) -> Self {
        self.lists.push(list);
        self
    }

    #[must_use]
    pub fn typing(&self) -> bool {
        self.lists
            .iter()
            .flat_map(|list| &list.rows)
            .any(|row| row.typed.as_ref().is_some_and(|typed| typed.focused))
    }

    /// Converts this survey into a flat [`Doc`] for non-interactive surfaces.
    #[must_use]
    pub fn as_doc(&self, glyphs: Glyphs) -> Doc {
        let mut doc = Doc::new();
        if let Some(said) = &self.said {
            doc = doc.with(Lines::new(vec![said.clone()]));
        }
        for list in &self.lists {
            doc = doc.with(Heading::new(list.heading.clone()));
            let rows = list.rows.iter().flat_map(|row| row.said(glyphs)).collect();
            doc = doc.with(Rows::new(rows));
        }
        doc.with(Rows::new(vec![self.foot.clone()]))
    }
}

/// One titled section of rows within a [`Survey`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct SurveyList {
    pub heading: String,
    pub rows: Vec<SurveyRow>,
}

impl SurveyList {
    #[must_use]
    pub fn new(heading: impl Into<String>) -> Self {
        Self {
            heading: heading.into(),
            rows: Vec::new(),
        }
    }

    #[must_use]
    pub fn row(mut self, row: SurveyRow) -> Self {
        self.rows.push(row);
        self
    }
}

/// One status-marked row inside a [`SurveyList`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SurveyRow {
    pub mark: Mark,
    pub label: String,
    pub value: SurveyValue,
    pub pointed: bool,
    pub typed: Option<TypedInPlace>,
}

impl SurveyRow {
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

    #[must_use]
    pub fn pointed(mut self, pointed: bool) -> Self {
        self.pointed = pointed;
        self
    }

    #[must_use]
    pub fn typed(mut self, typed: TypedInPlace) -> Self {
        self.typed = Some(typed);
        self
    }

    fn said(&self, glyphs: Glyphs) -> Vec<Line> {
        let pointer = if self.pointed {
            format!("{} ", glyphs.pointer())
        } else {
            String::new()
        };
        let value = match &self.value {
            SurveyValue::Found(found) => Line::new().plain(found.as_str()),
            SurveyValue::Composed(line) => line.clone(),
            SurveyValue::Chosen(choice) => {
                let words: Vec<String> = choice
                    .words
                    .iter()
                    .enumerate()
                    .map(|(at, word)| {
                        if at == choice.chosen_word() {
                            format!("{} {word}", glyphs.pointer())
                        } else {
                            word.clone()
                        }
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
            let line = Line::new()
                .push(Tone::Muted, format!("{}: ", typed.label))
                .push(Tone::Strong, typed.typed.text());
            let hint = typed
                .hint
                .iter()
                .map(|hint| Line::new().push(Tone::Muted, hint.as_str()));
            std::iter::once(line).chain(hint)
        });
        std::iter::once(row).chain(typed).collect()
    }
}

/// Value displayed on a [`SurveyRow`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SurveyValue {
    Found(String),
    Composed(Line),
    Chosen(WordChoice),
}

/// Inline text field opened beneath a [`SurveyRow`] while editing a setting.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypedInPlace {
    pub label: String,
    pub typed: TypedRow,
    pub hint: Option<String>,
    pub focused: bool,
}

impl TypedInPlace {
    #[must_use]
    pub fn new(label: impl Into<String>, typed: TypedRow) -> Self {
        Self {
            label: label.into(),
            typed,
            hint: None,
            focused: true,
        }
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }
}

impl Piece for Survey {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let cells = to.width.cells();
        if cells == 0 {
            return Vec::new();
        }
        let mut lines = Vec::new();
        if let Some(said) = &self.said {
            lines.extend(to.rows_within(said));
            lines.push(Line::new());
        }
        let widest = self
            .lists
            .iter()
            .flat_map(|l| &l.rows)
            .map(|r| to.measure(&r.label))
            .max()
            .unwrap_or(0);
        let value_at = to.measure(INDENT) + MARK + widest + GAP;

        for (list_idx, list) in self.lists.iter().enumerate() {
            if list_idx > 0 {
                lines.push(Line::new());
            }
            lines.push(to.cut(&Line::new().push(Tone::Muted, to.text(&list.heading).into_owned())));
            for row in &list.rows {
                let margin = Line::read_along(row.pointed, to.glyphs);
                let head = margin
                    .push(row.mark.tone(), to.glyphs.mark(row.mark).to_string())
                    .plain(" ")
                    .push(Tone::Strong, to.text(&row.label).into_owned());
                let pad = value_at.saturating_sub(to.measure(&head.text()));
                let val_line = match &row.value {
                    SurveyValue::Found(f) => Line::new().plain(to.text(f).into_owned()),
                    SurveyValue::Composed(l) => to.normalize(l.clone()),
                    SurveyValue::Chosen(wc) => wc.line(&to.inset(value_at)).unwrap_or_default(),
                };
                lines.push(to.cut(&head.plain(" ".repeat(pad)).then(val_line)));
                if let Some(typed) = &row.typed {
                    let box_w = cells.saturating_sub(value_at);
                    let mut boxed = draw_typed_box_titled(&typed.typed, &typed.label, box_w, to);
                    if !typed.focused {
                        for b in &mut boxed {
                            *b = b.clone().without_caret();
                        }
                    }
                    for b in boxed {
                        lines.push(b.under(&" ".repeat(value_at)));
                    }
                    if let Some(hint) = &typed.hint {
                        lines.push(
                            to.cut(
                                &Line::new()
                                    .plain(" ".repeat(value_at))
                                    .push(Tone::Muted, to.text(hint).into_owned()),
                            ),
                        );
                    }
                }
            }
        }
        lines.push(Line::new());
        lines.push(to.cut(&self.foot));
        lines
    }

    fn markup(&self, to: &Markup) -> String {
        self.as_doc(to.glyphs()).markup(to)
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let mut children = Vec::new();
        if let Some(said) = &self.said {
            children.push(Element::Text {
                role: TypeRole::Body,
                lines: vec![said.clone()],
                wrap: true,
            });
        }
        for (li, list) in self.lists.iter().enumerate() {
            children.push(Element::Text {
                role: TypeRole::Title3,
                lines: vec![Line::new().push(Tone::Muted, list.heading.as_str())],
                wrap: true,
            });
            for (ri, row) in list.rows.iter().enumerate() {
                children.push(Element::Status {
                    mark: row.mark,
                    label: row.label.clone(),
                });
                if let SurveyValue::Chosen(wc) = &row.value {
                    children.push(wc.boxes(&to.within(&format!("l{li}/r{ri}"))));
                }
                if let Some(typed) = &row.typed {
                    let val = typed.typed.text();
                    children.push(Element::Field {
                        part: to.part(&format!("l{li}/r{ri}/typed")),
                        label: typed.label.clone(),
                        value: val.clone(),
                        selection: Selection::collapsed(typed.typed.before.len().min(val.len())),
                        hint: typed.hint.clone().unwrap_or_default(),
                        multiline: false,
                    });
                }
            }
        }
        children.push(Element::Text {
            role: TypeRole::Caption,
            lines: vec![self.foot.clone()],
            wrap: true,
        });
        Element::column(Space::Sm, children)
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        Some(self)
    }
}

impl LaysRegion for Survey {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned {
        let mut lines = self.cells(to);
        if lines.len() > within.rows && within.rows > 0 {
            let foot = lines.pop().unwrap_or_default();
            lines.truncate(within.rows.saturating_sub(1));
            lines.push(foot);
        }
        let caret = find_caret(&lines);
        Paned {
            lines,
            caret,
            laid: Default::default(),
        }
    }
}
