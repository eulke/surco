//! Whole-interface layout model (`Screen`, `Region`, `Side`, `Measure`, `ScreenLaid`)
//! and unified cells/markup/boxes layout functions.

use surco_tokens::{Fill, Tone};

use crate::boxes::{Boxes, Element, GroupRole, PartId};
use crate::cells::{Cells, Width};
use crate::components::attention::Attention;
use crate::components::legend::Legend;
use crate::components::meter::Meter;
use crate::components::noted::Noted;
use crate::components::overlay::{Overlay, OverlayKind};
use crate::components::scroll::{Laid, Sight};
use crate::components::status::{StatusMark, Tally};
use crate::diagram::Shape;
use crate::doc::Doc;
use crate::glyphs::{EdgeKind, Glyphs};
use crate::line::Line;
use crate::markup::{self, Markup};
use crate::piece::{Paned, Piece, Within, find_caret, window_rows};
use crate::words;

/// Terminal width threshold from which a side region stands beside main.
pub const BESIDE_FROM: usize = 102;
const WIDE_FROM: usize = 98;
const SIDE_STANDARD: usize = 31;
const SIDE_WIDE: usize = 39;

/// Complete layout model for a full-screen view across terminal, browser, and desktop hosts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Screen {
    pub title: Option<String>,
    pub trail: Vec<String>,
    pub tally: Tally,
    /// Optional graphical shell toolbar/navigation bar (`None` on `Posture::Terminal`).
    pub chrome: Option<Doc>,
    pub about: Option<Doc>,
    pub main: Region,
    pub side: Option<Side>,
    pub meter: Option<Meter>,
    pub attention: Option<Attention>,
    pub noted: Option<Noted>,
    pub legend: Legend,
    pub anywhere: Legend,
    pub overlay: Option<Overlay>,
    /// Optional part that should hold focus on graphical hosts.
    pub focus: Option<PartId>,
}

impl Screen {
    #[must_use]
    pub fn new(main: Region) -> Self {
        Self {
            main,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub fn trail<S: Into<String>>(mut self, places: impl IntoIterator<Item = S>) -> Self {
        self.trail = places.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn tally(mut self, status: StatusMark, count: usize) -> Self {
        self.tally.push(status, count);
        self
    }

    #[must_use]
    pub fn with_tally(mut self, tally: Tally) -> Self {
        self.tally = tally;
        self
    }

    #[must_use]
    pub fn chrome(mut self, doc: Doc) -> Self {
        self.chrome = Some(doc);
        self
    }

    #[must_use]
    pub fn about(mut self, doc: Doc) -> Self {
        self.about = Some(doc);
        self
    }

    #[must_use]
    pub fn side(mut self, side: Side) -> Self {
        self.side = Some(side);
        self
    }

    #[must_use]
    pub fn meter(mut self, meter: Meter) -> Self {
        self.meter = Some(meter);
        self
    }

    #[must_use]
    pub fn attention(mut self, attention: Attention) -> Self {
        self.attention = Some(attention);
        self
    }

    #[must_use]
    pub fn noted(mut self, noted: Noted) -> Self {
        self.noted = Some(noted);
        self
    }

    #[must_use]
    pub fn legend(mut self, legend: Legend) -> Self {
        self.legend = legend;
        self
    }

    #[must_use]
    pub fn anywhere(mut self, anywhere: Legend) -> Self {
        self.anywhere = anywhere;
        self
    }

    #[must_use]
    pub fn overlay(mut self, overlay: Overlay) -> Self {
        self.overlay = Some(overlay);
        self
    }

    #[must_use]
    pub fn focus(mut self, focus: Option<PartId>) -> Self {
        self.focus = focus;
        self
    }

    #[must_use]
    pub fn main_focused(&self) -> bool {
        !self.side.as_ref().is_some_and(|side| side.focused)
    }

    /// Lays out this screen into terminal cell rows (`cols = to.width.cells()`, `rows`).
    #[must_use]
    pub fn cells(&self, to: &Cells, rows: usize) -> ScreenCells {
        let cols = to.width.cells();
        if cols == 0 || rows == 0 {
            return ScreenCells::default();
        }
        let wide = cols >= WIDE_FROM;
        let mut out_rows: Vec<Line> = Vec::with_capacity(rows);
        let mut laid = ScreenLaid::default();

        // 1. Header bar (trail + tally) if present.
        let has_header = !self.trail.is_empty() || !self.tally.is_uncounted();
        if has_header {
            out_rows.push(draw_header_row(self, to));
            if rows > 3 {
                out_rows
                    .push(Line::new().push(Tone::Faint, to.glyphs.rule().to_string().repeat(cols)));
            }
        }

        // 2. Optional about header doc.
        if let Some(about) = &self.about {
            let about_lines = about.cells(to);
            if !about_lines.is_empty() && out_rows.len() + about_lines.len() + 2 <= rows {
                out_rows.extend(about_lines);
                out_rows.push(Line::new());
            }
        }

        // 3. Reserve footer rows (meter, noted/attention, legend).
        let mut foot_rows: Vec<Line> = Vec::new();
        if let Some(meter) = &self.meter {
            foot_rows.push(meter.line(to));
        }
        if let Some(noted) = &self.noted {
            if let Some(line) = noted.cells(to).into_iter().next() {
                foot_rows.push(line);
            }
        } else if let Some(attention) = &self.attention {
            let banner = attention.banner_line(to);
            if !banner.text().is_empty() {
                foot_rows.push(banner);
            }
        }
        let active_legend = match &self.overlay {
            Some(ov) if !ov.legend.is_empty() => ov.legend.screen_row(&Legend::new(), wide, to),
            _ => self.legend.screen_row(&self.anywhere, wide, to),
        };
        if !active_legend.text().is_empty() {
            foot_rows.push(active_legend);
        }

        let body_start = out_rows.len();
        let body_rows = rows.saturating_sub(body_start + foot_rows.len());

        // 4. Main + optional side region.
        let mut caret: Option<(usize, usize)> = None;
        let show_side = self.side.as_ref().filter(|_| cols >= BESIDE_FROM);
        if let Some(side) = show_side {
            let side_w = side.width.resolve_cells(cols);
            let main_w = cols.saturating_sub(side_w + 3).max(1);
            let main_ctx = to.with_width(Width::exact(main_w));
            let side_ctx = to.with_width(Width::exact(side_w));
            let main_paned = lay_region(&self.main, &main_ctx, body_rows);
            let side_paned = lay_region(&side.region, &side_ctx, body_rows);
            laid.main = main_paned.laid;
            laid.side = Some(side_paned.laid);

            let (left_p, left_w, right_p, right_w) = match side.edge {
                SideEdge::Left => (side_paned, side_w, main_paned, main_w),
                SideEdge::Right => (main_paned, main_w, side_paned, side_w),
            };
            if let Some((r, c)) = left_p.caret {
                caret = Some((body_start + r, c));
            } else if let Some((r, c)) = right_p.caret {
                caret = Some((body_start + r, left_w + 3 + c));
            }
            let sep = format!(" {} ", to.glyphs.gutter());
            for i in 0..body_rows {
                let l = left_p.lines.get(i).cloned().unwrap_or_default();
                let r = right_p.lines.get(i).cloned().unwrap_or_default();
                let l_cut = to.cut_to(&l, left_w);
                let pad = left_w.saturating_sub(to.measure(&l_cut.text()));
                out_rows.push(
                    l_cut
                        .plain(" ".repeat(pad))
                        .push(Tone::Faint, sep.as_str())
                        .then(to.cut_to(&r, right_w)),
                );
            }
        } else {
            let main_paned = lay_region(&self.main, to, body_rows);
            laid.main = main_paned.laid;
            if let Some((r, c)) = main_paned.caret {
                caret = Some((body_start + r, c));
            }
            for i in 0..body_rows {
                out_rows.push(main_paned.lines.get(i).cloned().unwrap_or_default());
            }
        }

        // Pad to footer and append footer rows.
        while out_rows.len() + foot_rows.len() < rows {
            out_rows.push(Line::new());
        }
        out_rows.extend(foot_rows);
        out_rows.truncate(rows);

        // 5. Optional overlay box composited over the center/right of the screen.
        if let Some(overlay) = &self.overlay {
            let (ov_rows, ov_laid, ov_caret) = draw_overlay(overlay, to, cols, rows);
            laid.overlay = Some(ov_laid);
            let ov_h = ov_rows.len();
            let top = rows.saturating_sub(ov_h) / 2;
            for (idx, line) in ov_rows.into_iter().enumerate() {
                if top + idx < out_rows.len() {
                    out_rows[top + idx] = line;
                }
            }
            if let Some((r, c)) = ov_caret {
                caret = Some((top + r, c));
            }
        }

        ScreenCells {
            lines: out_rows,
            caret,
            laid,
        }
    }

    /// Renders this screen as GitHub-Flavored Markdown in reading order.
    #[must_use]
    pub fn markup(&self, to: &Markup) -> String {
        let glyphs = to.glyphs();
        let mut parts = Vec::new();
        let place = screen_place_markup(self, glyphs);
        if !place.is_empty() {
            parts.push(place);
        }
        if let Some(about) = &self.about {
            let s = about.markup(to);
            if !s.trim().is_empty() {
                parts.push(s);
            }
        }
        if let Some(side) = &self.side {
            let s = region_markup(&side.region, to);
            if !s.trim().is_empty() {
                parts.push(s);
            }
        }
        let main_s = region_markup(&self.main, to);
        if !main_s.trim().is_empty() {
            parts.push(main_s);
        }
        if let Some(meter) = &self.meter {
            parts.push(meter.markup(to));
        }
        if let Some(noted) = &self.noted {
            parts.push(noted.markup(to));
        } else if let Some(attention) = &self.attention {
            let s = attention.markup(to);
            if !s.trim().is_empty() {
                parts.push(s);
            }
        }
        let mut combined_keys = self.legend.0.clone();
        combined_keys.extend(self.anywhere.0.clone());
        let leg = Legend(combined_keys).markup(to);
        if !leg.is_empty() {
            parts.push(leg);
        }
        if let Some(ov) = &self.overlay {
            let mut ov_parts = Vec::new();
            if !ov.title.trim().is_empty() {
                ov_parts.push(format!("## {}", markup::plain_text(&ov.title)));
            }
            let body = ov.doc.markup(&to.following());
            if !body.trim().is_empty() {
                ov_parts.push(body);
            }
            let ov_leg = ov.legend.markup(to);
            if !ov_leg.is_empty() {
                ov_parts.push(ov_leg);
            }
            if !ov_parts.is_empty() {
                parts.push(ov_parts.join("\n\n"));
            }
        }
        parts
            .into_iter()
            .filter(|p| !p.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// Renders every screen slot as scoped [`Element`] trees with distinct [`PartId`] prefixes.
    #[must_use]
    pub fn boxes(&self, to: &Boxes) -> ScreenBoxes {
        ScreenBoxes {
            title: self.title.clone(),
            trail: self.trail.clone(),
            chrome: self.chrome.as_ref().map(|d| d.boxes(&to.within("chrome"))),
            about: self.about.as_ref().map(|d| d.boxes(&to.within("about"))),
            main: region_boxes(&self.main, &to.within("main")),
            side: self
                .side
                .as_ref()
                .map(|s| region_boxes(&s.region, &to.within("side"))),
            meter: self.meter.as_ref().map(|m| m.boxes(&to.within("meter"))),
            notice: self
                .noted
                .as_ref()
                .map(|n| n.boxes(&to.within("noted")))
                .or_else(|| {
                    self.attention
                        .as_ref()
                        .map(|a| a.boxes(&to.within("attention")))
                }),
            legend: (!self.legend.is_empty()).then(|| self.legend.boxes(&to.within("legend"))),
            anywhere: (!self.anywhere.is_empty())
                .then(|| self.anywhere.boxes(&to.within("anywhere"))),
            overlay: self.overlay.as_ref().map(|ov| OverlayBoxes {
                title: ov.title.clone(),
                kind: ov.kind.clone(),
                body: Element::Scroll {
                    part: to.within("overlay").part("scroll"),
                    label: ov.title.clone(),
                    sight: ov.sight.to_box_sight(None),
                    child: Box::new(ov.doc.boxes(&to.within("overlay"))),
                },
                legend: (!ov.legend.is_empty())
                    .then(|| ov.legend.boxes(&to.within("overlay/legend"))),
            }),
            focus: self.focus.clone(),
        }
    }
}

/// Output of [`Screen::cells`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScreenCells {
    pub lines: Vec<Line>,
    pub caret: Option<(usize, usize)>,
    pub laid: ScreenLaid,
}

/// Output of [`Screen::boxes`], consumed by `surco-web` and `surco-desktop`.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenBoxes {
    pub title: Option<String>,
    pub trail: Vec<String>,
    pub chrome: Option<Element>,
    pub about: Option<Element>,
    pub main: Element,
    pub side: Option<Element>,
    pub meter: Option<Element>,
    pub notice: Option<Element>,
    pub legend: Option<Element>,
    pub anywhere: Option<Element>,
    pub overlay: Option<OverlayBoxes>,
    pub focus: Option<PartId>,
}

/// Box representation of an active [`Overlay`].
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayBoxes {
    pub title: String,
    pub kind: OverlayKind,
    pub body: Element,
    pub legend: Option<Element>,
}

/// A titled region on a [`Screen`] holding a [`Doc`], optional progressively
/// shorter fallbacks, scroll [`Sight`], and optional typographic [`Measure`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Region {
    pub title: Vec<String>,
    pub edge: Option<String>,
    pub doc: Doc,
    /// Progressively shorter fallback documents, longest first.
    pub shorter: Vec<Doc>,
    pub sight: Sight,
    pub measure: Option<Measure>,
    pub close: bool,
}

impl Region {
    #[must_use]
    pub fn new(doc: Doc) -> Self {
        Self {
            doc,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn titled<S: Into<String>>(mut self, title: impl IntoIterator<Item = S>) -> Self {
        self.title = title.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn edge(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    #[must_use]
    pub fn shorter(mut self, docs: Vec<Doc>) -> Self {
        self.shorter = docs;
        self
    }

    #[must_use]
    pub fn in_sight(mut self, sight: Sight) -> Self {
        self.sight = sight;
        self
    }

    #[must_use]
    pub fn measured(mut self, measure: Measure) -> Self {
        self.measure = Some(measure);
        self
    }

    #[must_use]
    pub fn close(mut self) -> Self {
        self.close = true;
        self
    }
}

/// Typographic column measure (columns of the monospace face: cells in terminal,
/// `ch` on web, advance in desktop).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Measure {
    pub columns: usize,
    pub lowered: bool,
    pub centered: bool,
}

impl Measure {
    #[must_use]
    pub const fn new(columns: usize) -> Self {
        Self {
            columns,
            lowered: false,
            centered: false,
        }
    }

    #[must_use]
    pub const fn lowered(mut self) -> Self {
        self.lowered = true;
        self
    }

    #[must_use]
    pub const fn centered(mut self) -> Self {
        self.centered = true;
        self
    }
}

/// Which side of the screen a companion [`Side`] region stands on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SideEdge {
    Left,
    #[default]
    Right,
}

/// Proportional or semantic width of a companion [`Side`] region.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SideWidth {
    #[default]
    Standard,
    Wide,
    Third,
}

impl SideWidth {
    #[must_use]
    pub fn resolve_cells(self, total_cols: usize) -> usize {
        match self {
            Self::Standard => SIDE_STANDARD.min(total_cols / 2),
            Self::Wide => SIDE_WIDE.min(total_cols / 2),
            Self::Third => (total_cols / 3).max(20),
        }
    }
}

/// Companion region displayed beside [`Screen::main`] when the host has room (`View.beside`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Side {
    pub edge: SideEdge,
    pub width: SideWidth,
    pub region: Region,
    pub focused: bool,
}

impl Side {
    #[must_use]
    pub fn right(region: Region) -> Self {
        Self {
            edge: SideEdge::Right,
            width: SideWidth::Standard,
            region,
            focused: false,
        }
    }

    #[must_use]
    pub fn left(region: Region) -> Self {
        Self {
            edge: SideEdge::Left,
            width: SideWidth::Standard,
            region,
            focused: false,
        }
    }

    #[must_use]
    pub fn width(mut self, width: SideWidth) -> Self {
        self.width = width;
        self
    }

    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }
}

/// Scroll layout snapshot reported back to [`crate::App::update`] via [`crate::Input::Laid`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ScreenLaid {
    pub main: Laid,
    pub side: Option<Laid>,
    pub overlay: Option<Laid>,
}

fn draw_header_row(screen: &Screen, to: &Cells) -> Line {
    let glyphs = to.glyphs;
    let within = format!(" {} ", glyphs.within());
    let mut left = Line::new();
    for (at, place) in screen.trail.iter().enumerate() {
        if at > 0 {
            left = left.push(Tone::Faint, within.as_str());
        }
        let tone = if at == 0 { Tone::Strong } else { Tone::Plain };
        left = left.push(tone, to.text(place).into_owned());
    }
    let sep = glyphs.spaced_sep();
    let right = match &screen.tally {
        Tally::Uncounted => None,
        Tally::Counted(counts) if counts.is_empty() => {
            Some(Line::new().push(Tone::Muted, words::NOTHING_NEEDS_YOU))
        }
        Tally::Counted(counts) => {
            let mut r = Line::new();
            for (at, count) in counts.iter().enumerate() {
                if at > 0 {
                    r = r.push(Tone::Faint, sep.as_str());
                }
                r = r
                    .push(
                        count.status.tone(),
                        format!("{} ", glyphs.mark(count.status.mark)),
                    )
                    .push(Tone::Muted, to.text(&count.said()).into_owned());
            }
            Some(r)
        }
    };
    let cols = to.width.cells();
    match right {
        Some(right_line) => {
            let gap = cols
                .saturating_sub(to.measure(&left.text()) + to.measure(&right_line.text()))
                .max(1);
            to.cut(&left.plain(" ".repeat(gap)).then(right_line))
        }
        None => to.cut(&left),
    }
}

fn lay_region(region: &Region, to: &Cells, rows: usize) -> Paned {
    if rows == 0 {
        return Paned::default();
    }
    let cols = to.width.cells();
    let mut header_lines = Vec::new();
    if !region.title.is_empty() || region.edge.is_some() {
        let sep = to.glyphs.spaced_sep();
        let mut head = Line::new().push(
            Tone::Muted,
            region
                .title
                .iter()
                .map(|t| to.text(t).into_owned())
                .collect::<Vec<_>>()
                .join(&sep),
        );
        if let Some(edge) = &region.edge {
            let e = to.text(edge);
            let gap = cols
                .saturating_sub(to.measure(&head.text()) + to.measure(&e))
                .max(2);
            head = head
                .plain(" ".repeat(gap))
                .push(Tone::Muted, e.into_owned());
        }
        header_lines.push(to.cut(&head));
    }

    let body_budget = rows.saturating_sub(header_lines.len());
    let (inner_ctx, pad_left) = match region.measure {
        Some(m) if m.columns < cols => {
            let left = if m.centered {
                (cols - m.columns) / 2
            } else {
                0
            };
            (to.with_width(Width::exact(m.columns)), left)
        }
        _ => (*to, 0),
    };

    let mut paned = if let Some((idx, layer)) = region.doc.region_layer() {
        let (above, under) = region.doc.split_around(idx);
        let within = Within {
            rows: body_budget,
            close: region.close,
            above: &above,
            under: &under,
            shorter: &region.shorter,
            sight: region.sight,
        };
        layer.lay(&inner_ctx, &within)
    } else {
        let chosen_lines = std::iter::once(&region.doc)
            .chain(region.shorter.iter())
            .map(|doc| doc.cells_with_rhythm(&inner_ctx, region.close))
            .find(|lines| lines.len() <= body_budget)
            .unwrap_or_else(|| region.doc.cells_with_rhythm(&inner_ctx, region.close));
        window_rows(&inner_ctx, &chosen_lines, body_budget, region.sight, None)
    };

    if pad_left > 0 {
        let indent = " ".repeat(pad_left);
        paned.lines = paned.lines.into_iter().map(|l| l.under(&indent)).collect();
        paned.caret = paned.caret.map(|(r, c)| (r, c + pad_left));
    }

    let mut lines = header_lines;
    let offset = lines.len();
    if region.measure.is_some_and(|m| m.lowered) && paned.lines.len() < body_budget {
        let top_pad = (body_budget - paned.lines.len()) / 3;
        lines.extend(std::iter::repeat_n(Line::new(), top_pad));
    }
    let final_offset = lines.len();
    lines.extend(paned.lines);
    let _ = offset;
    Paned {
        lines,
        caret: paned.caret.map(|(r, c)| (r + final_offset, c)),
        laid: paned.laid,
    }
}

fn draw_overlay(
    overlay: &Overlay,
    to: &Cells,
    cols: usize,
    rows: usize,
) -> (Vec<Line>, Laid, Option<(usize, usize)>) {
    let max_w = match overlay.kind {
        OverlayKind::Confirmation => 64,
        OverlayKind::Popover { .. } => 48,
        OverlayKind::Box | OverlayKind::Drawer => 84,
    };
    let box_w = cols.saturating_sub(4).min(max_w).max(16).min(cols);
    let inner_w = box_w.saturating_sub(4).max(1);
    let max_body = rows.saturating_sub(4).max(1);
    let inner_ctx = to.with_width(Width::exact(inner_w));
    let reg = Region::new(overlay.doc.clone()).in_sight(overlay.sight);
    let paned = lay_region(&reg, &inner_ctx, max_body);

    let [tl, tr, bl, br] = to.glyphs.corners(Shape::Round);
    let h = to.glyphs.joint(false, false, true, true, EdgeKind::Open);
    let v = to.glyphs.joint(true, true, false, false, EdgeKind::Open);
    let pad_left = " ".repeat(cols.saturating_sub(box_w) / 2);
    let title = to.text(&overlay.title);
    let inside_top = box_w.saturating_sub(2);
    let top_bar = if title.trim().is_empty() {
        Line::new().plain(pad_left.as_str()).push(
            Tone::Muted,
            format!("{tl}{}{tr}", h.to_string().repeat(inside_top)),
        )
    } else {
        let t_w = to.measure(&title);
        let rest = inside_top.saturating_sub(t_w + 3);
        Line::new()
            .plain(pad_left.as_str())
            .push(Tone::Muted, format!("{tl}{h} "))
            .push(Tone::Strong, title.into_owned())
            .push(Tone::Muted, format!(" {}{tr}", h.to_string().repeat(rest)))
    };

    let mut out = vec![to.cut(&top_bar).filled(Fill::Tint)];
    for line in &paned.lines {
        let cut = to.cut_to(line, inner_w);
        let pad = inner_w.saturating_sub(to.measure(&cut.text()));
        out.push(
            Line::new()
                .plain(pad_left.as_str())
                .push(Tone::Muted, format!("{v} "))
                .then(cut)
                .plain(" ".repeat(pad))
                .push(Tone::Muted, format!(" {v}"))
                .filled(Fill::Tint),
        );
    }
    out.push(
        Line::new()
            .plain(pad_left.as_str())
            .push(
                Tone::Muted,
                format!("{bl}{}{br}", h.to_string().repeat(inside_top)),
            )
            .filled(Fill::Tint),
    );
    let caret = paned
        .caret
        .map(|(r, c)| (r + 1, cols.saturating_sub(box_w) / 2 + 2 + c));
    (out, paned.laid, caret)
}

fn screen_place_markup(screen: &Screen, glyphs: Glyphs) -> String {
    let within = format!(" {} ", glyphs.within());
    let trail: Vec<String> = screen
        .trail
        .iter()
        .enumerate()
        .map(|(at, place)| match at {
            0 => format!("**{}**", markup::plain_text(place)),
            _ => markup::plain_text(place),
        })
        .collect();
    let counts: Vec<String> = match &screen.tally {
        Tally::Uncounted => Vec::new(),
        Tally::Counted(counts) if counts.is_empty() => vec![words::NOTHING_NEEDS_YOU.to_string()],
        Tally::Counted(counts) => counts
            .iter()
            .map(|count| {
                format!(
                    "{} {}",
                    glyphs.mark(count.status.mark),
                    markup::plain_text(&count.said())
                )
            })
            .collect(),
    };
    let sep = glyphs.spaced_sep();
    match (trail.is_empty(), counts.is_empty()) {
        (true, true) => String::new(),
        (false, true) => trail.join(&within),
        (true, false) => counts.join(&sep),
        (false, false) => format!("{}{sep}{}", trail.join(&within), counts.join(&sep)),
    }
}

fn region_markup(region: &Region, to: &Markup) -> String {
    let mut parts = Vec::new();
    if !region.title.is_empty() {
        let title = region
            .title
            .iter()
            .map(|t| markup::plain_text(t))
            .collect::<Vec<_>>()
            .join(&to.glyphs().spaced_sep());
        parts.push(format!("## {title}"));
    }
    let body = region.doc.markup(&to.following());
    if !body.trim().is_empty() {
        parts.push(body);
    }
    parts.join("\n\n")
}

fn region_boxes(region: &Region, to: &Boxes) -> Element {
    let label = region.title.join(" · ");
    let body = region.doc.boxes(&to.within("doc"));
    Element::Group {
        role: GroupRole::Region,
        label: label.clone(),
        child: Box::new(Element::Scroll {
            part: to.part("scroll"),
            label,
            sight: region.sight.to_box_sight(None),
            child: Box::new(body),
        }),
    }
}

#[allow(dead_code)]
fn _keep_find_caret(lines: &[Line]) -> Option<(usize, usize)> {
    find_caret(lines)
}
