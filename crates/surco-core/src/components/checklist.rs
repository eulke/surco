//! Verification checklists: check outcomes, folded summary rows, and structured fixes.

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{Align, Axis, Boxes, Element, GroupRole};
use crate::cells::Cells;
use crate::components::document::{Heading, Prose};
use crate::components::said::Said;
use crate::doc::Doc;
use crate::glyphs::Mark;
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::width::INDENT;
use crate::words;

/// Outcome of a single [`Check`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Found {
    /// The check holds.
    Holds,
    /// Worth attention; does not block.
    Caution,
    /// Blocks completion or readiness.
    Problem,
    /// Nothing to check in this configuration.
    NotApplicable,
}

impl Found {
    #[must_use]
    pub const fn mark(self) -> Mark {
        match self {
            Found::Holds => Mark::Done,
            Found::Caution => Mark::Caution,
            Found::Problem => Mark::Failed,
            Found::NotApplicable => Mark::Absent,
        }
    }
}

/// How to resolve a finding or concern: an explanation and optional lines to paste.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fix {
    pub said: String,
    pub paste: Vec<String>,
}

impl Fix {
    #[must_use]
    pub fn said(said: impl Into<String>) -> Self {
        Self {
            said: said.into(),
            paste: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_paste(mut self, paste: impl IntoIterator<Item = String>) -> Self {
        self.paste = paste.into_iter().collect();
        self
    }

    /// Renders this fix as a standalone [`Doc`].
    #[must_use]
    pub fn doc(&self) -> Doc {
        if self.paste.is_empty() {
            Doc::new().with(Prose(self.said.clone()))
        } else {
            Doc::new()
                .with(Heading::new(self.said.clone()))
                .with(Said(self.paste.clone()))
        }
    }
}

/// One check entry in a [`Checklist`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Check {
    pub found: Found,
    pub subject: String,
    pub said: String,
    pub so: Option<String>,
    pub fix: Option<Fix>,
    pub brief: Option<String>,
    pub details: Vec<String>,
}

impl Check {
    #[must_use]
    pub fn new(found: Found, subject: impl Into<String>, said: impl Into<String>) -> Self {
        Self {
            found,
            subject: subject.into(),
            said: said.into(),
            so: None,
            fix: None,
            brief: None,
            details: Vec::new(),
        }
    }

    #[must_use]
    pub const fn holds(&self) -> bool {
        !matches!(self.found, Found::Problem)
    }

    #[must_use]
    pub fn so(mut self, so: impl Into<String>) -> Self {
        self.so = Some(so.into());
        self
    }

    #[must_use]
    pub fn fix(mut self, fix: Fix) -> Self {
        self.fix = Some(fix);
        self
    }

    #[must_use]
    pub fn brief(mut self, brief: impl Into<String>) -> Self {
        self.brief = Some(brief.into());
        self
    }

    #[must_use]
    pub fn details(mut self, details: Vec<String>) -> Self {
        self.details = details;
        self
    }
}

/// Summary row produced when holding checks in a [`Checklist`] fold together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistFold<'a> {
    pub subject: String,
    pub names: Vec<&'a str>,
}

/// Ordered verification checks with optional column alignment and folding.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Checklist {
    pub checks: Vec<Check>,
    pub aligned: Vec<String>,
    pub folded: Option<String>,
    pub pointed: Option<String>,
    pub close_under_its_fold: bool,
    pub on_their_rows: bool,
}

impl Checklist {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn aligned(subjects: Vec<String>) -> Self {
        Self {
            aligned: subjects,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn pointing_at(mut self, subject: impl Into<String>) -> Self {
        self.pointed = Some(subject.into());
        self
    }

    #[must_use]
    pub fn points_at(&self, check: &Check) -> bool {
        self.pointed.as_deref() == Some(check.subject.as_str())
    }

    #[must_use]
    pub fn folded(mut self, word: impl Into<String>) -> Self {
        self.folded = Some(word.into());
        self
    }

    #[must_use]
    pub fn close_under_its_fold(mut self) -> Self {
        self.close_under_its_fold = true;
        self
    }

    #[must_use]
    pub fn on_their_rows(mut self) -> Self {
        self.on_their_rows = true;
        self
    }

    #[must_use]
    pub fn folds(&self) -> bool {
        self.folded.is_some() && self.checks.iter().any(|check| check.found == Found::Holds)
    }

    #[must_use]
    pub fn fold(&self) -> Option<ChecklistFold<'_>> {
        let word = self.folded.as_deref().filter(|_| self.folds())?;
        let names: Vec<&str> = self
            .checks
            .iter()
            .filter(|check| check.found == Found::Holds)
            .map(|check| check.brief.as_deref().unwrap_or(&check.subject))
            .collect();
        Some(ChecklistFold {
            subject: format!("{} {word}", names.len()),
            names,
        })
    }

    pub fn unfolded(&self) -> impl Iterator<Item = &Check> {
        let folds = self.folds();
        self.checks
            .iter()
            .filter(move |check| !folds || check.found != Found::Holds)
    }

    pub fn push(&mut self, found: Found, subject: impl Into<String>, said: impl Into<String>) {
        self.checks.push(Check::new(found, subject, said));
    }

    pub fn push_check(&mut self, check: Check) {
        self.checks.push(check);
    }

    pub fn extend(&mut self, checks: impl IntoIterator<Item = Check>) {
        self.checks.extend(checks);
    }

    pub fn checks(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter()
    }

    #[must_use]
    pub fn count(&self, found: Found) -> usize {
        self.checks
            .iter()
            .filter(|check| check.found == found)
            .count()
    }

    #[must_use]
    pub fn all_hold(&self) -> bool {
        self.checks.iter().all(Check::holds)
    }
}

struct Layout {
    column: usize,
    under: String,
    room: usize,
}

impl Piece for Checklist {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let fold = self.fold();
        let rest: Vec<&Check> = self.unfolded().collect();
        let subjects = fold.iter().map(|f| f.subject.as_str());
        let layout = compute_layout(self, subjects, &rest, to);
        let mut out = Vec::new();
        if let Some(fold) = &fold {
            let mark = Found::Holds.mark();
            let subj = to.text(&fold.subject);
            let head = Line::new()
                .plain(INDENT)
                .push(mark.tone(), to.glyphs.mark(mark).to_string())
                .plain(" ")
                .push(Tone::Strong, subj.as_ref());
            let room = if self.on_their_rows {
                usize::MAX
            } else {
                layout.room
            };
            let names = to.packed(&fold.names, to.glyphs.sep(), room);
            out.extend(beside(head, &subj, names, &layout, to));
            if !rest.is_empty() && !self.close_under_its_fold {
                out.push(Line::new());
            }
        }
        for check in rest {
            out.extend(draw_check_row(
                check,
                self.points_at(check),
                &layout,
                self.on_their_rows,
                to,
            ));
        }
        if self.on_their_rows {
            out.into_iter().map(|line| to.cut(&line)).collect()
        } else {
            out
        }
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let sep = glyphs.spaced_sep();
        let fold = self.fold().map(|fold| {
            let names: Vec<String> = fold
                .names
                .iter()
                .map(|name| markup::plain_text(name))
                .collect();
            let head = format!(
                "- {} **{}** ",
                glyphs.mark(Found::Holds.mark()),
                markup::plain_text(&crate::text::one_line(&fold.subject))
            );
            markup::item(&head, "  ", &names.join(&sep))
        });
        fold.into_iter()
            .chain(
                self.unfolded()
                    .map(|check| check_item_markup(check, self.points_at(check), to)),
            )
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let mut children = Vec::new();
        if let Some(fold) = self.fold() {
            children.push(Element::Stack {
                axis: Axis::Horizontal,
                gap: Space::Sm,
                align: Align::Center,
                wrap: true,
                children: vec![
                    Element::Status {
                        mark: Found::Holds.mark(),
                        label: fold.subject,
                    },
                    Element::Text {
                        lines: vec![Line::new().push(Tone::Muted, fold.names.join(" · "))],
                        role: TypeRole::Body,
                        wrap: true,
                    },
                ],
            });
        }
        for check in self.unfolded() {
            let mut item_children = vec![Element::Stack {
                axis: Axis::Horizontal,
                gap: Space::Sm,
                align: Align::Center,
                wrap: true,
                children: vec![
                    Element::Status {
                        mark: check.found.mark(),
                        label: check.subject.clone(),
                    },
                    Element::Text {
                        lines: vec![Line::new().plain(check.said.as_str())],
                        role: TypeRole::Body,
                        wrap: true,
                    },
                ],
            }];
            if let Some(so) = &check.so {
                item_children.push(Element::Text {
                    lines: vec![
                        Line::new()
                            .push(Tone::Muted, format!("{} ", words::SO))
                            .plain(so.as_str()),
                    ],
                    role: TypeRole::Caption,
                    wrap: true,
                });
            }
            if let Some(fix) = &check.fix {
                item_children.push(Element::Text {
                    lines: vec![
                        Line::new()
                            .push(Tone::Muted, format!("{} ", words::FIX))
                            .plain(fix.said.as_str()),
                    ],
                    role: TypeRole::Caption,
                    wrap: true,
                });
            }
            children.push(Element::Group {
                role: GroupRole::Item,
                label: check.subject.clone(),
                child: Box::new(Element::column(Space::Xs, item_children)),
            });
        }
        Element::Group {
            role: GroupRole::List,
            label: String::new(),
            child: Box::new(Element::column(Space::Sm, children)),
        }
    }
}

fn compute_layout<'a>(
    checklist: &Checklist,
    fold: impl Iterator<Item = &'a str>,
    rows: &[&'a Check],
    to: &Cells,
) -> Layout {
    let lead = to.measure(INDENT) + 2;
    let half = to.width.cells() / 2;
    let labels = rows.iter().flat_map(|check| {
        [
            Some(check.subject.as_str()),
            check.so.as_ref().map(|_| words::SO),
            check.fix.as_ref().map(|_| words::FIX),
        ]
    });
    let column = fold
        .chain(labels.flatten())
        .map(|s| to.measure(s))
        .chain(checklist.aligned.iter().map(|s| to.measure(s)))
        .filter(|width| *width <= half)
        .max()
        .unwrap_or(0);
    let under = " ".repeat(lead + column + 2);
    let room = to.width.cells().saturating_sub(to.measure(&under));
    Layout {
        column,
        under,
        room,
    }
}

fn draw_check_row(
    check: &Check,
    pointed: bool,
    layout: &Layout,
    on_their_rows: bool,
    to: &Cells,
) -> Vec<Line> {
    let mark = check.found.mark();
    let margin = Line::read_along(pointed, to.glyphs);
    let subj = to.text(&check.subject);
    let head = margin
        .push(mark.tone(), to.glyphs.mark(mark).to_string())
        .plain(" ")
        .push(Tone::Strong, subj.as_ref());
    let said = if on_their_rows {
        vec![to.text(&check.said).into_owned()]
    } else {
        to.wrap_text(&check.said, layout.room)
    };
    let mut lines = beside(head, &subj, said, layout, to);
    lines.extend(hangers_cells(
        (check.so.as_deref(), check.fix.as_ref()),
        to.measure(INDENT) * 2,
        to.measure(&layout.under),
        on_their_rows,
        to,
    ));
    let hang = " ".repeat(to.measure(INDENT) * 2 + 2);
    lines.extend(
        check
            .details
            .iter()
            .flat_map(|detail| detail.lines())
            .map(|detail| {
                Line::new()
                    .plain(hang.as_str())
                    .plain(to.text(detail).into_owned())
            }),
    );
    lines
}

/// Shared cells renderer for `so` / `fix` hanger rows (used by `Checklist`, `Problem`, and `Concern`).
pub(crate) fn hangers_cells(
    (so, fix): (Option<&str>, Option<&Fix>),
    label_at: usize,
    text_at: usize,
    on_their_rows: bool,
    to: &Cells,
) -> Vec<Line> {
    let column = text_at.saturating_sub(label_at + 2);
    let layout = Layout {
        column,
        under: " ".repeat(text_at),
        room: to.width.cells().saturating_sub(text_at),
    };
    let label = |word: &str| {
        Line::new()
            .plain(" ".repeat(label_at))
            .push(Tone::Muted, word)
    };
    let mut lines = Vec::new();
    let said = |text: &str| {
        if on_their_rows {
            vec![to.text(text).into_owned()]
        } else {
            to.wrap_unbroken(text, layout.room)
        }
    };
    if let Some(so) = so {
        lines.extend(beside(label(words::SO), words::SO, said(so), &layout, to));
    }
    let Some(fix) = fix else {
        return lines;
    };
    lines.extend(beside(
        label(words::FIX),
        words::FIX,
        said(&fix.said),
        &layout,
        to,
    ));
    let deep = text_at + to.measure(INDENT);
    let fits = fix
        .paste
        .iter()
        .all(|line| deep + to.measure(line) <= to.width.cells());
    let margin = " ".repeat(if fits {
        deep
    } else {
        label_at + to.measure(INDENT)
    });
    lines.extend(fix.paste.iter().map(|line| {
        Line::new()
            .plain(margin.as_str())
            .plain(to.text(line).into_owned())
    }));
    lines
}

/// Shared Markdown renderer for `so` / `fix` hanger sub-items.
pub(crate) fn hangers_markup(so: Option<&str>, fix: Option<&Fix>) -> String {
    let mut out = String::new();
    if let Some(so) = so {
        out.push('\n');
        out.push_str(&markup::item(
            &format!("  - {}: ", words::SO),
            "    ",
            &markup::plain_text(so),
        ));
    }
    if let Some(fix) = fix {
        out.push('\n');
        out.push_str(&markup::item(
            &format!("  - {}: ", words::FIX),
            "    ",
            &markup::plain_text(&fix.said),
        ));
        if !fix.paste.is_empty() {
            let paste = markup::normalize_newlines(&fix.paste.join("\n"));
            let fence = markup::fence(&paste);
            let indented = markup::item("    ", "    ", &paste);
            out.push_str(&format!("\n\n    {fence}\n{indented}\n    {fence}"));
        }
    }
    out
}

fn check_item_markup(check: &Check, pointed: bool, to: &Markup) -> String {
    let glyphs = to.glyphs();
    let subject = markup::plain_text(&crate::text::one_line(&check.subject));
    let pointer = if pointed {
        format!("{} ", glyphs.pointer())
    } else {
        String::new()
    };
    let head = format!(
        "- {pointer}{} **{subject}** ",
        glyphs.mark(check.found.mark())
    );
    let mut row = markup::item(&head, "  ", &markup::plain_text(&check.said));
    row.push_str(&hangers_markup(check.so.as_deref(), check.fix.as_ref()));
    for detail in check
        .details
        .iter()
        .flat_map(|detail| detail.split(['\n', '\r']))
    {
        if !detail.trim().is_empty() {
            row.push_str(&format!("\n  - {}", markup::plain_text(detail)));
        }
    }
    row
}

fn beside(head: Line, subject: &str, said: Vec<String>, layout: &Layout, to: &Cells) -> Vec<Line> {
    let mut said = said.into_iter();
    let mut lines = Vec::new();
    let subj_w = to.measure(subject);
    match (subj_w <= layout.column, said.next()) {
        (true, Some(first)) => {
            let gap = " ".repeat(layout.column - subj_w + 2);
            lines.push(head.plain(gap).plain(first));
        }
        (false, Some(first)) => {
            lines.push(head);
            lines.push(Line::new().plain(layout.under.as_str()).plain(first));
        }
        (_, None) => lines.push(head),
    }
    lines.extend(said.map(|part| Line::new().plain(layout.under.as_str()).plain(part)));
    lines
}
