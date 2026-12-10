//! Suggested follow-up shell commands (`Next`) and shell equivalents
//! (`SameAtAShell`).

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{Align, Axis, Boxes, Element};
use crate::cells::Cells;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::width::{GAP, INDENT};
use crate::words;

/// Follow-up shell commands paired with short glosses describing what each command does.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Next {
    pub steps: Vec<(String, String)>,
}

impl Next {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn one(command: impl Into<String>, gloss: impl Into<String>) -> Self {
        Self::new().step(command, gloss)
    }

    #[must_use]
    pub fn step(mut self, command: impl Into<String>, gloss: impl Into<String>) -> Self {
        self.push(command, gloss);
        self
    }

    pub fn push(&mut self, command: impl Into<String>, gloss: impl Into<String>) -> &mut Self {
        self.steps.push((command.into(), gloss.into()));
        self
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

impl Piece for Next {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        if self.steps.is_empty() {
            return Vec::new();
        }
        let mut lines = vec![Line::new().push(Tone::Muted, words::NEXT)];
        lines.extend(draw_steps(&self.steps, INDENT, to));
        lines
    }

    fn markup(&self, _to: &Markup) -> String {
        if self.steps.is_empty() {
            return String::new();
        }
        let items = self
            .steps
            .iter()
            .map(|(command, gloss)| {
                let command = crate::text::one_line(command);
                markup::item(
                    &format!("- {}: ", markup::code_span(&command)),
                    "  ",
                    &markup::plain_text(gloss),
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!("**{}**\n\n{items}", words::NEXT)
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let mut children = vec![Element::Text {
            lines: vec![Line::new().push(Tone::Muted, words::NEXT)],
            role: TypeRole::Label,
            wrap: false,
        }];
        for (idx, (command, gloss)) in self.steps.iter().enumerate() {
            children.push(Element::Stack {
                axis: Axis::Horizontal,
                gap: Space::Sm,
                align: Align::Center,
                wrap: true,
                children: vec![
                    Element::Copy {
                        part: to.part(&format!("copy-{idx}")),
                        command: command.clone(),
                    },
                    Element::Text {
                        lines: vec![Line::new().push(Tone::Muted, gloss.as_str())],
                        role: TypeRole::Caption,
                        wrap: true,
                    },
                ],
            });
        }
        Element::column(Space::Xs, children)
    }
}

fn draw_steps(steps: &[(String, String)], margin: &str, to: &Cells) -> Vec<Line> {
    let room = to.width.cells().saturating_sub(to.measure(margin));
    let column = steps
        .iter()
        .map(|(command, _)| to.measure(command))
        .max()
        .unwrap_or(0)
        .min(room);
    steps
        .iter()
        .flat_map(|(command, gloss)| draw_step(command, gloss, margin, column, to))
        .collect()
}

fn draw_step(command: &str, gloss: &str, margin: &str, column: usize, to: &Cells) -> Vec<Line> {
    let mut pieces = to.command_lines(command, column);
    let last = pieces.pop().unwrap_or_default();
    let mut lines: Vec<Line> = pieces
        .into_iter()
        .map(|piece| Line::new().plain(margin).push(Tone::Strong, piece))
        .collect();
    let gloss_text = to.text(gloss);
    let beside = to.measure(margin) + column + to.measure(GAP) + to.measure(&gloss_text);
    if beside <= to.width.cells() {
        let pad = " ".repeat(column.saturating_sub(to.measure(&last)));
        lines.push(
            Line::new()
                .plain(margin)
                .push(Tone::Strong, format!("{last}{pad}"))
                .plain(GAP)
                .push(Tone::Muted, gloss_text.into_owned()),
        );
    } else {
        let under = format!("{margin}{INDENT}");
        let room = to.width.cells().saturating_sub(to.measure(&under));
        lines.push(Line::new().plain(margin).push(Tone::Strong, last));
        lines.extend(
            to.wrap_text(gloss, room)
                .into_iter()
                .filter(|part| !part.is_empty())
                .map(|part| Line::new().plain(under.as_str()).push(Tone::Muted, part)),
        );
    }
    lines
}

/// Shell commands equivalent to an action performed interactively, shown
/// without headings or glosses.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct SameAtAShell(pub Vec<String>);

impl SameAtAShell {
    #[must_use]
    pub fn new(commands: impl IntoIterator<Item = String>) -> Self {
        Self(commands.into_iter().collect())
    }

    #[must_use]
    pub fn command(mut self, command: impl Into<String>) -> Self {
        self.0.push(command.into());
        self
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Piece for SameAtAShell {
    fn cuts_without_wrapping(&self) -> bool {
        true
    }

    fn cells(&self, to: &Cells) -> Vec<Line> {
        let edge = to.width.reach();
        self.0
            .iter()
            .flat_map(|command| to.command_lines(command, to.width.cells()))
            .map(|piece| {
                if to.width.cuts() && to.measure(&piece) > edge {
                    to.truncate(&piece, edge).trim_end().to_string()
                } else {
                    piece
                }
            })
            .map(|piece| Line::new().push(Tone::Muted, piece))
            .collect()
    }

    fn markup(&self, _to: &Markup) -> String {
        self.0
            .iter()
            .map(|command| format!("- {}", markup::code_span(&crate::text::one_line(command))))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let children = self
            .0
            .iter()
            .enumerate()
            .map(|(idx, command)| Element::Copy {
                part: to.part(&format!("cmd-{idx}")),
                command: command.clone(),
            })
            .collect();
        Element::column(Space::Xs, children)
    }
}
