//! Document-level structural and prose pieces: `Title`, `Heading`, `Section`,
//! `Fold`, `Prose`, `Note`, `Marked`, `Lines`, `Rows`.

use surco_tokens::{Space, Tone, TypeRole};

use crate::boxes::{Boxes, Element, GroupRole};
use crate::cells::Cells;
use crate::doc::Doc;
use crate::glyphs::Mark;
use crate::line::Line;
use crate::markup::{self, Folds, Leaves, Markup};
use crate::piece::{LaysRegion, Paned, Piece, Stands, Within, window_rows};
use crate::width::INDENT;

/// What a whole document is, before anything it says: its name and the facts
/// stated beside it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Title {
    pub name: Line,
    pub facts: Vec<String>,
}

impl Title {
    #[must_use]
    pub fn named(name: Line) -> Self {
        Self {
            name,
            facts: Vec::new(),
        }
    }

    #[must_use]
    pub fn fact(mut self, fact: impl Into<String>) -> Self {
        self.facts.push(fact.into());
        self
    }

    #[must_use]
    pub fn facts(mut self, facts: impl IntoIterator<Item = String>) -> Self {
        self.facts.extend(facts);
        self
    }
}

impl Piece for Title {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let width = to.width.cells();
        let name = to.normalize(self.name.clone());
        if self.facts.is_empty() {
            return name.wrap(width);
        }
        let lead = to.measure(&name.text()) + to.measure(": ");
        let facts: Vec<&str> = self.facts.iter().map(String::as_str).collect();
        let mut pieces = to
            .joined(&facts, ",", width.saturating_sub(lead))
            .into_iter();
        let first = pieces.next().unwrap_or_default();
        let hang = " ".repeat(lead);
        let mut lines = vec![name.plain(": ").plain(first)];
        lines.extend(pieces.map(|piece| Line::new().plain(hang.as_str()).plain(piece)));
        lines
    }

    fn markup(&self, to: &Markup) -> String {
        let level = if to.description { 2 } else { 1 };
        let name = markup::line(&self.name);
        let rendered = if self.facts.is_empty() {
            name
        } else {
            let facts: Vec<String> = self.facts.iter().map(|f| markup::plain_text(f)).collect();
            if name.is_empty() {
                facts.join(", ")
            } else {
                format!("{name}: {}", facts.join(", "))
            }
        };
        if rendered.trim().is_empty() {
            return String::new();
        }
        format!("{} {}", Markup::hashes_for(level), rendered.trim())
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let mut line = self.name.clone();
        if !self.facts.is_empty() {
            line = line.plain(": ").push(Tone::Muted, self.facts.join(", "));
        }
        Element::Group {
            role: GroupRole::Heading(1),
            label: self.name.text(),
            child: Box::new(Element::Text {
                lines: vec![line],
                role: TypeRole::Title1,
                wrap: true,
            }),
        }
    }
}

/// A section heading that introduces the piece directly beneath it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Heading(pub String);

impl Heading {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self(title.into())
    }
}

impl Piece for Heading {
    fn stands(&self) -> Stands {
        Stands::Heads
    }

    fn cells(&self, to: &Cells) -> Vec<Line> {
        std::iter::once(Line::new())
            .chain(
                to.wrap_unbroken(&self.0, to.width.cells())
                    .into_iter()
                    .map(|part| Line::new().push(Tone::Muted, part)),
            )
            .collect()
    }

    fn markup(&self, to: &Markup) -> String {
        if self.0.trim().is_empty() {
            String::new()
        } else {
            format!("{} {}", to.hashes(), markup::plain_text(&self.0))
        }
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Group {
            role: GroupRole::Heading(2),
            label: self.0.clone(),
            child: Box::new(Element::Text {
                lines: vec![Line::new().push(Tone::Muted, self.0.as_str())],
                role: TypeRole::Title2,
                wrap: true,
            }),
        }
    }
}

/// What leads a [`Section`]'s title: a status mark, a list ordinal, or a movable pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lead {
    Mark(Mark),
    Ordinal(usize),
    Pointer { on: bool },
}

/// A titled section containing nested pieces inside a [`Doc`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Section {
    pub lead: Option<Lead>,
    pub title: Line,
    pub body: Doc,
}

impl Section {
    #[must_use]
    pub fn new(title: Line) -> Self {
        Self {
            lead: None,
            title,
            body: Doc::new(),
        }
    }

    #[must_use]
    pub fn lead(mut self, lead: Lead) -> Self {
        self.lead = Some(lead);
        self
    }

    #[must_use]
    pub fn with<P: Piece + PartialEq>(mut self, piece: P) -> Self {
        self.body = self.body.with(piece);
        self
    }

    /// Appends `piece` under an explicit stable [`crate::PartId`] scope segment.
    #[must_use]
    pub fn with_named<P: Piece + PartialEq>(mut self, id: impl Into<String>, piece: P) -> Self {
        self.body = self.body.with_named(id, piece);
        self
    }

    #[must_use]
    pub fn with_doc(mut self, doc: Doc) -> Self {
        self.body.extend(doc);
        self
    }

    fn lead_cells(&self, to: &Cells) -> Line {
        match self.lead {
            Some(Lead::Mark(mark)) => Line::new()
                .push(mark.tone(), to.glyphs.mark(mark).to_string())
                .plain(" "),
            Some(Lead::Ordinal(at)) => Line::new().push(Tone::Strong, format!("{at}  ")),
            Some(Lead::Pointer { on: true }) => Line::new()
                .push(Tone::Strong, to.glyphs.pointer().to_string())
                .plain(" "),
            Some(Lead::Pointer { on: false }) => Line::new().plain("  "),
            None => Line::new(),
        }
    }

    fn lead_markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        match self.lead {
            Some(Lead::Mark(mark)) => format!("{} ", glyphs.mark(mark)),
            Some(Lead::Ordinal(at)) => format!("{at}  "),
            Some(Lead::Pointer { on: true }) => format!("{} ", glyphs.pointer()),
            Some(Lead::Pointer { on: false }) | None => String::new(),
        }
    }
}

impl Piece for Section {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let inner = to.inset(to.measure(INDENT));
        let lead = self.lead_cells(to);
        let hang = " ".repeat(to.measure(&lead.text()));
        let room = inner.width.cells().saturating_sub(to.measure(&hang));
        let title_norm = to.normalize(self.title.clone());
        let mut lines = vec![Line::new()];
        for (at, part) in title_norm.wrap(room).into_iter().enumerate() {
            let part = match at {
                0 => lead.clone().then(part),
                _ => part.under(&hang),
            };
            lines.push(part.under(INDENT));
        }
        let body_lines = self.body.cells_with_rhythm(&inner, true);
        for line in body_lines {
            if line.text().is_empty() {
                lines.push(line);
            } else {
                lines.push(line.under(INDENT));
            }
        }
        lines
    }

    fn markup(&self, to: &Markup) -> String {
        let title_text = markup::line(&self.title);
        let lead_text = self.lead_markup(to);
        let mut parts = Vec::new();
        let inner_ctx = if title_text.trim().is_empty() && lead_text.trim().is_empty() {
            to.following()
        } else {
            let heading_body = format!("{lead_text}{}", title_text.trim());
            parts.push(format!("{} {}", to.hashes(), heading_body.trim_end()));
            to.under_heading()
        };
        let body = self.body.markup(&inner_ctx);
        if !body.trim().is_empty() {
            parts.push(body);
        }
        parts.join("\n\n")
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let mut children = Vec::new();
        if !self.title.text().trim().is_empty() {
            children.push(Element::Group {
                role: GroupRole::Heading(3),
                label: self.title.text(),
                child: Box::new(Element::Text {
                    lines: vec![self.title.clone()],
                    role: TypeRole::Title3,
                    wrap: true,
                }),
            });
        }
        if !self.body.is_empty() {
            children.push(self.body.boxes(&to.within("body")));
        }
        Element::Group {
            role: GroupRole::Region,
            label: self.title.text(),
            child: Box::new(Element::column(Space::Sm, children)),
        }
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        self.body.region_layer().map(|(_, layer)| layer)
    }
}

/// A collapsible section that graphical/Markdown surfaces fold under its title.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fold(pub Section);

impl Fold {
    #[must_use]
    pub fn new(section: Section) -> Self {
        Self(section)
    }
}

impl Piece for Fold {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        self.0.cells(to)
    }

    fn markup(&self, to: &Markup) -> String {
        if to.code == Leaves::NoFolds {
            return format!("{}{}", self.0.lead_markup(to), markup::line(&self.0.title));
        }
        let inside = to.under_heading().in_fold();
        let body = self.0.body.markup(&inside);
        if body.trim().is_empty() {
            return format!("{}{}", self.0.lead_markup(to), markup::line(&self.0.title));
        }
        match to.folds {
            Folds::Details => {
                let summary = format!(
                    "{}{}",
                    self.0.lead_markup(to),
                    html_line(&self.0.title).trim()
                );
                format!("<details>\n\n<summary>{summary}</summary>\n\n{body}\n\n</details>")
            }
            Folds::Titled => {
                let title = format!("{}{}", self.0.lead_markup(to), markup::line(&self.0.title));
                format!("**{}**\n\n{body}", title.trim())
            }
        }
    }

    fn boxes(&self, to: &Boxes) -> Element {
        Element::Fold {
            part: to.part("fold"),
            summary: self.0.title.text(),
            open: false,
            body: Box::new(self.0.body.boxes(&to.within("body"))),
        }
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        self.0.lays_region()
    }
}

fn html_line(title: &Line) -> String {
    title
        .spans()
        .iter()
        .map(|span| match span.tone {
            Tone::Strong => format!("<b>{}</b>", code_pairs(&escape_html(&span.text))),
            Tone::Command => format!("<code>{}</code>", escape_html(&span.text)),
            _ => code_pairs(&escape_html(&span.text)),
        })
        .collect()
}

fn escape_html(text: &str) -> String {
    markup::normalize_newlines(text)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn code_pairs(text: &str) -> String {
    let mut parts = text.split('`');
    let mut out = parts.next().unwrap_or_default().to_string();
    while let Some(code) = parts.next() {
        match parts.next() {
            Some(after) => out.push_str(&format!("<code>{code}</code>{after}")),
            None => out.push_str(&format!("`{code}")),
        }
    }
    out
}

/// A paragraph of prose wrapped to the surface width.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Prose(pub String);

impl Prose {
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl Piece for Prose {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let room = to.width.cells().saturating_sub(to.measure(INDENT));
        to.wrap_unbroken(&self.0, room)
            .into_iter()
            .map(|part| Line::new().plain(INDENT).push(Tone::Plain, part))
            .collect()
    }

    fn markup(&self, _to: &Markup) -> String {
        markup::plain_text(&self.0)
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Text {
            lines: vec![Line::new().plain(self.0.as_str())],
            role: TypeRole::Body,
            wrap: true,
        }
    }
}

/// A secondary remark set in a muted or parenthetical style.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Note(pub String);

impl Note {
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl Piece for Note {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let room = to.width.cells().saturating_sub(to.measure(INDENT));
        to.wrap_unbroken(&self.0, room)
            .into_iter()
            .map(|part| Line::new().plain(INDENT).push(Tone::Muted, part))
            .collect()
    }

    fn markup(&self, _to: &Markup) -> String {
        if self.0.trim().is_empty() {
            String::new()
        } else {
            format!("_{}_", markup::plain_text(&self.0))
        }
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Text {
            lines: vec![Line::new().push(Tone::Muted, self.0.as_str())],
            role: TypeRole::Caption,
            wrap: true,
        }
    }
}

/// A list of items sharing a single leading [`Mark`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Marked {
    pub mark: Mark,
    pub items: Vec<String>,
}

impl Marked {
    #[must_use]
    pub fn new(mark: Mark, items: impl IntoIterator<Item = String>) -> Self {
        Self {
            mark,
            items: items.into_iter().collect(),
        }
    }

    #[must_use]
    pub fn item(mut self, item: impl Into<String>) -> Self {
        self.items.push(item.into());
        self
    }
}

impl Piece for Marked {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let glyph = to.glyphs.mark(self.mark).to_string();
        let under = format!("{INDENT}{}", " ".repeat(to.measure(&glyph) + 1));
        let room = to.width.cells().saturating_sub(to.measure(&under));
        let mut lines = Vec::new();
        for item in &self.items {
            for (at, part) in to.wrap_unbroken(item, room).into_iter().enumerate() {
                lines.push(match at {
                    0 => Line::new()
                        .plain(INDENT)
                        .push(self.mark.tone(), glyph.as_str())
                        .plain(" ")
                        .plain(part),
                    _ => Line::new().plain(under.as_str()).plain(part),
                });
            }
        }
        lines
    }

    fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        if self.mark == Mark::Caution && !to.folded && !self.items.is_empty() {
            return std::iter::once("> [!CAUTION]".to_string())
                .chain(
                    self.items
                        .iter()
                        .map(|entry| markup::item("> - ", ">   ", &markup::plain_text(entry))),
                )
                .collect::<Vec<_>>()
                .join("\n");
        }
        let first = format!("- {} ", glyphs.mark(self.mark));
        self.items
            .iter()
            .map(|entry| markup::item(&first, "  ", &markup::plain_text(entry)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        let children = self
            .items
            .iter()
            .map(|item| Element::Status {
                mark: self.mark,
                label: item.clone(),
            })
            .collect();
        Element::Group {
            role: if self.mark == Mark::Caution {
                GroupRole::Alert
            } else {
                GroupRole::List
            },
            label: String::new(),
            child: Box::new(Element::column(Space::Xs, children)),
        }
    }
}

/// Pre-composed styled lines drawn verbatim.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Lines(pub Vec<Line>);

impl Lines {
    #[must_use]
    pub fn new(lines: Vec<Line>) -> Self {
        Self(lines)
    }
}

impl Piece for Lines {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        self.0.iter().map(|l| to.normalize(l.clone())).collect()
    }

    fn markup(&self, _to: &Markup) -> String {
        markup::rows(&self.0)
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Text {
            lines: self.0.clone(),
            role: TypeRole::Body,
            wrap: false,
        }
    }
}

/// Selectable / cut-to-row styled lines (e.g. a navigable list of rows).
/// Implements [`LaysRegion`] to keep a pointed row in sight inside bounded panes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Rows {
    pub rows: Vec<Line>,
    /// Optional index of the currently pointed/selected row.
    pub pointer: Option<usize>,
    /// Optional stable part-id keys parallel to `rows` for graphical `Element::List` picking.
    pub keys: Vec<String>,
}

impl Rows {
    #[must_use]
    pub fn new(rows: Vec<Line>) -> Self {
        Self {
            rows,
            pointer: None,
            keys: Vec::new(),
        }
    }

    #[must_use]
    pub fn pointing(mut self, index: Option<usize>) -> Self {
        self.pointer = index;
        self
    }

    #[must_use]
    pub fn with_keys(mut self, keys: Vec<String>) -> Self {
        self.keys = keys;
        self
    }

    fn detected_pointer(&self, glyphs: crate::glyphs::Glyphs) -> Option<usize> {
        if self.pointer.is_some() {
            return self.pointer;
        }
        let ptr_u = crate::glyphs::Glyphs::Unicode.pointer();
        let ptr_a = crate::glyphs::Glyphs::Ascii.pointer();
        let ptr_g = glyphs.pointer();
        self.rows.iter().position(|line| {
            let trimmed = line.text();
            let first = trimmed.trim_start().chars().next();
            first == Some(ptr_g) || first == Some(ptr_u) || first == Some(ptr_a)
        })
    }
}

impl Piece for Rows {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        self.rows.iter().map(|row| to.cut(row)).collect()
    }

    fn markup(&self, _to: &Markup) -> String {
        markup::rows(&self.rows)
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let items = self
            .rows
            .iter()
            .enumerate()
            .map(|(idx, row)| {
                let key = self
                    .keys
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| format!("row-{idx}"));
                Element::Pick {
                    part: to.part(&key),
                    label: row.text(),
                    selected: self.pointer == Some(idx),
                    content: Box::new(Element::Text {
                        lines: vec![row.clone()],
                        role: TypeRole::Body,
                        wrap: false,
                    }),
                }
            })
            .collect();
        Element::List {
            part: to.part("rows"),
            label: String::new(),
            sight: crate::components::scroll::Sight::FollowingPointer.to_box_sight(self.pointer),
            items,
        }
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        Some(self)
    }
}

impl LaysRegion for Rows {
    fn lay(&self, to: &Cells, within: &Within<'_>) -> Paned {
        let above_lines = if within.above.is_empty() {
            Vec::new()
        } else {
            within.above.cells_with_rhythm(to, within.close)
        };
        let under_lines = if within.under.is_empty() {
            Vec::new()
        } else {
            within.under.cells_with_rhythm(to, within.close)
        };
        let sep_above = usize::from(!above_lines.is_empty() && !within.close);
        let sep_under = usize::from(!under_lines.is_empty() && !within.close);
        let overhead = above_lines.len() + sep_above + under_lines.len() + sep_under;
        let budget = within.rows.saturating_sub(overhead);
        let ptr = self.detected_pointer(to.glyphs);
        let mut paned = window_rows(to, &self.rows, budget, within.sight, ptr);

        let mut lines = Vec::with_capacity(within.rows);
        lines.extend(above_lines);
        if sep_above > 0 && !paned.lines.is_empty() {
            lines.push(Line::new());
        }
        let caret_offset = lines.len();
        lines.extend(paned.lines);
        if sep_under > 0 && !under_lines.is_empty() {
            lines.push(Line::new());
        }
        lines.extend(under_lines);
        paned.caret = paned.caret.map(|(r, c)| (r + caret_offset, c));
        paned.lines = lines;
        paned
    }
}
