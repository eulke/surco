//! Composition and editorial data-visualization pieces: `Columns`, `Split`,
//! `Grid`, `Panel`, `Tree`, `Divider`, `Bar`, `Sparkline`, `SummaryStrip`,
//! `Chart`, `Pill`, and `Badge`.

use surco_tokens::{Fill, Space, Tone};

use crate::bars::{fine_bar, parts as bar_parts, sparkline};
use crate::boxes::{
    Align, Axis, BarSegment, Boxes, ChartDatum, ChartKind, Element, PanelFrame, TreeBranch,
};
use crate::cells::{Cells, Width};
use crate::doc::Doc;
use crate::glyphs::{Glyphs, Mark};
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::Piece;
use crate::width::INDENT;

const COL_GAP: usize = 2;

/// Side-by-side column composition of child documents.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Columns {
    pub items: Vec<Doc>,
    pub gap: Space,
}

impl Columns {
    #[must_use]
    pub fn new(items: impl IntoIterator<Item = Doc>) -> Self {
        Self {
            items: items.into_iter().collect(),
            gap: Space::Md,
        }
    }

    #[must_use]
    pub fn gap(mut self, gap: Space) -> Self {
        self.gap = gap;
        self
    }
}

impl Piece for Columns {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        if self.items.is_empty() {
            return Vec::new();
        }
        let n = self.items.len();
        let total_w = to.width.cells();
        let total_gaps = COL_GAP * n.saturating_sub(1);
        if total_w <= total_gaps + n * 10 {
            let mut out = Vec::new();
            for (idx, doc) in self.items.iter().enumerate() {
                if idx > 0 && !out.is_empty() {
                    out.push(Line::new());
                }
                out.extend(doc.cells(to));
            }
            return out;
        }
        let col_w = (total_w - total_gaps) / n;
        let rendered: Vec<Vec<Line>> = self
            .items
            .iter()
            .map(|doc| doc.cells(&to.with_width(Width::exact(col_w))))
            .collect();
        merge_columns(&rendered, &vec![col_w; n], COL_GAP, to)
    }

    fn markup(&self, to: &Markup) -> String {
        self.items
            .iter()
            .map(|d| d.markup(&to.following()))
            .filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let children = self
            .items
            .iter()
            .enumerate()
            .map(|(i, doc)| doc.boxes(&to.within(&format!("col-{i}"))))
            .collect();
        Element::Stack {
            axis: Axis::Horizontal,
            gap: self.gap,
            align: Align::Stretch,
            wrap: true,
            children,
        }
    }
}

/// Container-responsive two-pane split with optional resizable divider.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Split {
    pub primary: Doc,
    pub secondary: Doc,
    /// Primary pane share in `(0.1..=0.9)`.
    pub share: f32,
    /// Width threshold (in `ch` / terminal columns) below which panes stack vertically.
    pub collapse_at_ch: u16,
    pub resizable: bool,
}

impl Split {
    #[must_use]
    pub fn new(primary: Doc, secondary: Doc) -> Self {
        Self {
            primary,
            secondary,
            share: 0.6,
            collapse_at_ch: 80,
            resizable: false,
        }
    }

    #[must_use]
    pub fn share(mut self, share: f32) -> Self {
        self.share = share.clamp(0.1, 0.9);
        self
    }

    #[must_use]
    pub fn collapse_at(mut self, ch: u16) -> Self {
        self.collapse_at_ch = ch;
        self
    }

    #[must_use]
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }
}

impl Piece for Split {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let total = to.width.cells();
        if total < usize::from(self.collapse_at_ch) || total < 24 {
            let mut out = self.primary.cells(to);
            let sec = self.secondary.cells(to);
            if !out.is_empty() && !sec.is_empty() {
                out.push(Line::new());
            }
            out.extend(sec);
            return out;
        }
        let body = total.saturating_sub(3);
        let left_w = ((body as f32) * self.share).round() as usize;
        let left_w = left_w.clamp(10, body.saturating_sub(10));
        let right_w = body.saturating_sub(left_w);
        let left = self.primary.cells(&to.with_width(Width::exact(left_w)));
        let right = self.secondary.cells(&to.with_width(Width::exact(right_w)));
        let rows = left.len().max(right.len());
        let sep = format!(" {} ", to.glyphs.gutter());
        let mut out = Vec::with_capacity(rows);
        for i in 0..rows {
            let l = left.get(i).cloned().unwrap_or_default();
            let r = right.get(i).cloned().unwrap_or_default();
            let l_cut = to.cut_to(&l, left_w);
            let pad = left_w.saturating_sub(to.measure(&l_cut.text()));
            out.push(
                l_cut
                    .plain(" ".repeat(pad))
                    .push(Tone::Faint, sep.as_str())
                    .then(to.cut_to(&r, right_w)),
            );
        }
        out
    }

    fn markup(&self, to: &Markup) -> String {
        [
            self.primary.markup(&to.following()),
            self.secondary.markup(&to.following()),
        ]
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
    }

    fn boxes(&self, to: &Boxes) -> Element {
        Element::Split {
            part: to.part("split"),
            primary: Box::new(self.primary.boxes(&to.within("primary"))),
            secondary: Box::new(self.secondary.boxes(&to.within("secondary"))),
            ratio_percent: (self.share * 100.0).round().clamp(1.0, 99.0) as u8,
            collapse_at_ch: self.collapse_at_ch,
            resizable: self.resizable,
        }
    }
}

/// Responsive auto-flowing multi-column grid.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Grid {
    pub items: Vec<Doc>,
    pub min_column_ch: u16,
    pub gap: Space,
}

impl Grid {
    #[must_use]
    pub fn new(min_column_ch: u16, items: impl IntoIterator<Item = Doc>) -> Self {
        Self {
            items: items.into_iter().collect(),
            min_column_ch: min_column_ch.max(8),
            gap: Space::Md,
        }
    }

    #[must_use]
    pub fn gap(mut self, gap: Space) -> Self {
        self.gap = gap;
        self
    }
}

impl Piece for Grid {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        if self.items.is_empty() {
            return Vec::new();
        }
        let total = to.width.cells();
        let min_w = usize::from(self.min_column_ch).max(8);
        let cols = ((total + COL_GAP) / (min_w + COL_GAP))
            .max(1)
            .min(self.items.len());
        if cols == 1 {
            let mut out = Vec::new();
            for (idx, item) in self.items.iter().enumerate() {
                if idx > 0 && !out.is_empty() {
                    out.push(Line::new());
                }
                out.extend(item.cells(to));
            }
            return out;
        }
        let col_w = (total.saturating_sub(COL_GAP * (cols - 1))) / cols;
        let mut out = Vec::new();
        for (row_idx, chunk) in self.items.chunks(cols).enumerate() {
            if row_idx > 0 && !out.is_empty() {
                out.push(Line::new());
            }
            let rendered: Vec<Vec<Line>> = chunk
                .iter()
                .map(|doc| doc.cells(&to.with_width(Width::exact(col_w))))
                .collect();
            out.extend(merge_columns(
                &rendered,
                &vec![col_w; chunk.len()],
                COL_GAP,
                to,
            ));
        }
        out
    }

    fn markup(&self, to: &Markup) -> String {
        self.items
            .iter()
            .map(|d| d.markup(&to.following()))
            .filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let children = self
            .items
            .iter()
            .enumerate()
            .map(|(i, doc)| doc.boxes(&to.within(&format!("cell-{i}"))))
            .collect();
        Element::Grid {
            min_column_ch: self.min_column_ch,
            gap: self.gap,
            children,
        }
    }
}

/// Framed, tinted, or accent-edged container with an optional title.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Panel {
    pub title: Option<String>,
    pub frame: PanelFrame,
    pub body: Doc,
}

impl Panel {
    #[must_use]
    pub fn new(body: Doc) -> Self {
        Self {
            title: None,
            frame: PanelFrame::Bordered,
            body,
        }
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub fn frame(mut self, frame: PanelFrame) -> Self {
        self.frame = frame;
        self
    }
}

impl Piece for Panel {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let width = to.width.cells();
        let inner_w = width.saturating_sub(4).max(1);
        let body_lines = self.body.cells(&to.with_width(Width::exact(inner_w)));
        match self.frame {
            PanelFrame::Accent(tone) => {
                let bar = format!("{} ", to.glyphs.marked_rule());
                let mut out = Vec::new();
                if let Some(title) = &self.title {
                    out.push(
                        Line::new()
                            .push(tone, bar.as_str())
                            .push(Tone::Strong, to.text(title).into_owned()),
                    );
                }
                for line in body_lines {
                    out.push(Line::new().push(tone, bar.as_str()).then(line));
                }
                out
            }
            PanelFrame::Tinted => {
                let mut out = Vec::new();
                if let Some(title) = &self.title {
                    out.push(
                        Line::new()
                            .plain(INDENT)
                            .push(Tone::Strong, to.text(title).into_owned())
                            .filled(Fill::Tint),
                    );
                }
                for line in body_lines {
                    out.push(line.under(INDENT).filled(Fill::Tint));
                }
                out
            }
            PanelFrame::Plain => {
                let mut out = Vec::new();
                if let Some(title) = &self.title {
                    out.push(
                        Line::new()
                            .plain(INDENT)
                            .push(Tone::Strong, to.text(title).into_owned()),
                    );
                }
                out.extend(body_lines.into_iter().map(|l| l.under(INDENT)));
                out
            }
            PanelFrame::Bordered => {
                let (tl, tr, bl, br, h, v) = match to.glyphs {
                    Glyphs::Unicode => ("╭", "╮", "╰", "╯", "─", "│"),
                    Glyphs::Ascii => ("+", "+", "+", "+", "-", "|"),
                };
                let inside = width.saturating_sub(2);
                let top = if let Some(title) = &self.title {
                    let t = to.text(title);
                    let t_w = to.measure(&t);
                    let rest = inside.saturating_sub(t_w + 3);
                    Line::new()
                        .push(Tone::Faint, format!("{tl}{h} "))
                        .push(Tone::Strong, t.into_owned())
                        .push(Tone::Faint, format!(" {}{tr}", h.repeat(rest)))
                } else {
                    Line::new().push(Tone::Faint, format!("{tl}{}{tr}", h.repeat(inside)))
                };
                let mut out = vec![to.cut(&top)];
                for line in body_lines {
                    let cut_line = to.cut_to(&line, inner_w);
                    let pad = inner_w.saturating_sub(to.measure(&cut_line.text()));
                    out.push(
                        Line::new()
                            .push(Tone::Faint, format!("{v} "))
                            .then(cut_line)
                            .plain(" ".repeat(pad))
                            .push(Tone::Faint, format!(" {v}")),
                    );
                }
                out.push(Line::new().push(Tone::Faint, format!("{bl}{}{br}", h.repeat(inside))));
                out
            }
        }
    }

    fn markup(&self, to: &Markup) -> String {
        let mut parts = Vec::new();
        if let Some(title) = &self.title {
            parts.push(format!("**{}**", markup::plain_text(title)));
        }
        let body = self.body.markup(&to.following());
        if !body.trim().is_empty() {
            parts.push(body);
        }
        if parts.is_empty() {
            String::new()
        } else {
            markup::item("> ", "> ", &parts.join("\n\n"))
        }
    }

    fn boxes(&self, to: &Boxes) -> Element {
        Element::Panel {
            title: self.title.clone(),
            frame: self.frame,
            padding: Space::Md,
            child: Box::new(self.body.boxes(&to.within("body"))),
        }
    }
}

/// One node in a [`Tree`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TreeNode {
    pub label: Line,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    #[must_use]
    pub fn leaf(label: Line) -> Self {
        Self {
            label,
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn branch(label: Line, children: impl IntoIterator<Item = TreeNode>) -> Self {
        Self {
            label,
            children: children.into_iter().collect(),
        }
    }

    fn to_box_branch(&self) -> TreeBranch {
        TreeBranch {
            label: self.label.clone(),
            children: self.children.iter().map(Self::to_box_branch).collect(),
        }
    }
}

/// Hierarchical tree with guide lines.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Tree {
    pub roots: Vec<TreeNode>,
}

impl Tree {
    #[must_use]
    pub fn new(roots: impl IntoIterator<Item = TreeNode>) -> Self {
        Self {
            roots: roots.into_iter().collect(),
        }
    }
}

impl Piece for Tree {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let mut out = Vec::new();
        for (idx, root) in self.roots.iter().enumerate() {
            let is_last = idx + 1 == self.roots.len();
            draw_tree_node(root, INDENT, true, is_last, to, &mut out);
        }
        out
    }

    fn markup(&self, _to: &Markup) -> String {
        let mut out = Vec::new();
        for root in &self.roots {
            tree_markup_node(root, 0, &mut out);
        }
        out.join("\n")
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Tree {
            branches: self.roots.iter().map(TreeNode::to_box_branch).collect(),
        }
    }
}

fn draw_tree_node(
    node: &TreeNode,
    prefix: &str,
    is_root: bool,
    is_last: bool,
    to: &Cells,
    out: &mut Vec<Line>,
) {
    let (tee, ell, pipe) = match to.glyphs {
        Glyphs::Unicode => ("├─ ", "└─ ", "│  "),
        Glyphs::Ascii => ("|- ", "\\- ", "|  "),
    };
    let line = if is_root {
        Line::new()
            .plain(prefix)
            .then(to.normalize(node.label.clone()))
    } else {
        let branch = if is_last { ell } else { tee };
        Line::new()
            .push(Tone::Faint, format!("{prefix}{branch}"))
            .then(to.normalize(node.label.clone()))
    };
    out.push(to.cut(&line));
    let next_prefix = if is_root {
        prefix.to_string()
    } else if is_last {
        format!("{prefix}   ")
    } else {
        format!("{prefix}{pipe}")
    };
    for (idx, child) in node.children.iter().enumerate() {
        draw_tree_node(
            child,
            &next_prefix,
            false,
            idx + 1 == node.children.len(),
            to,
            out,
        );
    }
}

fn tree_markup_node(node: &TreeNode, depth: usize, out: &mut Vec<String>) {
    let indent = "  ".repeat(depth);
    out.push(format!("{indent}- {}", markup::line(&node.label)));
    for child in &node.children {
        tree_markup_node(child, depth + 1, out);
    }
}

/// Horizontal divider rule with optional inline label.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Divider {
    pub label: Option<String>,
}

impl Divider {
    #[must_use]
    pub fn new() -> Self {
        Self { label: None }
    }

    #[must_use]
    pub fn labeled(label: impl Into<String>) -> Self {
        Self {
            label: Some(label.into()),
        }
    }
}

impl Piece for Divider {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let w = to.width.cells();
        let rule = to.glyphs.rule();
        let Some(label) = self.label.as_deref().filter(|l| !l.trim().is_empty()) else {
            return vec![Line::new().push(Tone::Faint, rule.to_string().repeat(w))];
        };
        let text = to.text(label);
        let label_w = to.measure(&text);
        let lead = 2usize.min(w);
        let tail = w.saturating_sub(lead + label_w + 2);
        vec![
            to.cut(
                &Line::new()
                    .push(Tone::Faint, format!("{} ", rule.to_string().repeat(lead)))
                    .push(Tone::Muted, text.into_owned())
                    .push(Tone::Faint, format!(" {}", rule.to_string().repeat(tail))),
            ),
        ]
    }

    fn markup(&self, _to: &Markup) -> String {
        match self.label.as_deref().filter(|l| !l.trim().is_empty()) {
            Some(label) => format!("---\n\n_{}_", markup::plain_text(label)),
            None => "---".to_string(),
        }
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Rule {
            axis: Axis::Horizontal,
            label: self.label.clone(),
        }
    }
}

/// One proportional item inside [`Bar`] or [`SummaryStrip`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cohort {
    pub label: String,
    pub count: u64,
    pub tone: Tone,
    /// Optional part segment making this cohort clickable in graphical hosts.
    pub pick: Option<String>,
}

impl Cohort {
    #[must_use]
    pub fn new(label: impl Into<String>, count: u64, tone: Tone) -> Self {
        Self {
            label: label.into(),
            count,
            tone,
            pick: None,
        }
    }

    #[must_use]
    pub fn pick(mut self, segment: impl Into<String>) -> Self {
        self.pick = Some(segment.into());
        self
    }
}

/// Simple proportional horizontal bar piece.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Bar {
    pub segments: Vec<Cohort>,
    pub gapped: bool,
}

impl Bar {
    #[must_use]
    pub fn new(segments: impl IntoIterator<Item = Cohort>) -> Self {
        Self {
            segments: segments.into_iter().collect(),
            gapped: false,
        }
    }

    #[must_use]
    pub fn gapped(mut self, gapped: bool) -> Self {
        self.gapped = gapped;
        self
    }
}

impl Piece for Bar {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let width = to.width.cells();
        if self.segments.is_empty() || width == 0 {
            return Vec::new();
        }
        let weights: Vec<f64> = self.segments.iter().map(|s| s.count as f64).collect();
        let counts = bar_parts(&weights, width);
        let fill_ch = match to.glyphs {
            Glyphs::Unicode => '█',
            Glyphs::Ascii => '#',
        };
        let mut line = Line::new();
        for (seg, cells) in self.segments.iter().zip(counts) {
            if cells > 0 {
                line = line.push(seg.tone, fill_ch.to_string().repeat(cells));
            }
        }
        vec![line]
    }

    fn markup(&self, to: &Markup) -> String {
        let sep = to.glyphs().spaced_sep();
        self.segments
            .iter()
            .map(|s| format!("{}: {}", markup::plain_text(&s.label), s.count))
            .collect::<Vec<_>>()
            .join(&sep)
    }

    fn boxes(&self, to: &Boxes) -> Element {
        Element::Bar {
            label: String::new(),
            segments: self
                .segments
                .iter()
                .map(|s| BarSegment {
                    label: s.label.clone(),
                    count: s.count,
                    tone: s.tone,
                    part: s.pick.as_deref().map(|seg| to.part(seg)),
                })
                .collect(),
        }
    }
}

/// Inline sparkline series piece.
#[derive(Debug, Clone)]
pub struct Sparkline {
    pub values: Vec<f64>,
    pub tone: Tone,
}

impl Default for Sparkline {
    fn default() -> Self {
        Self {
            values: Vec::new(),
            tone: Tone::Running,
        }
    }
}

impl PartialEq for Sparkline {
    fn eq(&self, other: &Self) -> bool {
        self.tone == other.tone
            && self.values.len() == other.values.len()
            && self
                .values
                .iter()
                .zip(&other.values)
                .all(|(a, b)| a.to_bits() == b.to_bits())
    }
}

impl Sparkline {
    #[must_use]
    pub fn new(values: impl IntoIterator<Item = f64>) -> Self {
        Self {
            values: values.into_iter().collect(),
            tone: Tone::Running,
        }
    }

    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

impl Piece for Sparkline {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        if self.values.is_empty() {
            return Vec::new();
        }
        let w = self.values.len().min(to.width.cells());
        vec![Line::new().push(self.tone, sparkline(&self.values, w, to.glyphs))]
    }

    fn markup(&self, to: &Markup) -> String {
        if self.values.is_empty() {
            return String::new();
        }
        sparkline(&self.values, self.values.len(), to.glyphs())
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Spark {
            label: String::new(),
            values: self.values.clone(),
            tone: self.tone,
        }
    }
}

/// Editorial proportional cohort strip with an explicit denominator and
/// clickable cohort segments.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct SummaryStrip {
    pub total: u64,
    pub unit: String,
    pub cohorts: Vec<Cohort>,
}

impl SummaryStrip {
    #[must_use]
    pub fn new(
        total: u64,
        unit: impl Into<String>,
        cohorts: impl IntoIterator<Item = Cohort>,
    ) -> Self {
        Self {
            total,
            unit: unit.into(),
            cohorts: cohorts.into_iter().collect(),
        }
    }
}

impl Piece for SummaryStrip {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let width = to.width.cells();
        let bar_w = width.saturating_sub(to.measure(INDENT)).min(48);
        let fill_ch = match to.glyphs {
            Glyphs::Unicode => '█',
            Glyphs::Ascii => '#',
        };
        let weights: Vec<f64> = self.cohorts.iter().map(|c| c.count as f64).collect();
        let counts = if self.cohorts.is_empty() {
            Vec::new()
        } else {
            bar_parts(&weights, bar_w)
        };
        let mut bar_line = Line::new().plain(INDENT);
        for (cohort, cells) in self.cohorts.iter().zip(counts) {
            if cells > 0 {
                bar_line = bar_line.push(cohort.tone, fill_ch.to_string().repeat(cells));
            }
        }
        let unit = to.text(&self.unit);
        let sep = to.glyphs.spaced_sep();
        let mut legend = Line::new()
            .plain(INDENT)
            .push(Tone::Strong, format!("{} {unit}", self.total));
        for cohort in &self.cohorts {
            let pct = if self.total > 0 {
                ((cohort.count as f64 / self.total as f64) * 100.0).round() as u64
            } else {
                0
            };
            legend = legend
                .push(Tone::Faint, sep.as_str())
                .push(cohort.tone, format!("{}", cohort.count))
                .push(Tone::Muted, format!(" {} ({pct}%)", to.text(&cohort.label)));
        }
        vec![to.cut(&bar_line), to.cut(&legend)]
    }

    fn markup(&self, to: &Markup) -> String {
        let sep = to.glyphs().spaced_sep();
        let parts: Vec<String> = self
            .cohorts
            .iter()
            .map(|c| {
                let pct = if self.total > 0 {
                    ((c.count as f64 / self.total as f64) * 100.0).round() as u64
                } else {
                    0
                };
                format!("{} {} ({pct}%)", c.count, markup::plain_text(&c.label))
            })
            .collect();
        format!(
            "**{} {}**{}{}",
            self.total,
            markup::plain_text(&self.unit),
            if parts.is_empty() { "" } else { sep.as_str() },
            parts.join(&sep)
        )
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let rows = self
            .cohorts
            .iter()
            .map(|c| {
                let pct = if self.total > 0 {
                    ((c.count as f64 / self.total as f64) * 100.0).round() as u64
                } else {
                    0
                };
                vec![
                    Line::new().plain(c.label.as_str()),
                    Line::new().push(c.tone, format!("{} ({pct}%)", c.count)),
                ]
            })
            .collect();
        let table = Element::Table {
            columns: vec![
                crate::boxes::TableColumn {
                    title: self.unit.clone(),
                    align: crate::boxes::ColumnAlign::Left,
                },
                crate::boxes::TableColumn {
                    title: format!("of {}", self.total),
                    align: crate::boxes::ColumnAlign::Right,
                },
            ],
            show_head: true,
            labelled_facts: false,
            rows,
            accessible_only: true,
        };
        Element::SummaryStrip {
            part: to.part("summary-strip"),
            label: format!("{} {}", self.total, self.unit),
            denominator: self.total,
            segments: self
                .cohorts
                .iter()
                .map(|c| BarSegment {
                    label: c.label.clone(),
                    count: c.count,
                    tone: c.tone,
                    part: c.pick.as_deref().map(|seg| to.part(seg)),
                })
                .collect(),
            table: Box::new(table),
        }
    }
}

/// One datum inside an editorial [`Chart`].
#[derive(Debug, Clone)]
pub struct ChartEntry {
    pub label: String,
    pub value: f64,
    pub secondary: Option<f64>,
    pub detail: String,
    pub tone: Tone,
    pub pick: Option<String>,
}

impl PartialEq for ChartEntry {
    fn eq(&self, other: &Self) -> bool {
        self.label == other.label
            && self.value.to_bits() == other.value.to_bits()
            && self.secondary.map(f64::to_bits) == other.secondary.map(f64::to_bits)
            && self.detail == other.detail
            && self.tone == other.tone
            && self.pick == other.pick
    }
}

impl ChartEntry {
    #[must_use]
    pub fn new(
        label: impl Into<String>,
        value: f64,
        detail: impl Into<String>,
        tone: Tone,
    ) -> Self {
        Self {
            label: label.into(),
            value,
            secondary: None,
            detail: detail.into(),
            tone,
            pick: None,
        }
    }

    #[must_use]
    pub fn secondary(mut self, value: f64) -> Self {
        self.secondary = Some(value);
        self
    }

    #[must_use]
    pub fn pick(mut self, segment: impl Into<String>) -> Self {
        self.pick = Some(segment.into());
        self
    }
}

/// Editorial quantitative chart carrying an explicit unit, denominator, and
/// mandatory accessible table equivalent in every medium.
#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    pub kind: ChartKind,
    pub title: String,
    pub unit: String,
    pub denominator: Option<String>,
    pub data: Vec<ChartEntry>,
}

impl Chart {
    #[must_use]
    pub fn new(
        kind: ChartKind,
        title: impl Into<String>,
        unit: impl Into<String>,
        data: impl IntoIterator<Item = ChartEntry>,
    ) -> Self {
        Self {
            kind,
            title: title.into(),
            unit: unit.into(),
            denominator: None,
            data: data.into_iter().collect(),
        }
    }

    #[must_use]
    pub fn denominator(mut self, denominator: impl Into<String>) -> Self {
        self.denominator = Some(denominator.into());
        self
    }

    fn max_value(&self) -> f64 {
        self.data
            .iter()
            .flat_map(|d| std::iter::once(d.value).chain(d.secondary))
            .fold(0.0_f64, f64::max)
    }
}

impl Piece for Chart {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        let mut out = Vec::new();
        let mut header = Line::new()
            .plain(INDENT)
            .push(Tone::Strong, to.text(&self.title).into_owned());
        if let Some(denom) = &self.denominator {
            header = header
                .push(Tone::Faint, to.glyphs.spaced_sep())
                .push(Tone::Muted, to.text(denom).into_owned());
        }
        out.push(to.cut(&header));
        let label_w = self
            .data
            .iter()
            .map(|d| to.measure(&d.label))
            .max()
            .unwrap_or(0)
            .min(to.width.cells() / 3);
        let detail_w = self
            .data
            .iter()
            .map(|d| to.measure(&d.detail))
            .max()
            .unwrap_or(0);
        let bar_room = to
            .width
            .cells()
            .saturating_sub(to.measure(INDENT) + label_w + detail_w + 4)
            .min(32);
        let max_v = self.max_value().max(1.0);
        for d in &self.data {
            let lbl = to.truncate(&d.label, label_w);
            let bar = fine_bar(d.value, max_v, bar_room, to.glyphs).drawn();
            let bar_pad = bar_room.saturating_sub(to.measure(&bar));
            let row = Line::new()
                .plain(INDENT)
                .plain(lbl)
                .plain("  ")
                .push(d.tone, bar)
                .plain(" ".repeat(bar_pad))
                .plain("  ")
                .push(Tone::Muted, to.text(&d.detail).into_owned());
            out.push(to.cut(&row));
        }
        out
    }

    fn markup(&self, _to: &Markup) -> String {
        let mut out = format!("**{}**", markup::plain_text(&self.title));
        if let Some(denom) = &self.denominator {
            out.push_str(&format!(" ({})", markup::plain_text(denom)));
        }
        out.push_str(&format!(
            "\n\n| item | {} |\n|---|---|",
            markup::cell(&self.unit)
        ));
        for d in &self.data {
            out.push_str(&format!(
                "\n| {} | {} |",
                markup::cell(&d.label),
                markup::cell(&d.detail)
            ));
        }
        out
    }

    fn boxes(&self, to: &Boxes) -> Element {
        let table_rows = self
            .data
            .iter()
            .map(|d| {
                vec![
                    Line::new().plain(d.label.as_str()),
                    Line::new().push(d.tone, d.detail.as_str()),
                ]
            })
            .collect();
        let denom_num = self
            .denominator
            .as_deref()
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(self.data.len() as u64);
        let label = match &self.denominator {
            Some(d) => format!("{} ({d})", self.title),
            None => self.title.clone(),
        };
        let table = Element::Table {
            columns: vec![
                crate::boxes::TableColumn {
                    title: self.title.clone(),
                    align: crate::boxes::ColumnAlign::Left,
                },
                crate::boxes::TableColumn {
                    title: self.unit.clone(),
                    align: crate::boxes::ColumnAlign::Right,
                },
            ],
            show_head: true,
            labelled_facts: false,
            rows: table_rows,
            accessible_only: true,
        };
        Element::Chart {
            part: to.part("chart"),
            kind: self.kind,
            label,
            unit: self.unit.clone(),
            denominator: denom_num,
            data: self
                .data
                .iter()
                .map(|d| ChartDatum {
                    label: d.label.clone(),
                    value: d.value,
                    secondary: d.secondary,
                    detail: d.detail.clone(),
                    tone: d.tone,
                    part: d.pick.as_deref().map(|seg| to.part(seg)),
                })
                .collect(),
            table: Box::new(table),
        }
    }
}

/// Solid tinted tag piece.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pill {
    pub label: String,
    pub tone: Tone,
}

impl Pill {
    #[must_use]
    pub fn new(label: impl Into<String>, tone: Tone) -> Self {
        Self {
            label: label.into(),
            tone,
        }
    }
}

impl Piece for Pill {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        vec![Line::new().push_filled(self.tone, Fill::Pill, format!(" {} ", to.text(&self.label)))]
    }

    fn markup(&self, _to: &Markup) -> String {
        format!("**{}**", markup::plain_text(&self.label))
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Pill {
            label: self.label.clone(),
            tone: self.tone,
        }
    }
}

/// Semantic status badge pairing a [`Mark`] with a label.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Badge {
    pub mark: Mark,
    pub label: String,
}

impl Badge {
    #[must_use]
    pub fn new(mark: Mark, label: impl Into<String>) -> Self {
        Self {
            mark,
            label: label.into(),
        }
    }
}

impl Piece for Badge {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        vec![
            Line::new()
                .push(self.mark.tone(), to.glyphs.mark(self.mark).to_string())
                .plain(" ")
                .plain(to.text(&self.label).into_owned()),
        ]
    }

    fn markup(&self, to: &Markup) -> String {
        format!(
            "{} {}",
            to.glyphs().mark(self.mark),
            markup::plain_text(&self.label)
        )
    }

    fn boxes(&self, _to: &Boxes) -> Element {
        Element::Status {
            mark: self.mark,
            label: self.label.clone(),
        }
    }
}

fn merge_columns(rendered: &[Vec<Line>], widths: &[usize], gap: usize, to: &Cells) -> Vec<Line> {
    let rows = rendered.iter().map(Vec::len).max().unwrap_or(0);
    let spacer = " ".repeat(gap);
    let mut out = Vec::with_capacity(rows);
    for r in 0..rows {
        let mut line = Line::new();
        for (c, col_lines) in rendered.iter().enumerate() {
            if c > 0 {
                line = line.plain(spacer.as_str());
            }
            let w = widths[c];
            let cell = col_lines.get(r).cloned().unwrap_or_default();
            let cut = to.cut_to(&cell, w);
            let pad = w.saturating_sub(to.measure(&cut.text()));
            line = line.then(cut);
            if c + 1 < rendered.len() && pad > 0 {
                line = line.plain(" ".repeat(pad));
            }
        }
        out.push(line);
    }
    out
}
