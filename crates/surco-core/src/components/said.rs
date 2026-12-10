//! Verbatim multi-line messages (`Said`) and annotated path lists (`Paths`).

use std::path::PathBuf;

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{Boxes, Element, GroupRole};
use crate::cells::Cells;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::width::{INDENT, indent};

/// Lines said whole as written, without wrapping or re-joining.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Said(pub Vec<String>);

impl Said {
    #[must_use]
    pub fn new(lines: Vec<String>) -> Self {
        Self(lines)
    }
}

impl Piece for Said {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        self.0
            .iter()
            .map(|s| Line::new().plain(INDENT).plain(to.text(s).into_owned()))
            .collect()
    }

    fn markup(&self, _to: &Markup) -> String {
        self.0
            .iter()
            .map(|entry| markup::plain_text(entry))
            .collect::<Vec<_>>()
            .join("  \n")
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Text {
            lines: self
                .0
                .iter()
                .map(|s| Line::new().plain(s.as_str()))
                .collect(),
            role: TypeRole::Body,
            wrap: false,
        }
    }
}

/// A file path paired with an optional explanation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PathNote {
    pub path: PathBuf,
    pub reason: Option<String>,
}

impl PathNote {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path, reason: None }
    }

    #[must_use]
    pub fn with_reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }
}

/// A heading and a list of annotated paths.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Paths {
    pub heading: String,
    pub paths: Vec<PathNote>,
}

impl Paths {
    #[must_use]
    pub fn new(heading: impl Into<String>, paths: Vec<PathNote>) -> Self {
        Self {
            heading: heading.into(),
            paths,
        }
    }
}

impl Piece for Paths {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        std::iter::once(
            Line::new()
                .plain(INDENT)
                .plain(to.text(&self.heading).into_owned()),
        )
        .chain(self.paths.iter().map(|note| {
            let shown = note.path.display().to_string();
            let line = Line::new()
                .plain(indent(2))
                .plain(to.text(&shown).into_owned());
            match &note.reason {
                Some(reason) => line.plain(format!(" ({})", to.text(reason))),
                None => line,
            }
        }))
        .collect()
    }

    fn markup(&self, _to: &Markup) -> String {
        std::iter::once(markup::plain_text(&self.heading))
            .chain(self.paths.iter().map(|note| {
                let path = markup::code_span(&note.path.display().to_string());
                match &note.reason {
                    Some(reason) => format!(
                        "- {path} ({})",
                        markup::plain_text(&crate::text::one_line(reason))
                    ),
                    None => format!("- {path}"),
                }
            }))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let mut children = vec![Element::Text {
            lines: vec![Line::new().push(Tone::Strong, self.heading.as_str())],
            role: TypeRole::Label,
            wrap: true,
        }];
        for note in &self.paths {
            let mut line = Line::new().push(Tone::Command, note.path.display().to_string());
            if let Some(reason) = &note.reason {
                line = line.push(Tone::Muted, format!(" ({reason})"));
            }
            children.push(Element::Group {
                role: GroupRole::Item,
                label: String::new(),
                child: Box::new(Element::Text {
                    lines: vec![line],
                    role: TypeRole::Body,
                    wrap: true,
                }),
            });
        }
        Element::Group {
            role: GroupRole::List,
            label: self.heading.clone(),
            child: Box::new(Element::column(Space::Xs, children)),
        }
    }
}
