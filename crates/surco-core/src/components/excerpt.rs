//! Quoted command output (`Excerpt`): its trailing lines and where the full output lives.

use std::path::{Path, PathBuf};

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{BoxCodeLine, Boxes, Element};
use crate::cells::Cells;
use crate::line::{Hidden, Line};
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::text::counted;
use crate::width::INDENT;
use crate::words;

/// Maximum number of trailing lines quoted by default.
pub const QUOTED: usize = 6;

/// Where the complete output of a command is stored or inspected.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Whole {
    /// A file containing the full output, paired with a shortened display form.
    File { shown: String, path: PathBuf },
    /// A command the reader can run to inspect the full output.
    Command(String),
}

impl Whole {
    #[must_use]
    pub fn file(path: PathBuf, cwd: &Path, home: Option<&Path>) -> Self {
        Self::File {
            shown: crate::paths::shown(&path, cwd, home),
            path,
        }
    }
}

/// The tail of command output together with a pointer to the complete output.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Excerpt {
    pub tail: Vec<String>,
    pub whole: Option<Whole>,
    /// Maximum trailing lines kept when constrained by pane height; `None`
    /// keeps up to [`QUOTED`].
    pub kept: Option<usize>,
}

impl Excerpt {
    #[must_use]
    pub fn new(tail: Vec<String>) -> Self {
        Self {
            tail,
            whole: None,
            kept: None,
        }
    }

    #[must_use]
    pub fn whole(mut self, whole: Whole) -> Self {
        self.whole = Some(whole);
        self
    }

    #[must_use]
    pub fn kept(mut self, kept: usize) -> Self {
        self.kept = Some(kept);
        self
    }

    #[must_use]
    pub fn quoted(&self) -> &[String] {
        let most = self.kept.map_or(QUOTED, |kept| kept.min(QUOTED));
        let skipped = self.tail.len().saturating_sub(most);
        self.tail.get(skipped..).unwrap_or_default()
    }

    #[must_use]
    pub fn cut(&self) -> bool {
        self.kept.is_some() && self.above() > 0
    }

    #[must_use]
    pub fn above(&self) -> usize {
        self.tail.len().saturating_sub(self.quoted().len())
    }
}

impl Piece for Excerpt {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let gutter = format!("{INDENT}{} ", to.glyphs.gutter());
        let room = to.width.cells().saturating_sub(to.measure(&gutter));
        let skipped = self.above();
        let counted_above = self
            .cut()
            .then(|| Line::hidden(skipped, Hidden::Above, to.glyphs))
            .flatten()
            .map(|count| Line::new().push(Tone::Muted, gutter.as_str()).then(count));
        let quoted = self.quoted().iter().map(|said| {
            Line::new()
                .push(Tone::Muted, gutter.as_str())
                .plain(to.truncate(said, room).trim_end())
        });
        let mut out: Vec<Line> = counted_above.into_iter().chain(quoted).collect();
        let mut rest: Vec<Line> = Vec::new();
        if skipped > 0 && !self.cut() {
            rest.push(Line::new().push(
                Tone::Muted,
                format!("{} {}", counted(skipped, words::LINE), words::ABOVE),
            ));
        }
        if let Some(whole) = &self.whole {
            let said = Line::new().push(Tone::Muted, words::WHOLE_OUTPUT);
            rest.push(match whole {
                Whole::File { shown, path } => said.path(to.text(shown).into_owned(), path),
                Whole::Command(command) => said.push(Tone::Strong, to.text(command).into_owned()),
            });
        }
        let sep = to.glyphs.spaced_sep();
        let joined = rest.iter().map(Line::text).collect::<Vec<_>>().join(&sep);
        let room = to.width.cells().saturating_sub(to.measure(INDENT));
        if !rest.is_empty() && to.measure(&joined) <= room {
            let mut line = Line::new().plain(INDENT);
            for (at, part) in rest.into_iter().enumerate() {
                if at > 0 {
                    line = line.push(Tone::Muted, sep.as_str());
                }
                line = line.then(part);
            }
            out.push(line);
        } else {
            out.extend(rest.into_iter().map(|part| part.under(INDENT)));
        }
        out
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let quoted = markup::normalize_newlines(&self.quoted().join("\n"));
        let fence = markup::fence(&quoted);
        let mut out = format!("{fence}\n{quoted}\n{fence}");
        let mut rest = Vec::new();
        let above = self.above();
        if above > 0 {
            rest.push(format!("{} {}", counted(above, words::LINE), words::ABOVE));
        }
        if let Some(whole) = &self.whole {
            rest.push(match whole {
                Whole::File { shown, .. } => {
                    format!("{}{}", words::WHOLE_OUTPUT, markup::code_span(shown))
                }
                Whole::Command(command) => {
                    format!("{}{}", words::WHOLE_OUTPUT, markup::code_span(command))
                }
            });
        }
        if !rest.is_empty() {
            out.push_str(&format!("\n\n{}", rest.join(&glyphs.spaced_sep())));
        }
        out
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let lines = self
            .quoted()
            .iter()
            .map(|l| BoxCodeLine {
                line: Line::new().plain(l.as_str()),
                number: None,
                base: None,
                head: None,
                role: crate::boxes::CodeLineRole::Context,
                marked: false,
                part: None,
                under: None,
            })
            .collect();
        let mut children = vec![Element::Code {
            part: to.part("excerpt"),
            title: None,
            caption: None,
            language: None,
            copy_text: Some(self.quoted().join("\n")),
            lines,
            fold_after: None,
        }];
        if let Some(whole) = &self.whole {
            let note = match whole {
                Whole::File { shown, path } => Line::new()
                    .push(Tone::Muted, words::WHOLE_OUTPUT)
                    .path(shown.as_str(), path),
                Whole::Command(cmd) => Line::new()
                    .push(Tone::Muted, words::WHOLE_OUTPUT)
                    .push(Tone::Command, cmd.as_str()),
            };
            children.push(Element::Text {
                lines: vec![note],
                role: TypeRole::Caption,
                wrap: true,
            });
        }
        Element::column(Space::Xs, children)
    }
}
