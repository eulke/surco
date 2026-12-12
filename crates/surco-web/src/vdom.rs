//! Target-independent virtual DOM tree and keyed patcher for `surco-web`.
//!
//! Lowers [`ScreenBoxes`] and [`Element`] into a canonical [`VNode`] tree with:
//! - `data-part` identity on every stateful/interactive part;
//! - `O(1)` subtree skipping on [`Element::Memo`] when `(part, revision)` matches;
//! - windowed virtualization for long `List`, `Stream`, and `Code` containers;
//! - focused-node preservation: siblings move around an active/composing node
//!   rather than detaching and re-inserting it (Safari lacks `moveBefore`).
//!
//! Keeping this tree pure and target-independent lets native tests verify that
//! patching consecutive views matches fresh rendering byte-for-byte.

use std::collections::HashMap;
use std::fmt::Write as _;

use surco_core::boxes::{
    Axis, BoxSight, ColumnAlign, Element, GroupRole, PanelFrame, PlacedDrawing, SelectStyle,
    TreeBranch,
};
use surco_core::components::{OverlayBoxes, OverlayKind, ScreenBoxes};
use surco_core::glyphs::Glyphs;
use surco_core::line::Line;
use surco_core::link::Target;
use surco_core::prompt::{Key, Mods, Stroke};
use surco_tokens::{Fill, Space, Syntax, Tone, TypeRole};

/// Row count threshold above which `List`, `Stream`, and `Code` render a
/// windowed slice around the tracked scroll offset.
pub const VIRTUALIZE_THRESHOLD: usize = 120;
/// Number of rows rendered inside a virtualized window (overscan included).
pub const VIRTUAL_WINDOW_ROWS: usize = 80;
/// Estimated row height in `rem` used for virtualized spacer bars.
const VIRTUAL_ROW_REM: f32 = 1.65;

/// Persistent host-side state consulted when building a [`VNode`] tree.
#[derive(Debug, Clone, Default)]
pub struct HostUiState {
    /// Scroll top row index per virtualized `PartId`.
    pub scroll_rows: HashMap<String, usize>,
    /// User-dragged split ratio percent per `Split` `PartId`.
    pub split_ratios: HashMap<String, u8>,
    /// Live canvas pan/zoom transform `(pan_x, pan_y, zoom)` per `Canvas` `PartId`.
    pub canvas_transforms: HashMap<String, (f32, f32, f32)>,
    /// Live local port-drag rubber-band `(from_x, from_y, to_x, to_y)` per `Canvas` `PartId`.
    pub canvas_rubber_band: HashMap<String, (f32, f32, f32, f32)>,
    /// Optional active notification toast `(title, body)`.
    pub notification: Option<(String, String)>,
}

/// Canonical virtual DOM node shared between the pure patch simulator and the
/// live `wasm32` browser DOM patcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VNode {
    Text(String),
    Element(VElement),
}

/// Element variant of [`VNode`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VElement {
    pub tag: &'static str,
    pub svg: bool,
    pub part: Option<String>,
    pub key: Option<String>,
    pub memo: Option<(String, u64)>,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<VNode>,
}

impl VElement {
    fn new(tag: &'static str) -> Self {
        Self {
            tag,
            svg: false,
            part: None,
            key: None,
            memo: None,
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    fn svg(tag: &'static str) -> Self {
        Self {
            tag,
            svg: true,
            part: None,
            key: None,
            memo: None,
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    fn attr(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.attrs.push((k.into(), v.into()));
        self
    }

    fn part(mut self, id: impl Into<String>) -> Self {
        let s = id.into();
        self.attrs.push(("data-part".to_string(), s.clone()));
        self.part = Some(s);
        self
    }

    /// Sets an internal reconciliation key without emitting a DOM `data-part` attribute.
    fn key(mut self, id: impl Into<String>) -> Self {
        self.key = Some(id.into());
        self
    }

    /// Reconciliation key for keyed sibling diffing (`key` overrides `part`).
    #[must_use]
    pub fn reconciliation_key(&self) -> Option<&str> {
        self.key.as_deref().or(self.part.as_deref())
    }

    fn child(mut self, node: VNode) -> Self {
        self.children.push(node);
        self
    }

    fn text(mut self, text: impl Into<String>) -> Self {
        self.children.push(VNode::Text(text.into()));
        self
    }

    fn into_node(self) -> VNode {
        VNode::Element(self)
    }

    /// Looks up an attribute by name.
    #[must_use]
    pub fn attr_value(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Encodes a [`Stroke`] into the attribute format read by the root click handler.
#[must_use]
pub fn encode_stroke(stroke: Stroke) -> String {
    match stroke {
        Stroke::Enter => "enter".to_string(),
        Stroke::Decline => "esc".to_string(),
        Stroke::Tab => "tab".to_string(),
        Stroke::BackTab => "shift+tab".to_string(),
        Stroke::Backspace => "backspace".to_string(),
        Stroke::Delete => "delete".to_string(),
        Stroke::Left => "left".to_string(),
        Stroke::Right => "right".to_string(),
        Stroke::Up => "up".to_string(),
        Stroke::Down => "down".to_string(),
        Stroke::Home => "home".to_string(),
        Stroke::End => "end".to_string(),
        Stroke::PageUp => "pageup".to_string(),
        Stroke::PageDown => "pagedown".to_string(),
        Stroke::Interrupt => "ctrl+c".to_string(),
        Stroke::Char(ch) => format!("char:{ch}"),
        Stroke::Chord(mods, key) => {
            let mut s = String::from("chord:");
            if mods.control {
                s.push('C');
            }
            if mods.alt {
                s.push('A');
            }
            if mods.shift {
                s.push('S');
            }
            if mods.command {
                s.push('M');
            }
            s.push(':');
            s.push_str(&key.label(Glyphs::Ascii));
            s
        }
    }
}

/// Decodes a `data-stroke` attribute produced by [`encode_stroke`].
#[must_use]
pub fn decode_stroke(raw: &str) -> Option<Stroke> {
    if let Some(rest) = raw.strip_prefix("chord:") {
        let (mods_str, key_str) = rest.split_once(':')?;
        let mut mods = Mods::default();
        for ch in mods_str.chars() {
            match ch {
                'C' => mods.control = true,
                'A' => mods.alt = true,
                'S' => mods.shift = true,
                'M' => mods.command = true,
                _ => return None,
            }
        }
        if !mods.any() {
            return None;
        }
        let key = match key_str {
            "space" => Key::Char(' '),
            "enter" => Key::Enter,
            "tab" => Key::Tab,
            "backspace" => Key::Backspace,
            "del" | "delete" => Key::Delete,
            "left" => Key::Left,
            "right" => Key::Right,
            "up" => Key::Up,
            "down" => Key::Down,
            "home" => Key::Home,
            "end" => Key::End,
            "pgup" | "pageup" => Key::PageUp,
            "pgdn" | "pagedown" => Key::PageDown,
            other => {
                let mut chars = other.chars();
                let ch = chars.next()?;
                if chars.next().is_some() {
                    return None;
                }
                Key::Char(ch)
            }
        };
        return Some(Stroke::Chord(mods, key));
    }
    match raw {
        "enter" => Some(Stroke::Enter),
        "esc" => Some(Stroke::Decline),
        "tab" => Some(Stroke::Tab),
        "shift+tab" => Some(Stroke::BackTab),
        "backspace" => Some(Stroke::Backspace),
        "delete" => Some(Stroke::Delete),
        "left" => Some(Stroke::Left),
        "right" => Some(Stroke::Right),
        "up" => Some(Stroke::Up),
        "down" => Some(Stroke::Down),
        "home" => Some(Stroke::Home),
        "end" => Some(Stroke::End),
        "pageup" => Some(Stroke::PageUp),
        "pagedown" => Some(Stroke::PageDown),
        "ctrl+c" => Some(Stroke::Interrupt),
        _ => raw.strip_prefix("char:").and_then(|rest| {
            let mut chars = rest.chars();
            let ch = chars.next()?;
            chars.next().is_none().then_some(Stroke::Char(ch))
        }),
    }
}

/// Builds the full root [`VNode`] for a [`ScreenBoxes`].
#[must_use]
pub fn build_screen_vdom(screen: &ScreenBoxes, ui: &HostUiState) -> VNode {
    let mut root = VElement::new("div")
        .attr("class", "s-app")
        .attr("data-surco-root", "1");

    // Top header: either fixed `Screen.chrome` or trail header.
    if let Some(chrome) = &screen.chrome {
        let mut header = VElement::new("header")
            .attr("class", "s-chrome")
            .attr("role", "banner")
            .part("chrome-bar");
        if !screen.trail.is_empty() {
            header = header.child(
                VElement::new("nav")
                    .attr("aria-label", "breadcrumb")
                    .attr("class", "s-type-caption")
                    .text(screen.trail.join(" / "))
                    .into_node(),
            );
        }
        header = header.child(build_element_vdom(chrome, ui));
        root = root.child(header.into_node());
    } else if !screen.trail.is_empty() {
        root = root.child(
            VElement::new("header")
                .attr("class", "s-chrome")
                .attr("role", "banner")
                .child(
                    VElement::new("nav")
                        .attr("aria-label", "breadcrumb")
                        .attr("class", "s-type-caption")
                        .text(screen.trail.join(" / "))
                        .into_node(),
                )
                .into_node(),
        );
    } else {
        root = root.child(VElement::new("div").attr("class", "sr-only").into_node());
    }

    // Workspace: optional side + main.
    let ws_class = if screen.side.is_some() {
        "s-workspace"
    } else {
        "s-workspace s-no-side"
    };
    let mut ws = VElement::new("div").attr("class", ws_class);
    if let Some(side) = &screen.side {
        ws = ws.child(
            VElement::new("aside")
                .attr("aria-label", "sidebar")
                .part("slot-side")
                .child(build_element_vdom(side, ui))
                .into_node(),
        );
    }
    let mut main = VElement::new("main").attr("role", "main").part("slot-main");
    if let Some(about) = &screen.about {
        main = main.child(build_element_vdom(about, ui));
    }
    main = main.child(build_element_vdom(&screen.main, ui));
    if let Some(meter) = &screen.meter {
        main = main.child(build_element_vdom(meter, ui));
    }
    if let Some(notice) = &screen.notice {
        main = main.child(
            VElement::new("div")
                .attr("role", "status")
                .attr("aria-live", "polite")
                .part("slot-notice")
                .child(build_element_vdom(notice, ui))
                .into_node(),
        );
    }
    ws = ws.child(main.into_node());
    root = root.child(ws.into_node());

    // Footer legend.
    let mut footer = VElement::new("footer")
        .attr("class", "s-footer")
        .attr("role", "contentinfo")
        .part("slot-footer");
    if let Some(legend) = &screen.legend {
        footer = footer.child(build_element_vdom(legend, ui));
    }
    if let Some(anywhere) = &screen.anywhere {
        footer = footer.child(build_element_vdom(anywhere, ui));
    }
    root = root.child(footer.into_node());

    // Optional notification live banner (`Ask::Notify`).
    if let Some((title, body)) = &ui.notification {
        root = root.child(
            VElement::new("div")
                .attr("class", "s-notify")
                .attr("role", "status")
                .attr("aria-live", "polite")
                .part("surco-notify")
                .child(VElement::new("strong").text(title.as_str()).into_node())
                .child(VElement::new("span").text(body.as_str()).into_node())
                .child(
                    VElement::new("button")
                        .attr("type", "button")
                        .attr("class", "s-btn")
                        .attr("data-notify-action", "1")
                        .text("Open")
                        .into_node(),
                )
                .into_node(),
        );
    }

    // Active overlay (`Box`, `Confirmation`, `Drawer`, or `Popover`).
    if let Some(overlay) = &screen.overlay {
        root = root.child(build_overlay_vdom(overlay, ui));
    }

    root.into_node()
}

fn build_overlay_vdom(overlay: &OverlayBoxes, ui: &HostUiState) -> VNode {
    match &overlay.kind {
        OverlayKind::Box | OverlayKind::Confirmation => {
            let mut dlg = VElement::new("dialog")
                .attr("class", "s-dialog")
                .attr("aria-label", overlay.title.as_str())
                .attr("data-overlay-kind", "modal")
                .part("overlay-dialog");
            dlg = dlg
                .child(
                    VElement::new("h2")
                        .attr("class", "s-type-title2")
                        .text(overlay.title.as_str())
                        .into_node(),
                )
                .child(build_element_vdom(&overlay.body, ui));
            if let Some(leg) = &overlay.legend {
                dlg = dlg.child(build_element_vdom(leg, ui));
            }
            dlg.into_node()
        }
        OverlayKind::Drawer => {
            let mut dlg = VElement::new("dialog")
                .attr("class", "s-dialog s-drawer")
                .attr("aria-label", overlay.title.as_str())
                .attr("data-overlay-kind", "drawer")
                .part("overlay-drawer");
            dlg = dlg
                .child(
                    VElement::new("h2")
                        .attr("class", "s-type-title2")
                        .text(overlay.title.as_str())
                        .into_node(),
                )
                .child(build_element_vdom(&overlay.body, ui));
            if let Some(leg) = &overlay.legend {
                dlg = dlg.child(build_element_vdom(leg, ui));
            }
            dlg.into_node()
        }
        OverlayKind::Popover { anchor } => {
            let mut pop = VElement::new("div")
                .attr("class", "s-popover")
                .attr("role", "dialog")
                .attr("tabindex", "-1")
                .attr("aria-label", overlay.title.as_str())
                .attr("data-overlay-kind", "popover")
                .attr("data-anchor", anchor.as_str())
                .part("overlay-popover");
            pop = pop
                .child(
                    VElement::new("h3")
                        .attr("class", "s-type-title3")
                        .text(overlay.title.as_str())
                        .into_node(),
                )
                .child(build_element_vdom(&overlay.body, ui));
            if let Some(leg) = &overlay.legend {
                pop = pop.child(build_element_vdom(leg, ui));
            }
            pop.into_node()
        }
    }
}

/// Lowers one [`Element`] into a [`VNode`].
#[must_use]
pub fn build_element_vdom(element: &Element, ui: &HostUiState) -> VNode {
    match element {
        Element::Text { role, lines, wrap } => {
            let tag = match role {
                TypeRole::Title1 => "h1",
                TypeRole::Title2 => "h2",
                TypeRole::Title3 => "h3",
                TypeRole::Body | TypeRole::Label | TypeRole::Caption | TypeRole::Code => "p",
            };
            let cls = format!(
                "{}{}",
                type_role_class(*role),
                if *wrap { "" } else { " s-nowrap" }
            );
            let mut el = VElement::new(tag).attr("class", cls);
            for (idx, line) in lines.iter().enumerate() {
                if idx > 0 {
                    el = el.child(VElement::new("br").into_node());
                }
                append_line_vnodes(&mut el, line);
            }
            el.into_node()
        }
        Element::Stack {
            axis,
            gap,
            wrap,
            children,
            ..
        } => {
            let axis_cls = match axis {
                Axis::Vertical => "s-axis-v",
                Axis::Horizontal => "s-axis-h",
            };
            let mut cls = format!("s-stack {axis_cls}");
            if let Some(g) = space_class(*gap) {
                cls.push(' ');
                cls.push_str(g);
            }
            if *wrap {
                cls.push_str(" s-wrap");
            }
            let mut el = VElement::new("div").attr("class", cls);
            if let Some(Element::Field { part, .. }) = children.first() {
                el = el.key(format!("{}/stack", part.as_str()));
            }
            for child in children {
                el = el.child(build_element_vdom(child, ui));
            }
            el.into_node()
        }
        Element::Table {
            columns,
            show_head,
            labelled_facts,
            rows,
            accessible_only,
        } => {
            if *labelled_facts && columns.len() == 2 && !*accessible_only {
                let mut dl = VElement::new("dl").attr("class", "s-facts");
                for row in rows {
                    if let Some(k) = row.first() {
                        let mut dt = VElement::new("dt");
                        append_line_vnodes(&mut dt, k);
                        dl = dl.child(dt.into_node());
                    }
                    if let Some(v) = row.get(1) {
                        let mut dd = VElement::new("dd");
                        append_line_vnodes(&mut dd, v);
                        dl = dl.child(dd.into_node());
                    }
                }
                return dl.into_node();
            }
            let cls = if *accessible_only {
                "s-table sr-only"
            } else {
                "s-table"
            };
            let mut table = VElement::new("table").attr("class", cls);
            if *show_head && !columns.is_empty() {
                let mut tr = VElement::new("tr");
                for col in columns {
                    let mut th = VElement::new("th").text(col.title.as_str());
                    if col.align == ColumnAlign::Right {
                        th = th.attr("class", "s-align-r");
                    }
                    tr = tr.child(th.into_node());
                }
                table = table.child(VElement::new("thead").child(tr.into_node()).into_node());
            }
            let mut tbody = VElement::new("tbody");
            for row in rows {
                let mut tr = VElement::new("tr");
                for (i, cell) in row.iter().enumerate() {
                    let mut td = VElement::new("td");
                    if columns
                        .get(i)
                        .is_some_and(|c| c.align == ColumnAlign::Right)
                    {
                        td = td.attr("class", "s-align-r");
                    }
                    append_line_vnodes(&mut td, cell);
                    tr = tr.child(td.into_node());
                }
                tbody = tbody.child(tr.into_node());
            }
            table.child(tbody.into_node()).into_node()
        }
        Element::Panel {
            title,
            frame,
            child,
            ..
        } => {
            let cls = match frame {
                PanelFrame::Bordered => "s-panel",
                PanelFrame::Tinted => "s-panel s-frame-tinted",
                PanelFrame::Accent(_) => "s-panel s-frame-accent",
                PanelFrame::Plain => "s-panel s-frame-plain",
            };
            let mut el = VElement::new("section").attr("class", cls);
            if let Some(t) = title {
                el = el.child(
                    VElement::new("h3")
                        .attr("class", "s-type-label")
                        .text(t.as_str())
                        .into_node(),
                );
            }
            el.child(build_element_vdom(child, ui)).into_node()
        }
        Element::Rule { label, .. } => {
            if let Some(l) = label {
                VElement::new("div")
                    .attr("role", "separator")
                    .attr("aria-label", l.as_str())
                    .attr("class", "s-type-caption")
                    .text(l.as_str())
                    .into_node()
            } else {
                VElement::new("hr").attr("class", "s-rule").into_node()
            }
        }
        Element::Pill { label, tone } => VElement::new("span")
            .attr("class", format!("s-pill {}", tone_class(*tone)))
            .text(label.as_str())
            .into_node(),
        Element::Status { mark, label } => VElement::new("span")
            .attr("class", format!("s-status {}", tone_class(mark.tone())))
            .child(
                VElement::new("span")
                    .attr("aria-hidden", "true")
                    .text(Glyphs::Unicode.mark(*mark).to_string())
                    .into_node(),
            )
            .text(label.as_str())
            .into_node(),
        Element::Bar { label, segments } => {
            let total = segments.iter().map(|s| s.count).sum::<u64>().max(1);
            let mut bar = VElement::new("div")
                .attr("class", "s-bar")
                .attr("role", "img")
                .attr("aria-label", label.as_str());
            for seg in segments {
                let pct = ((seg.count as f64 / total as f64) * 100.0).max(1.0);
                bar = bar.child(
                    VElement::new("span")
                        .attr("class", "s-bar-seg")
                        .attr(
                            "style",
                            format!("flex:{pct:.2} 0 0;background:{}", tone_var(seg.tone)),
                        )
                        .attr("title", format!("{}: {}", seg.label, seg.count))
                        .into_node(),
                );
            }
            bar.into_node()
        }
        Element::Spark {
            label,
            values,
            tone,
        } => {
            let w = (values.len().max(2) as f32) * 8.0;
            let h = 24.0f32;
            let max_v = values
                .iter()
                .copied()
                .fold(0.0f64, f64::max)
                .max(f64::EPSILON);
            let mut pts = String::new();
            for (i, v) in values.iter().enumerate() {
                let x = (i as f32) * 8.0 + 4.0;
                let y = h - ((*v / max_v) as f32 * (h - 4.0)) - 2.0;
                if !pts.is_empty() {
                    pts.push(' ');
                }
                let _ = write!(pts, "{x:.1},{y:.1}");
            }
            VElement::svg("svg")
                .attr("class", "s-svg")
                .attr("role", "img")
                .attr("aria-label", label.as_str())
                .attr("viewBox", format!("0 0 {w:.0} {h:.0}"))
                .attr("width", format!("{w:.0}"))
                .attr("height", format!("{h:.0}"))
                .child(
                    VElement::svg("polyline")
                        .attr("fill", "none")
                        .attr("stroke", tone_var(*tone))
                        .attr("stroke-width", "2")
                        .attr("points", pts)
                        .into_node(),
                )
                .into_node()
        }
        Element::SummaryStrip {
            part,
            label,
            denominator,
            segments,
            table,
        } => {
            let mut fig = VElement::new("figure")
                .attr("class", "s-summary-strip")
                .part(part.as_str());
            fig = fig.child(
                VElement::new("figcaption")
                    .attr("class", "s-type-caption")
                    .text(format!("{label} (total {denominator})"))
                    .into_node(),
            );
            let mut track = VElement::new("div").attr("class", "s-strip-track");
            let denom = (*denominator).max(1);
            for seg in segments {
                let pct = ((seg.count as f64 / denom as f64) * 100.0).max(1.0);
                let mut btn = VElement::new("button")
                    .attr("type", "button")
                    .attr("class", "s-bar-seg")
                    .attr("data-pick", "1")
                    .attr(
                        "style",
                        format!("flex:{pct:.2} 0 0;background:{}", tone_var(seg.tone)),
                    )
                    .attr("aria-label", format!("{}: {}", seg.label, seg.count));
                if let Some(p) = &seg.part {
                    btn = btn.part(p.as_str());
                }
                track = track.child(btn.into_node());
            }
            fig.child(track.into_node())
                .child(build_element_vdom(table, ui))
                .into_node()
        }
        Element::Chart {
            part,
            label,
            unit,
            denominator,
            data,
            table,
            ..
        } => {
            let mut fig = VElement::new("figure")
                .attr("class", "s-chart")
                .part(part.as_str());
            fig = fig.child(
                VElement::new("figcaption")
                    .attr("class", "s-type-label")
                    .text(format!("{label} ({unit}, n={denominator})"))
                    .into_node(),
            );
            let max_v = data
                .iter()
                .map(|d| d.value)
                .fold(0.0f64, f64::max)
                .max(f64::EPSILON);
            let mut bars = VElement::new("div").attr("class", "s-stack s-axis-v s-gap-xs");
            for d in data {
                let pct = (d.value / max_v * 100.0).clamp(2.0, 100.0);
                let mut row = VElement::new("button")
                    .attr("type", "button")
                    .attr("class", "s-btn")
                    .attr("data-pick", "1")
                    .attr("aria-label", format!("{}: {}", d.label, d.detail))
                    .child(VElement::new("span").text(d.label.as_str()).into_node())
                    .child(
                        VElement::new("span")
                            .attr(
                                "style",
                                format!(
                                    "display:inline-block;height:0.6rem;width:{pct:.1}%;background:{}",
                                    tone_var(d.tone)
                                ),
                            )
                            .into_node(),
                    )
                    .child(
                        VElement::new("span")
                            .attr("class", "s-type-caption")
                            .text(d.detail.as_str())
                            .into_node(),
                    );
                if let Some(p) = &d.part {
                    row = row.part(p.as_str());
                }
                bars = bars.child(row.into_node());
            }
            fig.child(bars.into_node())
                .child(build_element_vdom(table, ui))
                .into_node()
        }
        Element::Tree { branches } => build_tree_vdom(branches),
        Element::Code {
            part,
            title,
            caption,
            lines,
            ..
        } => {
            let mut fig = VElement::new("figure")
                .attr("class", "s-code")
                .part(part.as_str());
            if title.is_some() || caption.is_some() {
                let mut cap = String::new();
                if let Some(t) = title {
                    cap.push_str(t);
                }
                if let Some(c) = caption {
                    if !cap.is_empty() {
                        cap.push_str(" — ");
                    }
                    cap.push_str(c);
                }
                fig = fig.child(VElement::new("figcaption").text(cap).into_node());
            }
            let (start, end) = virtual_window(
                lines.len(),
                ui.scroll_rows.get(part.as_str()).copied(),
                None,
            );
            let mut ol = VElement::new("ol")
                .attr("class", "s-code-lines")
                .attr("data-virtual-part", part.as_str())
                .attr("data-total-rows", lines.len().to_string())
                .attr("data-window-start", start.to_string())
                .attr("data-window-end", end.to_string());
            if start > 0 {
                ol = ol.child(spacer_li(start, "__surco-spacer-top"));
            }
            for row in &lines[start..end] {
                let mut li = VElement::new("li").attr("class", "s-code-line");
                if row.marked {
                    li = li.attr("data-marked", "true");
                }
                if let Some(p) = &row.part {
                    li = li
                        .part(p.as_str())
                        .attr("data-pick", "1")
                        .attr("tabindex", "-1");
                }
                let num_text = row.number.map_or_else(String::new, |n| n.to_string());
                let mut code_span = VElement::new("code");
                append_line_vnodes(&mut code_span, &row.line);
                li = li
                    .child(
                        VElement::new("span")
                            .attr("class", "s-code-num")
                            .text(num_text)
                            .into_node(),
                    )
                    .child(code_span.into_node());
                if let Some(under) = &row.under {
                    li = li.child(
                        VElement::new("div")
                            .attr("class", "s-code-under")
                            .child(build_element_vdom(under, ui))
                            .into_node(),
                    );
                }
                ol = ol.child(li.into_node());
            }
            if end < lines.len() {
                ol = ol.child(spacer_li(lines.len() - end, "__surco-spacer-bottom"));
            }
            fig.child(ol.into_node()).into_node()
        }
        Element::Drawing { drawing } => build_svg_vdom(drawing, None, None, None),
        Element::Canvas {
            part,
            drawing,
            connecting_from,
        } => {
            let transform = ui.canvas_transforms.get(part.as_str()).copied();
            let rubber = ui.canvas_rubber_band.get(part.as_str()).copied();
            let mut wrap = VElement::new("div")
                .attr("class", "s-canvas-wrap")
                .attr("data-canvas", "1")
                .attr("tabindex", "-1")
                .part(part.as_str());
            if let Some(from) = connecting_from {
                wrap = wrap.child(
                    VElement::new("p")
                        .attr("class", "s-type-caption")
                        .text(format!("connecting from {from}"))
                        .into_node(),
                );
            }
            wrap.child(build_svg_vdom(
                drawing,
                Some(part.as_str()),
                transform,
                rubber,
            ))
            .into_node()
        }
        Element::Art { label, rows } => VElement::new("pre")
            .attr("class", "s-art")
            .attr("role", "img")
            .attr("aria-label", label.as_str())
            .text(rows.join("\n"))
            .into_node(),
        Element::Group { role, label, child } => {
            let (tag, aria_role) = match role {
                GroupRole::Region => ("section", Some("region")),
                GroupRole::Navigation => ("nav", None),
                GroupRole::Status => ("div", Some("status")),
                GroupRole::Alert => ("div", Some("alert")),
                GroupRole::List => ("div", Some("list")),
                GroupRole::Item => ("div", Some("listitem")),
                GroupRole::Dialog => ("div", Some("dialog")),
                GroupRole::Note => ("aside", Some("note")),
                GroupRole::Figure => ("figure", None),
                GroupRole::Heading(_) => ("div", None),
            };
            let mut el = VElement::new(tag);
            if let Some(r) = aria_role {
                el = el.attr("role", r);
            }
            if !label.is_empty() {
                el = el.attr("aria-label", label.as_str());
            }
            el.child(build_element_vdom(child, ui)).into_node()
        }
        Element::Fold {
            part,
            summary,
            open,
            body,
        } => {
            let mut d = VElement::new("details")
                .attr("class", "s-fold")
                .part(part.as_str());
            if *open {
                d = d.attr("open", "");
            }
            d.child(VElement::new("summary").text(summary.as_str()).into_node())
                .child(build_element_vdom(body, ui))
                .into_node()
        }
        Element::Scroll {
            part,
            label,
            sight,
            child,
        } => VElement::new("div")
            .attr("class", "s-scroll")
            .attr("role", "region")
            .attr("aria-label", label.as_str())
            .attr("tabindex", "0")
            .attr("data-sight", encode_sight(*sight))
            .part(part.as_str())
            .child(build_element_vdom(child, ui))
            .into_node(),
        Element::List {
            part,
            label,
            sight,
            items,
        } => {
            let sight_hint = sight_anchor(*sight, items.len());
            let (start, end) = virtual_window(
                items.len(),
                ui.scroll_rows.get(part.as_str()).copied(),
                sight_hint,
            );
            let mut el = VElement::new("div")
                .attr("class", "s-list")
                .attr("role", "listbox")
                .attr("aria-label", label.as_str())
                .attr("data-sight", encode_sight(*sight))
                .attr("data-virtual-part", part.as_str())
                .attr("data-total-rows", items.len().to_string())
                .attr("data-window-start", start.to_string())
                .attr("data-window-end", end.to_string())
                .part(part.as_str());
            if start > 0 {
                el = el.child(spacer_div(start, "__surco-spacer-top"));
            }
            for item in &items[start..end] {
                el = el.child(build_element_vdom(item, ui));
            }
            if end < items.len() {
                el = el.child(spacer_div(items.len() - end, "__surco-spacer-bottom"));
            }
            el.into_node()
        }
        Element::Stream {
            part,
            label,
            sight,
            rows,
        } => {
            let sight_hint = sight_anchor(*sight, rows.len());
            let (start, end) = virtual_window(
                rows.len(),
                ui.scroll_rows.get(part.as_str()).copied(),
                sight_hint,
            );
            let mut el = VElement::new("div")
                .attr("class", "s-stream")
                .attr("role", "log")
                .attr("aria-live", "polite")
                .attr("aria-label", label.as_str())
                .attr("data-sight", encode_sight(*sight))
                .attr("data-virtual-part", part.as_str())
                .attr("data-total-rows", rows.len().to_string())
                .attr("data-window-start", start.to_string())
                .attr("data-window-end", end.to_string())
                .part(part.as_str());
            if start > 0 {
                el = el.child(spacer_div(start, "__surco-spacer-top"));
            }
            for row in &rows[start..end] {
                el = el.child(build_element_vdom(row, ui));
            }
            if end < rows.len() {
                el = el.child(spacer_div(rows.len() - end, "__surco-spacer-bottom"));
            }
            el.into_node()
        }
        Element::Split {
            part,
            ratio_percent,
            resizable,
            primary,
            secondary,
            ..
        } => {
            let ratio = ui
                .split_ratios
                .get(part.as_str())
                .copied()
                .unwrap_or(*ratio_percent)
                .clamp(15, 85);
            let cls = if *resizable {
                "s-split s-split-resizable"
            } else {
                "s-split"
            };
            let mut el = VElement::new("div")
                .attr("class", cls)
                .attr("style", format!("--s-split-ratio:{ratio}%"))
                .part(part.as_str())
                .child(build_element_vdom(primary, ui));
            if *resizable {
                el = el.child(
                    VElement::new("div")
                        .attr("class", "s-split-handle")
                        .attr("role", "separator")
                        .attr("aria-orientation", "vertical")
                        .attr("aria-valuenow", ratio.to_string())
                        .attr("data-split-part", part.as_str())
                        .into_node(),
                );
            }
            el.child(build_element_vdom(secondary, ui)).into_node()
        }
        Element::Grid {
            min_column_ch,
            gap,
            children,
        } => {
            let mut cls = String::from("s-grid");
            if let Some(g) = space_class(*gap) {
                cls.push(' ');
                cls.push_str(g);
            }
            let mut el = VElement::new("div").attr("class", cls).attr(
                "style",
                format!("--s-grid-min:{}ch", (*min_column_ch).max(8)),
            );
            for child in children {
                el = el.child(build_element_vdom(child, ui));
            }
            el.into_node()
        }
        Element::Button {
            part,
            label,
            stroke,
            primary,
        } => {
            let key_text = stroke.label(Glyphs::Unicode);
            let cls = if *primary { "s-btn s-primary" } else { "s-btn" };
            VElement::new("button")
                .attr("type", "button")
                .attr("class", cls)
                .attr("aria-keyshortcuts", key_text.as_str())
                .attr("data-stroke", encode_stroke(*stroke))
                .part(part.as_str())
                .child(VElement::new("kbd").text(key_text).into_node())
                .text(label.as_str())
                .into_node()
        }
        Element::Pick {
            part,
            label,
            selected,
            content,
        } => VElement::new("div")
            .attr("class", "s-pick")
            .attr("role", "option")
            .attr("tabindex", "0")
            .attr("data-pick", "1")
            .attr("aria-label", label.as_str())
            .attr("aria-selected", if *selected { "true" } else { "false" })
            .part(part.as_str())
            .child(build_element_vdom(content, ui))
            .into_node(),
        Element::Field {
            part,
            label,
            value,
            hint,
            multiline,
            ..
        } => {
            let input_id = part_dom_id("sf", part.as_str());
            let mut wrap = VElement::new("div")
                .attr("class", "s-field")
                .key(format!("{}/wrap", part.as_str()));
            wrap = wrap.child(
                VElement::new("label")
                    .attr("for", input_id.as_str())
                    .attr("class", "s-type-label")
                    .text(label.as_str())
                    .into_node(),
            );
            let field_el = if *multiline {
                VElement::new("textarea")
                    .attr("id", input_id)
                    .attr("placeholder", hint.as_str())
                    .attr("data-field", "1")
                    .attr("data-value", value.as_str())
                    .part(part.as_str())
                    .text(value.as_str())
            } else {
                VElement::new("input")
                    .attr("type", "text")
                    .attr("id", input_id)
                    .attr("placeholder", hint.as_str())
                    .attr("data-field", "1")
                    .attr("value", value.as_str())
                    .part(part.as_str())
            };
            wrap.child(field_el.into_node()).into_node()
        }
        Element::Select {
            part,
            label,
            selected,
            options,
            style,
            hint,
            placeholder,
        } => {
            let has_selection =
                !selected.is_empty() && options.iter().any(|o| o.value == *selected);
            match style {
                SelectStyle::Chips => {
                    let mut group = VElement::new("div")
                        .attr("class", "s-select-chips")
                        .attr("role", "radiogroup")
                        .attr("aria-label", label.as_str())
                        .part(part.as_str());
                    for (idx, opt) in options.iter().enumerate() {
                        let is_sel = has_selection && opt.value == *selected;
                        let tab_index = if is_sel || (!has_selection && idx == 0) {
                            "0"
                        } else {
                            "-1"
                        };
                        let btn = VElement::new("button")
                            .attr("type", "button")
                            .attr("class", "s-chip")
                            .attr("role", "radio")
                            .attr("tabindex", tab_index)
                            .attr("aria-checked", if is_sel { "true" } else { "false" })
                            .attr("data-select-chip", "1")
                            .attr("data-part", part.as_str())
                            .attr("data-value", opt.value.as_str())
                            .text(opt.label.as_str());
                        group = group.child(btn.into_node());
                    }
                    let mut wrap = VElement::new("div")
                        .attr("class", "s-select")
                        .key(format!("{}/wrap", part.as_str()))
                        .child(
                            VElement::new("span")
                                .attr("class", "s-type-label")
                                .text(label.as_str())
                                .into_node(),
                        )
                        .child(group.into_node());
                    if !has_selection
                        && let Some(p) = placeholder.as_deref().filter(|s| !s.is_empty())
                    {
                        wrap = wrap.child(
                            VElement::new("span")
                                .attr("class", "s-type-caption s-select-placeholder")
                                .text(p)
                                .into_node(),
                        );
                    }
                    if let Some(h) = hint.as_deref().filter(|s| !s.is_empty()) {
                        wrap = wrap.child(
                            VElement::new("span")
                                .attr("class", "s-type-caption")
                                .text(h)
                                .into_node(),
                        );
                    }
                    wrap.into_node()
                }
                SelectStyle::Dropdown => {
                    let id = part_dom_id("ss", part.as_str());
                    let mut sel = VElement::new("select")
                        .attr("id", id.as_str())
                        .attr("data-select", "1")
                        .attr(
                            "data-selected",
                            if has_selection { selected.as_str() } else { "" },
                        )
                        .part(part.as_str());
                    if !has_selection {
                        let p = placeholder
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("—");
                        sel = sel.child(
                            VElement::new("option")
                                .attr("value", "")
                                .attr("disabled", "")
                                .attr("selected", "")
                                .text(p)
                                .into_node(),
                        );
                    }
                    for opt in options {
                        let mut o = VElement::new("option")
                            .attr("value", opt.value.as_str())
                            .text(opt.label.as_str());
                        if has_selection && opt.value == *selected {
                            o = o.attr("selected", "");
                        }
                        sel = sel.child(o.into_node());
                    }
                    let mut wrap = VElement::new("div")
                        .attr("class", "s-select")
                        .key(format!("{}/wrap", part.as_str()))
                        .child(
                            VElement::new("label")
                                .attr("for", id)
                                .attr("class", "s-type-label")
                                .text(label.as_str())
                                .into_node(),
                        )
                        .child(sel.into_node());
                    if let Some(h) = hint.as_deref().filter(|s| !s.is_empty()) {
                        wrap = wrap.child(
                            VElement::new("span")
                                .attr("class", "s-type-caption")
                                .text(h)
                                .into_node(),
                        );
                    }
                    wrap.into_node()
                }
            }
        }
        Element::Toggle {
            part,
            label,
            hint,
            checked,
        } => {
            let id = part_dom_id("st", part.as_str());
            let mut inp = VElement::new("input")
                .attr("type", "checkbox")
                .attr("role", "switch")
                .attr("id", id.as_str())
                .attr("data-toggle", "1")
                .attr("aria-checked", if *checked { "true" } else { "false" })
                .part(part.as_str());
            if *checked {
                inp = inp.attr("checked", "");
            }
            let mut wrap = VElement::new("div")
                .attr("class", "s-toggle")
                .key(format!("{}/wrap", part.as_str()))
                .child(inp.into_node())
                .child(
                    VElement::new("label")
                        .attr("for", id)
                        .text(label.as_str())
                        .into_node(),
                );
            if let Some(h) = hint.as_deref().filter(|s| !s.is_empty()) {
                wrap = wrap.child(
                    VElement::new("span")
                        .attr("class", "s-type-caption")
                        .text(h)
                        .into_node(),
                );
            }
            wrap.into_node()
        }
        Element::Copy { part, command } => VElement::new("div")
            .attr("class", "s-copy")
            .part(part.as_str())
            .child(VElement::new("code").text(command.as_str()).into_node())
            .child(
                VElement::new("button")
                    .attr("type", "button")
                    .attr("class", "s-btn")
                    .attr("data-copy", command.as_str())
                    .attr("aria-label", format!("copy {command}"))
                    .text("Copy")
                    .into_node(),
            )
            .into_node(),
        Element::Memo {
            part,
            revision,
            child,
        } => {
            let mut el = VElement::new("div")
                .attr("class", "s-memo")
                .attr("data-memo-rev", revision.to_string())
                .part(part.as_str());
            el.memo = Some((part.as_str().to_string(), *revision));
            el.child(build_element_vdom(child, ui)).into_node()
        }
    }
}

fn encode_sight(sight: BoxSight) -> String {
    match sight {
        BoxSight::Start => "start".to_string(),
        BoxSight::End => "end".to_string(),
        BoxSight::Row(r) => format!("row:{r}"),
        BoxSight::Pointer(p) => format!("ptr:{p}"),
    }
}

pub(crate) fn sight_anchor(sight: BoxSight, total: usize) -> Option<usize> {
    match sight {
        BoxSight::Start => None,
        BoxSight::Row(r) => Some(r.min(total.saturating_sub(1))),
        BoxSight::End => Some(total.saturating_sub(1)),
        BoxSight::Pointer(p) => Some(p.min(total.saturating_sub(1))),
    }
}

pub(crate) fn virtual_window(
    total: usize,
    scroll_row: Option<usize>,
    pointer: Option<usize>,
) -> (usize, usize) {
    if total <= VIRTUALIZE_THRESHOLD {
        return (0, total);
    }
    let anchor = scroll_row.or(pointer).unwrap_or(0);
    let half = VIRTUAL_WINDOW_ROWS / 2;
    let start = anchor
        .saturating_sub(half)
        .min(total.saturating_sub(VIRTUAL_WINDOW_ROWS));
    let end = (start + VIRTUAL_WINDOW_ROWS).min(total);
    (start, end)
}

fn spacer_div(rows: usize, key: &str) -> VNode {
    VElement::new("div")
        .key(key)
        .attr("aria-hidden", "true")
        .attr(
            "style",
            format!(
                "height:{:.2}rem;flex:0 0 auto",
                rows as f32 * VIRTUAL_ROW_REM
            ),
        )
        .into_node()
}

fn spacer_li(rows: usize, key: &str) -> VNode {
    VElement::new("li")
        .key(key)
        .attr("aria-hidden", "true")
        .attr(
            "style",
            format!("height:{:.2}rem", rows as f32 * VIRTUAL_ROW_REM),
        )
        .into_node()
}

fn build_tree_vdom(branches: &[TreeBranch]) -> VNode {
    let mut ul = VElement::new("ul").attr("class", "s-tree");
    for b in branches {
        let mut li = VElement::new("li");
        append_line_vnodes(&mut li, &b.label);
        if !b.children.is_empty() {
            li = li.child(build_tree_vdom(&b.children));
        }
        ul = ul.child(li.into_node());
    }
    ul.into_node()
}

fn build_svg_vdom(
    drawing: &PlacedDrawing,
    canvas_part: Option<&str>,
    transform: Option<(f32, f32, f32)>,
    rubber_band: Option<(f32, f32, f32, f32)>,
) -> VNode {
    let scale = 9.0f32;
    let w = (drawing.width * scale).max(200.0);
    let h = (drawing.height * scale).max(120.0);
    let mut svg = VElement::svg("svg")
        .attr("class", "s-svg")
        .attr("role", "img")
        .attr("aria-label", drawing.summary.as_str())
        .attr("viewBox", format!("0 0 {w:.0} {h:.0}"));
    if let Some(cp) = canvas_part {
        svg = svg.attr("data-canvas-svg", cp);
    }

    let mut viewport = VElement::svg("g");
    if let Some((px, py, zoom)) = transform {
        viewport = viewport.attr(
            "transform",
            format!("translate({px:.1} {py:.1}) scale({zoom:.3})"),
        );
    }

    for edge in &drawing.edges {
        let mut pts = String::new();
        for (x, y) in &edge.points {
            if !pts.is_empty() {
                pts.push(' ');
            }
            let _ = write!(pts, "{:.1},{:.1}", x * scale, y * scale);
        }
        let mut g = VElement::svg("g")
            .attr("tabindex", "0")
            .attr("data-canvas-edge", edge.id.as_str())
            .attr(
                "aria-label",
                edge.label.as_deref().unwrap_or(edge.id.as_str()),
            );
        let mut poly = VElement::svg("polyline")
            .attr("fill", "none")
            .attr(
                "stroke",
                if edge.selected {
                    "var(--s-focus)"
                } else {
                    "var(--s-muted)"
                },
            )
            .attr("stroke-width", if edge.thick { "2.5" } else { "1.5" })
            .attr("points", pts);
        if edge.dotted {
            poly = poly.attr("stroke-dasharray", "4 4");
        }
        g = g.child(poly.into_node());
        if let (Some(lbl), Some((lx, ly, _, _))) = (&edge.label, edge.label_at) {
            g = g.child(
                VElement::svg("text")
                    .attr("x", format!("{:.1}", lx * scale))
                    .attr("y", format!("{:.1}", ly * scale + 12.0))
                    .attr("fill", "var(--s-ink)")
                    .attr("font-size", "12")
                    .text(lbl.as_str())
                    .into_node(),
            );
        }
        viewport = viewport.child(g.into_node());
    }

    for b in &drawing.boxes {
        let x = b.x * scale;
        let y = b.y * scale;
        let bw = (b.width * scale).max(40.0);
        let bh = (b.height * scale).max(24.0);
        let mut g = VElement::svg("g")
            .attr("tabindex", "0")
            .attr("role", "button")
            .attr("data-canvas-box", b.id.as_str())
            .attr("aria-label", b.label.as_str());
        if b.selected {
            g = g.attr("aria-pressed", "true");
        }
        g = g
            .child(
                VElement::svg("rect")
                    .attr("x", format!("{x:.1}"))
                    .attr("y", format!("{y:.1}"))
                    .attr("width", format!("{bw:.1}"))
                    .attr("height", format!("{bh:.1}"))
                    .attr("rx", if b.rounded { "8" } else { "3" })
                    .attr("fill", "var(--s-panel)")
                    .attr(
                        "stroke",
                        if b.selected {
                            "var(--s-focus)"
                        } else {
                            "var(--s-rule)"
                        },
                    )
                    .attr("stroke-width", if b.selected { "2" } else { "1" })
                    .into_node(),
            )
            .child(
                VElement::svg("text")
                    .attr("x", format!("{:.1}", x + 8.0))
                    .attr("y", format!("{:.1}", y + bh * 0.6))
                    .attr("fill", "var(--s-ink)")
                    .attr("font-size", "12")
                    .text(b.label.as_str())
                    .into_node(),
            );
        if canvas_part.is_some() && !b.group {
            // Output connection port on right edge of each canvas node.
            g = g.child(
                VElement::svg("circle")
                    .attr("class", "s-canvas-port")
                    .attr("cx", format!("{:.1}", x + bw))
                    .attr("cy", format!("{:.1}", y + bh * 0.5))
                    .attr("r", "5")
                    .attr("data-canvas-port", b.id.as_str())
                    .into_node(),
            );
        }
        viewport = viewport.child(g.into_node());
    }

    if let Some((x1, y1, x2, y2)) = rubber_band {
        viewport = viewport.child(
            VElement::svg("line")
                .attr("class", "s-canvas-rubber")
                .attr("x1", format!("{x1:.1}"))
                .attr("y1", format!("{y1:.1}"))
                .attr("x2", format!("{x2:.1}"))
                .attr("y2", format!("{y2:.1}"))
                .into_node(),
        );
    }

    svg.child(viewport.into_node()).into_node()
}

fn append_line_vnodes(parent: &mut VElement, line: &Line) {
    for span in line.spans() {
        let mut cls = String::from(tone_class(span.tone));
        if let Some(fill) = span.fill.or_else(|| line.fill())
            && let Some(fc) = fill_class(fill)
        {
            cls.push(' ');
            cls.push_str(fc);
        }
        if let Some(link) = &span.link {
            let href = match link.target() {
                Target::Web(u) | Target::Mail(u) => u.to_string(),
                Target::File(p) => format!("file://{}", p.display()),
                Target::Within(a) => format!("#{a}"),
            };
            parent.children.push(
                VElement::new("a")
                    .attr("class", cls)
                    .attr("href", href)
                    .text(span.text.as_str())
                    .into_node(),
            );
        } else {
            parent.children.push(
                VElement::new("span")
                    .attr("class", cls)
                    .text(span.text.as_str())
                    .into_node(),
            );
        }
    }
}

const fn type_role_class(role: TypeRole) -> &'static str {
    match role {
        TypeRole::Title1 => "s-type-title1",
        TypeRole::Title2 => "s-type-title2",
        TypeRole::Title3 => "s-type-title3",
        TypeRole::Body => "s-type-body",
        TypeRole::Label => "s-type-label",
        TypeRole::Caption => "s-type-caption",
        TypeRole::Code => "s-type-code",
    }
}

const fn space_class(space: Space) -> Option<&'static str> {
    match space {
        Space::None => None,
        Space::Xs => Some("s-gap-xs"),
        Space::Sm => Some("s-gap-sm"),
        Space::Md => Some("s-gap-md"),
        Space::Lg => Some("s-gap-lg"),
        Space::Xl => Some("s-gap-xl"),
        Space::Xxl => Some("s-gap-xxl"),
    }
}

const fn tone_class(tone: Tone) -> &'static str {
    match tone {
        Tone::Plain => "s-tone-plain",
        Tone::Strong => "s-tone-strong",
        Tone::Muted => "s-tone-muted",
        Tone::Faint => "s-tone-faint",
        Tone::Done => "s-tone-done",
        Tone::Failed => "s-tone-failed",
        Tone::Running => "s-tone-running",
        Tone::NeedsYou => "s-tone-needs",
        Tone::Caution => "s-tone-caution",
        Tone::Added => "s-tone-added",
        Tone::Removed => "s-tone-removed",
        Tone::Command => "s-tone-command",
        Tone::Code(Syntax::Keyword) => "s-syn-keyword",
        Tone::Code(Syntax::Type) => "s-syn-type",
        Tone::Code(Syntax::Function) => "s-syn-function",
        Tone::Code(Syntax::Text) => "s-syn-text",
        Tone::Code(Syntax::Number) => "s-syn-number",
        Tone::Code(Syntax::Comment) => "s-syn-comment",
        Tone::Code(Syntax::Attribute) => "s-syn-attribute",
        Tone::Code(Syntax::Macro) => "s-syn-macro",
    }
}

const fn tone_var(tone: Tone) -> &'static str {
    match tone {
        Tone::Done | Tone::Added => "var(--s-done)",
        Tone::Failed | Tone::Removed => "var(--s-failed)",
        Tone::Running => "var(--s-running)",
        Tone::NeedsYou => "var(--s-needs)",
        Tone::Caution => "var(--s-caution)",
        Tone::Strong | Tone::Command => "var(--s-strong)",
        Tone::Muted | Tone::Faint => "var(--s-muted)",
        Tone::Plain | Tone::Code(_) => "var(--s-ink)",
    }
}

const fn fill_class(fill: Fill) -> Option<&'static str> {
    match fill {
        Fill::Tint => Some("s-fill-tint"),
        Fill::Selection => Some("s-fill-selection"),
        Fill::Code => Some("s-fill-code"),
        Fill::Added => Some("s-fill-added"),
        Fill::Removed => Some("s-fill-removed"),
        Fill::Pill => None,
    }
}

/// Metrics returned by [`patch_vnode`] to verify `Memo` skips and focused-node stability.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PatchMetrics {
    pub memo_skips: usize,
    pub nodes_replaced: usize,
    pub focused_node_moved: bool,
}

/// Applies an in-place keyed diff transforming `current` into `next` while:
/// 1. skipping any `Memo` subtree whose `(part, revision)` is unchanged (`O(1)`), and
/// 2. never detaching or moving the child matching `focused_part` (moving siblings around it).
pub fn patch_vnode(
    current: &mut VNode,
    next: &VNode,
    focused_part: Option<&str>,
    metrics: &mut PatchMetrics,
) {
    match (current, next) {
        (VNode::Text(cur_t), VNode::Text(next_t)) => {
            if cur_t != next_t {
                *cur_t = next_t.clone();
            }
        }
        (VNode::Element(cur_el), VNode::Element(next_el))
            if cur_el.tag == next_el.tag && cur_el.svg == next_el.svg =>
        {
            if cur_el.memo.is_some() && cur_el.memo == next_el.memo {
                metrics.memo_skips += 1;
                return;
            }
            cur_el.part = next_el.part.clone();
            cur_el.key = next_el.key.clone();
            cur_el.memo = next_el.memo.clone();
            if cur_el.attrs != next_el.attrs {
                cur_el.attrs = next_el.attrs.clone();
            }
            patch_children(
                &mut cur_el.children,
                &next_el.children,
                focused_part,
                metrics,
            );
        }
        (cur, next_node) => {
            if focused_part.is_some_and(|fp| vnode_contains_part(cur, fp)) {
                metrics.focused_node_moved = true;
            }
            *cur = next_node.clone();
            metrics.nodes_replaced += 1;
        }
    }
}

fn part_dom_id(prefix: &str, part: &str) -> String {
    format!("{prefix}-{}", part.replace('-', "--").replace('/', "-"))
}

/// Returns `true` if `node` or any descendant carries `part` as its `PartId`.
#[must_use]
pub fn vnode_contains_part(node: &VNode, target: &str) -> bool {
    match node {
        VNode::Text(_) => false,
        VNode::Element(el) => {
            el.part.as_deref() == Some(target)
                || el
                    .children
                    .iter()
                    .any(|child| vnode_contains_part(child, target))
        }
    }
}

fn node_key(node: &VNode) -> Option<&str> {
    match node {
        VNode::Element(el) => el.reconciliation_key(),
        VNode::Text(_) => None,
    }
}

fn patch_children(
    current: &mut Vec<VNode>,
    next: &[VNode],
    focused_part: Option<&str>,
    metrics: &mut PatchMetrics,
) {
    // Build a lookup of keyed nodes in `current`, plus unkeyed queue in original order.
    let mut keyed: HashMap<String, VNode> = HashMap::new();
    let mut unkeyed: Vec<VNode> = Vec::new();
    for child in current.drain(..) {
        if let Some(k) = node_key(&child) {
            keyed.insert(k.to_string(), child);
        } else {
            unkeyed.push(child);
        }
    }
    let mut unkeyed_iter = unkeyed.into_iter();
    let mut rebuilt = Vec::with_capacity(next.len());

    for target in next {
        if let Some(k) = node_key(target) {
            if let Some(mut existing) = keyed.remove(k) {
                patch_vnode(&mut existing, target, focused_part, metrics);
                rebuilt.push(existing);
            } else {
                rebuilt.push(target.clone());
                metrics.nodes_replaced += 1;
            }
        } else if let Some(mut existing) = unkeyed_iter.next() {
            patch_vnode(&mut existing, target, focused_part, metrics);
            rebuilt.push(existing);
        } else {
            rebuilt.push(target.clone());
            metrics.nodes_replaced += 1;
        }
    }

    *current = rebuilt;
}

/// Computes viewport-clamped `(left, top)` CSS pixel coordinates for an anchored
/// [`OverlayKind::Popover`].
///
/// Prefers placing the popover just below `anchor` aligned to its left edge,
/// flips above `anchor` if space below would clip the bottom edge, and clamps
/// both axes inside `(vw, vh)` with an 8 px margin. Falls back to top-right
/// when `anchor` is `None`.
#[cfg(any(target_arch = "wasm32", test))]
#[must_use]
pub(crate) fn clamp_popover_position(
    anchor: Option<(f64, f64, f64, f64)>,
    pop_w: f64,
    pop_h: f64,
    vw: f64,
    vh: f64,
) -> (f64, f64) {
    const MARGIN: f64 = 8.0;
    const GAP: f64 = 6.0;

    let vw = if vw.is_finite() && vw > 0.0 {
        vw
    } else {
        1024.0
    };
    let vh = if vh.is_finite() && vh > 0.0 {
        vh
    } else {
        768.0
    };
    let pw = if pop_w.is_finite() && pop_w > 0.0 {
        pop_w.min(vw)
    } else {
        260.0_f64.min(vw)
    };
    let ph = if pop_h.is_finite() && pop_h > 0.0 {
        pop_h.min(vh)
    } else {
        140.0_f64.min(vh)
    };
    let margin_x = MARGIN.min(((vw - pw) * 0.5).max(0.0));
    let margin_y = MARGIN.min(((vh - ph) * 0.5).max(0.0));
    let max_left = (vw - pw - margin_x).max(margin_x);
    let max_top = (vh - ph - margin_y).max(margin_y);

    let valid_anchor =
        anchor.filter(|(l, t, _, b)| l.is_finite() && t.is_finite() && b.is_finite());
    let Some((a_left, a_top, _a_right, a_bottom)) = valid_anchor else {
        let fallback_left = (vw - pw - 24.0).clamp(margin_x, max_left);
        let fallback_top = 48.0_f64.clamp(margin_y, max_top);
        return (fallback_left.round(), fallback_top.round());
    };

    let left = a_left.clamp(margin_x, max_left);
    let below = a_bottom + GAP;
    let above = a_top - GAP - ph;
    let top = if below + ph + margin_y <= vh {
        below.clamp(margin_y, max_top)
    } else if above >= margin_y {
        above.min(max_top)
    } else {
        below.clamp(margin_y, max_top)
    };
    (left.round(), top.round())
}

#[cfg(test)]
mod tests {
    use super::*;
    use surco_catalog::StudioApp;
    use surco_core::boxes::Boxes;
    use surco_core::components::Prose;
    use surco_core::{App, Doc, Input, Posture, Stroke, View};

    #[test]
    fn patching_every_consecutive_studio_view_equals_fresh_render() {
        let mut app = StudioApp::new();
        let view = View {
            posture: Posture::Web,
            beside: true,
            ..View::default()
        };
        let _ = app.update(Input::Posture(Posture::Web));
        let boxes_ctx = Boxes::default();
        let ui = HostUiState::default();

        let mut live = build_screen_vdom(&app.view(&view).boxes(&boxes_ctx), &ui);
        let inputs = [
            Input::Key(Stroke::Down),
            Input::Key(Stroke::Tab),
            Input::Key(Stroke::Char('s')),
            Input::Key(Stroke::Char('i')),
            Input::Key(Stroke::Decline),
            Input::Key(Stroke::Char('o')),
            Input::Key(Stroke::Decline),
            Input::Key(Stroke::Char('?')),
            Input::Key(Stroke::Decline),
            Input::Key(Stroke::Char('d')),
        ];
        for input in inputs {
            let _ = app.update(input);
            let fresh = build_screen_vdom(&app.view(&view).boxes(&boxes_ctx), &ui);
            let mut metrics = PatchMetrics::default();
            patch_vnode(&mut live, &fresh, None, &mut metrics);
            assert_eq!(live, fresh, "patched tree diverged from fresh render");
        }
    }

    #[test]
    fn memo_skips_unchanged_subtree_in_o1_and_preserves_focused_sibling() {
        let boxes_ctx = Boxes::default();
        let ui = HostUiState::default();
        let doc1 = Doc::new()
            .with(Prose::new("before"))
            .memo("stable", 7, || Prose::new("cached content"));
        let doc2 = Doc::new()
            .with(Prose::new("before-updated"))
            .with(Prose::new("inserted"))
            .memo("stable", 7, || Prose::new("cached content"));

        let mut tree = build_element_vdom(&doc1.boxes(&boxes_ctx), &ui);
        let target = build_element_vdom(&doc2.boxes(&boxes_ctx), &ui);
        let mut metrics = PatchMetrics::default();
        patch_vnode(&mut tree, &target, Some("stable"), &mut metrics);
        assert_eq!(tree, target);
        assert!(metrics.memo_skips >= 1, "expected O(1) Memo skip");
        assert!(
            !metrics.focused_node_moved,
            "focused node must not be replaced"
        );
    }

    #[test]
    fn select_chips_dropdown_and_toggle_vdom_patch_cleanly() {
        use surco_core::components::{Select, SelectStyle, Toggle};

        let boxes_ctx = Boxes::default();
        let ui = HostUiState::default();

        let doc_a = Doc::new()
            .with_named(
                "channel",
                Select::new("Channel", [("stable", "Stable"), ("beta", "Beta")])
                    .style(SelectStyle::Chips)
                    .unselected()
                    .placeholder("Choose channel")
                    .hint("Release cadence"),
            )
            .with_named(
                "target",
                Select::new("Target", [("dev", "Development"), ("prod", "Production")])
                    .style(SelectStyle::Dropdown)
                    .unselected()
                    .placeholder("Choose target")
                    .hint("Environment"),
            )
            .with_named("dry", Toggle::new("Dry run", false).hint("safe preview"));

        let doc_b = Doc::new()
            .with_named(
                "channel",
                Select::new("Channel", [("stable", "Stable"), ("beta", "Beta")])
                    .style(SelectStyle::Chips)
                    .selected("beta")
                    .placeholder("Choose channel")
                    .hint("Release cadence"),
            )
            .with_named(
                "target",
                Select::new("Target", [("dev", "Development"), ("prod", "Production")])
                    .style(SelectStyle::Dropdown)
                    .selected("prod")
                    .placeholder("Choose target")
                    .hint("Environment"),
            )
            .with_named("dry", Toggle::new("Dry run", true).hint("safe preview"));

        let mut tree = build_element_vdom(&doc_a.boxes(&boxes_ctx), &ui);
        let target = build_element_vdom(&doc_b.boxes(&boxes_ctx), &ui);

        // Verify initial Chips radiogroup & Dropdown placeholder attributes.
        let VNode::Element(root) = &tree else {
            panic!("expected stack element");
        };
        let VNode::Element(chips_wrap) = &root.children[0] else {
            panic!("expected chips wrapper");
        };
        let VNode::Element(radiogroup) = &chips_wrap.children[1] else {
            panic!("expected radiogroup");
        };
        assert_eq!(radiogroup.attr_value("role"), Some("radiogroup"));
        assert_eq!(radiogroup.attr_value("data-part"), Some("channel/select"));
        assert_eq!(radiogroup.children.len(), 2);
        let VNode::Element(chip0) = &radiogroup.children[0] else {
            panic!("expected chip button");
        };
        assert_eq!(chip0.tag, "button");
        assert_eq!(chip0.attr_value("role"), Some("radio"));
        assert_eq!(chip0.attr_value("aria-checked"), Some("false"));
        assert_eq!(chip0.attr_value("data-select-chip"), Some("1"));
        assert_eq!(chip0.attr_value("data-part"), Some("channel/select"));
        assert_eq!(chip0.attr_value("data-value"), Some("stable"));

        let mut metrics = PatchMetrics::default();
        patch_vnode(&mut tree, &target, Some("channel/select"), &mut metrics);
        assert_eq!(tree, target);
        assert!(!metrics.focused_node_moved);
    }

    #[test]
    fn inserting_sibling_above_named_controls_preserves_keyed_nodes_and_focus() {
        use surco_core::Line;
        use surco_core::components::{Select, SelectStyle, Toggle, TypedAnswer, TypedRow};

        let boxes_ctx = Boxes::default();
        let ui = HostUiState::default();

        let make_controls = |with_banner: bool| {
            let mut doc = Doc::new();
            if with_banner {
                doc = doc.with(Prose::new("Inserted validation banner"));
            }
            doc.with_named(
                "channel",
                Select::new("Channel", [("stable", "Stable"), ("beta", "Beta")])
                    .style(SelectStyle::Chips),
            )
            .with_named("dry", Toggle::new("Dry run", false))
            .with_named(
                "tag",
                TypedAnswer::new(Line::new().plain("Tag"), TypedRow::new("> ").before("v0.3"))
                    .hint("semantic version"),
            )
        };

        let mut tree = build_element_vdom(&make_controls(false).boxes(&boxes_ctx), &ui);
        let target = build_element_vdom(&make_controls(true).boxes(&boxes_ctx), &ui);
        let mut metrics = PatchMetrics::default();
        patch_vnode(&mut tree, &target, Some("tag/field"), &mut metrics);
        assert_eq!(tree, target);
        assert_eq!(
            metrics.nodes_replaced, 1,
            "only the newly inserted banner should be created; keyed Select/Toggle/TypedAnswer must patch in-place"
        );
        assert!(
            !metrics.focused_node_moved,
            "focused field wrapper must never be replaced"
        );
    }

    #[test]
    fn popover_position_clamps_right_and_flips_or_clamps_bottom() {
        // Normal placement below anchor.
        let (l, t) = clamp_popover_position(
            Some((100.0, 120.0, 220.0, 148.0)),
            280.0,
            140.0,
            1280.0,
            820.0,
        );
        assert_eq!(l, 100.0);
        assert_eq!(t, 154.0);

        // Near right edge: clamps left so right edge stays inside viewport margin.
        let (l, t) = clamp_popover_position(
            Some((1150.0, 100.0, 1260.0, 128.0)),
            300.0,
            140.0,
            1280.0,
            820.0,
        );
        assert_eq!(l, 1280.0 - 300.0 - 8.0);
        assert_eq!(t, 134.0);

        // Near bottom edge: flips cleanly above anchor when space exists above.
        let (l, t) = clamp_popover_position(
            Some((40.0, 740.0, 240.0, 770.0)),
            280.0,
            140.0,
            1280.0,
            820.0,
        );
        assert_eq!(l, 40.0);
        assert_eq!(t, 740.0 - 6.0 - 140.0);

        // Tiny viewport where neither above nor below fits: clamps inside [8, vh - ph - 8].
        let (l, t) =
            clamp_popover_position(Some((20.0, 90.0, 120.0, 110.0)), 280.0, 160.0, 320.0, 200.0);
        assert!(l >= 8.0 && l + 280.0 <= 320.0);
        assert!(t >= 8.0 && t + 160.0 <= 200.0);

        // Off-bottom anchor (`a_top > vh`): stays clamped inside viewport instead of drifting off-screen.
        let (l, t) = clamp_popover_position(
            Some((40.0, 900.0, 240.0, 930.0)),
            280.0,
            140.0,
            1280.0,
            500.0,
        );
        assert_eq!(l, 40.0);
        assert!(t >= 8.0 && t + 140.0 <= 500.0 - 8.0);

        // Off-top anchor (`a_bottom < 0`): clamps cleanly to top margin.
        let (l, t) = clamp_popover_position(
            Some((40.0, -80.0, 240.0, -50.0)),
            280.0,
            140.0,
            1280.0,
            500.0,
        );
        assert_eq!(l, 40.0);
        assert_eq!(t, 8.0);

        // Tight viewport where popover exactly fills viewport: adaptive margin drops to 0.
        let (l, t) = clamp_popover_position(
            Some((120.0, 80.0, 200.0, 100.0)),
            300.0,
            200.0,
            300.0,
            200.0,
        );
        assert_eq!(l, 0.0);
        assert_eq!(t, 0.0);

        // Non-finite anchor falls back cleanly near top-right.
        let (l, t) = clamp_popover_position(
            Some((f64::NAN, 10.0, 50.0, 30.0)),
            300.0,
            140.0,
            1280.0,
            820.0,
        );
        assert_eq!(l, 1280.0 - 300.0 - 24.0);
        assert_eq!(t, 48.0);

        // Missing anchor falls back cleanly near top-right.
        let (l, t) = clamp_popover_position(None, 300.0, 140.0, 1280.0, 820.0);
        assert_eq!(l, 1280.0 - 300.0 - 24.0);
        assert_eq!(t, 48.0);
    }

    #[test]
    fn encode_and_decode_stroke_round_trip_all_variants_including_chords() {
        let cases = [
            Stroke::Enter,
            Stroke::Decline,
            Stroke::Tab,
            Stroke::BackTab,
            Stroke::Backspace,
            Stroke::Delete,
            Stroke::Left,
            Stroke::Right,
            Stroke::Up,
            Stroke::Down,
            Stroke::Home,
            Stroke::End,
            Stroke::PageUp,
            Stroke::PageDown,
            Stroke::Interrupt,
            Stroke::Char('q'),
            Stroke::Char(' '),
            Stroke::Char(':'),
            Stroke::Chord(Mods::CTRL, Key::Char('s')),
            Stroke::Chord(Mods::CMD, Key::Char('k')),
            Stroke::Chord(Mods::ALT, Key::Char(' ')),
            Stroke::Chord(Mods::CTRL, Key::Char(':')),
            Stroke::Chord(Mods::SHIFT, Key::Enter),
            Stroke::Chord(
                Mods {
                    control: true,
                    alt: true,
                    shift: true,
                    command: true,
                },
                Key::PageDown,
            ),
            Stroke::Chord(Mods::CTRL, Key::Tab),
            Stroke::Chord(Mods::ALT, Key::Backspace),
            Stroke::Chord(Mods::CMD, Key::Delete),
            Stroke::Chord(Mods::SHIFT, Key::Left),
            Stroke::Chord(Mods::SHIFT, Key::Right),
            Stroke::Chord(Mods::ALT, Key::Up),
            Stroke::Chord(Mods::ALT, Key::Down),
            Stroke::Chord(Mods::CMD, Key::Home),
            Stroke::Chord(Mods::CMD, Key::End),
            Stroke::Chord(Mods::CTRL, Key::PageUp),
        ];
        for stroke in cases {
            let encoded = encode_stroke(stroke);
            assert_eq!(
                decode_stroke(&encoded),
                Some(stroke),
                "round-trip failed for {stroke:?} ({encoded})"
            );
        }
        assert_eq!(decode_stroke("chord::s"), None);
        assert_eq!(decode_stroke("chord:X:s"), None);
        assert_eq!(decode_stroke("chord:C:"), None);
        assert_eq!(decode_stroke("chord:C:unknown"), None);
        assert_eq!(decode_stroke("char:ab"), None);
    }

    #[test]
    fn resizable_split_uses_three_track_class_and_virtual_list_tracks_scroll_and_sight() {
        let split_res = Element::Split {
            part: surco_core::PartId::new("sp"),
            ratio_percent: 40,
            collapse_at_ch: 60,
            resizable: true,
            primary: Box::new(Element::Text {
                role: TypeRole::Body,
                lines: vec![Line::new().plain("left")],
                wrap: true,
            }),
            secondary: Box::new(Element::Text {
                role: TypeRole::Body,
                lines: vec![Line::new().plain("right")],
                wrap: true,
            }),
        };
        let VNode::Element(res_el) = build_element_vdom(&split_res, &HostUiState::default()) else {
            panic!("expected split element");
        };
        assert_eq!(
            res_el.attr_value("class"),
            Some("s-split s-split-resizable")
        );
        assert_eq!(res_el.children.len(), 3);

        let items: Vec<Element> = (0..200)
            .map(|i| Element::Pick {
                part: surco_core::PartId::new(format!("row-{i}")),
                label: format!("row-{i}"),
                selected: i == 160,
                content: Box::new(Element::Text {
                    role: TypeRole::Body,
                    lines: vec![Line::new().plain(format!("row-{i}"))],
                    wrap: false,
                }),
            })
            .collect();
        let list = Element::List {
            part: surco_core::PartId::new("big-list"),
            label: "big".to_string(),
            sight: BoxSight::End,
            items,
        };
        let VNode::Element(end_el) = build_element_vdom(&list, &HostUiState::default()) else {
            panic!("expected list element");
        };
        assert_eq!(end_el.attr_value("data-sight"), Some("end"));
        assert_eq!(end_el.attr_value("data-window-start"), Some("120"));
        assert_eq!(end_el.attr_value("data-window-end"), Some("200"));
        assert!(vnode_contains_part(&VNode::Element(end_el), "row-199"));

        let mut ui = HostUiState::default();
        ui.scroll_rows.insert("big-list".to_string(), 155);
        let VNode::Element(scrolled_el) = build_element_vdom(&list, &ui) else {
            panic!("expected list element");
        };
        assert!(vnode_contains_part(&VNode::Element(scrolled_el), "row-155"));

        // Verify top and bottom virtual spacers have distinct reconciliation keys
        // so patching from top-window (bottom spacer only) to bottom-window (top spacer only)
        // never reuses the bottom spacer node as the top spacer (which would trigger
        // Blink/Gecko scroll anchoring to snap scrollTop backward).
        let mut ui_top = HostUiState::default();
        ui_top.scroll_rows.insert("big-list".to_string(), 0);
        let mut live = build_element_vdom(&list, &ui_top);
        let VNode::Element(top_el) = &live else {
            panic!("expected list element");
        };
        let Some(VNode::Element(bottom_spacer)) = top_el.children.last() else {
            panic!("expected trailing spacer");
        };
        assert_eq!(
            bottom_spacer.reconciliation_key(),
            Some("__surco-spacer-bottom")
        );

        let bottom_fresh = build_element_vdom(&list, &ui);
        let VNode::Element(bot_el) = &bottom_fresh else {
            panic!("expected list element");
        };
        let Some(VNode::Element(top_spacer)) = bot_el.children.first() else {
            panic!("expected leading spacer");
        };
        assert_eq!(top_spacer.reconciliation_key(), Some("__surco-spacer-top"));

        let mut metrics = PatchMetrics::default();
        patch_vnode(&mut live, &bottom_fresh, None, &mut metrics);
        assert_eq!(live, bottom_fresh);
        // Top spacer + 80 newly materialized rows must all be fresh nodes (zero spacer reuse).
        assert_eq!(metrics.nodes_replaced, 81);

        // Verify `Element::Stream` (`spacer_div`) and `Element::Code` (`spacer_li`) also use
        // distinct top/bottom reconciliation keys across virtual windows.
        let stream = Element::Stream {
            part: surco_core::PartId::new("big-stream"),
            label: "stream".to_string(),
            sight: BoxSight::Row(100),
            rows: (0..200)
                .map(|i| Element::Text {
                    role: TypeRole::Body,
                    lines: vec![Line::new().plain(format!("log-{i}"))],
                    wrap: false,
                })
                .collect(),
        };
        let VNode::Element(stream_el) = build_element_vdom(&stream, &HostUiState::default()) else {
            panic!("expected stream element");
        };
        assert_eq!(
            match stream_el.children.first() {
                Some(VNode::Element(e)) => e.reconciliation_key(),
                _ => None,
            },
            Some("__surco-spacer-top")
        );
        assert_eq!(
            match stream_el.children.last() {
                Some(VNode::Element(e)) => e.reconciliation_key(),
                _ => None,
            },
            Some("__surco-spacer-bottom")
        );

        let code = Element::Code {
            part: surco_core::PartId::new("big-code"),
            title: Some("big.rs".to_string()),
            caption: None,
            copy_text: None,
            language: Some("rust".to_string()),
            lines: (0..200)
                .map(|i| surco_core::boxes::BoxCodeLine {
                    line: Line::new().plain(format!("let x_{i} = {i};")),
                    number: Some(i as u32 + 1),
                    base: None,
                    head: None,
                    role: surco_core::boxes::CodeLineRole::Context,
                    marked: false,
                    part: None,
                    under: None,
                })
                .collect(),
            fold_after: None,
        };
        let mut code_ui = HostUiState::default();
        code_ui.scroll_rows.insert("big-code".to_string(), 100);
        let VNode::Element(code_fig) = build_element_vdom(&code, &code_ui) else {
            panic!("expected code figure");
        };
        let Some(VNode::Element(code_ol)) = code_fig.children.last() else {
            panic!("expected code <ol>");
        };
        assert_eq!(
            match code_ol.children.first() {
                Some(VNode::Element(e)) => e.reconciliation_key(),
                _ => None,
            },
            Some("__surco-spacer-top")
        );
        assert_eq!(
            match code_ol.children.last() {
                Some(VNode::Element(e)) => e.reconciliation_key(),
                _ => None,
            },
            Some("__surco-spacer-bottom")
        );
    }
}
