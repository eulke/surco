//! Compiler-style diagnostic problems, source locations, and command refusals.

use surco_tokens::{Fill, Space, Tone, TypeRole};

use crate::boxes::{Boxes, Element, GroupRole};
use crate::cells::Cells;
use crate::code::{Language, highlighted, painted};
use crate::components::checklist::{Fix, hangers_cells};
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::width::INDENT;
use crate::words;

/// How grave a problem is: an error stops what was asked, a warning is worth
/// hearing, and info records an advisory note with no alert mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Severity::Error => words::ERROR,
            Severity::Warning => words::WARNING,
            Severity::Info => words::INFO,
        }
    }

    #[must_use]
    pub const fn tone(self) -> Tone {
        match self {
            Severity::Error => Tone::Failed,
            Severity::Warning => Tone::Caution,
            Severity::Info => Tone::Muted,
        }
    }
}

/// One diagnostic problem with optional rule tag, source [`Place`], impact (`so`),
/// remediation ([`Fix`]), and help hints.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Problem {
    pub severity: Severity,
    pub code: Option<String>,
    pub said: String,
    pub at: Option<Place>,
    pub so: Option<String>,
    pub fix: Option<Fix>,
    pub help: Vec<String>,
}

impl Problem {
    #[must_use]
    pub fn new(severity: Severity, said: impl Into<String>) -> Self {
        Self {
            severity,
            code: None,
            said: said.into(),
            at: None,
            so: None,
            fix: None,
            help: Vec::new(),
        }
    }

    #[must_use]
    pub fn tagged(severity: Severity, code: impl Into<String>, said: impl Into<String>) -> Self {
        Self::new(severity, said).code(code)
    }

    #[must_use]
    pub fn error(said: impl Into<String>, at: Option<Place>) -> Self {
        Self {
            severity: Severity::Error,
            code: None,
            said: said.into(),
            at,
            so: None,
            fix: None,
            help: Vec::new(),
        }
    }

    #[must_use]
    pub fn warning(said: impl Into<String>) -> Self {
        Self::new(Severity::Warning, said)
    }

    #[must_use]
    pub fn info(said: impl Into<String>) -> Self {
        Self::new(Severity::Info, said)
    }

    #[must_use]
    pub fn code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    #[must_use]
    pub fn at(mut self, place: Place) -> Self {
        self.at = Some(place);
        self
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
    pub fn fix_said(mut self, said: impl Into<String>) -> Self {
        self.fix = Some(Fix::said(said));
        self
    }

    #[must_use]
    pub fn help(mut self, help: impl IntoIterator<Item = String>) -> Self {
        self.help.extend(help);
        self
    }

    #[must_use]
    pub fn help_item(mut self, item: impl Into<String>) -> Self {
        self.help.push(item.into());
        self
    }

    #[must_use]
    pub fn washed(mut self) -> Self {
        if let Some(place) = &mut self.at {
            place.wash = true;
        }
        self
    }
}

/// Source location of a problem: 1-based line and column, optional quoted line,
/// fault span length, optional inline annotation, and optional snippet wash flag.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub path: String,
    pub line: usize,
    pub col: usize,
    pub source: Option<String>,
    pub len: usize,
    pub marked: Option<(usize, usize)>,
    pub note: Option<String>,
    pub wash: bool,
}

impl Place {
    #[must_use]
    pub fn new(path: impl Into<String>, line: usize, col: usize) -> Self {
        Self {
            path: path.into(),
            line,
            col,
            source: None,
            len: 1,
            marked: None,
            note: None,
            wash: false,
        }
    }

    #[must_use]
    pub fn with_source(mut self, source: impl Into<String>, len: usize) -> Self {
        self.source = Some(source.into());
        self.len = len;
        self
    }

    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    #[must_use]
    pub fn washed(mut self) -> Self {
        self.wash = true;
        self
    }

    #[must_use]
    pub fn named(&self) -> String {
        format!("{}:{}:{}", self.path, self.line, self.col)
    }

    #[must_use]
    pub fn pad(&self) -> String {
        " ".repeat(crate::width::cell_width(&self.line.to_string()))
    }

    #[must_use]
    pub fn fault(&self) -> Option<(String, String, usize)> {
        let source = self.source.as_ref()?.replace('\t', "    ");
        let (at, len) = self
            .marked
            .unwrap_or((self.col.saturating_sub(1), self.len));
        let before: String = source.chars().take(at).collect();
        let rest = source
            .chars()
            .count()
            .saturating_sub(before.chars().count());
        let len = len.clamp(1, rest.max(1));
        Some((source, before, len))
    }
}

impl Piece for Problem {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let tone = self.severity.tone();
        let word = self.severity.word();
        let code = self.code.as_deref().filter(|c| !c.is_empty());
        let prefix_w = match code {
            Some(c) => to.measure(INDENT) + to.measure(word) + 2 + to.measure(c) + 2,
            None => to.measure(INDENT) + to.measure(word) + 2,
        };
        let clamped_under = prefix_w.min(to.width.cells() / 2);
        let under = " ".repeat(clamped_under);
        let room = to.width.cells().saturating_sub(clamped_under);

        let mut lines: Vec<Line> = to
            .wrap_unbroken(&self.said, room)
            .into_iter()
            .enumerate()
            .map(|(at, part)| match at {
                0 => {
                    let head = Line::new().plain(INDENT).push(tone, word).plain("  ");
                    let head = match code {
                        Some(c) => head.push(Tone::Strong, to.text(c).into_owned()).plain("  "),
                        None => head,
                    };
                    head.plain(part)
                }
                _ => Line::new().plain(under.as_str()).plain(part),
            })
            .collect();

        if let Some(place) = &self.at {
            lines.extend(place_lines(place, tone, to));
        }

        let label_at = match &self.at {
            Some(place) => to.measure(INDENT) + to.measure(&place.pad()) + 1,
            None => to.measure(INDENT) * 2,
        };
        let text_at = label_at + to.measure(words::HELP_COLON) + 1;
        if self.so.is_some() || self.fix.is_some() {
            lines.extend(hangers_cells(
                (self.so.as_deref(), self.fix.as_ref()),
                label_at,
                text_at,
                false,
                to,
            ));
        }
        lines.extend(helped_cells(self, to));
        lines
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let mut out = format!("**{}**", self.severity.word());
        if let Some(code_tag) = self.code.as_deref().filter(|c| !c.trim().is_empty()) {
            out.push_str(&format!(" {}", markup::code_span(code_tag.trim())));
        }
        if !self.said.trim().is_empty() {
            out.push_str(&format!(" {}", markup::plain_text(&self.said)));
        }
        if let Some(place) = &self.at {
            out.push_str(&format!(
                "  \n{} {}",
                words::AT_WORD,
                markup::code_span(&place.named())
            ));
            if let Some((source, before, len)) = place.fault() {
                let number = place.line;
                let pad = place.pad();
                let gutter = glyphs.gutter();
                let faulted: String = source
                    .get(before.len()..)
                    .unwrap_or_default()
                    .chars()
                    .take(len)
                    .collect();
                let fault_cells = crate::width::cell_width(&faulted).max(1);
                let marks = glyphs.fault().to_string().repeat(fault_cells);
                let under = " ".repeat(crate::width::cell_width(&before));
                let note_suffix = place
                    .note
                    .as_deref()
                    .filter(|n| !n.trim().is_empty())
                    .map(|n| format!(" {}", markup::normalize_newlines(&crate::text::one_line(n))))
                    .unwrap_or_default();
                let body = markup::normalize_newlines(&format!(
                    "{number} {gutter} {source}\n{pad} {gutter} {under}{marks}{note_suffix}"
                ));
                let fence = markup::fence(&body);
                out.push_str(&format!("\n\n{fence}text\n{body}\n{fence}"));
            }
        }
        let mut hangers = Vec::new();
        if let Some(so) = &self.so {
            hangers.push(markup::item(
                &format!("- {}: ", words::SO),
                "  ",
                &markup::plain_text(so),
            ));
        }
        if let Some(fix) = &self.fix {
            let mut fix_item = markup::item(
                &format!("- {}: ", words::FIX),
                "  ",
                &markup::plain_text(&fix.said),
            );
            if !fix.paste.is_empty() {
                let paste = markup::normalize_newlines(&fix.paste.join("\n"));
                let fence = markup::fence(&paste);
                let indented = markup::item("  ", "  ", &paste);
                fix_item.push_str(&format!("\n\n  {fence}\n{indented}\n  {fence}"));
            }
            hangers.push(fix_item);
        }
        if !hangers.is_empty() {
            out.push_str(&format!("\n\n{}", hangers.join("\n")));
        }
        if !self.help.is_empty() {
            let help: Vec<String> = self
                .help
                .iter()
                .map(|entry| markup::plain_text(entry))
                .collect();
            let help = help.join(&glyphs.spaced_sep());
            out.push_str(&format!("\n\n_{}_ {help}", words::HELP_COLON));
        }
        out
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let mut head = Line::new().push(self.severity.tone(), self.severity.word());
        if let Some(code) = &self.code {
            head = head.plain(" ").push(Tone::Strong, code.as_str());
        }
        head = head.plain(" ").plain(self.said.as_str());
        let mut children = vec![Element::Text {
            lines: vec![head],
            role: TypeRole::Body,
            wrap: true,
        }];
        if let Some(place) = &self.at {
            children.push(Element::Text {
                lines: vec![Line::new().push(Tone::Muted, place.named())],
                role: TypeRole::Code,
                wrap: false,
            });
        }
        if !self.help.is_empty() {
            children.push(Element::Text {
                lines: vec![
                    Line::new()
                        .push(Tone::Strong, format!("{} ", words::HELP_COLON))
                        .plain(self.help.join(" · ")),
                ],
                role: TypeRole::Caption,
                wrap: true,
            });
        }
        Element::Group {
            role: match self.severity {
                Severity::Error => GroupRole::Alert,
                Severity::Warning => GroupRole::Status,
                Severity::Info => GroupRole::Note,
            },
            label: String::new(),
            child: Box::new(Element::column(Space::Xs, children)),
        }
    }
}

fn helped_cells(problem: &Problem, to: &Cells) -> Vec<Line> {
    if problem.help.is_empty() {
        return Vec::new();
    }
    let lead = match &problem.at {
        Some(place) => format!("{INDENT}{} ", place.pad()),
        None => format!("{INDENT}{INDENT}"),
    };
    let under = format!("{lead}{}", " ".repeat(to.measure(words::HELP_COLON) + 1));
    let room = to.width.cells().saturating_sub(to.measure(&under));
    let items: Vec<&str> = problem.help.iter().map(String::as_str).collect();
    to.packed(&items, to.glyphs.sep(), room)
        .into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => Line::new()
                .plain(lead.as_str())
                .push(Tone::Strong, words::HELP_COLON)
                .plain(" ")
                .plain(part),
            _ => Line::new().plain(under.as_str()).plain(part),
        })
        .collect()
}

fn place_lines(place: &Place, tone: Tone, to: &Cells) -> Vec<Line> {
    let number = place.line.to_string();
    let pad = place.pad();
    let gutter = format!(" {} ", to.glyphs.gutter());
    let mut lines = vec![
        Line::new()
            .plain(INDENT)
            .plain(pad.as_str())
            .push(Tone::Muted, to.glyphs.points_at())
            .plain(" ")
            .plain(to.text(&place.named()).into_owned()),
    ];
    let Some((source, before, len)) = place.fault() else {
        return lines;
    };
    let source_text = to.text(&source);
    let before_text = to.text(&before);
    let marks = to.glyphs.fault().to_string().repeat(len);
    let indent = " ".repeat(to.measure(&before_text));

    let mut fault_line = Line::new()
        .plain(INDENT)
        .plain(pad.as_str())
        .push(Tone::Muted, gutter.as_str())
        .plain(indent)
        .push(tone, marks);
    if let Some(note) = place.note.as_deref().filter(|n| !n.trim().is_empty()) {
        fault_line = fault_line
            .plain(" ")
            .push(Tone::Muted, to.text(note).into_owned());
    }

    let snippet = [
        Line::new()
            .plain(INDENT)
            .plain(pad.as_str())
            .push(Tone::Muted, gutter.trim_end()),
        Line::new()
            .plain(INDENT)
            .push(Tone::Muted, number)
            .push(Tone::Muted, gutter.as_str())
            .then(painted(
                &source_text,
                0..source_text.len(),
                &highlighted(&source_text, Language::of(&place.path)),
            )),
        fault_line,
    ];
    if place.wash {
        lines.extend(snippet.into_iter().map(|l| {
            l.filled(Fill::Code)
                .fill_tone(Tone::Added, Fill::Added)
                .fill_tone(Tone::Removed, Fill::Removed)
        }));
    } else {
        lines.extend(snippet);
    }
    lines
}

/// What a command refused to do, paired with optional context on where it looked.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Refusal {
    pub said: String,
    pub detail: Option<String>,
}

impl Refusal {
    #[must_use]
    pub fn new(said: impl Into<String>) -> Self {
        Self {
            said: said.into(),
            detail: None,
        }
    }

    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

impl Piece for Refusal {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let mut written = self.said.lines();
        let first = written.next().unwrap_or_default();
        let room = to
            .width
            .cells()
            .saturating_sub(to.measure(words::ERROR_COLON) + 1);
        let mut lines: Vec<Line> = to
            .wrap_unbroken(first, room)
            .into_iter()
            .enumerate()
            .map(|(at, part)| match at {
                0 => Line::new()
                    .push(Tone::Failed, words::ERROR_COLON)
                    .plain(" ")
                    .plain(part),
                _ => Line::new().plain(INDENT).plain(part),
            })
            .collect();
        lines.extend(written.map(|line| Line::new().plain(to.text(line).into_owned())));
        if let Some(detail) = &self.detail {
            lines.push(
                Line::new()
                    .plain(INDENT)
                    .push(Tone::Muted, to.text(detail).into_owned()),
            );
        }
        lines
    }

    fn markup(&self, _to: &Markup) -> String {
        let normalized = markup::normalize_newlines(&self.said);
        let said = format!(
            "**{}** {}",
            words::ERROR_COLON,
            normalized
                .split('\n')
                .map(markup::plain_text)
                .collect::<Vec<_>>()
                .join("  \n")
        );
        match &self.detail {
            Some(detail) => format!("{said}  \n_{}_", markup::plain_text(detail)),
            None => said,
        }
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let mut children = vec![Element::Text {
            lines: vec![
                Line::new()
                    .push(Tone::Failed, format!("{} ", words::ERROR_COLON))
                    .plain(self.said.as_str()),
            ],
            role: TypeRole::Body,
            wrap: true,
        }];
        if let Some(detail) = &self.detail {
            children.push(Element::Text {
                lines: vec![Line::new().push(Tone::Muted, detail.as_str())],
                role: TypeRole::Caption,
                wrap: true,
            });
        }
        Element::Group {
            role: GroupRole::Alert,
            label: String::new(),
            child: Box::new(Element::column(Space::Xs, children)),
        }
    }
}
