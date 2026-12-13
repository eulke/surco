//! Unified, target-independent `surco_core::v1::Node` / `Shell` → [`VNode`]
//! pipeline, keyed VDOM patcher, HTML5/SVG serializer, and WAI-ARIA APG helpers.
//!
//! Both static HTML5 export ([`crate::v1::Page`]) and live WebAssembly browser
//! patching (`crate::v1::mount` on `wasm32`) execute the exact same [`build_vnode`] and
//! [`build_shell_vnode`] functions — guaranteeing zero static-vs-live drift.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use surco_core::v1::{
    Align, Axis, BadgeVariant, ButtonVariant, CardSurface, CheckState, CodeLineRole, ColumnAlign,
    ColumnWidth, ControlSize, DiffMark, FieldMeta, Flex, GridColumns, IconKind, InputKind, Justify,
    KeyCode, KeyLabelStyle, Layer, LayerKind, LayerSize, Link, Measure, MenuEntry, Modifiers, Node,
    Notice, Pane, PaneWidth, ProgressKind, RichText, ScrollAnchor, SelectMode, SelectOption,
    SheetEdge, Shell, Shortcut, SkeletonShape, SortDirection, Strings, TabStyle, Target, TextFill,
    TextRun, ToggleKind, TrackSize, TreeNode, ViewportClass, VirtualWindow, WrapMode,
};
use surco_tokens::v2::{Density, Space, Syntax, Tone, TypeRole};

use super::icons::icon_paths;
use super::viz::{build_chart_vnode, build_flow_vnode};

/// Persistent host-side UI state consulted by [`build_vnode`] and [`build_shell_vnode`].
#[derive(Debug, Clone)]
pub struct WebUiState {
    /// Scroll top row index per virtualized `NodeId`.
    pub scroll_rows: HashMap<String, usize>,
    /// Live user-dragged split ratio percent per `Split` `NodeId`.
    pub split_ratios: HashMap<String, u8>,
    /// Live canvas pan/zoom transform `(pan_x, pan_y, zoom)` per `FlowCanvas` `NodeId`.
    pub canvas_transforms: HashMap<String, (f32, f32, f32)>,
    /// Live port-drag rubber-band `(x1, y1, x2, y2)` in graph coords per `FlowCanvas` `NodeId`.
    pub canvas_rubber_band: HashMap<String, (f32, f32, f32, f32)>,
    /// Recently copied `[data-copy-id]` showing transient `"Copied"` feedback.
    pub copied_id: Option<String>,
    /// Shortcut display style (`Standard` vs `Apple`).
    pub key_label_style: KeyLabelStyle,
    /// Localized chrome strings.
    pub strings: Strings,
    /// When `true` (static HTML export), masks secret `Password` values out of
    /// attributes, stamps `open` on dialogs, and omits `popover="manual"` so
    /// snapshots render visibly without JS.
    pub static_mode: bool,
}

impl Default for WebUiState {
    fn default() -> Self {
        Self {
            scroll_rows: HashMap::new(),
            split_ratios: HashMap::new(),
            canvas_transforms: HashMap::new(),
            canvas_rubber_band: HashMap::new(),
            copied_id: None,
            key_label_style: KeyLabelStyle::Standard,
            strings: Strings::english(),
            static_mode: false,
        }
    }
}

impl WebUiState {
    /// Constructs a [`WebUiState`] configured for static HTML document export.
    #[must_use]
    pub fn for_static() -> Self {
        Self {
            static_mode: true,
            ..Self::default()
        }
    }
}

/// Canonical virtual DOM node shared by static HTML serialization, native patch
/// verification tests, and the live `wasm32` browser DOM patcher.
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
    pub node_id: Option<String>,
    pub key: Option<String>,
    pub memo: Option<(String, u64)>,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<VNode>,
}

impl VElement {
    #[must_use]
    pub fn new(tag: &'static str) -> Self {
        Self {
            tag,
            svg: false,
            node_id: None,
            key: None,
            memo: None,
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn svg(tag: &'static str) -> Self {
        Self {
            tag,
            svg: true,
            node_id: None,
            key: None,
            memo: None,
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn attr(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        let key = k.into();
        let val = v.into();
        if let Some((_, existing)) = self.attrs.iter_mut().find(|(ek, _)| *ek == key) {
            *existing = val;
        } else {
            self.attrs.push((key, val));
        }
        self
    }

    #[must_use]
    pub fn node_id(mut self, id: impl Into<String>) -> Self {
        let s = id.into();
        if !s.is_empty() {
            self = self.attr("data-node-id", s.clone());
            self.node_id = Some(s);
        }
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Reconciliation key used during keyed sibling diffing (`key` overrides `node_id`).
    #[must_use]
    pub fn reconciliation_key(&self) -> Option<&str> {
        self.key.as_deref().or(self.node_id.as_deref())
    }

    #[must_use]
    pub fn child(mut self, node: VNode) -> Self {
        self.children.push(node);
        self
    }

    #[must_use]
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.children.push(VNode::Text(text.into()));
        self
    }

    #[must_use]
    pub fn into_node(self) -> VNode {
        VNode::Element(self)
    }

    /// Looks up an attribute value by exact name.
    #[must_use]
    pub fn attr_value(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Extracted heading entry for static page tables of contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    pub id: String,
    pub level: u8,
    pub title: String,
}

/// Metrics collected by [`patch_vnode`] for deterministic testing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatchMetrics {
    pub memo_skips: usize,
    pub nodes_replaced: usize,
    pub attrs_updated: usize,
    pub focused_node_moved: bool,
}

/// Escapes HTML text content (`&`, `<`, `>`).
#[must_use]
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escapes an HTML attribute value (`&`, `<`, `>`, `"`).
#[must_use]
pub fn esc_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Collision-free, CSS-selector-safe HTML `id` token encoding for any `NodeId`.
#[must_use]
pub(crate) fn encode_dom_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    for ch in raw.chars() {
        match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' => out.push(ch),
            '_' => out.push_str("__"),
            '/' => out.push_str("_s_"),
            other => {
                let _ = write!(out, "_x{:x}_", other as u32);
            }
        }
    }
    if out.is_empty() {
        out.push_str("root");
    }
    out
}

/// Returns the HTML `id` attribute string for a `NodeId`.
#[must_use]
pub fn dom_id(raw: &str) -> String {
    format!("s-id-{}", encode_dom_id(raw))
}

struct BuildCtx<'a> {
    ui: &'a WebUiState,
    heading_level: u8,
    inline_ctx: bool,
    used_heading_slugs: HashSet<String>,
    /// Anchor `NodeId` -> `(layer_dom_id, aria_haspopup_role)` for open `Anchored` layers.
    active_anchored: HashMap<String, (String, &'static str)>,
}

impl<'a> BuildCtx<'a> {
    fn new(ui: &'a WebUiState) -> Self {
        Self {
            ui,
            heading_level: 1,
            inline_ctx: false,
            used_heading_slugs: HashSet::new(),
            active_anchored: HashMap::new(),
        }
    }

    fn next_slug(&mut self, raw: &str) -> String {
        let mut base = String::new();
        let mut prev_dash = false;
        for ch in raw.chars() {
            if ch.is_ascii_alphanumeric() {
                base.push(ch.to_ascii_lowercase());
                prev_dash = false;
            } else if !prev_dash && !base.is_empty() {
                base.push('-');
                prev_dash = true;
            }
        }
        let base = base.trim_end_matches('-');
        let stem = if base.is_empty() { "section" } else { base };
        if self.used_heading_slugs.insert(stem.to_string()) {
            return stem.to_string();
        }
        let mut n = 2usize;
        loop {
            let candidate = format!("{stem}-{n}");
            if self.used_heading_slugs.insert(candidate.clone()) {
                return candidate;
            }
            n += 1;
        }
    }
}

/// Lowers any [`surco_core::v1::Node`] into the canonical [`VNode`] tree.
#[must_use]
pub fn build_vnode(node: &Node, ui: &WebUiState) -> VNode {
    let mut ctx = BuildCtx::new(ui);
    lower_node(node, &mut ctx)
}

/// Lowers a complete [`surco_core::v1::Shell`] into the canonical full-bleed
/// `.s-app` [`VNode`] tree (including skip-to-content, breadcrumbs, 1/2/3 panes,
/// stacked `Dialog`/`Confirm`/`Sheet`/`Anchored` layers, and persistent `aria-live`
/// notice region).
#[must_use]
pub fn build_shell_vnode(shell: &Shell, ui: &WebUiState) -> VNode {
    let mut ctx = BuildCtx::new(ui);

    // Index active Anchored layers so their anchor triggers automatically
    // receive `aria-haspopup`, `aria-expanded="true"`, and `aria-controls`.
    for layer in &shell.layers {
        if let LayerKind::Anchored { anchor } = &layer.kind {
            let popup_kind = anchored_popup_kind(&layer.body);
            ctx.active_anchored.insert(
                anchor.as_str().to_string(),
                (dom_id(layer.id.as_str()), popup_kind),
            );
        }
    }

    let mut app = VElement::new("div")
        .attr("class", "s-app")
        .key("__surco-app");

    // Skip-to-content landmark link
    app = app.child(
        VElement::new("a")
            .attr("class", "s-skip-link")
            .attr("href", "#surco-main")
            .text(ui.strings.skip_to_content.clone())
            .into_node(),
    );

    // Optional top chrome bar (breadcrumbs + header)
    if !shell.breadcrumbs.is_empty() || shell.header.is_some() {
        let mut chrome = VElement::new("header")
            .attr("class", "s-chrome")
            .key("__surco-chrome");
        if !shell.breadcrumbs.is_empty() {
            let mut ol = VElement::new("ol");
            let count = shell.breadcrumbs.len();
            for (idx, crumb) in shell.breadcrumbs.iter().enumerate() {
                let mut li = VElement::new("li");
                if idx > 0 {
                    li = li.child(
                        VElement::new("span")
                            .attr("class", "s-breadcrumb-sep")
                            .attr("aria-hidden", "true")
                            .text("/")
                            .into_node(),
                    );
                }
                let is_current = crumb.current || idx + 1 == count;
                if is_current {
                    li = li.child(
                        VElement::new("span")
                            .attr("class", "s-breadcrumb-current")
                            .attr("aria-current", "page")
                            .node_id(crumb.id.as_str())
                            .text(crumb.label.clone())
                            .into_node(),
                    );
                } else {
                    li = li.child(
                        VElement::new("button")
                            .attr("type", "button")
                            .attr("class", "s-breadcrumb-btn")
                            .node_id(crumb.id.as_str())
                            .attr("data-activate", crumb.id.as_str())
                            .text(crumb.label.clone())
                            .into_node(),
                    );
                }
                ol = ol.child(li.into_node());
            }
            chrome = chrome.child(
                VElement::new("nav")
                    .attr("class", "s-breadcrumbs")
                    .attr("aria-label", "Breadcrumb")
                    .child(ol.into_node())
                    .into_node(),
            );
        }
        if let Some(header) = &shell.header {
            chrome = chrome.child(lower_node(header, &mut ctx));
        }
        app = app.child(chrome.into_node());
    }

    // 1-, 2-, or 3-pane workspace
    let mut ws_classes = vec!["s-workspace"];
    match (&shell.panes.left, &shell.panes.right) {
        (None, None) => ws_classes.push("s-panes-1"),
        (Some(left), None) => {
            ws_classes.push("s-panes-2l");
            ws_classes.push(pane_width_class(left.width, true));
        }
        (None, Some(right)) => {
            ws_classes.push("s-panes-2r");
            ws_classes.push(pane_width_class(right.width, false));
        }
        (Some(left), Some(right)) => {
            ws_classes.push("s-panes-3");
            ws_classes.push(pane_width_class(left.width, true));
            ws_classes.push(pane_width_class(right.width, false));
        }
    }
    let mut workspace = VElement::new("div")
        .attr("class", ws_classes.join(" "))
        .key("__surco-workspace");

    if let Some(left) = &shell.panes.left {
        workspace = workspace.child(lower_pane(left, "aside", "s-pane s-pane-left", &mut ctx));
    }
    workspace = workspace.child(lower_primary_pane(&shell.panes.primary, &mut ctx));
    if let Some(right) = &shell.panes.right {
        workspace = workspace.child(lower_pane(right, "aside", "s-pane s-pane-right", &mut ctx));
    }
    app = app.child(
        VElement::new("div")
            .attr("class", "s-workspace-wrap")
            .key("__surco-workspace-wrap")
            .child(workspace.into_node())
            .into_node(),
    );

    // Optional footer
    if let Some(footer) = &shell.footer {
        app = app.child(
            VElement::new("footer")
                .attr("class", "s-footer")
                .key("__surco-footer")
                .child(lower_node(footer, &mut ctx))
                .into_node(),
        );
    }

    // Stacked layers (Dialog, Confirm, Sheet, Anchored)
    for layer in &shell.layers {
        app = app.child(lower_layer(layer, &mut ctx));
    }

    // Persistent mounted aria-live notification region
    let mut notices_el = VElement::new("div")
        .attr("class", "s-notices")
        .attr("role", "region")
        .attr("aria-label", "Notifications")
        .attr("aria-live", "polite")
        .attr("aria-atomic", "false")
        .key("__surco-notices");
    if !ui.static_mode {
        notices_el = notices_el.attr("popover", "manual");
    }
    for notice in &shell.notices {
        notices_el = notices_el.child(lower_notice(notice, ui));
    }
    app = app.child(notices_el.into_node());

    app.into_node()
}

fn lower_pane(pane: &Pane, tag: &'static str, class: &str, ctx: &mut BuildCtx<'_>) -> VNode {
    let mut el = VElement::new(tag)
        .attr("class", class)
        .node_id(pane.id.as_str());
    if let Some(title) = &pane.title {
        el = el.attr("aria-label", title.clone()).child(
            VElement::new("div")
                .attr("class", "s-pane-title")
                .text(title.clone())
                .into_node(),
        );
    }
    el.child(lower_node(&pane.body, ctx)).into_node()
}

fn lower_primary_pane(pane: &Pane, ctx: &mut BuildCtx<'_>) -> VNode {
    let mut el = VElement::new("main")
        .attr("class", "s-pane s-pane-primary")
        .attr("id", "surco-main")
        .attr("tabindex", "-1")
        .node_id(pane.id.as_str());
    if let Some(title) = &pane.title {
        el = el.attr("aria-label", title.clone());
    }
    el.child(lower_node(&pane.body, ctx)).into_node()
}

const fn pane_width_class(w: PaneWidth, left: bool) -> &'static str {
    match (w, left) {
        (PaneWidth::Narrow, true) => "s-left-narrow",
        (PaneWidth::Standard, true) => "s-left-std",
        (PaneWidth::Wide, true) => "s-left-wide",
        (PaneWidth::Narrow, false) => "s-right-narrow",
        (PaneWidth::Standard, false) => "s-right-std",
        (PaneWidth::Wide, false) => "s-right-wide",
    }
}

fn anchored_popup_kind(body: &Node) -> &'static str {
    match body {
        Node::Menu { .. } => "menu",
        Node::List { .. } => "listbox",
        Node::Memo { child, .. } => anchored_popup_kind(child),
        Node::AtDepth { child, .. } => anchored_popup_kind(child),
        _ => "dialog",
    }
}

fn lower_layer(layer: &Layer, ctx: &mut BuildCtx<'_>) -> VNode {
    let layer_dom_id = dom_id(layer.id.as_str());
    let title_dom_id = format!("{layer_dom_id}-title");
    let size_cls = match layer.size {
        LayerSize::Sm => "s-layer-sm",
        LayerSize::Md => "s-layer-md",
        LayerSize::Lg => "s-layer-lg",
        LayerSize::Full => "s-layer-full",
    };

    let mut header = VElement::new("div").attr("class", "s-layer-header");
    let prev_inline = ctx.inline_ctx;
    ctx.inline_ctx = true;
    let title_vnode = lower_node(&layer.title, ctx);
    ctx.inline_ctx = prev_inline;
    header = header.child(
        VElement::new("div")
            .attr("class", "s-layer-title")
            .attr("id", title_dom_id.clone())
            .child(title_vnode)
            .into_node(),
    );
    if layer.dismissible {
        header = header.child(
            VElement::new("button")
                .attr("type", "button")
                .attr("class", "s-layer-close")
                .attr("data-dismiss-layer", layer.id.as_str())
                .attr("aria-label", ctx.ui.strings.close.clone())
                .child(build_icon_svg(
                    IconKind::Close,
                    ControlSize::Sm,
                    Tone::Default,
                    None,
                ))
                .into_node(),
        );
    }

    let body = VElement::new("div")
        .attr("class", "s-layer-body")
        .child(lower_node(&layer.body, ctx));

    let footer_el = layer.footer.as_ref().map(|f| {
        VElement::new("div")
            .attr("class", "s-layer-footer")
            .child(lower_node(f, ctx))
            .into_node()
    });

    match &layer.kind {
        LayerKind::Dialog | LayerKind::Confirm | LayerKind::Sheet { .. } => {
            let (kind_attr, classes) = match &layer.kind {
                LayerKind::Dialog => ("dialog", format!("s-dialog {size_cls}")),
                LayerKind::Confirm => ("confirm", format!("s-dialog s-dialog-confirm {size_cls}")),
                LayerKind::Sheet { edge } => {
                    let edge_cls = match edge {
                        SheetEdge::Left => "s-sheet-left",
                        SheetEdge::Right => "s-sheet-right",
                        SheetEdge::Bottom => "s-sheet-bottom",
                    };
                    ("sheet", format!("s-dialog s-sheet {edge_cls} {size_cls}"))
                }
                LayerKind::Anchored { .. } => ("anchored", size_cls.to_string()),
            };
            let mut dlg = VElement::new("dialog")
                .attr("class", classes)
                .attr("id", layer_dom_id)
                .node_id(layer.id.as_str())
                .attr("data-layer-id", layer.id.as_str())
                .attr("data-layer-kind", kind_attr)
                .attr(
                    "data-dismissible",
                    if layer.dismissible { "true" } else { "false" },
                )
                .attr("aria-labelledby", title_dom_id);
            if ctx.ui.static_mode {
                dlg = dlg.attr("open", "");
            }
            dlg = dlg.child(header.into_node()).child(body.into_node());
            if let Some(f) = footer_el {
                dlg = dlg.child(f);
            }
            dlg.into_node()
        }
        LayerKind::Anchored { anchor } => {
            let popup_kind = anchored_popup_kind(&layer.body);
            let show_header = !matches!(layer.title, Node::Empty) || layer.dismissible;
            let mut pop = VElement::new("div")
                .attr("class", format!("s-anchored {size_cls}"))
                .attr("id", layer_dom_id)
                .node_id(layer.id.as_str())
                .attr("data-layer-id", layer.id.as_str())
                .attr("data-layer-kind", "anchored")
                .attr("data-anchor", anchor.as_str())
                .attr(
                    "data-dismissible",
                    if layer.dismissible { "true" } else { "false" },
                );
            if popup_kind == "dialog" {
                pop = pop.attr("role", "dialog").attr("tabindex", "-1");
                if show_header {
                    pop = pop.attr("aria-labelledby", title_dom_id);
                }
            }
            if show_header {
                pop = pop.child(header.into_node());
            }
            pop = pop.child(body.into_node());
            if let Some(f) = footer_el {
                pop = pop.child(f);
            }
            pop.into_node()
        }
    }
}

fn lower_notice(notice: &Notice, ui: &WebUiState) -> VNode {
    let mut el = VElement::new("div")
        .attr("class", format!("s-notice {}", tone_box_class(notice.tone)))
        .attr(
            "role",
            if matches!(notice.tone, Tone::Danger) {
                "alert"
            } else {
                "status"
            },
        )
        .node_id(notice.id.as_str());

    let mut content = VElement::new("div")
        .attr("class", "s-notice-content")
        .child(
            VElement::new("div")
                .attr("class", "s-notice-title")
                .text(notice.title.clone())
                .into_node(),
        );
    if let Some(body) = &notice.body {
        content = content.child(
            VElement::new("div")
                .attr("class", "s-notice-body")
                .text(body.clone())
                .into_node(),
        );
    }
    el = el.child(content.into_node());

    if notice.action.is_some() || notice.dismissible {
        let mut actions = VElement::new("div").attr("class", "s-notice-actions");
        if let Some(act) = &notice.action {
            actions = actions.child(
                VElement::new("button")
                    .attr("type", "button")
                    .attr("class", "s-btn s-btn-soft s-btn-sm s-tone-box-accent")
                    .node_id(act.id.as_str())
                    .attr("data-activate", act.id.as_str())
                    .text(act.label.clone())
                    .into_node(),
            );
        }
        if notice.dismissible {
            actions = actions.child(
                VElement::new("button")
                    .attr("type", "button")
                    .attr("class", "s-layer-close")
                    .attr("data-dismiss-notice", notice.id.as_str())
                    .attr("aria-label", ui.strings.dismiss.clone())
                    .child(build_icon_svg(
                        IconKind::Close,
                        ControlSize::Sm,
                        Tone::Default,
                        None,
                    ))
                    .into_node(),
            );
        }
        el = el.child(actions.into_node());
    }
    el.into_node()
}

fn lower_node(node: &Node, ctx: &mut BuildCtx<'_>) -> VNode {
    match node {
        Node::Empty => VElement::new("span")
            .attr("class", "s-empty")
            .attr("aria-hidden", "true")
            .into_node(),

        Node::Stack {
            axis,
            gap,
            align,
            justify,
            wrap,
            padding,
            children,
        } => {
            let mut classes = vec![
                "s-stack",
                match axis {
                    Axis::Horizontal => "s-axis-h",
                    Axis::Vertical => "s-axis-v",
                },
                gap_class(*gap),
                align_class(*align),
                justify_class(*justify),
            ];
            if *wrap {
                classes.push("s-wrap");
            }
            if !matches!(padding, Space::None) {
                classes.push(pad_class(*padding));
            }
            let mut el = VElement::new("div").attr("class", classes.join(" "));
            for item in children {
                if matches!(item.node, Node::Empty) {
                    continue;
                }
                let child_vn = lower_node(&item.node, ctx);
                el = el.child(apply_flex(child_vn, item.flex));
            }
            el.into_node()
        }

        Node::Spacer => VElement::new("div")
            .attr("class", "s-spacer")
            .attr("aria-hidden", "true")
            .into_node(),

        Node::Grid {
            columns,
            gap,
            items,
        } => {
            let mut el = match columns {
                GridColumns::Fixed(n) => {
                    let cols = (*n).clamp(1, 12);
                    VElement::new("div")
                        .attr("class", format!("s-grid s-grid-fixed {}", gap_class(*gap)))
                        .attr("style", format!("--s-grid-cols:{cols}"))
                }
                GridColumns::Responsive(sz) => {
                    let cls = match sz {
                        TrackSize::Sm => "s-grid-resp-sm",
                        TrackSize::Md => "s-grid-resp-md",
                        TrackSize::Lg => "s-grid-resp-lg",
                    };
                    VElement::new("div").attr("class", format!("s-grid {cls} {}", gap_class(*gap)))
                }
            };
            for item in items {
                let mut cell = VElement::new("div")
                    .attr("class", "s-grid-item")
                    .child(lower_node(&item.node, ctx));
                if item.col_span > 1 {
                    cell = cell.attr("style", format!("grid-column:span {}", item.col_span));
                }
                el = el.child(cell.into_node());
            }
            el.into_node()
        }

        Node::Split {
            id,
            axis,
            ratio_percent,
            collapse_below,
            resizable,
            primary,
            secondary,
        } => {
            let ratio = ctx
                .ui
                .split_ratios
                .get(id.as_str())
                .copied()
                .unwrap_or(*ratio_percent)
                .clamp(15, 85);
            let axis_cls = match axis {
                Axis::Horizontal => "s-split-h",
                Axis::Vertical => "s-split-v",
            };
            let mut classes = format!("s-split {axis_cls}");
            match collapse_below {
                ViewportClass::Compact => {}
                ViewportClass::Medium => classes.push_str(" s-collapse-medium"),
                ViewportClass::Expanded => classes.push_str(" s-collapse-expanded"),
            }
            if *resizable {
                classes.push_str(" s-split-resizable");
            }
            let mut el = VElement::new("div")
                .attr("class", classes)
                .attr("style", format!("--s-split-primary:{ratio}%"))
                .child(
                    VElement::new("div")
                        .attr("class", "s-split-pane")
                        .child(lower_node(primary, ctx))
                        .into_node(),
                );
            if *resizable {
                let (orientation, axis_attr) = match axis {
                    Axis::Horizontal => ("vertical", "h"),
                    Axis::Vertical => ("horizontal", "v"),
                };
                el = el.child(
                    VElement::new("div")
                        .attr("class", "s-split-handle")
                        .attr("role", "separator")
                        .attr("tabindex", "0")
                        .attr("aria-orientation", orientation)
                        .attr("aria-valuemin", "15")
                        .attr("aria-valuemax", "85")
                        .attr("aria-valuenow", ratio.to_string())
                        .attr("aria-label", format!("Resize split {}", id.as_str()))
                        .attr("data-split-handle", id.as_str())
                        .attr("data-split-axis", axis_attr)
                        .into_node(),
                );
            }
            el = el.child(
                VElement::new("div")
                    .attr("class", "s-split-pane")
                    .child(lower_node(secondary, ctx))
                    .into_node(),
            );
            VElement::new("div")
                .attr("class", "s-split-wrap")
                .node_id(id.as_str())
                .child(el.into_node())
                .into_node()
        }

        Node::Frame {
            max_width,
            padding,
            drop_target,
            child,
        } => {
            let mut classes = vec!["s-frame"];
            if let Some(m) = max_width {
                classes.push(match m {
                    Measure::Narrow => "s-measure-narrow",
                    Measure::Reading => "s-measure-reading",
                    Measure::Wide => "s-measure-wide",
                    Measure::Full => "s-measure-full",
                    Measure::Viewport(ViewportClass::Compact) => "s-measure-vp-compact",
                    Measure::Viewport(ViewportClass::Medium) => "s-measure-vp-medium",
                    Measure::Viewport(ViewportClass::Expanded) => "s-measure-vp-expanded",
                });
            }
            if !matches!(padding, Space::None) {
                classes.push(pad_class(*padding));
            }
            if drop_target.is_some() {
                classes.push("s-drop-target");
            }
            let mut el = VElement::new("div").attr("class", classes.join(" "));
            if let Some(dt) = drop_target {
                el = el
                    .node_id(dt.id.as_str())
                    .attr("data-drop-target", dt.id.as_str())
                    .attr("aria-label", dt.label.clone());
                if !dt.accept.is_empty() {
                    el = el.attr("data-drop-accept", dt.accept.join(","));
                }
            }
            el.child(lower_node(child, ctx)).into_node()
        }

        Node::ScrollArea {
            id,
            label,
            anchor,
            sticky_header,
            sticky_footer,
            child,
        } => {
            let mut el = VElement::new("div")
                .attr("class", "s-scroll-area")
                .attr("role", "region")
                .attr("aria-label", label.clone())
                .node_id(id.as_str())
                .attr("data-scroll-anchor", format_scroll_anchor(anchor));
            if let Some(head) = sticky_header {
                el = el.child(
                    VElement::new("div")
                        .attr("class", "s-scroll-sticky-head")
                        .child(lower_node(head, ctx))
                        .into_node(),
                );
            }
            el = el.child(
                VElement::new("div")
                    .attr("class", "s-scroll-body")
                    .attr("data-scroll-body", id.as_str())
                    .child(lower_node(child, ctx))
                    .into_node(),
            );
            if let Some(foot) = sticky_footer {
                el = el.child(
                    VElement::new("div")
                        .attr("class", "s-scroll-sticky-foot")
                        .child(lower_node(foot, ctx))
                        .into_node(),
                );
            }
            el.into_node()
        }

        Node::Divider { axis, label } => match (axis, label) {
            (Axis::Horizontal, None) => VElement::new("hr")
                .attr("class", "s-divider s-divider-h")
                .into_node(),
            (Axis::Horizontal, Some(lbl)) => {
                let prev_inline = ctx.inline_ctx;
                ctx.inline_ctx = true;
                let inner = lower_node(lbl, ctx);
                ctx.inline_ctx = prev_inline;
                VElement::new("div")
                    .attr("class", "s-divider s-divider-labeled")
                    .attr("role", "separator")
                    .child(inner)
                    .into_node()
            }
            (Axis::Vertical, lbl) => {
                let mut el = VElement::new("div")
                    .attr("class", "s-divider s-divider-v")
                    .attr("role", "separator")
                    .attr("aria-orientation", "vertical");
                if let Some(l) = lbl {
                    let prev_inline = ctx.inline_ctx;
                    ctx.inline_ctx = true;
                    el = el.child(lower_node(l, ctx));
                    ctx.inline_ctx = prev_inline;
                }
                el.into_node()
            }
        },

        Node::Text {
            id,
            role,
            content,
            wrap,
        } => {
            let tag = if ctx.inline_ctx { "span" } else { "p" };
            let wrap_cls = match wrap {
                WrapMode::Wrap => "s-wrap-wrap",
                WrapMode::NoWrap => "s-wrap-nowrap",
                WrapMode::Truncate => "s-wrap-truncate",
            };
            let mut el = VElement::new(tag).attr(
                "class",
                format!("s-text {} {wrap_cls}", type_role_class(*role)),
            );
            if let Some(nid) = id {
                el = el.attr("id", dom_id(nid.as_str())).node_id(nid.as_str());
            }
            lower_rich_text(content, el).into_node()
        }

        Node::Heading {
            level,
            title,
            subtitle,
            trailing,
        } => {
            let rank = level.map_or(ctx.heading_level, |l| l.as_u8()).clamp(1, 6);
            let h_tag = match rank {
                1 => "h1",
                2 => "h2",
                3 => "h3",
                4 => "h4",
                5 => "h5",
                _ => "h6",
            };
            let type_cls = match rank {
                1 => "s-type-title1",
                2 => "s-type-title2",
                _ => "s-type-title3",
            };
            let plain = extract_plain_text(title);
            let slug = ctx.next_slug(&plain);
            let prev_inline = ctx.inline_ctx;
            ctx.inline_ctx = true;
            let title_inner = lower_node(title, ctx);
            ctx.inline_ctx = prev_inline;
            let heading_el = VElement::new(h_tag)
                .attr("class", format!("s-heading-title {type_cls}"))
                .attr("id", slug)
                .child(title_inner);

            if subtitle.is_none() && trailing.is_none() {
                return heading_el.into_node();
            }
            let mut main = VElement::new("div")
                .attr("class", "s-heading-main")
                .child(heading_el.into_node());
            if let Some(sub) = subtitle {
                main = main.child(
                    VElement::new("div")
                        .attr("class", "s-heading-sub")
                        .child(lower_node(sub, ctx))
                        .into_node(),
                );
            }
            let mut wrap = VElement::new("div")
                .attr("class", "s-heading")
                .child(main.into_node());
            if let Some(trail) = trailing {
                wrap = wrap.child(
                    VElement::new("div")
                        .attr("class", "s-heading-trail")
                        .child(lower_node(trail, ctx))
                        .into_node(),
                );
            }
            wrap.into_node()
        }

        Node::Icon {
            icon,
            tone,
            size,
            label,
        } => build_icon_svg(*icon, *size, *tone, label.as_deref()),

        Node::Card {
            id,
            surface,
            padding,
            header,
            body,
            footer,
            interactive,
            selected,
            disabled,
        } => {
            let (surf_cls, tone_box) = match surface {
                CardSurface::Bordered => ("s-card-bordered", None),
                CardSurface::Subtle => ("s-card-subtle", None),
                CardSurface::Raised => ("s-card-raised", None),
                CardSurface::Accent(t) => ("s-card-accent", Some(tone_box_class(*t))),
                CardSurface::Plain => ("s-card-plain", None),
            };
            let mut classes = vec!["s-card", surf_cls];
            if let Some(tb) = tone_box {
                classes.push(tb);
            }
            if !matches!(padding, Space::None) {
                classes.push(pad_class(*padding));
            }
            if *interactive {
                classes.push("s-card-interactive");
            }
            if *selected {
                classes.push("s-selected");
            }
            if *disabled {
                classes.push("s-disabled");
            }
            let mut card = VElement::new("section").attr("class", classes.join(" "));
            if let Some(nid) = id {
                card = card.node_id(nid.as_str());
                if *interactive && !*disabled {
                    card = card
                        .attr("role", "button")
                        .attr("tabindex", "0")
                        .attr("aria-pressed", if *selected { "true" } else { "false" })
                        .attr("data-activate", nid.as_str());
                } else if *interactive {
                    card = card
                        .attr("role", "button")
                        .attr("aria-disabled", "true")
                        .attr("aria-pressed", if *selected { "true" } else { "false" });
                }
            }
            if let Some(hdr) = header {
                card = card.child(
                    VElement::new("div")
                        .attr("class", "s-card-header")
                        .child(lower_node(hdr, ctx))
                        .into_node(),
                );
            }
            let mut body_vn = lower_node(body, ctx);
            if header.is_none() && footer.is_none() {
                annotate_copyable_card(body, &mut body_vn, ctx.ui);
            }
            card = card.child(
                VElement::new("div")
                    .attr("class", "s-card-body")
                    .child(body_vn)
                    .into_node(),
            );
            if let Some(ftr) = footer {
                card = card.child(
                    VElement::new("div")
                        .attr("class", "s-card-footer")
                        .child(lower_node(ftr, ctx))
                        .into_node(),
                );
            }
            card.into_node()
        }

        Node::Disclosure {
            id,
            open,
            summary,
            body,
            disabled,
        } => {
            let cls = if *disabled {
                "s-disclosure s-disabled"
            } else {
                "s-disclosure"
            };
            let mut details = VElement::new("details")
                .attr("class", cls)
                .node_id(id.as_str())
                .attr("data-disclosure", id.as_str());
            if *open {
                details = details.attr("open", "");
            }
            if *disabled {
                details = details.attr("data-disabled", "true");
            }
            let prev_inline = ctx.inline_ctx;
            ctx.inline_ctx = true;
            let sum_inner = lower_node(summary, ctx);
            ctx.inline_ctx = prev_inline;
            let mut summary_el = VElement::new("summary")
                .attr("class", "s-disclosure-summary")
                .child(build_icon_svg_with_class(
                    IconKind::ChevronRight,
                    "s-icon s-icon-sm s-disclosure-chevron",
                    None,
                ))
                .child(sum_inner);
            if *disabled {
                summary_el = summary_el
                    .attr("aria-disabled", "true")
                    .attr("tabindex", "-1");
            }
            details
                .child(summary_el.into_node())
                .child(
                    VElement::new("div")
                        .attr("class", "s-disclosure-body")
                        .child(lower_node(body, ctx))
                        .into_node(),
                )
                .into_node()
        }

        Node::Tabs {
            id,
            style,
            active,
            tabs,
            panel,
        } => {
            let style_cls = match style {
                TabStyle::Underline => "s-tabs-underline",
                TabStyle::Segmented => "s-tabs-segmented",
            };
            let panel_dom_id = format!("{}-panel", dom_id(id.as_str()));
            let mut tablist = VElement::new("div")
                .attr("class", "s-tablist")
                .attr("role", "tablist")
                .attr("data-tablist", id.as_str());
            let mut active_tab_dom_id: Option<String> = None;
            let has_active_match = tabs.iter().any(|t| t.key == *active && !t.disabled);
            let first_enabled_idx = tabs.iter().position(|t| !t.disabled);

            for (idx, tab) in tabs.iter().enumerate() {
                let is_active = tab.key == *active;
                let tab_dom_id = dom_id(tab.id.as_str());
                if is_active {
                    active_tab_dom_id = Some(tab_dom_id.clone());
                }
                let is_roving = if has_active_match {
                    is_active
                } else {
                    first_enabled_idx == Some(idx)
                };
                let prev_inline = ctx.inline_ctx;
                ctx.inline_ctx = true;
                let label_vn = lower_node(&tab.label, ctx);
                let badge_vn = tab.badge.as_ref().map(|b| lower_node(b, ctx));
                ctx.inline_ctx = prev_inline;

                let mut btn = VElement::new("button")
                    .attr("type", "button")
                    .attr("class", "s-tab")
                    .attr("role", "tab")
                    .attr("id", tab_dom_id)
                    .attr("aria-selected", if is_active { "true" } else { "false" })
                    .attr("aria-controls", panel_dom_id.clone())
                    .attr(
                        "tabindex",
                        if is_roving && !tab.disabled {
                            "0"
                        } else {
                            "-1"
                        },
                    )
                    .node_id(tab.id.as_str())
                    .attr("data-tab-key", tab.key.clone())
                    .attr("data-activate", tab.id.as_str())
                    .child(label_vn);
                if tab.disabled {
                    btn = btn.attr("disabled", "");
                }
                if let Some(b) = badge_vn {
                    btn = btn.child(b);
                }
                tablist = tablist.child(btn.into_node());
            }

            let mut panel_el = VElement::new("div")
                .attr("class", "s-tabpanel")
                .attr("role", "tabpanel")
                .attr("id", panel_dom_id)
                .attr("tabindex", "0")
                .child(lower_node(panel, ctx));
            if let Some(tid) = active_tab_dom_id {
                panel_el = panel_el.attr("aria-labelledby", tid);
            }

            VElement::new("div")
                .attr("class", format!("s-tabs {style_cls}"))
                .node_id(id.as_str())
                .child(tablist.into_node())
                .child(panel_el.into_node())
                .into_node()
        }

        Node::Callout {
            id,
            tone,
            icon,
            title,
            body,
            actions,
            dismissible,
        } => {
            let role = match tone {
                Tone::Danger => "alert",
                Tone::Warning | Tone::Success | Tone::Info => "status",
                _ => "note",
            };
            let mut el = VElement::new("aside")
                .attr("class", format!("s-callout {}", tone_box_class(*tone)))
                .attr("role", role);
            if let Some(nid) = id {
                el = el.node_id(nid.as_str());
            }
            if let Some(ic) = icon {
                el = el.child(build_icon_svg_with_class(
                    *ic,
                    "s-icon s-icon-md s-callout-icon",
                    None,
                ));
            }
            let mut content = VElement::new("div").attr("class", "s-callout-content");
            if let Some(t) = title {
                content = content.child(
                    VElement::new("div")
                        .attr("class", "s-callout-title")
                        .child(lower_node(t, ctx))
                        .into_node(),
                );
            }
            content = content.child(
                VElement::new("div")
                    .attr("class", "s-callout-body")
                    .child(lower_node(body, ctx))
                    .into_node(),
            );
            if !actions.is_empty() {
                let mut bar = VElement::new("div").attr("class", "s-callout-actions");
                for act in actions {
                    bar = bar.child(lower_node(act, ctx));
                }
                content = content.child(bar.into_node());
            }
            el = el.child(content.into_node());
            if *dismissible && let Some(nid) = id {
                el = el.child(
                    VElement::new("button")
                        .attr("type", "button")
                        .attr("class", "s-callout-dismiss")
                        .attr("data-dismiss-callout", nid.as_str())
                        .attr("aria-label", ctx.ui.strings.dismiss.clone())
                        .child(build_icon_svg(
                            IconKind::Close,
                            ControlSize::Sm,
                            Tone::Default,
                            None,
                        ))
                        .into_node(),
                );
            }
            el.into_node()
        }

        Node::Button {
            id,
            variant,
            tone,
            size,
            label,
            icon,
            shortcut,
            disabled,
            loading,
            hint,
        } => {
            let var_cls = match variant {
                ButtonVariant::Solid => "s-btn-solid",
                ButtonVariant::Soft => "s-btn-soft",
                ButtonVariant::Outline => "s-btn-outline",
                ButtonVariant::Ghost => "s-btn-ghost",
            };
            let size_cls = match size {
                ControlSize::Sm => "s-btn-sm",
                ControlSize::Md => "s-btn-md",
                ControlSize::Lg => "s-btn-lg",
            };
            let mut classes = format!(
                "s-btn {var_cls} {} {} {size_cls}",
                btn_tone_class(*tone),
                tone_box_class(*tone),
            );
            if *loading {
                classes.push_str(" s-btn-loading");
            }
            let mut btn = VElement::new("button")
                .attr("type", "button")
                .attr("class", classes)
                .node_id(id.as_str());

            if *loading {
                btn = btn.attr("aria-disabled", "true").attr("aria-busy", "true");
            } else if *disabled {
                btn = btn.attr("disabled", "").attr("aria-disabled", "true");
            } else {
                btn = btn.attr("data-activate", id.as_str());
            }

            if let Some(sc) = shortcut {
                btn = btn.attr(
                    "aria-keyshortcuts",
                    aria_keyshortcuts(*sc, ctx.ui.key_label_style),
                );
            }
            if let Some((layer_dom, popup_kind)) = ctx.active_anchored.get(id.as_str()) {
                btn = btn
                    .attr("aria-haspopup", *popup_kind)
                    .attr("aria-expanded", "true")
                    .attr("aria-controls", layer_dom.clone());
            }

            if *loading {
                btn = btn.child(
                    VElement::new("span")
                        .attr("class", "s-spinner s-spinner-sm s-spinner-inline")
                        .attr("aria-hidden", "true")
                        .into_node(),
                );
            } else if let Some(ic) = icon {
                btn = btn.child(build_icon_svg(*ic, *size, Tone::Default, None));
            }

            let prev_inline = ctx.inline_ctx;
            ctx.inline_ctx = true;
            btn = btn.child(lower_node(label, ctx));
            if let Some(h) = hint {
                btn = btn.child(
                    VElement::new("span")
                        .attr("class", "s-btn-hint")
                        .child(lower_node(h, ctx))
                        .into_node(),
                );
            }
            ctx.inline_ctx = prev_inline;

            if let Some(sc) = shortcut {
                btn = btn.child(
                    VElement::new("kbd")
                        .attr("class", "s-kbd")
                        .attr("aria-hidden", "true")
                        .text(sc.format_label(ctx.ui.key_label_style))
                        .into_node(),
                );
            }
            btn.into_node()
        }

        Node::TextInput {
            id,
            kind,
            label,
            value,
            selection,
            placeholder,
            field_meta,
            disabled,
            read_only,
            invalid,
            max_len,
            clearable,
        } => {
            let mut wrap_cls = String::from("s-input-wrap");
            if *invalid {
                wrap_cls.push_str(" s-input-invalid");
            }
            if *disabled {
                wrap_cls.push_str(" s-disabled");
            }
            let mut input_el = if matches!(kind, InputKind::Multiline) {
                VElement::new("textarea")
                    .attr("class", "s-input s-input-multiline")
                    .text(value.clone())
            } else {
                let html_type = match kind {
                    InputKind::Text | InputKind::Multiline => "text",
                    InputKind::Search => "search",
                    InputKind::Password => "password",
                    InputKind::Number => "number",
                    InputKind::Email => "email",
                };
                let mut inp = VElement::new("input")
                    .attr("type", html_type)
                    .attr("class", "s-input");
                if matches!(kind, InputKind::Password) && ctx.ui.static_mode {
                    if !value.is_empty() && placeholder.is_empty() {
                        inp = inp.attr("placeholder", "••••••••");
                    }
                } else {
                    inp = inp.attr("value", value.clone());
                }
                inp
            };

            input_el = input_el
                .node_id(id.as_str())
                .attr("data-text-input", id.as_str());
            if !ctx.ui.static_mode {
                input_el = input_el
                    .attr("data-sel-anchor", selection.anchor.to_string())
                    .attr("data-sel-head", selection.head.to_string());
            }
            if !placeholder.is_empty() {
                input_el = input_el.attr("placeholder", placeholder.clone());
            }
            input_el = apply_field_meta(input_el, field_meta.as_ref(), label, *invalid);
            if *disabled {
                input_el = input_el.attr("disabled", "");
            }
            if *read_only {
                input_el = input_el.attr("readonly", "");
            }
            if let Some(ml) = max_len {
                input_el = input_el.attr("maxlength", ml.to_string());
            }

            let mut wrap = VElement::new("div")
                .attr("class", wrap_cls)
                .child(input_el.into_node());
            if *clearable && !value.is_empty() && !*disabled && !*read_only {
                wrap = wrap.child(
                    VElement::new("button")
                        .attr("type", "button")
                        .attr("class", "s-input-clear")
                        .attr("data-clear-input", id.as_str())
                        .attr("aria-label", ctx.ui.strings.clear.clone())
                        .child(build_icon_svg(
                            IconKind::Close,
                            ControlSize::Sm,
                            Tone::Default,
                            None,
                        ))
                        .into_node(),
                );
            }
            wrap.into_node()
        }

        Node::Select {
            id,
            label,
            mode,
            multiple,
            options,
            selected,
            placeholder,
            filter,
            field_meta,
            disabled,
            invalid,
        } => lower_select(
            id.as_str(),
            label,
            *mode,
            *multiple,
            options,
            selected,
            placeholder.as_deref(),
            filter.as_deref(),
            field_meta.as_ref(),
            *disabled,
            *invalid,
            ctx.ui,
        ),

        Node::Toggle {
            id,
            kind,
            state,
            label,
            description,
            field_meta,
            disabled,
            invalid,
        } => {
            let mut wrap_cls = String::from("s-toggle-wrap");
            if *disabled {
                wrap_cls.push_str(" s-disabled");
            }
            if *invalid {
                wrap_cls.push_str(" s-toggle-invalid");
            }
            let input_cls = match kind {
                ToggleKind::Switch => "s-toggle-input s-toggle-switch",
                ToggleKind::Checkbox => "s-toggle-input s-toggle-checkbox",
            };
            let mut inp = VElement::new("input")
                .attr("type", "checkbox")
                .attr("class", input_cls)
                .node_id(id.as_str())
                .attr("data-toggle", id.as_str());
            if matches!(kind, ToggleKind::Switch) {
                inp = inp.attr("role", "switch");
            }
            match state {
                CheckState::Checked => {
                    inp = inp.attr("checked", "").attr("aria-checked", "true");
                }
                CheckState::Unchecked => {
                    inp = inp.attr("aria-checked", "false");
                }
                CheckState::Indeterminate => {
                    if matches!(kind, ToggleKind::Switch) {
                        inp = inp.attr("aria-checked", "false");
                    } else {
                        inp = inp
                            .attr("aria-checked", "mixed")
                            .attr("data-indeterminate", "true");
                    }
                }
            }
            inp = apply_field_meta(inp, field_meta.as_ref(), "", *invalid);
            if *disabled {
                inp = inp.attr("disabled", "");
            }

            let prev_inline = ctx.inline_ctx;
            ctx.inline_ctx = true;
            let label_vn = lower_node(label, ctx);
            ctx.inline_ctx = prev_inline;

            let mut wrap = VElement::new("div").attr("class", wrap_cls).child(
                VElement::new("label")
                    .attr("class", "s-toggle")
                    .child(inp.into_node())
                    .child(label_vn)
                    .into_node(),
            );
            if let Some(desc) = description {
                wrap = wrap.child(
                    VElement::new("div")
                        .attr("class", "s-toggle-desc")
                        .child(lower_node(desc, ctx))
                        .into_node(),
                );
            }
            wrap.into_node()
        }

        Node::Menu { id, label, entries } => {
            let mut menu = VElement::new("div")
                .attr("class", "s-menu")
                .attr("role", "menu")
                .attr("aria-label", label.clone())
                .node_id(id.as_str());
            let mut first_roving = true;
            for entry in entries {
                menu = menu.child(lower_menu_entry(entry, &mut first_roving, ctx.ui));
            }
            menu.into_node()
        }

        Node::Badge {
            variant,
            tone,
            icon,
            dot,
            label,
            remove_id,
        } => {
            let var_cls = match variant {
                BadgeVariant::Solid => "s-badge-solid",
                BadgeVariant::Soft => "s-badge-soft",
                BadgeVariant::Outline => "s-badge-outline",
            };
            let mut badge = VElement::new("span").attr(
                "class",
                format!("s-badge {var_cls} {}", tone_box_class(*tone)),
            );
            if *dot {
                badge = badge.child(
                    VElement::new("span")
                        .attr("class", "s-badge-dot")
                        .attr("aria-hidden", "true")
                        .into_node(),
                );
            }
            if let Some(ic) = icon {
                badge = badge.child(build_icon_svg(*ic, ControlSize::Sm, Tone::Default, None));
            }
            badge = badge.text(label.clone());
            if let Some(rid) = remove_id {
                badge = badge.child(
                    VElement::new("button")
                        .attr("type", "button")
                        .attr("class", "s-badge-remove")
                        .node_id(rid.as_str())
                        .attr("data-activate", rid.as_str())
                        .attr("aria-label", format!("Remove {label}"))
                        .child(build_icon_svg(
                            IconKind::Close,
                            ControlSize::Sm,
                            Tone::Default,
                            None,
                        ))
                        .into_node(),
                );
            }
            badge.into_node()
        }

        Node::DataTable {
            id,
            label,
            columns,
            rows,
            virtual_window,
            sticky_header,
            empty,
        } => {
            let mut wrap = VElement::new("div")
                .attr(
                    "class",
                    if *sticky_header {
                        "s-table-wrap s-table-sticky"
                    } else {
                        "s-table-wrap"
                    },
                )
                .node_id(id.as_str());
            if let Some(vw) = virtual_window {
                wrap = attach_virtual_attrs(
                    wrap,
                    id.as_str(),
                    *vw,
                    rows.len(),
                    row_rem_for_density(vw.row_density),
                );
            }

            if rows.is_empty() && virtual_window.is_none_or(|vw| vw.total_rows == 0) {
                let empty_node = match empty {
                    Some(e) => lower_node(e, ctx),
                    None => VElement::new("div")
                        .attr("class", "s-chart-empty")
                        .text(ctx.ui.strings.no_data.clone())
                        .into_node(),
                };
                return wrap.child(empty_node).into_node();
            }

            let mut head_row = VElement::new("tr");
            for col in columns {
                let align_cls = col_align_class(col.align);
                let mut th = VElement::new("th")
                    .attr("scope", "col")
                    .attr("class", align_cls);
                if let Some(style) = col_width_style(col.width) {
                    th = th.attr("style", style);
                }
                if col.sortable {
                    let (aria_sort, next_dir, icon) = match col.sort {
                        Some(SortDirection::Ascending) => {
                            ("ascending", "desc", Some(IconKind::SortAsc))
                        }
                        Some(SortDirection::Descending) => {
                            ("descending", "asc", Some(IconKind::SortDesc))
                        }
                        None => ("none", "asc", None),
                    };
                    th = th.attr("aria-sort", aria_sort);
                    let mut btn = VElement::new("button")
                        .attr("type", "button")
                        .attr("class", "s-sort-btn")
                        .attr("data-sort-table", id.as_str())
                        .attr("data-sort-col", col.id.clone())
                        .attr("data-sort-dir", next_dir)
                        .text(col.title.clone());
                    if let Some(ic) = icon {
                        btn = btn.child(build_icon_svg(ic, ControlSize::Sm, Tone::Default, None));
                    }
                    th = th.child(btn.into_node());
                } else {
                    th = th.text(col.title.clone());
                }
                head_row = head_row.child(th.into_node());
            }

            let mut tbody = VElement::new("tbody");
            let col_span = columns.len().max(1);
            if let Some(vw) = virtual_window
                && vw.offset > 0
            {
                let h = vw.offset as f32 * row_rem_for_density(vw.row_density);
                tbody = tbody.child(
                    VElement::new("tr")
                        .attr("class", "s-table-spacer")
                        .attr("aria-hidden", "true")
                        .key("__surco-spacer-top")
                        .child(
                            VElement::new("td")
                                .attr("colspan", col_span.to_string())
                                .attr("style", format!("height:{h:.2}rem"))
                                .into_node(),
                        )
                        .into_node(),
                );
            }

            for row in rows {
                let mut r_cls = String::from("s-table-row");
                if row.selected {
                    r_cls.push_str(" s-selected");
                }
                if row.disabled {
                    r_cls.push_str(" s-disabled");
                }
                let mut tr = VElement::new("tr").attr("class", r_cls);
                if let Some(rid) = &row.id {
                    tr = tr
                        .node_id(rid.as_str())
                        .attr("aria-selected", if row.selected { "true" } else { "false" });
                    if row.disabled {
                        tr = tr.attr("aria-disabled", "true");
                    } else {
                        tr = tr
                            .attr("data-activate", rid.as_str())
                            .attr("data-inspect", rid.as_str());
                    }
                }
                for (ci, cell) in row.cells.iter().enumerate() {
                    let align = columns.get(ci).map_or(ColumnAlign::Left, |c| c.align);
                    let mut td = VElement::new("td").attr("class", col_align_class(align));
                    td = td.child(lower_node(cell, ctx));
                    tr = tr.child(td.into_node());
                }
                tbody = tbody.child(tr.into_node());
            }

            if let Some(vw) = virtual_window {
                let rendered_end = vw.offset.saturating_add(rows.len());
                if rendered_end < vw.total_rows {
                    let rem_rows = vw.total_rows - rendered_end;
                    let h = rem_rows as f32 * row_rem_for_density(vw.row_density);
                    tbody = tbody.child(
                        VElement::new("tr")
                            .attr("class", "s-table-spacer")
                            .attr("aria-hidden", "true")
                            .key("__surco-spacer-bottom")
                            .child(
                                VElement::new("td")
                                    .attr("colspan", col_span.to_string())
                                    .attr("style", format!("height:{h:.2}rem"))
                                    .into_node(),
                            )
                            .into_node(),
                    );
                }
            }

            wrap.child(
                VElement::new("table")
                    .attr("class", "s-table")
                    .attr("aria-label", label.clone())
                    .child(
                        VElement::new("thead")
                            .child(head_row.into_node())
                            .into_node(),
                    )
                    .child(tbody.into_node())
                    .into_node(),
            )
            .into_node()
        }

        Node::List {
            id,
            label,
            items,
            virtual_window,
            empty,
        } => {
            let mut list = VElement::new("div")
                .attr("class", "s-list")
                .attr("role", "listbox")
                .attr("aria-label", label.clone())
                .node_id(id.as_str());
            if let Some(vw) = virtual_window {
                list = attach_virtual_attrs(
                    list,
                    id.as_str(),
                    *vw,
                    items.len(),
                    row_rem_for_density(vw.row_density),
                );
            }

            if items.is_empty() && virtual_window.is_none_or(|vw| vw.total_rows == 0) {
                let empty_vn = match empty {
                    Some(e) => lower_node(e, ctx),
                    None => VElement::new("div")
                        .attr("class", "s-chart-empty")
                        .text(ctx.ui.strings.no_items.clone())
                        .into_node(),
                };
                return list.child(empty_vn).into_node();
            }

            if let Some(vw) = virtual_window
                && vw.offset > 0
            {
                let h = vw.offset as f32 * row_rem_for_density(vw.row_density);
                list = list.child(
                    VElement::new("div")
                        .attr("class", "s-virtual-spacer")
                        .attr("aria-hidden", "true")
                        .attr("style", format!("height:{h:.2}rem"))
                        .key("__surco-spacer-top")
                        .into_node(),
                );
            }

            let roving_idx = items
                .iter()
                .position(|i| i.selected && !i.disabled)
                .or_else(|| items.iter().position(|i| !i.disabled));

            for (idx, item) in items.iter().enumerate() {
                let mut cls = String::from("s-list-item");
                if item.selected {
                    cls.push_str(" s-selected");
                }
                if item.disabled {
                    cls.push_str(" s-disabled");
                }
                let roving = roving_idx == Some(idx);
                let mut row = VElement::new("div")
                    .attr("class", cls)
                    .attr("role", "option")
                    .attr("tabindex", if roving { "0" } else { "-1" })
                    .attr(
                        "aria-selected",
                        if item.selected { "true" } else { "false" },
                    )
                    .node_id(item.id.as_str())
                    .child(lower_node(&item.content, ctx));
                if item.disabled {
                    row = row.attr("aria-disabled", "true");
                } else {
                    row = row
                        .attr("data-activate", item.id.as_str())
                        .attr("data-inspect", item.id.as_str());
                }
                list = list.child(row.into_node());
            }

            if let Some(vw) = virtual_window {
                let rendered_end = vw.offset.saturating_add(items.len());
                if rendered_end < vw.total_rows {
                    let rem_rows = vw.total_rows - rendered_end;
                    let h = rem_rows as f32 * row_rem_for_density(vw.row_density);
                    list = list.child(
                        VElement::new("div")
                            .attr("class", "s-virtual-spacer")
                            .attr("aria-hidden", "true")
                            .attr("style", format!("height:{h:.2}rem"))
                            .key("__surco-spacer-bottom")
                            .into_node(),
                    );
                }
            }
            list.into_node()
        }

        Node::Tree { id, label, nodes } => {
            let mut ul = VElement::new("ul")
                .attr("class", "s-tree")
                .attr("role", "tree")
                .attr("aria-label", label.clone())
                .node_id(id.as_str());
            let prefer_selected = tree_has_selected(nodes);
            let mut roving_assigned = false;
            for n in nodes {
                ul = ul.child(lower_tree_node(
                    n,
                    prefer_selected,
                    &mut roving_assigned,
                    ctx,
                ));
            }
            ul.into_node()
        }

        Node::CodeBlock {
            id,
            title,
            caption,
            language,
            copy_text,
            lines,
            virtual_window,
        } => {
            let mut fig = VElement::new("figure")
                .attr("class", "s-code")
                .node_id(id.as_str());
            if title.is_some() || caption.is_some() || language.is_some() || copy_text.is_some() {
                let mut head = VElement::new("figcaption").attr("class", "s-code-head");
                let mut meta = VElement::new("span").attr("class", "s-code-meta");
                if let Some(t) = title {
                    meta = meta.child(
                        VElement::new("span")
                            .attr("class", "s-code-title")
                            .text(t.clone())
                            .into_node(),
                    );
                }
                if let Some(lang) = language {
                    meta = meta.child(
                        VElement::new("span")
                            .attr("class", "s-code-lang")
                            .text(lang.clone())
                            .into_node(),
                    );
                }
                if let Some(cap) = caption {
                    meta = meta.text(cap.clone());
                }
                head = head.child(meta.into_node());
                if let Some(ct) = copy_text {
                    let is_copied = ctx.ui.copied_id.as_deref() == Some(id.as_str());
                    let label_txt = if is_copied {
                        ctx.ui.strings.copied.clone()
                    } else {
                        ctx.ui.strings.copy.clone()
                    };
                    let icon = if is_copied {
                        IconKind::Check
                    } else {
                        IconKind::Copy
                    };
                    let mut btn = VElement::new("button")
                        .attr("type", "button")
                        .attr("class", "s-btn s-btn-ghost s-btn-sm s-code-copy")
                        .attr("data-copy", ct.clone())
                        .attr("data-copy-id", id.as_str())
                        .attr("data-copied-label", ctx.ui.strings.copied.clone())
                        .child(build_icon_svg(icon, ControlSize::Sm, Tone::Default, None))
                        .child(
                            VElement::new("span")
                                .attr("class", "s-copy-label")
                                .text(label_txt)
                                .into_node(),
                        );
                    if is_copied {
                        btn = btn.attr("data-copied", "true");
                    }
                    head = head.child(btn.into_node());
                }
                fig = fig.child(head.into_node());
            }

            let is_diff = lines.iter().any(|l| l.base.is_some() || l.head.is_some());
            let mut ol = VElement::new("ol").attr("class", "s-code-lines");
            if let Some(vw) = virtual_window {
                ol = attach_virtual_attrs(ol, id.as_str(), *vw, lines.len(), 1.35);
                if vw.offset > 0 {
                    let h = vw.offset as f32 * 1.35;
                    ol = ol.child(
                        VElement::new("li")
                            .attr("class", "s-virtual-spacer")
                            .attr("aria-hidden", "true")
                            .attr("style", format!("height:{h:.2}rem"))
                            .key("__surco-spacer-top")
                            .into_node(),
                    );
                }
            }

            for cl in lines {
                let mut cls = String::from("s-code-line");
                if is_diff {
                    cls.push_str(" s-code-line-diff");
                }
                match cl.role {
                    CodeLineRole::Context => {}
                    CodeLineRole::Added => cls.push_str(" s-code-role-added"),
                    CodeLineRole::Removed => cls.push_str(" s-code-role-removed"),
                    CodeLineRole::Folded => cls.push_str(" s-code-role-folded"),
                }
                let mut li = VElement::new("li").attr("class", cls);
                if let Some(lid) = &cl.id {
                    li = li.node_id(lid.as_str()).attr("data-activate", lid.as_str());
                }
                if cl.marked {
                    li = li.attr("data-marked", "true");
                }
                if is_diff {
                    let base_s = cl.base.map_or_else(String::new, |n| n.to_string());
                    let head_s = cl.head.map_or_else(String::new, |n| n.to_string());
                    li = li
                        .child(
                            VElement::new("span")
                                .attr("class", "s-code-num s-num")
                                .attr("aria-hidden", "true")
                                .text(base_s)
                                .into_node(),
                        )
                        .child(
                            VElement::new("span")
                                .attr("class", "s-code-num s-num")
                                .attr("aria-hidden", "true")
                                .text(head_s)
                                .into_node(),
                        );
                } else {
                    let num_s = cl.number.map_or_else(String::new, |n| n.to_string());
                    li = li.child(
                        VElement::new("span")
                            .attr("class", "s-code-num s-num")
                            .attr("aria-hidden", "true")
                            .text(num_s)
                            .into_node(),
                    );
                }
                let code_el = lower_rich_text(&cl.line, VElement::new("code"));
                li = li.child(code_el.into_node());
                if let Some(under) = &cl.under {
                    li = li.child(
                        VElement::new("div")
                            .attr("class", "s-code-under")
                            .child(lower_node(under, ctx))
                            .into_node(),
                    );
                }
                ol = ol.child(li.into_node());
            }

            if let Some(vw) = virtual_window {
                let rendered_end = vw.offset.saturating_add(lines.len());
                if rendered_end < vw.total_rows {
                    let h = (vw.total_rows - rendered_end) as f32 * 1.35;
                    ol = ol.child(
                        VElement::new("li")
                            .attr("class", "s-virtual-spacer")
                            .attr("aria-hidden", "true")
                            .attr("style", format!("height:{h:.2}rem"))
                            .key("__surco-spacer-bottom")
                            .into_node(),
                    );
                }
            }

            fig.child(ol.into_node()).into_node()
        }

        Node::Progress { kind } => match kind {
            ProgressKind::Bar { value, label, tone } => {
                let mut el = VElement::new("div")
                    .attr("class", "s-progress")
                    .attr("role", "progressbar")
                    .attr("aria-label", label.clone());
                let (fill_el, pct_label) = match value.filter(|v| v.is_finite()) {
                    Some(v) => {
                        let pct = (v.clamp(0.0, 1.0) * 100.0).round();
                        el = el
                            .attr("aria-valuemin", "0")
                            .attr("aria-valuemax", "100")
                            .attr("aria-valuenow", format!("{pct:.0}"));
                        (
                            VElement::new("div")
                                .attr(
                                    "class",
                                    format!("s-progress-fill {}", tone_fill_class(*tone)),
                                )
                                .attr("style", format!("inline-size:{pct:.1}%")),
                            Some(format!("{pct:.0}%")),
                        )
                    }
                    None => (
                        VElement::new("div").attr(
                            "class",
                            format!(
                                "s-progress-fill s-progress-indeterminate {}",
                                tone_fill_class(*tone)
                            ),
                        ),
                        None,
                    ),
                };
                let mut head = VElement::new("div")
                    .attr("class", "s-progress-head")
                    .child(VElement::new("span").text(label.clone()).into_node());
                if let Some(p) = pct_label {
                    head = head.child(
                        VElement::new("span")
                            .attr("class", "s-num")
                            .text(p)
                            .into_node(),
                    );
                }
                el.child(head.into_node())
                    .child(
                        VElement::new("div")
                            .attr("class", "s-progress-track")
                            .child(fill_el.into_node())
                            .into_node(),
                    )
                    .into_node()
            }
            ProgressKind::Segmented {
                id,
                label,
                denominator,
                segments,
                show_legend,
            } => {
                let denom = (*denominator)
                    .max(segments.iter().map(|s| s.count).sum::<u64>())
                    .max(1);
                let has_interactive = segments.iter().any(|s| s.id.is_some());
                let mut track = VElement::new("div")
                    .attr("class", "s-segmented-track")
                    .attr("role", if has_interactive { "group" } else { "img" })
                    .attr("aria-label", label.clone());
                let mut legend = VElement::new("div").attr("class", "s-segmented-legend");
                for seg in segments {
                    let pct = (seg.count as f64 / denom as f64) * 100.0;
                    let mut seg_cls = format!("s-segmented-seg {}", tone_fill_class(seg.tone));
                    if seg.selected {
                        seg_cls.push_str(" s-selected");
                    }
                    let leg_cls = if seg.selected {
                        "s-segmented-legend-item s-selected"
                    } else {
                        "s-segmented-legend-item"
                    };
                    let swatch = VElement::new("span")
                        .attr(
                            "class",
                            format!("s-segmented-swatch {}", tone_fill_class(seg.tone)),
                        )
                        .attr("aria-hidden", "true")
                        .into_node();
                    let leg_text = format!("{} {}", seg.label, seg.count);

                    if let Some(sid) = &seg.id {
                        let seg_btn = VElement::new("button")
                            .attr("type", "button")
                            .attr("class", seg_cls)
                            .attr("style", format!("inline-size:{pct:.2}%"))
                            .attr("aria-label", format!("{}: {}", seg.label, seg.count))
                            .node_id(sid.as_str())
                            .attr("data-activate", sid.as_str())
                            .attr("aria-pressed", if seg.selected { "true" } else { "false" });
                        let leg_btn = VElement::new("button")
                            .attr("type", "button")
                            .attr("class", leg_cls)
                            .attr("data-activate", sid.as_str())
                            .child(swatch)
                            .text(leg_text);
                        track = track.child(seg_btn.into_node());
                        legend = legend.child(leg_btn.into_node());
                    } else {
                        let seg_div = VElement::new("div")
                            .attr("class", seg_cls)
                            .attr("style", format!("inline-size:{pct:.2}%"))
                            .attr("title", format!("{}: {}", seg.label, seg.count));
                        let leg_span = VElement::new("span")
                            .attr("class", leg_cls)
                            .child(swatch)
                            .text(leg_text);
                        track = track.child(seg_div.into_node());
                        legend = legend.child(leg_span.into_node());
                    }
                }
                let mut wrap = VElement::new("div")
                    .attr("class", "s-segmented")
                    .node_id(id.as_str())
                    .child(track.into_node());
                if *show_legend {
                    wrap = wrap.child(legend.into_node());
                }
                wrap.into_node()
            }
            ProgressKind::Spinner { label, size } => {
                let sz = match size {
                    ControlSize::Sm => "s-spinner-sm",
                    ControlSize::Md => "s-spinner-md",
                    ControlSize::Lg => "s-spinner-lg",
                };
                VElement::new("span")
                    .attr("class", "s-spinner-wrap")
                    .attr("role", "status")
                    .attr("aria-live", "polite")
                    .child(
                        VElement::new("span")
                            .attr("class", format!("s-spinner {sz}"))
                            .attr("aria-hidden", "true")
                            .into_node(),
                    )
                    .child(VElement::new("span").text(label.clone()).into_node())
                    .into_node()
            }
            ProgressKind::Skeleton { shape } => {
                let cls = match shape {
                    SkeletonShape::TextLine => "s-skeleton s-skeleton-line",
                    SkeletonShape::Block => "s-skeleton s-skeleton-block",
                    SkeletonShape::Circle => "s-skeleton s-skeleton-circle",
                };
                VElement::new("div")
                    .attr("class", cls)
                    .attr("aria-hidden", "true")
                    .into_node()
            }
        },

        Node::Chart(spec) => build_chart_vnode(spec, ctx.ui),

        Node::FlowCanvas(spec) => build_flow_vnode(spec, ctx.ui),

        Node::AtDepth { depth: _, child } => lower_node(child, ctx),

        Node::Memo {
            id,
            revision,
            child,
        } => {
            let mut inner = lower_node(child, ctx);
            match &mut inner {
                VNode::Element(el) => {
                    el.memo = Some((id.as_str().to_string(), *revision));
                    upsert_attr(&mut el.attrs, "data-memo-rev", revision.to_string());
                    if el.key.is_none() && el.node_id.is_none() {
                        el.key = Some(id.as_str().to_string());
                    }
                    inner
                }
                VNode::Text(_) => {
                    let mut wrap = VElement::new("div")
                        .attr("class", "s-memo")
                        .attr("data-memo-rev", revision.to_string())
                        .key(id.as_str())
                        .child(inner);
                    wrap.memo = Some((id.as_str().to_string(), *revision));
                    wrap.into_node()
                }
            }
        }
    }
}

/// Annotates `Copyable`-shaped `Card` bodies (`Text(Code)` + `Button(Copy|Check)`)
/// with `[data-copy]` and `.s-copy-label` so both static `copy_v1.js` and live
/// WASM handle copy confirmation uniformly.
fn annotate_copyable_card(body: &Node, body_vn: &mut VNode, ui: &WebUiState) {
    let Node::Stack {
        axis: Axis::Horizontal,
        children,
        ..
    } = body
    else {
        return;
    };
    if children.len() != 2 {
        return;
    }
    let Node::Text {
        role: TypeRole::Code,
        content,
        ..
    } = &children[0].node
    else {
        return;
    };
    let Node::Button {
        id,
        icon: Some(IconKind::Copy | IconKind::Check),
        ..
    } = &children[1].node
    else {
        return;
    };
    let copy_str = content.plain_text();
    let VNode::Element(stack_el) = body_vn else {
        return;
    };
    let Some(VNode::Element(btn_el)) = stack_el.children.get_mut(1) else {
        return;
    };
    btn_el.attrs.push(("data-copy".to_string(), copy_str));
    btn_el
        .attrs
        .push(("data-copy-id".to_string(), id.as_str().to_string()));
    btn_el
        .attrs
        .push(("data-copied-label".to_string(), ui.strings.copied.clone()));
    if ui.copied_id.as_deref() == Some(id.as_str()) {
        btn_el
            .attrs
            .push(("data-copied".to_string(), "true".to_string()));
    }
    for ch in &mut btn_el.children {
        if let VNode::Element(span_el) = ch
            && span_el.tag == "span"
            && let Some((_, cls)) = span_el.attrs.iter_mut().find(|(k, _)| k == "class")
            && cls.contains("s-text")
        {
            cls.push_str(" s-copy-label");
            if ui.copied_id.as_deref() == Some(id.as_str()) {
                span_el.children = vec![VNode::Text(ui.strings.copied.clone())];
            }
            break;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn lower_select(
    id: &str,
    label: &str,
    mode: SelectMode,
    multiple: bool,
    options: &[SelectOption],
    selected: &[String],
    placeholder: Option<&str>,
    filter: Option<&str>,
    field_meta: Option<&FieldMeta>,
    disabled: bool,
    invalid: bool,
    ui: &WebUiState,
) -> VNode {
    let selected_set: HashSet<&str> = selected.iter().map(String::as_str).collect();
    match mode {
        SelectMode::Compact => {
            let mut sel = VElement::new("select")
                .attr("class", "s-select-native")
                .node_id(id)
                .attr("data-select", id);
            if multiple {
                sel = sel.attr("multiple", "");
            }
            if disabled {
                sel = sel.attr("disabled", "");
            }
            sel = apply_field_meta(sel, field_meta, label, invalid);
            if !multiple
                && selected.is_empty()
                && let Some(ph) = placeholder
            {
                sel = sel.child(
                    VElement::new("option")
                        .key("__surco-placeholder")
                        .attr("value", "")
                        .attr("disabled", "")
                        .attr("selected", "")
                        .text(ph.to_string())
                        .into_node(),
                );
            }
            let mut cur_group: Option<&str> = None;
            let mut optgroup: Option<VElement> = None;
            for opt in options {
                if opt.group.as_deref() != cur_group {
                    if let Some(og) = optgroup.take() {
                        sel = sel.child(og.into_node());
                    }
                    cur_group = opt.group.as_deref();
                    if let Some(g) = cur_group {
                        optgroup = Some(
                            VElement::new("optgroup")
                                .key(format!("__surco-grp-{g}"))
                                .attr("label", g.to_string()),
                        );
                    }
                }
                let mut o = VElement::new("option")
                    .key(format!("__surco-opt-{}", opt.value))
                    .attr("value", opt.value.clone())
                    .text(opt.label.clone());
                if selected_set.contains(opt.value.as_str()) {
                    o = o.attr("selected", "");
                }
                if opt.disabled {
                    o = o.attr("disabled", "");
                }
                if let Some(og) = optgroup.as_mut() {
                    og.children.push(o.into_node());
                } else {
                    sel = sel.child(o.into_node());
                }
            }
            if let Some(og) = optgroup {
                sel = sel.child(og.into_node());
            }
            sel.into_node()
        }
        SelectMode::Inline => {
            let mut group = VElement::new("div")
                .attr("class", "s-select-inline")
                .attr("role", if multiple { "group" } else { "radiogroup" })
                .node_id(id)
                .attr("data-select-inline", id);
            group = apply_field_meta(group, field_meta, label, invalid);
            let roving_idx = options
                .iter()
                .position(|o| selected_set.contains(o.value.as_str()) && !o.disabled && !disabled)
                .or_else(|| options.iter().position(|o| !o.disabled && !disabled));
            for (idx, opt) in options.iter().enumerate() {
                let is_sel = selected_set.contains(opt.value.as_str());
                let opt_disabled = disabled || opt.disabled;
                let roving = !opt_disabled && roving_idx == Some(idx);
                let mut chip = VElement::new("button")
                    .attr("type", "button")
                    .attr("class", "s-chip")
                    .attr("role", if multiple { "checkbox" } else { "radio" })
                    .attr("aria-checked", if is_sel { "true" } else { "false" })
                    .attr("tabindex", if roving { "0" } else { "-1" })
                    .attr("data-select-option", id)
                    .attr("data-value", opt.value.clone())
                    .attr("data-multiple", if multiple { "true" } else { "false" });
                if opt_disabled {
                    chip = chip.attr("disabled", "");
                }
                if let Some(ic) = opt.icon {
                    chip = chip.child(build_icon_svg(ic, ControlSize::Sm, Tone::Default, None));
                }
                chip = chip.text(opt.label.clone());
                group = group.child(chip.into_node());
            }
            group.into_node()
        }
        SelectMode::List => lower_select_listbox(
            id,
            label,
            multiple,
            options,
            &selected_set,
            None,
            field_meta,
            disabled,
            invalid,
            ui,
            false,
        ),
        SelectMode::Searchable => {
            let list_dom_id = format!("{}-list", dom_id(id));
            let query = filter.unwrap_or("");
            let ph = placeholder.unwrap_or(&ui.strings.search_placeholder);
            let mut inp = VElement::new("input")
                .attr("type", "search")
                .attr("class", "s-input s-select-filter")
                .attr("role", "combobox")
                .attr("aria-autocomplete", "list")
                .attr("aria-expanded", "true")
                .attr("aria-controls", list_dom_id.clone())
                .attr("value", query.to_string())
                .attr("placeholder", ph.to_string())
                .attr("data-select-filter", id);
            inp = apply_field_meta(inp, field_meta, label, invalid);
            if disabled {
                inp = inp.attr("disabled", "");
            }
            let list_vn = lower_select_listbox(
                id,
                label,
                multiple,
                options,
                &selected_set,
                Some(query),
                None,
                disabled,
                false,
                ui,
                true,
            );
            VElement::new("div")
                .attr("class", "s-select-searchable")
                .node_id(id)
                .child(inp.into_node())
                .child(list_vn)
                .into_node()
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn lower_select_listbox(
    id: &str,
    label: &str,
    multiple: bool,
    options: &[SelectOption],
    selected_set: &HashSet<&str>,
    filter: Option<&str>,
    field_meta: Option<&FieldMeta>,
    disabled: bool,
    invalid: bool,
    ui: &WebUiState,
    as_child_list: bool,
) -> VNode {
    let q = filter.map(|s| s.trim().to_ascii_lowercase());
    let filtered: Vec<&SelectOption> = options
        .iter()
        .filter(|o| match q.as_deref() {
            None | Some("") => true,
            Some(needle) => {
                o.label.to_ascii_lowercase().contains(needle)
                    || o.description
                        .as_deref()
                        .is_some_and(|d| d.to_ascii_lowercase().contains(needle))
                    || o.group
                        .as_deref()
                        .is_some_and(|g| g.to_ascii_lowercase().contains(needle))
            }
        })
        .collect();

    let mut list = VElement::new("div")
        .attr("class", "s-select-list")
        .attr("role", "listbox");
    if as_child_list {
        list = list.attr("id", format!("{}-list", dom_id(id)));
    } else {
        list = list.node_id(id);
    }
    if multiple {
        list = list.attr("aria-multiselectable", "true");
    }
    list = apply_field_meta(list, field_meta, label, invalid);

    if filtered.is_empty() {
        return list
            .child(
                VElement::new("div")
                    .attr("class", "s-chart-empty")
                    .text(ui.strings.no_items.clone())
                    .into_node(),
            )
            .into_node();
    }

    let roving_idx = filtered
        .iter()
        .position(|o| selected_set.contains(o.value.as_str()) && !o.disabled && !disabled)
        .or_else(|| filtered.iter().position(|o| !o.disabled && !disabled));
    let mut cur_group: Option<&str> = None;

    for (idx, opt) in filtered.iter().enumerate() {
        if opt.group.as_deref() != cur_group {
            cur_group = opt.group.as_deref();
            if let Some(g) = cur_group {
                list = list.child(
                    VElement::new("div")
                        .attr("class", "s-select-group-label")
                        .attr("role", "presentation")
                        .text(g.to_string())
                        .into_node(),
                );
            }
        }
        let is_sel = selected_set.contains(opt.value.as_str());
        let opt_disabled = disabled || opt.disabled;
        let roving = !opt_disabled && roving_idx == Some(idx);
        let mut btn = VElement::new("button")
            .attr("type", "button")
            .attr("class", "s-select-option")
            .attr("role", "option")
            .attr("aria-selected", if is_sel { "true" } else { "false" })
            .attr("tabindex", if roving { "0" } else { "-1" })
            .attr("data-select-option", id)
            .attr("data-value", opt.value.clone())
            .attr("data-multiple", if multiple { "true" } else { "false" });
        if opt_disabled {
            btn = btn.attr("disabled", "");
        }
        if let Some(ic) = opt.icon {
            btn = btn.child(build_icon_svg(ic, ControlSize::Sm, Tone::Default, None));
        }
        let mut body = VElement::new("span")
            .attr("class", "s-select-option-body")
            .child(VElement::new("span").text(opt.label.clone()).into_node());
        if let Some(desc) = &opt.description {
            body = body.child(
                VElement::new("span")
                    .attr("class", "s-select-option-desc")
                    .text(desc.clone())
                    .into_node(),
            );
        }
        btn = btn.child(body.into_node());
        if is_sel {
            btn = btn.child(build_icon_svg(
                IconKind::Check,
                ControlSize::Sm,
                Tone::Accent,
                None,
            ));
        }
        list = list.child(btn.into_node());
    }
    list.into_node()
}

fn lower_menu_entry(entry: &MenuEntry, first_roving: &mut bool, ui: &WebUiState) -> VNode {
    match entry {
        MenuEntry::Separator => VElement::new("hr")
            .attr("class", "s-menu-sep")
            .attr("role", "separator")
            .into_node(),
        MenuEntry::Group { label, entries } => {
            let mut g = VElement::new("div")
                .attr("class", "s-menu-group")
                .attr("role", "group")
                .attr("aria-label", label.clone())
                .child(
                    VElement::new("div")
                        .attr("class", "s-menu-group-label")
                        .text(label.clone())
                        .into_node(),
                );
            for sub in entries {
                g = g.child(lower_menu_entry(sub, first_roving, ui));
            }
            g.into_node()
        }
        MenuEntry::Item {
            id,
            label,
            icon,
            shortcut,
            tone,
            disabled,
            checked,
        } => {
            let roving = if !*disabled && *first_roving {
                *first_roving = false;
                true
            } else {
                false
            };
            let role = if checked.is_some() {
                "menuitemcheckbox"
            } else {
                "menuitem"
            };
            let mut btn = VElement::new("button")
                .attr("type", "button")
                .attr("class", format!("s-menu-item {}", tone_class(*tone)))
                .attr("role", role)
                .attr("tabindex", if roving { "0" } else { "-1" })
                .node_id(id.as_str());
            if *disabled {
                btn = btn.attr("disabled", "");
            } else {
                btn = btn.attr("data-activate", id.as_str());
            }
            if let Some(chk) = checked {
                btn = btn.attr("aria-checked", if *chk { "true" } else { "false" });
            }
            if let Some(sc) = shortcut {
                btn = btn.attr(
                    "aria-keyshortcuts",
                    aria_keyshortcuts(*sc, ui.key_label_style),
                );
            }
            if let Some(true) = checked {
                btn = btn.child(build_icon_svg(
                    IconKind::Check,
                    ControlSize::Sm,
                    *tone,
                    None,
                ));
            } else if let Some(ic) = icon {
                btn = btn.child(build_icon_svg(*ic, ControlSize::Sm, *tone, None));
            }
            btn = btn.child(
                VElement::new("span")
                    .attr("class", "s-menu-item-label")
                    .text(label.clone())
                    .into_node(),
            );
            if let Some(sc) = shortcut {
                btn = btn.child(
                    VElement::new("kbd")
                        .attr("class", "s-kbd")
                        .attr("aria-hidden", "true")
                        .text(sc.format_label(ui.key_label_style))
                        .into_node(),
                );
            }
            btn.into_node()
        }
    }
}

fn tree_has_selected(nodes: &[TreeNode]) -> bool {
    nodes
        .iter()
        .any(|n| n.selected || (n.expanded && tree_has_selected(&n.children)))
}

fn lower_tree_node(
    node: &TreeNode,
    prefer_selected: bool,
    roving_assigned: &mut bool,
    ctx: &mut BuildCtx<'_>,
) -> VNode {
    let roving = if !*roving_assigned && (!prefer_selected || node.selected) {
        *roving_assigned = true;
        true
    } else {
        false
    };
    let mut li = VElement::new("li")
        .attr("class", "s-tree-node")
        .attr("role", "treeitem")
        .attr("tabindex", if roving { "0" } else { "-1" })
        .attr(
            "aria-selected",
            if node.selected { "true" } else { "false" },
        )
        .node_id(node.id.as_str())
        .attr("data-activate", node.id.as_str())
        .attr("data-inspect", node.id.as_str());
    if !node.children.is_empty() {
        li = li.attr(
            "aria-expanded",
            if node.expanded { "true" } else { "false" },
        );
    }
    let mut row = VElement::new("div").attr(
        "class",
        if node.selected {
            "s-tree-row s-selected"
        } else {
            "s-tree-row"
        },
    );
    let chevron = if node.children.is_empty() {
        VElement::new("span")
            .attr("class", "s-tree-chevron")
            .attr("aria-hidden", "true")
            .into_node()
    } else {
        let ic = if node.expanded {
            IconKind::ChevronDown
        } else {
            IconKind::ChevronRight
        };
        VElement::new("span")
            .attr("class", "s-tree-chevron")
            .attr("aria-hidden", "true")
            .child(build_icon_svg(ic, ControlSize::Sm, Tone::Muted, None))
            .into_node()
    };
    row = row.child(chevron);
    if let Some(ic) = node.icon {
        row = row.child(build_icon_svg(ic, ControlSize::Sm, Tone::Default, None));
    }
    let prev_inline = ctx.inline_ctx;
    ctx.inline_ctx = true;
    row = row.child(lower_node(&node.label, ctx));
    ctx.inline_ctx = prev_inline;
    li = li.child(row.into_node());

    if node.expanded && !node.children.is_empty() {
        let mut group = VElement::new("ul")
            .attr("class", "s-tree-group")
            .attr("role", "group");
        for ch in &node.children {
            group = group.child(lower_tree_node(ch, prefer_selected, roving_assigned, ctx));
        }
        li = li.child(group.into_node());
    }
    li.into_node()
}

fn lower_rich_text(rt: &RichText, mut parent: VElement) -> VElement {
    for run in &rt.runs {
        if run.text.is_empty() {
            continue;
        }
        parent = parent.child(lower_text_run(run));
    }
    parent
}

fn lower_text_run(run: &TextRun) -> VNode {
    let mut classes: Vec<&'static str> = Vec::new();
    if !matches!(run.tone, Tone::Default) {
        classes.push(tone_class(run.tone));
    }
    if let Some(bg) = run.bg {
        classes.push(text_fill_class(bg));
    }
    if let Some(syn) = run.syntax {
        classes.push(syntax_class(syn));
    }
    if let Some(dm) = run.diff_mark {
        classes.push(match dm {
            DiffMark::Added => "s-diff-run-add",
            DiffMark::Removed => "s-diff-run-rem",
        });
    }
    if run.code {
        classes.push("s-inline-code");
    }

    let mut vn = VNode::Text(run.text.clone());
    if run.code {
        vn = VElement::new("code").child(vn).into_node();
    }
    if run.strikethrough {
        vn = VElement::new("s").child(vn).into_node();
    }
    if run.emphasis {
        vn = VElement::new("em").child(vn).into_node();
    }
    if run.strong {
        vn = VElement::new("strong").child(vn).into_node();
    }

    if let Some(link) = &run.link
        && let Some((href, external)) = safe_link_href(link)
    {
        let mut a = VElement::new("a")
            .attr(
                "class",
                if classes.is_empty() {
                    "s-link".to_string()
                } else {
                    format!("s-link {}", classes.join(" "))
                },
            )
            .attr("href", href.clone())
            .child(vn);
        if external {
            a = a
                .attr("target", "_blank")
                .attr("rel", "noopener noreferrer")
                .attr("data-external-link", href);
        }
        return a.into_node();
    }

    if classes.is_empty() {
        vn
    } else {
        VElement::new("span")
            .attr("class", classes.join(" "))
            .child(vn)
            .into_node()
    }
}

fn safe_link_href(link: &Link) -> Option<(String, bool)> {
    match link.target() {
        Target::Web(u) => {
            let trimmed = u.trim();
            if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return None;
            }
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("https://") || lower.starts_with("http://") {
                Some((trimmed.to_string(), true))
            } else {
                None
            }
        }
        Target::Mail(u) => {
            let trimmed = u.trim();
            if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return None;
            }
            if trimmed.to_ascii_lowercase().starts_with("mailto:") {
                Some((trimmed.to_string(), true))
            } else {
                None
            }
        }
        Target::Within(frag) => {
            let clean = frag.trim().trim_start_matches('#');
            if clean.is_empty() || clean.chars().any(|c| c.is_control() || c.is_whitespace()) {
                None
            } else {
                Some((format!("#{clean}"), false))
            }
        }
        Target::File(_) => None,
    }
}

fn build_icon_svg(icon: IconKind, size: ControlSize, tone: Tone, label: Option<&str>) -> VNode {
    let sz_cls = match size {
        ControlSize::Sm => "s-icon-sm",
        ControlSize::Md => "s-icon-md",
        ControlSize::Lg => "s-icon-lg",
    };
    let cls = if matches!(tone, Tone::Default) {
        format!("s-icon {sz_cls}")
    } else {
        format!("s-icon {sz_cls} {}", tone_class(tone))
    };
    build_icon_svg_with_class(icon, &cls, label)
}

fn build_icon_svg_with_class(icon: IconKind, class: &str, label: Option<&str>) -> VNode {
    let mut svg = VElement::svg("svg")
        .attr("class", class)
        .attr("viewBox", "0 0 16 16")
        .attr("fill", "none")
        .attr("stroke", "currentColor")
        .attr("stroke-width", "1.5")
        .attr("stroke-linecap", "round")
        .attr("stroke-linejoin", "round");
    match label {
        Some(l) if !l.is_empty() => {
            svg = svg.attr("role", "img").attr("aria-label", l.to_string());
        }
        _ => {
            svg = svg.attr("aria-hidden", "true");
        }
    }
    for d in icon_paths(icon) {
        svg = svg.child(VElement::svg("path").attr("d", *d).into_node());
    }
    svg.into_node()
}

fn apply_flex(mut node: VNode, flex: Flex) -> VNode {
    match flex {
        Flex::Auto => node,
        Flex::Fixed => match &mut node {
            VNode::Element(el) => {
                append_class(el, "s-flex-fixed");
                node
            }
            VNode::Text(_) => VElement::new("span")
                .attr("class", "s-flex-fixed")
                .child(node)
                .into_node(),
        },
        Flex::Grow(w) => {
            let weight = w.max(1);
            match &mut node {
                VNode::Element(el) => {
                    append_class(el, "s-flex-grow");
                    if weight != 1 {
                        append_style(el, &format!("--s-flex-grow:{weight}"));
                    }
                    node
                }
                VNode::Text(_) => {
                    let mut wrap = VElement::new("div")
                        .attr("class", "s-flex-grow")
                        .child(node);
                    if weight != 1 {
                        wrap = wrap.attr("style", format!("--s-flex-grow:{weight}"));
                    }
                    wrap.into_node()
                }
            }
        }
    }
}

fn upsert_attr(attrs: &mut Vec<(String, String)>, key: &str, value: String) {
    if let Some((_, existing)) = attrs.iter_mut().find(|(k, _)| k == key) {
        *existing = value;
    } else {
        attrs.push((key.to_string(), value));
    }
}

fn append_class(el: &mut VElement, extra: &str) {
    if let Some((_, val)) = el.attrs.iter_mut().find(|(k, _)| k == "class") {
        if !val.is_empty() {
            val.push(' ');
        }
        val.push_str(extra);
    } else {
        el.attrs.push(("class".to_string(), extra.to_string()));
    }
}

fn append_style(el: &mut VElement, decl: &str) {
    if let Some((_, val)) = el.attrs.iter_mut().find(|(k, _)| k == "style") {
        if !val.is_empty() && !val.ends_with(';') {
            val.push(';');
        }
        val.push_str(decl);
    } else {
        el.attrs.push(("style".to_string(), decl.to_string()));
    }
}

fn apply_field_meta(
    mut el: VElement,
    meta: Option<&FieldMeta>,
    fallback_label: &str,
    invalid: bool,
) -> VElement {
    let mut has_labelled_by = false;
    if let Some(m) = meta {
        if let Some(lid) = &m.labelled_by {
            el = el.attr("aria-labelledby", dom_id(lid.as_str()));
            has_labelled_by = true;
        }
        if !m.described_by.is_empty() {
            let ids: Vec<String> = m.described_by.iter().map(|d| dom_id(d.as_str())).collect();
            el = el.attr("aria-describedby", ids.join(" "));
        }
        if m.required {
            el = el.attr("required", "").attr("aria-required", "true");
        }
    }
    if !has_labelled_by && !fallback_label.is_empty() {
        el = el.attr("aria-label", fallback_label.to_string());
    }
    if invalid {
        el = el.attr("aria-invalid", "true");
    }
    el
}

fn attach_virtual_attrs(
    el: VElement,
    id: &str,
    vw: VirtualWindow,
    rendered: usize,
    row_rem: f32,
) -> VElement {
    let density = match vw.row_density {
        Density::Compact => "compact",
        Density::Default => "default",
        Density::Comfortable => "comfortable",
    };
    let end = vw.offset.saturating_add(rendered).min(vw.total_rows);
    el.attr("data-virtual-id", id)
        .attr("data-total-rows", vw.total_rows.to_string())
        .attr("data-window-start", vw.offset.to_string())
        .attr("data-window-end", end.to_string())
        .attr("data-row-density", density)
        .attr("data-row-rem", format!("{row_rem:.2}"))
}

/// Calibrated virtual row height in `rem` matching CSS v2 density spacing.
#[must_use]
pub const fn row_rem_for_density(density: Density) -> f32 {
    match density {
        Density::Compact => 1.85,
        Density::Default => 2.25,
        Density::Comfortable => 2.65,
    }
}

fn format_scroll_anchor(anchor: &ScrollAnchor) -> String {
    match anchor {
        ScrollAnchor::Start => String::from("start"),
        ScrollAnchor::End => String::from("end"),
        ScrollAnchor::Item(id) => format!("item:{}", id.as_str()),
        ScrollAnchor::Index(idx) => format!("index:{idx}"),
    }
}

/// Formats a portable [`Shortcut`] as a WAI-ARIA 1.2 `aria-keyshortcuts` value
/// (e.g., `"Meta+K"`, `"Control+S"`, `"Shift+F10"`, `"Enter"`).
#[must_use]
pub fn aria_keyshortcuts(sc: Shortcut, style: KeyLabelStyle) -> String {
    let mut parts: Vec<String> = Vec::new();
    let has_primary = sc.modifiers.contains(Modifiers::PRIMARY);
    let has_ctrl = sc.modifiers.contains(Modifiers::CONTROL);
    let has_meta = sc.modifiers.contains(Modifiers::META);

    match style {
        KeyLabelStyle::Apple => {
            if has_ctrl {
                parts.push(String::from("Control"));
            }
            if sc.modifiers.contains(Modifiers::ALT) {
                parts.push(String::from("Alt"));
            }
            if sc.modifiers.contains(Modifiers::SHIFT) {
                parts.push(String::from("Shift"));
            }
            if has_primary || has_meta {
                parts.push(String::from("Meta"));
            }
        }
        KeyLabelStyle::Standard => {
            if has_primary || has_ctrl {
                parts.push(String::from("Control"));
            }
            if has_meta {
                parts.push(String::from("Meta"));
            }
            if sc.modifiers.contains(Modifiers::ALT) {
                parts.push(String::from("Alt"));
            }
            if sc.modifiers.contains(Modifiers::SHIFT) {
                parts.push(String::from("Shift"));
            }
        }
    }

    let key_tok = match sc.key {
        KeyCode::Char(' ') => String::from("Space"),
        KeyCode::Char('+') => String::from("Plus"),
        KeyCode::Char(c) => c.to_ascii_uppercase().to_string(),
        KeyCode::Enter => String::from("Enter"),
        KeyCode::Escape => String::from("Escape"),
        KeyCode::Tab => String::from("Tab"),
        KeyCode::Space => String::from("Space"),
        KeyCode::Backspace => String::from("Backspace"),
        KeyCode::Delete => String::from("Delete"),
        KeyCode::Home => String::from("Home"),
        KeyCode::End => String::from("End"),
        KeyCode::PageUp => String::from("PageUp"),
        KeyCode::PageDown => String::from("PageDown"),
        KeyCode::Up => String::from("ArrowUp"),
        KeyCode::Down => String::from("ArrowDown"),
        KeyCode::Left => String::from("ArrowLeft"),
        KeyCode::Right => String::from("ArrowRight"),
        KeyCode::F(n) => format!("F{n}"),
    };
    parts.push(key_tok);
    parts.join("+")
}

fn extract_plain_text(node: &Node) -> String {
    let mut out = String::new();
    collect_plain_text(node, &mut out);
    out
}

fn collect_plain_text(node: &Node, out: &mut String) {
    match node {
        Node::Text { content, .. } => out.push_str(&content.plain_text()),
        Node::Badge { label, .. } => out.push_str(label),
        Node::Heading { title, .. } => collect_plain_text(title, out),
        Node::Stack { children, .. } => {
            for item in children {
                if !out.is_empty() {
                    out.push(' ');
                }
                collect_plain_text(&item.node, out);
            }
        }
        Node::Memo { child, .. } => collect_plain_text(child, out),
        Node::AtDepth { child, .. } | Node::Frame { child, .. } => {
            collect_plain_text(child, out);
        }
        _ => {}
    }
}

const fn gap_class(step: Space) -> &'static str {
    match step {
        Space::None => "s-gap-none",
        Space::Xxs => "s-gap-xxs",
        Space::Xs => "s-gap-xs",
        Space::Sm => "s-gap-sm",
        Space::Md => "s-gap-md",
        Space::Lg => "s-gap-lg",
        Space::Xl => "s-gap-xl",
        Space::Xxl => "s-gap-xxl",
    }
}

const fn pad_class(step: Space) -> &'static str {
    match step {
        Space::None => "s-pad-none",
        Space::Xxs => "s-pad-xxs",
        Space::Xs => "s-pad-xs",
        Space::Sm => "s-pad-sm",
        Space::Md => "s-pad-md",
        Space::Lg => "s-pad-lg",
        Space::Xl => "s-pad-xl",
        Space::Xxl => "s-pad-xxl",
    }
}

const fn align_class(a: Align) -> &'static str {
    match a {
        Align::Start => "s-align-start",
        Align::Center => "s-align-center",
        Align::End => "s-align-end",
        Align::Stretch => "s-align-stretch",
        Align::Baseline => "s-align-baseline",
    }
}

const fn justify_class(j: Justify) -> &'static str {
    match j {
        Justify::Start => "s-justify-start",
        Justify::Center => "s-justify-center",
        Justify::End => "s-justify-end",
        Justify::SpaceBetween => "s-justify-between",
        Justify::SpaceAround => "s-justify-around",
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

const fn tone_class(tone: Tone) -> &'static str {
    match tone {
        Tone::Default => "s-tone-default",
        Tone::Strong => "s-tone-strong",
        Tone::Muted => "s-tone-muted",
        Tone::Accent => "s-tone-accent",
        Tone::Success => "s-tone-success",
        Tone::Warning => "s-tone-warning",
        Tone::Danger => "s-tone-danger",
        Tone::Info => "s-tone-info",
    }
}

const fn tone_box_class(tone: Tone) -> &'static str {
    match tone {
        Tone::Default => "s-tone-box-default",
        Tone::Strong => "s-tone-box-strong",
        Tone::Muted => "s-tone-box-muted",
        Tone::Accent => "s-tone-box-accent",
        Tone::Success => "s-tone-box-success",
        Tone::Warning => "s-tone-box-warning",
        Tone::Danger => "s-tone-box-danger",
        Tone::Info => "s-tone-box-info",
    }
}

const fn tone_fill_class(tone: Tone) -> &'static str {
    match tone {
        Tone::Default => "s-tone-fill-default",
        Tone::Strong => "s-tone-fill-strong",
        Tone::Muted => "s-tone-fill-muted",
        Tone::Accent => "s-tone-fill-accent",
        Tone::Success => "s-tone-fill-success",
        Tone::Warning => "s-tone-fill-warning",
        Tone::Danger => "s-tone-fill-danger",
        Tone::Info => "s-tone-fill-info",
    }
}

const fn btn_tone_class(tone: Tone) -> &'static str {
    match tone {
        Tone::Default => "s-btn-tone-default",
        Tone::Strong => "s-btn-tone-strong",
        Tone::Muted => "s-btn-tone-muted",
        Tone::Accent => "s-btn-tone-accent",
        Tone::Success => "s-btn-tone-success",
        Tone::Warning => "s-btn-tone-warning",
        Tone::Danger => "s-btn-tone-danger",
        Tone::Info => "s-btn-tone-info",
    }
}

const fn text_fill_class(fill: TextFill) -> &'static str {
    match fill {
        TextFill::Selected => "s-bg-selected",
        TextFill::Subtle => "s-bg-subtle",
        TextFill::Tone(Tone::Default) => "s-bg-tone-default",
        TextFill::Tone(Tone::Strong) => "s-bg-tone-strong",
        TextFill::Tone(Tone::Muted) => "s-bg-tone-muted",
        TextFill::Tone(Tone::Accent) => "s-bg-tone-accent",
        TextFill::Tone(Tone::Success) => "s-bg-tone-success",
        TextFill::Tone(Tone::Warning) => "s-bg-tone-warning",
        TextFill::Tone(Tone::Danger) => "s-bg-tone-danger",
        TextFill::Tone(Tone::Info) => "s-bg-tone-info",
        TextFill::DiffAdded => "s-bg-diff-add",
        TextFill::DiffRemoved => "s-bg-diff-rem",
    }
}

const fn syntax_class(syn: Syntax) -> &'static str {
    match syn {
        Syntax::Keyword => "s-syn-keyword",
        Syntax::Type => "s-syn-type",
        Syntax::Function => "s-syn-function",
        Syntax::String => "s-syn-string",
        Syntax::Number => "s-syn-number",
        Syntax::Comment => "s-syn-comment",
        Syntax::Attribute => "s-syn-attribute",
        Syntax::Macro => "s-syn-macro",
    }
}

const fn col_align_class(align: ColumnAlign) -> &'static str {
    match align {
        ColumnAlign::Left => "s-align-l",
        ColumnAlign::Center => "s-align-c",
        ColumnAlign::Right => "s-align-r",
    }
}

fn col_width_style(width: ColumnWidth) -> Option<String> {
    match width {
        ColumnWidth::Auto => None,
        ColumnWidth::Shrink => Some(String::from("width:1%;white-space:nowrap")),
        ColumnWidth::Grow(w) => Some(format!("width:{}%", (u16::from(w.max(1)) * 15).min(80))),
        ColumnWidth::Percent(p) => Some(format!("width:{}%", p.clamp(5, 95))),
    }
}

// ---------------------------------------------------------------------------
// HTML5 + Inline SVG Serialization & TOC Extraction
// ---------------------------------------------------------------------------

/// Serializes any [`VNode`] directly into HTML5 + inline SVG markup.
#[must_use]
pub fn serialize_vnode(node: &VNode) -> String {
    let mut out = String::with_capacity(1024);
    write_vnode(node, &mut out);
    out
}

fn is_html_void(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn write_vnode(node: &VNode, out: &mut String) {
    match node {
        VNode::Text(s) => out.push_str(&esc(s)),
        VNode::Element(el) => {
            out.push('<');
            out.push_str(el.tag);
            for (k, v) in &el.attrs {
                out.push(' ');
                out.push_str(k);
                if !v.is_empty() || !is_boolean_attr(k) {
                    out.push_str("=\"");
                    out.push_str(&esc_attr(v));
                    out.push('"');
                }
            }
            if !el.svg && is_html_void(el.tag) {
                out.push('>');
                return;
            }
            if el.svg && el.children.is_empty() {
                out.push_str("/>");
                return;
            }
            out.push('>');
            for ch in &el.children {
                write_vnode(ch, out);
            }
            out.push_str("</");
            out.push_str(el.tag);
            out.push('>');
        }
    }
}

fn is_boolean_attr(name: &str) -> bool {
    matches!(
        name,
        "disabled" | "checked" | "selected" | "open" | "readonly" | "required" | "multiple"
    )
}

/// Extracts `<h1>..<h6>` heading entries directly from a [`VNode`] tree in one pass.
#[must_use]
pub fn collect_toc(node: &VNode) -> Vec<TocEntry> {
    let mut entries = Vec::new();
    walk_toc(node, &mut entries);
    entries
}

fn walk_toc(node: &VNode, out: &mut Vec<TocEntry>) {
    let VNode::Element(el) = node else {
        return;
    };
    let level = match el.tag {
        "h1" => Some(1),
        "h2" => Some(2),
        "h3" => Some(3),
        "h4" => Some(4),
        "h5" => Some(5),
        "h6" => Some(6),
        _ => None,
    };
    if let Some(lvl) = level
        && let Some(id) = el.attr_value("id")
    {
        let mut title = String::new();
        collect_vnode_text(node, &mut title);
        if !title.trim().is_empty() {
            out.push(TocEntry {
                id: id.to_string(),
                level: lvl,
                title: title.trim().to_string(),
            });
        }
    }
    for ch in &el.children {
        walk_toc(ch, out);
    }
}

fn collect_vnode_text(node: &VNode, out: &mut String) {
    match node {
        VNode::Text(s) => out.push_str(s),
        VNode::Element(el) => {
            for ch in &el.children {
                collect_vnode_text(ch, out);
            }
        }
    }
}

/// Returns `true` if `node` or any descendant carries a `data-copy` attribute.
#[must_use]
pub fn vnode_has_copy(node: &VNode) -> bool {
    match node {
        VNode::Text(_) => false,
        VNode::Element(el) => {
            el.attr_value("data-copy").is_some() || el.children.iter().any(vnode_has_copy)
        }
    }
}

/// Returns `true` if `node` or any descendant matches `node_id`.
#[must_use]
pub fn vnode_contains_id(node: &VNode, target_id: &str) -> bool {
    match node {
        VNode::Text(_) => false,
        VNode::Element(el) => {
            el.node_id.as_deref() == Some(target_id)
                || el.children.iter().any(|c| vnode_contains_id(c, target_id))
        }
    }
}

// ---------------------------------------------------------------------------
// Target-Independent Keyed VDOM Patcher
// ---------------------------------------------------------------------------

/// Patches `current` in place to equal `next`, skipping unchanged `Node::Memo`
/// subtrees in `O(1)` and recording [`PatchMetrics`].
pub fn patch_vnode(
    current: &mut VNode,
    next: &VNode,
    focused_id: Option<&str>,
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
            if let (Some(cm), Some(nm)) = (&cur_el.memo, &next_el.memo)
                && cm == nm
            {
                metrics.memo_skips += 1;
                return;
            }
            if cur_el.attrs != next_el.attrs {
                cur_el.attrs = next_el.attrs.clone();
                metrics.attrs_updated += 1;
            }
            cur_el.node_id = next_el.node_id.clone();
            cur_el.key = next_el.key.clone();
            cur_el.memo = next_el.memo.clone();
            patch_children(&mut cur_el.children, &next_el.children, focused_id, metrics);
        }
        (cur, nxt) => {
            if let Some(fid) = focused_id
                && vnode_contains_id(cur, fid)
            {
                metrics.focused_node_moved = true;
            }
            *cur = nxt.clone();
            metrics.nodes_replaced += 1;
        }
    }
}

fn patch_children(
    current: &mut Vec<VNode>,
    next: &[VNode],
    focused_id: Option<&str>,
    metrics: &mut PatchMetrics,
) {
    let any_keyed = next.iter().any(|n| match n {
        VNode::Element(e) => e.reconciliation_key().is_some(),
        VNode::Text(_) => false,
    });
    if !any_keyed {
        let min_len = current.len().min(next.len());
        for i in 0..min_len {
            patch_vnode(&mut current[i], &next[i], focused_id, metrics);
        }
        if current.len() > next.len() {
            current.truncate(next.len());
        } else {
            for item in &next[min_len..] {
                current.push(item.clone());
                metrics.nodes_replaced += 1;
            }
        }
        return;
    }

    let mut old_by_key: HashMap<String, VNode> = HashMap::new();
    let mut old_unkeyed: Vec<VNode> = Vec::new();
    for old in current.drain(..) {
        match &old {
            VNode::Element(e) => {
                if let Some(k) = e.reconciliation_key() {
                    old_by_key.insert(k.to_string(), old);
                } else {
                    old_unkeyed.push(old);
                }
            }
            VNode::Text(_) => old_unkeyed.push(old),
        }
    }
    let mut unkeyed_iter = old_unkeyed.into_iter();
    let mut out = Vec::with_capacity(next.len());
    for target in next {
        let matched = match target {
            VNode::Element(e) => e.reconciliation_key().and_then(|k| old_by_key.remove(k)),
            VNode::Text(_) => None,
        };
        if let Some(mut old) = matched {
            patch_vnode(&mut old, target, focused_id, metrics);
            out.push(old);
        } else if matches!(target, VNode::Element(e) if e.reconciliation_key().is_some()) {
            out.push(target.clone());
            metrics.nodes_replaced += 1;
        } else if let Some(mut old) = unkeyed_iter.next() {
            patch_vnode(&mut old, target, focused_id, metrics);
            out.push(old);
        } else {
            out.push(target.clone());
            metrics.nodes_replaced += 1;
        }
    }
    *current = out;
}

/// Computes viewport-clamped `(left, top)` pixel coordinates for an `Anchored`
/// layer relative to its anchor bounding box `(left, top, right, bottom)`.
#[must_use]
pub fn clamp_anchored_position(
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
