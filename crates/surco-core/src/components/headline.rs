//! What a page is about, on its first line.

use std::borrow::Cow;

use surco_tokens::{Fill, Space, Tone, TypeRole};

use crate::boxes::{Align, Axis, Boxes, Element, GroupRole};
use crate::cells::Cells;
use crate::glyphs::Mark;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;

/// What a page is about, on its first line: the mark that says who moves
/// it, the subject, the status word it stands at, the facts beside it, and
/// what names it at the line's far edge.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Headline {
    pub mark: Mark,
    /// What the page is about: a target, a package, a check, a workflow.
    pub subject: String,
    /// Status word pill, e.g. `"needs you"` or `"finished in 7h41m"`; may be empty.
    pub said: String,
    /// Facts beside the word, each after a separator; a narrow line drops
    /// them from the last.
    pub facts: Vec<String>,
    /// Optional per-fact semantic tones parallel to [`Headline::facts`];
    /// omitted or shorter indices default to [`Tone::Muted`].
    pub fact_tones: Vec<Tone>,
    /// What names it at the line's far edge, such as a handle or id.
    pub edge: Option<String>,
    /// Whether something else in sight says the edge too, so the edge gives
    /// way first when the line is too narrow for the whole headline.
    pub edge_said_elsewhere: bool,
}

impl Headline {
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

    #[must_use]
    pub fn done(subject: impl Into<String>) -> Self {
        Self::new(Mark::Done, subject, "")
    }

    #[must_use]
    pub fn caution(subject: impl Into<String>) -> Self {
        Self::new(Mark::Caution, subject, "")
    }

    #[must_use]
    pub fn failed(subject: impl Into<String>) -> Self {
        Self::new(Mark::Failed, subject, "")
    }

    #[must_use]
    pub fn running(subject: impl Into<String>) -> Self {
        Self::new(Mark::Running, subject, "")
    }

    #[must_use]
    pub fn needs_you(subject: impl Into<String>) -> Self {
        Self::new(Mark::NeedsYou, subject, "")
    }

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

    #[must_use]
    pub fn fact_tone(&self, index: usize) -> Tone {
        self.fact_tones.get(index).copied().unwrap_or(Tone::Muted)
    }

    #[must_use]
    pub fn edge(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    #[must_use]
    pub fn edge_said_elsewhere(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self.edge_said_elsewhere = true;
        self
    }
}

impl Piece for Headline {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let glyphs = to.glyphs;
        let cells = to.width.cells();
        let tone = self.mark.tone();
        let sep = glyphs.spaced_sep();
        let mark = format!("{} ", glyphs.mark(self.mark));
        let subject_raw = to.text(&self.subject);
        let said_raw = to.text(&self.said);
        let facts_raw: Vec<String> = self.facts.iter().map(|f| to.text(f).into_owned()).collect();
        let edge_raw = self.edge.as_deref().map(|e| to.text(e).into_owned());

        let raw_edge = edge_shown(
            edge_raw.as_deref().unwrap_or_default(),
            self.edge_said_elsewhere,
            &subject_raw,
            &said_raw,
            &facts_raw,
            cells,
            &mark,
            &sep,
            to,
        );
        let edge: Cow<'_, str> = if raw_edge.is_empty() {
            Cow::Borrowed("")
        } else {
            let max_edge = cells.saturating_sub(to.measure(&mark) + 2);
            if to.measure(raw_edge) > max_edge {
                if max_edge == 0 {
                    Cow::Borrowed("")
                } else {
                    Cow::Owned(to.middle_cut(raw_edge, max_edge))
                }
            } else {
                Cow::Borrowed(raw_edge)
            }
        };
        let room = if edge.is_empty() {
            cells
        } else {
            cells.saturating_sub(to.measure(&edge) + 2)
        };
        let (said_shown, worded) = if said_raw.is_empty() {
            (Cow::Borrowed(""), false)
        } else {
            let said_budget = room.saturating_sub(to.measure(&mark) + to.measure(&sep));
            if said_budget == 0 {
                (Cow::Borrowed(""), false)
            } else if to.measure(&said_raw) > said_budget {
                if said_budget < to.measure(glyphs.ellipsis()) {
                    (Cow::Borrowed(""), false)
                } else {
                    let cut = to.truncate(&said_raw, said_budget).trim_end().to_string();
                    if cut.is_empty() {
                        (Cow::Borrowed(""), false)
                    } else {
                        (Cow::Owned(cut), true)
                    }
                }
            } else {
                (Cow::Borrowed(said_raw.as_ref()), true)
            }
        };
        let word = if worded {
            to.measure(&sep) + to.measure(&said_shown)
        } else {
            0
        };
        let fixed = to.measure(&mark) + word;
        let subject = if to.measure(&subject_raw) + fixed <= room {
            subject_raw.into_owned()
        } else {
            to.truncate(&subject_raw, room.saturating_sub(fixed))
                .trim_end()
                .to_string()
        };
        let mut used = fixed + to.measure(&subject);
        let facts = fitting(&facts_raw, &sep, &mut used, room, to);
        let line = Line::new()
            .push(tone, mark.trim_end())
            .plain(" ")
            .push(Tone::Strong, subject);
        let mut line = worded_line(
            self,
            line,
            &sep,
            said_shown.as_ref(),
            worded,
            facts.is_empty() && edge.is_empty(),
        );
        for (at, fact) in facts.iter().enumerate() {
            let lead = match (at, worded) {
                (0, true) => sep.trim_start(),
                _ => sep.as_str(),
            };
            let fact_tone = self.fact_tone(at);
            if fact_tone == Tone::Muted {
                line = line.push(Tone::Muted, format!("{lead}{fact}"));
            } else {
                line = line.push(Tone::Muted, lead).push(fact_tone, *fact);
            }
        }
        if !edge.is_empty() {
            let gap = cells.saturating_sub(used + to.measure(&edge)).max(2);
            let gap = gap - usize::from(worded && facts.is_empty());
            line = line.plain(" ".repeat(gap)).plain(edge.as_ref());
        }
        if to.measure(&line.text()) > cells {
            line = to.cut(&line);
        }
        vec![line]
    }

    fn markup(&self, to: &Markup) -> String {
        if to.first {
            if to.description {
                let subject = if self.subject.trim().is_empty() {
                    String::new()
                } else {
                    format!("**{}**", markup::plain_text(self.subject.trim()))
                };
                headline_said(self, &subject, to)
            } else {
                format!(
                    "# {}",
                    headline_said(self, &markup::plain_text(&self.subject), to)
                )
            }
        } else {
            format!(
                "## {}",
                headline_said(self, &markup::plain_text(&self.subject), to)
            )
        }
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let mut items = Vec::new();
        items.push(Element::Status {
            mark: self.mark,
            label: self.subject.clone(),
        });
        if !self.said.trim().is_empty() {
            items.push(Element::Pill {
                label: self.said.clone(),
                tone: self.mark.tone(),
            });
        }
        for (at, fact) in self.facts.iter().enumerate() {
            items.push(Element::Text {
                lines: vec![Line::new().push(self.fact_tone(at), fact.as_str())],
                role: TypeRole::Caption,
                wrap: false,
            });
        }
        if let Some(edge) = &self.edge {
            items.push(Element::Text {
                lines: vec![Line::new().push(Tone::Muted, edge.as_str())],
                role: TypeRole::Code,
                wrap: false,
            });
        }
        Element::Group {
            role: GroupRole::Heading(1),
            label: self.subject.clone(),
            child: Box::new(Element::Stack {
                axis: Axis::Horizontal,
                gap: Space::Sm,
                align: Align::Center,
                wrap: true,
                children: items,
            }),
        }
    }
}

fn headline_said(headline: &Headline, subject: &str, to: &Markup) -> String {
    let glyphs = to.glyphs();
    let sep = glyphs.sep();
    let mut parts = Vec::new();
    if !subject.trim().is_empty() {
        parts.push(subject.trim().to_string());
    }
    if !headline.said.trim().is_empty() {
        parts.push(markup::plain_text(&headline.said));
    }
    for fact in headline.facts.iter().chain(&headline.edge) {
        if !fact.trim().is_empty() {
            parts.push(markup::plain_text(fact));
        }
    }
    let mark = glyphs.mark(headline.mark);
    if parts.is_empty() {
        mark.to_string()
    } else {
        format!("{mark} {}", parts.join(&format!(" {sep} ")))
    }
}

fn worded_line(
    headline: &Headline,
    line: Line,
    sep: &str,
    said: &str,
    worded: bool,
    last: bool,
) -> Line {
    if !worded {
        return line;
    }
    let after = if last { "" } else { " " };
    line.push(Tone::Muted, sep.trim_end()).push_filled(
        headline.mark.tone(),
        Fill::Pill,
        format!(" {said}{after}"),
    )
}

#[allow(clippy::too_many_arguments)]
fn edge_shown<'a>(
    edge: &'a str,
    edge_said_elsewhere: bool,
    subject: &str,
    said: &str,
    facts: &[String],
    cells: usize,
    mark: &str,
    sep: &str,
    to: &Cells,
) -> &'a str {
    let facts_w: usize = facts
        .iter()
        .map(|fact| to.measure(sep) + to.measure(fact))
        .sum();
    let whole =
        to.measure(mark) + to.measure(subject) + to.measure(sep) + to.measure(said) + facts_w;
    if edge_said_elsewhere && whole + 2 + to.measure(edge) > cells {
        ""
    } else {
        edge
    }
}

fn fitting<'a>(
    facts: &'a [String],
    sep: &str,
    used: &mut usize,
    room: usize,
    to: &Cells,
) -> Vec<&'a str> {
    let mut taken = Vec::new();
    for fact in facts {
        let takes = to.measure(sep) + to.measure(fact);
        if *used + takes > room {
            break;
        }
        *used += takes;
        taken.push(fact.as_str());
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(headline.facts, ["184 files", "2 errors", "3,420 symbols"]);
        assert_eq!(headline.fact_tone(0), Tone::Muted);
        assert_eq!(headline.fact_tone(1), Tone::Failed);
        assert_eq!(headline.edge.as_deref(), Some("main"));
    }

    #[test]
    fn cells_and_markup_draw_headline() {
        let headline = Headline::new(Mark::Done, "release", "ready")
            .fact("4 checks")
            .edge("v0.2.0");
        let lines = headline.cells(&Cells::unicode(80));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].text().contains("release"));
        assert!(lines[0].text().contains("ready"));
        assert!(lines[0].text().contains("v0.2.0"));
        assert!(headline.markup(&Markup::forge()).starts_with("# ✓ release"));
    }
}
