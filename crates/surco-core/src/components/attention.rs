//! Attention banner requesting human action and how to answer it.

use surco_tokens::{Fill, Space, Tone, TypeRole};

use crate::boxes::{Align, Axis, Boxes, Element, GroupRole};
use crate::cells::Cells;
use crate::components::legend::Binding;
use crate::components::status::StatusMark;
use crate::glyphs::Mark;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::prompt::{Keys, Stroke};
use crate::words;

const APART: usize = 2;

/// A banner indicating that an item needs human attention and how the user
/// can answer it (shell command, keybinding, external terminal, or unkeyed).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Attention {
    pub subject: Option<String>,
    pub asks: String,
    pub answer: Answer,
    pub status: Option<StatusMark>,
}

/// How the user answers an [`Attention`] prompt.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Answer {
    /// Answered by typing a command at a shell.
    Command(String),
    /// Answered by pressing a key binding inside the current view.
    Key(Binding),
    /// Answered externally in another terminal or process.
    Elsewhere,
    /// Shown while typing is active, so no shortcut key captures input.
    Unkeyed,
}

impl Attention {
    #[must_use]
    pub fn command(asks: impl Into<String>, command: impl Into<String>) -> Self {
        Self {
            subject: None,
            asks: asks.into(),
            answer: Answer::Command(command.into()),
            status: None,
        }
    }

    #[must_use]
    pub fn key(asks: impl Into<String>, stroke: Stroke, does: impl Into<String>) -> Self {
        Self {
            subject: None,
            asks: asks.into(),
            answer: Answer::Key(Binding::new(Keys::One(stroke), does)),
            status: None,
        }
    }

    #[must_use]
    pub fn elsewhere(asks: impl Into<String>) -> Self {
        Self {
            subject: None,
            asks: asks.into(),
            answer: Answer::Elsewhere,
            status: None,
        }
    }

    #[must_use]
    pub fn unkeyed(asks: impl Into<String>) -> Self {
        Self {
            subject: None,
            asks: asks.into(),
            answer: Answer::Unkeyed,
            status: None,
        }
    }

    #[must_use]
    pub fn of(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    #[must_use]
    pub fn with_status(mut self, status: StatusMark) -> Self {
        self.status = Some(status);
        self
    }

    #[must_use]
    pub fn resolved_status(&self) -> StatusMark {
        self.status
            .clone()
            .unwrap_or_else(|| StatusMark::new(Mark::NeedsYou, words::NEEDS_YOU))
    }

    /// Renders this attention notice as a tinted single-row banner for a screen slot.
    #[must_use]
    pub fn banner_line(&self, to: &Cells) -> Line {
        self.cells(to)
            .into_iter()
            .next()
            .unwrap_or_default()
            .filled(Fill::Tint)
    }
}

impl Piece for Attention {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        if self.asks.trim().is_empty() {
            return Vec::new();
        }
        let glyphs = to.glyphs;
        let width = to.width.cells();
        let asks_text = to.text(&self.asks);
        let row = match &self.answer {
            Answer::Command(command) => head_cells(self, to)
                .push(Tone::Strong, to.text(command).into_owned())
                .push(Tone::Muted, format!(" ({asks_text})")),
            Answer::Key(binding) => {
                let head = head_cells(self, to);
                let tail = Line::new()
                    .push(
                        Tone::Faint,
                        format!("{}{} ", " ".repeat(APART), glyphs.sep()),
                    )
                    .push(Tone::Strong, binding.keys.label(glyphs))
                    .push(Tone::Muted, format!(" {}", to.text(&binding.does)));
                let room =
                    width.saturating_sub(to.measure(&head.text()) + to.measure(&tail.text()));
                let asks = if to.measure(&asks_text) <= room {
                    asks_text.into_owned()
                } else {
                    to.truncate(&asks_text, room)
                };
                head.plain(asks).then(tail)
            }
            Answer::Elsewhere | Answer::Unkeyed => {
                head_cells(self, to).plain(asks_text.into_owned())
            }
        };
        vec![to.cut(&row)]
    }

    fn markup(&self, to: &Markup) -> String {
        if self.asks.trim().is_empty() {
            return String::new();
        }
        let glyphs = to.glyphs();
        let status = self.resolved_status();
        let mark = glyphs.mark(status.mark);
        let word = markup::plain_text(&status.label);
        let head = match &self.subject {
            None => format!("{mark} {word}: "),
            Some(subject) => format!("{mark} **{}** {word}: ", markup::plain_text(subject)),
        };
        let asks = markup::plain_text(&self.asks);
        match &self.answer {
            Answer::Command(command) => format!("{head}{} ({asks})", markup::code_span(command)),
            Answer::Elsewhere | Answer::Unkeyed => format!("{head}{asks}"),
            Answer::Key(binding) => format!(
                "{head}{asks} {} {} {}",
                glyphs.sep(),
                markup::code_span(&binding.keys.label(glyphs)),
                markup::plain_text(&binding.does)
            ),
        }
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let status = self.resolved_status();
        let mut children = vec![
            Element::Status {
                mark: status.mark,
                label: match &self.subject {
                    Some(subj) => format!("{subj} {}", status.label),
                    None => status.label,
                },
            },
            Element::Text {
                lines: vec![Line::new().plain(self.asks.as_str())],
                role: TypeRole::Body,
                wrap: true,
            },
        ];
        match &self.answer {
            Answer::Command(cmd) => {
                children.push(Element::Copy {
                    part: to.part("cmd"),
                    command: cmd.clone(),
                });
            }
            Answer::Key(binding) => {
                if let Some(stroke) = binding.keys.primary_stroke() {
                    children.push(Element::Button {
                        part: to.part("key"),
                        stroke,
                        label: if binding.does.trim().is_empty() {
                            binding.keys.label(crate::glyphs::Glyphs::Unicode)
                        } else {
                            binding.does.clone()
                        },
                        primary: true,
                    });
                }
            }
            Answer::Elsewhere | Answer::Unkeyed => {}
        }
        Element::Group {
            role: GroupRole::Alert,
            label: self.asks.clone(),
            child: Box::new(Element::Stack {
                axis: Axis::Horizontal,
                gap: Space::Sm,
                align: Align::Center,
                wrap: true,
                children,
            }),
        }
    }
}

fn head_cells(attention: &Attention, to: &Cells) -> Line {
    let status = attention.resolved_status();
    let mark = to.glyphs.mark(status.mark);
    let tone = status.tone();
    let word = to.text(&status.label);
    let head = match &attention.subject {
        None => Line::new().push(tone, format!("{mark} {word}")),
        Some(subject) => Line::new()
            .push(tone, mark.to_string())
            .plain(" ")
            .push(Tone::Strong, to.text(subject).into_owned())
            .push(tone, format!(" {word}")),
    };
    head.plain(": ")
}
