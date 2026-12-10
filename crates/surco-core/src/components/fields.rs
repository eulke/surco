//! Labelled facts, one to a row, the label in a column of its own.

use surco_tokens::Tone;

use crate::boxes::{Boxes, ColumnAlign, Element, TableColumn};
use crate::cells::Cells;
use crate::glyphs::Mark;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::width::{INDENT, LABEL_WIDTH};

/// How a reader reads what a field says, which guides how each surface formats it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reads {
    /// Words, which set inline code apart in backticks.
    Words,
    /// Text read as written: a path, a name.
    Literal,
    /// A command a reader copies.
    Command,
}

/// One fact: its label, an optional leading mark, its value, and how it is read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Field {
    pub label: String,
    pub mark: Option<Mark>,
    pub value: String,
    pub reads: Reads,
}

/// Labelled rows; blank or whitespace-only values are omitted automatically.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Fields {
    pub rows: Vec<Field>,
    /// When true, cuts long values on a single row instead of wrapping them.
    pub on_their_rows: bool,
}

impl Fields {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn push_if(self, label: impl Into<String>, value: impl Into<String>) -> Self {
        self.push(label, None, value.into(), Reads::Words)
    }

    #[must_use]
    pub fn push_literal(self, label: impl Into<String>, text: impl Into<String>) -> Self {
        self.push(label, None, text.into(), Reads::Literal)
    }

    #[must_use]
    pub fn push_command(self, label: impl Into<String>, command: impl Into<String>) -> Self {
        self.push(label, None, command.into(), Reads::Command)
    }

    #[must_use]
    pub fn push_marked(
        self,
        label: impl Into<String>,
        mark: Mark,
        value: impl Into<String>,
    ) -> Self {
        self.push(label, Some(mark), value.into(), Reads::Words)
    }

    #[must_use]
    pub fn on_their_rows(mut self) -> Self {
        self.on_their_rows = true;
        self
    }

    fn push(
        mut self,
        label: impl Into<String>,
        mark: Option<Mark>,
        value: String,
        reads: Reads,
    ) -> Self {
        if !value.trim().is_empty() {
            self.rows.push(Field {
                label: label.into(),
                mark,
                value,
                reads,
            });
        }
        self
    }

    #[must_use]
    pub fn rows(&self) -> &[Field] {
        &self.rows
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

impl Piece for Fields {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let widest = self
            .rows
            .iter()
            .map(|f| to.measure(&f.label))
            .max()
            .unwrap_or(0)
            .max(LABEL_WIDTH);
        let column_spaces = " ".repeat(to.measure(INDENT) + widest + 1);
        let mut lines = Vec::new();
        let mut above: Option<&str> = None;

        for field in &self.rows {
            let mark = field
                .mark
                .map(|m| (m.tone(), format!("{} ", to.glyphs.mark(m))));
            let under = format!(
                "{column_spaces}{}",
                " ".repeat(mark.as_ref().map_or(0, |(_, g)| to.measure(g)))
            );
            let room = to.width.cells().saturating_sub(to.measure(&under));
            let (tone, parts) = match (field.reads, self.on_their_rows) {
                (Reads::Command, false) => (Tone::Command, to.command_lines(&field.value, room)),
                (Reads::Command, true) => (Tone::Command, vec![to.text(&field.value).into_owned()]),
                (Reads::Words | Reads::Literal, false) => {
                    (Tone::Plain, to.wrap_unbroken(&field.value, room))
                }
                (Reads::Words | Reads::Literal, true) => {
                    (Tone::Plain, vec![to.text(&field.value).into_owned()])
                }
            };
            let label = if above == Some(field.label.as_str()) {
                ""
            } else {
                field.label.as_str()
            };
            above = Some(field.label.as_str());
            let label_text = to.text(label);
            let pad = " ".repeat(widest.saturating_sub(to.measure(&label_text)));

            for (at, part) in parts.into_iter().enumerate() {
                lines.push(match (at, &mark) {
                    (0, mark) => {
                        let line = Line::new()
                            .plain(INDENT)
                            .push(Tone::Muted, format!("{label_text}{pad}"))
                            .plain(" ");
                        match mark {
                            Some((m_tone, glyph)) => line.push(*m_tone, glyph.as_str()),
                            None => line,
                        }
                        .push(tone, part)
                    }
                    _ => Line::new().plain(under.as_str()).push(tone, part),
                });
            }
        }

        if self.on_their_rows {
            lines.into_iter().map(|line| to.cut(&line)).collect()
        } else {
            lines
        }
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let mut items: Vec<String> = Vec::new();
        let mut above: Option<&str> = None;
        for field in self.rows() {
            let value = match field.reads {
                Reads::Words => markup::plain_text(&field.value),
                Reads::Literal => markup::literal(&field.value),
                Reads::Command => markup::code_span(&field.value),
            };
            let value = match field.mark {
                Some(mark) => format!("{} {value}", glyphs.mark(mark)),
                None => value,
            };
            let goes_on = field.label.is_empty() || above == Some(field.label.as_str());
            above = Some(field.label.as_str());
            match (goes_on, items.last_mut()) {
                (true, Some(existing)) => {
                    existing.push_str("  \n");
                    existing.push_str(&markup::item("  ", "  ", &value));
                }
                _ => items.push(markup::item(
                    &format!("- {}: ", markup::plain_text(&field.label)),
                    "  ",
                    &value,
                )),
            }
        }
        items.join("\n")
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let rows = self
            .rows
            .iter()
            .map(|field| {
                let tone = match field.reads {
                    Reads::Command => Tone::Command,
                    Reads::Words | Reads::Literal => Tone::Plain,
                };
                let val_line = match field.mark {
                    Some(mark) => Line::new()
                        .push(
                            mark.tone(),
                            format!("{} ", crate::glyphs::Glyphs::Unicode.mark(mark)),
                        )
                        .push(tone, field.value.as_str()),
                    None => Line::new().push(tone, field.value.as_str()),
                };
                vec![
                    Line::new().push(Tone::Muted, field.label.as_str()),
                    val_line,
                ]
            })
            .collect();
        Element::Table {
            columns: vec![
                TableColumn {
                    title: String::new(),
                    align: ColumnAlign::Left,
                },
                TableColumn {
                    title: String::new(),
                    align: ColumnAlign::Left,
                },
            ],
            show_head: false,
            labelled_facts: true,
            rows,
            accessible_only: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_skips_blank_values_and_preserves_read_modes() {
        let fields = Fields::new()
            .push_if("empty", "   \n\t ")
            .push_if("tokens", "20.2k")
            .push_literal("path", "src/diseño.rs")
            .push_command("run", "cargo test")
            .push_marked("status", Mark::Done, "ok");

        assert!(!fields.is_empty());
        assert_eq!(fields.rows().len(), 4);
        assert_eq!(fields.rows()[0].reads, Reads::Words);
        assert_eq!(fields.rows()[1].reads, Reads::Literal);
        assert_eq!(fields.rows()[2].reads, Reads::Command);
        assert_eq!(fields.rows()[3].mark, Some(Mark::Done));
    }
}
