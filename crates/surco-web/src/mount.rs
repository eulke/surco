//! WebAssembly browser application host (`mount`, `Root`, `Mounted`).
//!
//! Compiles exclusively for `wasm32-unknown-unknown`. Drives any [`surco_core::App`]
//! over [`surco_core::Turns`], patches the live DOM by `PartId` with `O(1)` `Memo`
//! skipping and focused-node stability, preserves native browser Undo (`⌘Z`) and
//! Safari IME composition carets, and records event-to-rAF timings in a 1,000-entry
//! ring buffer on `window.__surcoFrameTimes`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use js_sys::{Array, Function, Reflect, Uint8Array};
use surco_core::boxes::{BoxSight, Boxes, Element};
use surco_core::canvas::CanvasInput;
use surco_core::components::{OverlayKind, ScreenBoxes};
use surco_core::prompt::{Key, Mods, Selection, Stroke};
use surco_core::{
    App, Ask, Dropped, Glyphs, Input, Mailbox, Motion, NotifyAction, PartId, Performs, Posture,
    Route, Tick, Timestamp, Turns, View,
};
use surco_tokens::Theme;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::{Closure, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AddEventListenerOptions, CompositionEvent, Document, DragEvent, Element as DomElement, Event,
    FocusOptions, HtmlDialogElement, HtmlElement, HtmlInputElement, HtmlSelectElement,
    HtmlTextAreaElement, KeyboardEvent, MouseEvent, Node, PointerEvent, VisibilityState,
    WheelEvent, Window,
};

use crate::style::{theme_color_scheme, theme_css_properties};
use crate::vdom::{
    HostUiState, VIRTUALIZE_THRESHOLD, VNode, build_screen_vdom, clamp_popover_position,
    decode_stroke, sight_anchor, virtual_window, vnode_contains_part,
};

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const FRAME_RING_CAP: usize = 1000;
/// Maximum per-file byte size read during browser drag-and-drop (`16 MiB`).
const MAX_DROP_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Mount target and theme pair passed to [`mount`].
#[derive(Debug, Clone)]
pub struct Root {
    pub element: DomElement,
    pub dark: Theme,
    pub light: Theme,
}

impl Root {
    /// Creates a [`Root`] around `element` using Surco's built-in dark and light themes.
    #[must_use]
    pub fn new(element: DomElement) -> Self {
        Self {
            element,
            dark: Theme::dark(),
            light: Theme::light(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RoutingMode {
    History,
    Hash,
}

impl RoutingMode {
    fn from_root(root: &DomElement) -> Self {
        match root.get_attribute("data-routing").as_deref() {
            Some("hash") => Self::Hash,
            _ => Self::History,
        }
    }

    fn current_route(self, window: &Window) -> Option<String> {
        match self {
            Self::History => {
                let path = window.location().pathname().ok()?;
                (!path.is_empty()).then_some(path)
            }
            Self::Hash => {
                let raw = window.location().hash().ok()?;
                let trimmed = raw.strip_prefix('#').unwrap_or(&raw);
                if trimmed.is_empty() {
                    None
                } else if trimmed.starts_with('/') {
                    Some(trimmed.to_string())
                } else {
                    Some(format!("/{trimmed}"))
                }
            }
        }
    }

    fn format_url(self, route_path: &str) -> String {
        match self {
            Self::History => route_path.to_string(),
            Self::Hash => {
                if route_path.starts_with('#') {
                    route_path.to_string()
                } else if route_path.starts_with('/') {
                    format!("#{route_path}")
                } else {
                    format!("#/{route_path}")
                }
            }
        }
    }
}

type RafClosure = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

struct ListenerRegistration {
    target: web_sys::EventTarget,
    kind: &'static str,
    capture: bool,
    closure: Closure<dyn FnMut(Event)>,
}

impl Drop for ListenerRegistration {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback_and_bool(
            self.kind,
            self.closure.as_ref().unchecked_ref(),
            self.capture,
        );
    }
}

/// Active browser mount handle. Dropping it detaches all event listeners and
/// cancels any pending animation frame callback.
pub struct Mounted {
    window: Window,
    _listeners: Vec<ListenerRegistration>,
    raf_id: Rc<RefCell<Option<i32>>>,
    raf: RafClosure,
}

impl Drop for Mounted {
    fn drop(&mut self) {
        if let Some(id) = self.raf_id.borrow_mut().take() {
            let _ = self.window.cancel_animation_frame(id);
        }
        *self.raf.borrow_mut() = None;
    }
}

struct ActiveDrag {
    pointer_id: i32,
    kind: DragKind,
}

enum DragKind {
    CanvasPan {
        part: String,
        last_x: f32,
        last_y: f32,
    },
    CanvasPort {
        part: String,
        from_node: String,
        start_x: f32,
        start_y: f32,
    },
    Split {
        part: String,
    },
}

struct HostState<A: App, P: Performs<A>> {
    window: Window,
    document: Document,
    root: DomElement,
    routing: RoutingMode,
    last_route: String,
    turns: Turns<A, P>,
    boxes_ctx: Boxes,
    ui: HostUiState,
    last_sights: HashMap<String, (BoxSight, usize)>,
    last_vdom: Option<VNode>,
    last_title: String,
    composing_part: Option<String>,
    last_screen_focus: Option<String>,
    last_focused_part: Option<String>,
    overlay_open: bool,
    overlay_return_part: Option<String>,
    last_popover_anchor: Option<String>,
    notify_action: Option<NotifyAction>,
    active_drag: Option<ActiveDrag>,
    touch_points: HashMap<i32, (f32, f32)>,
    last_pinch_dist: Option<f32>,
    frame_times: Vec<f64>,
    pending_event_ts: Option<f64>,
    raf_id: Rc<RefCell<Option<i32>>>,
    raf_closure: RafClosure,
}

impl<A, P> HostState<A, P>
where
    A: App + 'static,
    P: Performs<A> + 'static,
{
    fn now_ms(&self) -> f64 {
        self.window.performance().map_or(0.0, |p| p.now())
    }

    fn current_tick(&self) -> Tick {
        let ms = self.now_ms().max(0.0) as u64;
        Tick {
            elapsed: Duration::from_millis(ms),
            now: Timestamp::from_millis(ms as i64),
        }
    }

    fn current_view(&self) -> View {
        let width = self
            .window
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(1280.0);
        let reduced = self
            .window
            .match_media("(prefers-reduced-motion: reduce)")
            .ok()
            .flatten()
            .is_some_and(|m| m.matches());
        View {
            posture: Posture::Web,
            beside: width >= 900.0,
            glyphs: Glyphs::Unicode,
            motion: if reduced {
                Motion::Still
            } else {
                Motion::Moves
            },
        }
    }

    fn dispatch(&mut self, input: Input<A::News>, event_ts: Option<f64>) -> bool {
        let outcome = self.turns.turn(input);
        let news_asks = self.turns.drain_news();
        let has_asks = !outcome.asks.is_empty() || !news_asks.is_empty();
        if !outcome.handled && !has_asks {
            return false;
        }
        if self.pending_event_ts.is_none() {
            self.pending_event_ts = event_ts.or_else(|| Some(self.now_ms()));
        }
        for ask in outcome.asks.into_iter().chain(news_asks) {
            self.handle_ask(ask);
        }
        self.render_and_patch();
        self.schedule_frame_timing();
        outcome.handled
    }

    fn handle_ask(&mut self, ask: Ask) {
        match ask {
            Ask::Navigate(route) => {
                if let Ok(history) = self.window.history() {
                    let current = self.routing.current_route(&self.window).unwrap_or_default();
                    if current != route.path {
                        let target = self.routing.format_url(&route.path);
                        let _ = if route.replace {
                            history.replace_state_with_url(&JsValue::NULL, "", Some(&target))
                        } else {
                            history.push_state_with_url(&JsValue::NULL, "", Some(&target))
                        };
                    }
                    self.last_route = route.path;
                }
            }
            Ask::Notify {
                title,
                body,
                action,
                ..
            } => {
                self.ui.notification = Some((title, body));
                self.notify_action = action;
            }
            Ask::Copy(text) => {
                let nav = self.window.navigator();
                let _ = nav.clipboard().write_text(&text);
            }
            Ask::Leave(_) | Ask::Bell => {}
        }
    }

    fn active_part_id(&self) -> Option<String> {
        self.document
            .active_element()
            .and_then(|el| el.get_attribute("data-part"))
    }

    fn render_and_patch(&mut self) {
        let view = self.current_view();
        let screen = self.turns.view(&view);
        if let Some(title) = &screen.title
            && self.last_title != *title
        {
            self.document.set_title(title);
            self.last_title = title.clone();
        }
        let screen_boxes = screen.boxes(&self.boxes_ctx);
        let next_overlay = screen_boxes.overlay.as_ref().map(|o| o.kind.clone());
        let focus_target = screen_boxes.focus.as_ref().map(|p| p.as_str().to_string());

        // Track `BoxSight` changes (and growing `BoxSight::End` streams) so
        // programmatic updates sync both virtualized window offsets and DOM
        // `scrollTop` without fighting manual user scrolling, and prune stale
        // `scroll_rows` entries for containers removed from the current view.
        let mut current_sights = Vec::new();
        let mut active_virtual = HashSet::new();
        collect_screen_sights(&screen_boxes, &mut current_sights, &mut active_virtual);
        self.ui
            .scroll_rows
            .retain(|part, _| active_virtual.contains(part));

        let mut changed_sights = Vec::new();
        let mut next_sights = HashMap::with_capacity(current_sights.len());
        for (part, sight, total) in current_sights {
            let prev = self.last_sights.get(&part).copied();
            let sight_changed = prev.map(|(s, _)| s) != Some(sight);
            let end_grew = matches!(prev, Some((BoxSight::End, prev_total)) if sight == BoxSight::End
                && total > prev_total
                && self
                    .ui
                    .scroll_rows
                    .get(&part)
                    .is_none_or(|&row| row.saturating_add(20) >= prev_total));
            if prev.is_none() || sight_changed || end_grew {
                if total > VIRTUALIZE_THRESHOLD {
                    let target_row = sight_anchor(sight, total).unwrap_or(0);
                    self.ui.scroll_rows.insert(part.clone(), target_row);
                }
                if prev.is_some() || sight != BoxSight::Start {
                    changed_sights.push((part.clone(), sight, total));
                }
            }
            next_sights.insert(part, (sight, total));
        }
        self.last_sights = next_sights;

        // Save triggering PartId before opening (or re-anchoring) an overlay.
        match &next_overlay {
            Some(OverlayKind::Popover { anchor }) => {
                self.overlay_return_part = Some(anchor.as_str().to_string());
            }
            Some(_) if !self.overlay_open => {
                self.overlay_return_part = self.active_part_id();
            }
            _ => {}
        }

        let next_vdom = build_screen_vdom(&screen_boxes, &self.ui);
        let focused_part = self
            .composing_part
            .clone()
            .or_else(|| self.active_part_id());

        if let Some(prev) = self.last_vdom.take() {
            if let Some(first_child) = self.root.first_child() {
                let _ = patch_dom_node(
                    &self.document,
                    &self.root,
                    &first_child,
                    &prev,
                    &next_vdom,
                    focused_part.as_deref(),
                    self.composing_part.as_deref(),
                );
            } else if let Ok(created) = create_dom_node(&self.document, &next_vdom) {
                let _ = self.root.append_child(&created);
            }
        } else {
            self.root.set_inner_html("");
            if let Ok(created) = create_dom_node(&self.document, &next_vdom) {
                let _ = self.root.append_child(&created);
            }
        }
        self.last_vdom = Some(next_vdom);

        // Keep DOM focus synchronized with the checked radio chip when focus
        // is already inside a `SelectStyle::Chips` radiogroup.
        if let Some(active) = self.document.active_element()
            && active.has_attribute("data-select-chip")
            && active.get_attribute("aria-checked").as_deref() != Some("true")
            && let Ok(Some(group)) = active.closest("[role='radiogroup']")
            && let Ok(Some(checked)) = group.query_selector("[role='radio'][aria-checked='true']")
            && let Ok(html) = checked.dyn_into::<HtmlElement>()
        {
            focus_no_scroll(&html);
        }

        // Synchronize DOM scroll offsets for containers whose `BoxSight` changed.
        self.sync_sights(&changed_sights);

        // Manage `<dialog>` modal/drawer open state, Popover anchor positioning, and focus restoration.
        self.sync_overlay(next_overlay, focus_target.as_deref());
    }

    fn sync_sights(&self, changed: &[(String, BoxSight, usize)]) {
        for (part, sight, total) in changed {
            let sel = format!("[data-part='{}']", css_escape(part));
            let Ok(Some(el)) = self.root.query_selector(&sel) else {
                continue;
            };
            let scroller = if el.scroll_height() > el.client_height() {
                el.clone()
            } else if let Ok(Some(anc)) = el.closest(".s-scroll, .s-stream") {
                anc
            } else {
                el.clone()
            };
            match *sight {
                BoxSight::Start => scroller.set_scroll_top(0),
                BoxSight::End => scroller.set_scroll_top(scroller.scroll_height()),
                BoxSight::Pointer(_) => {
                    if let Ok(Some(active)) = el.query_selector("[aria-selected='true']") {
                        let sr = scroller.get_bounding_client_rect();
                        let ar = active.get_bounding_client_rect();
                        if ar.top() < sr.top() {
                            let delta = (sr.top() - ar.top()).ceil() as i32;
                            scroller.set_scroll_top((scroller.scroll_top() - delta).max(0));
                        } else if ar.bottom() > sr.bottom() {
                            let delta = (ar.bottom() - sr.bottom()).ceil() as i32;
                            scroller.set_scroll_top(scroller.scroll_top() + delta);
                        }
                    }
                }
                BoxSight::Row(row) => {
                    if *total > 0 {
                        let frac = (row as f64 / *total as f64).clamp(0.0, 1.0);
                        let target_y = (frac * f64::from(scroller.scroll_height())).round() as i32;
                        scroller.set_scroll_top(target_y);
                    }
                }
            }
        }
    }

    fn handle_container_scroll(&mut self, scroller: &DomElement) {
        if !self.root.contains(Some(scroller.as_ref())) {
            return;
        }
        // Ignore purely horizontal scroll containers (e.g. `ol.s-code-lines`
        // with `overflow-x: auto` and no vertical overflow) so horizontal
        // scrolling never overwrites vertical virtualized window offsets.
        if scroller.scroll_height() <= scroller.client_height() {
            return;
        }
        let mut virtual_els = Vec::new();
        if scroller.has_attribute("data-virtual-part") {
            virtual_els.push(scroller.clone());
        } else if let Ok(nodes) = scroller.query_selector_all("[data-virtual-part]") {
            for idx in 0..nodes.length() {
                if let Some(node) = nodes.item(idx)
                    && let Ok(el) = node.dyn_into::<DomElement>()
                {
                    virtual_els.push(el);
                }
            }
        }
        if virtual_els.is_empty() {
            return;
        }

        let mut changed = false;
        let scroller_rect = scroller.get_bounding_client_rect();
        let client_h = f64::from(scroller.client_height()).max(0.0);
        for vel in virtual_els {
            let Some(part) = vel.get_attribute("data-virtual-part") else {
                continue;
            };
            let Some(total) = vel
                .get_attribute("data-total-rows")
                .and_then(|s| s.parse::<usize>().ok())
            else {
                continue;
            };
            if total <= VIRTUALIZE_THRESHOLD {
                continue;
            }
            let cur_start = vel
                .get_attribute("data-window-start")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
            let cur_end = vel
                .get_attribute("data-window-end")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(total);

            let row = if scroller.is_same_node(Some(vel.as_ref())) {
                let scroll_top = f64::from(scroller.scroll_top()).max(0.0);
                let scroll_h = f64::from(scroller.scroll_height()).max(1.0);
                let center = (scroll_top + client_h * 0.5).min(scroll_h);
                ((center / scroll_h) * (total as f64))
                    .floor()
                    .clamp(0.0, (total - 1) as f64) as usize
            } else {
                let vr = vel.get_bounding_client_rect();
                let vh = vr.height().max(1.0);
                let offset_into_vel = (scroller_rect.top() - vr.top()).max(0.0);
                let center = (offset_into_vel + client_h * 0.5).min(vh);
                ((center / vh) * (total as f64))
                    .floor()
                    .clamp(0.0, (total - 1) as f64) as usize
            };

            let margin = 15usize;
            let near_top = cur_start > 0 && row < cur_start.saturating_add(margin);
            let near_bottom = cur_end < total && row.saturating_add(margin) >= cur_end;
            let outside = row < cur_start || row >= cur_end;
            if outside || near_top || near_bottom {
                let (new_start, new_end) = virtual_window(total, Some(row), None);
                if (new_start, new_end) != (cur_start, cur_end) {
                    self.ui.scroll_rows.insert(part, row);
                    changed = true;
                }
            }
        }
        if changed {
            self.render_and_patch();
        }
    }

    fn reposition_popover(&self, anchor: &str) -> Option<HtmlElement> {
        let pop = self
            .root
            .query_selector("[data-part='overlay-popover']")
            .ok()
            .flatten()?;
        let pop_html = pop.dyn_into::<HtmlElement>().ok()?;
        // Reset previous coordinates before measuring so re-anchoring from near
        // the right viewport edge measures natural width instead of a squeezed box.
        let style = pop_html.style();
        let _ = style.set_property("left", "0px");
        let _ = style.set_property("top", "0px");
        let anchor_sel = format!("[data-part='{}']", css_escape(anchor));
        let anchor_rect = self
            .root
            .query_selector(&anchor_sel)
            .ok()
            .flatten()
            .map(|el| {
                let r = el.get_bounding_client_rect();
                (r.left(), r.top(), r.right(), r.bottom())
            });
        let pop_rect = pop_html.get_bounding_client_rect();
        let vw = self
            .window
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(1024.0);
        let vh = self
            .window
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(768.0);
        let (left, top) =
            clamp_popover_position(anchor_rect, pop_rect.width(), pop_rect.height(), vw, vh);
        let _ = style.set_property("left", &format!("{left:.0}px"));
        let _ = style.set_property("top", &format!("{top:.0}px"));
        Some(pop_html)
    }

    fn sync_overlay(&mut self, next_overlay: Option<OverlayKind>, focus_target: Option<&str>) {
        if let Some(kind) = next_overlay {
            let was_open = self.overlay_open;
            self.overlay_open = true;
            // Clear IME state before moving focus into a modal/popover so a
            // synchronous `focusout` / `compositionend` never leaves it stuck.
            self.composing_part = None;
            match kind {
                OverlayKind::Box | OverlayKind::Confirmation | OverlayKind::Drawer => {
                    self.last_popover_anchor = None;
                    let is_drawer = matches!(kind, OverlayKind::Drawer);
                    if let Some(body) = self.document.body() {
                        let _ = if is_drawer {
                            body.class_list().add_1("s-drawer-open")
                        } else {
                            body.class_list().remove_1("s-drawer-open")
                        };
                    }
                    let sel = if is_drawer {
                        "[data-part='overlay-drawer']"
                    } else {
                        "[data-part='overlay-dialog']"
                    };
                    if let Ok(Some(el)) = self.root.query_selector(sel)
                        && let Ok(dlg) = el.dyn_into::<HtmlDialogElement>()
                        && !dlg.open()
                    {
                        let _ = dlg.show_modal();
                    }
                }
                OverlayKind::Popover { anchor } => {
                    if let Some(body) = self.document.body() {
                        let _ = body.class_list().remove_1("s-drawer-open");
                    }
                    let anchor_changed =
                        self.last_popover_anchor.as_deref() != Some(anchor.as_str());
                    self.last_popover_anchor = Some(anchor.as_str().to_string());
                    if let Some(pop_html) = self.reposition_popover(anchor.as_str())
                        && (!was_open || anchor_changed)
                    {
                        focus_no_scroll(&pop_html);
                    }
                }
            }
        } else if self.overlay_open {
            self.overlay_open = false;
            self.last_popover_anchor = None;
            if let Some(body) = self.document.body() {
                let _ = body.class_list().remove_1("s-drawer-open");
            }
            if let Some(return_part) = self.overlay_return_part.take() {
                self.focus_part(&return_part);
            } else if let Some(target) = focus_target {
                self.focus_part(target);
            }
        } else {
            let focus_changed = self.last_screen_focus.as_deref() != focus_target;
            self.last_screen_focus = focus_target.map(str::to_string);
            if focus_changed
                && let Some(target) = focus_target
                && self.active_part_id().as_deref() != Some(target)
            {
                self.focus_part(target);
            }
        }
    }

    fn focus_part(&mut self, part: &str) {
        let sel = format!("[data-part='{}']", css_escape(part));
        if let Ok(Some(el)) = self.root.query_selector(&sel) {
            if el.get_attribute("role").as_deref() == Some("radiogroup")
                && let Ok(Some(radio)) = el
                    .query_selector("[role='radio'][aria-checked='true']")
                    .ok()
                    .flatten()
                    .map_or_else(|| el.query_selector("[role='radio']"), |r| Ok(Some(r)))
                && let Ok(html) = radio.dyn_into::<HtmlElement>()
            {
                self.last_focused_part = Some(part.to_string());
                focus_no_scroll(&html);
                return;
            }
            if let Ok(html) = el.dyn_into::<HtmlElement>() {
                self.last_focused_part = Some(part.to_string());
                focus_no_scroll(&html);
            }
        }
    }

    fn schedule_frame_timing(&mut self) {
        if self.raf_id.borrow().is_some() {
            return;
        }
        if let Some(cb) = self.raf_closure.borrow().as_ref() {
            let func: &Function = cb.as_ref().unchecked_ref();
            if let Ok(id) = self.window.request_animation_frame(func) {
                *self.raf_id.borrow_mut() = Some(id);
            }
        }
    }

    fn record_frame_done(&mut self) {
        *self.raf_id.borrow_mut() = None;
        if let Some(start) = self.pending_event_ts.take() {
            let elapsed = (self.now_ms() - start).max(0.0);
            if self.frame_times.len() >= FRAME_RING_CAP {
                self.frame_times.remove(0);
            }
            self.frame_times.push(elapsed);
            let arr = Array::new_with_length(self.frame_times.len() as u32);
            for (i, &ms) in self.frame_times.iter().enumerate() {
                arr.set(i as u32, JsValue::from_f64(ms));
            }
            let _ = Reflect::set(
                self.window.as_ref(),
                &JsValue::from_str("__surcoFrameTimes"),
                &arr,
            );
        }
    }
}

fn focus_no_scroll(el: &HtmlElement) {
    let opts = FocusOptions::new();
    opts.set_prevent_scroll(true);
    let _ = el.focus_with_options(&opts);
}

fn css_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

fn apply_theme_cssom(document: &Document, theme: &Theme) {
    let Some(doc_el) = document.document_element() else {
        return;
    };
    let Ok(html) = doc_el.dyn_into::<HtmlElement>() else {
        return;
    };
    let scheme = theme_color_scheme(theme);
    let _ = html.set_attribute("data-theme", scheme);
    let style = html.style();
    let _ = style.set_property("color-scheme", scheme);
    for (name, value) in theme_css_properties(theme) {
        let _ = style.set_property(name, &value);
    }
}

fn collect_screen_sights(
    screen: &ScreenBoxes,
    out: &mut Vec<(String, BoxSight, usize)>,
    active_virtual: &mut HashSet<String>,
) {
    if let Some(chrome) = &screen.chrome {
        collect_element_sights(chrome, out, active_virtual);
    }
    if let Some(about) = &screen.about {
        collect_element_sights(about, out, active_virtual);
    }
    if let Some(side) = &screen.side {
        collect_element_sights(side, out, active_virtual);
    }
    collect_element_sights(&screen.main, out, active_virtual);
    if let Some(meter) = &screen.meter {
        collect_element_sights(meter, out, active_virtual);
    }
    if let Some(notice) = &screen.notice {
        collect_element_sights(notice, out, active_virtual);
    }
    if let Some(legend) = &screen.legend {
        collect_element_sights(legend, out, active_virtual);
    }
    if let Some(anywhere) = &screen.anywhere {
        collect_element_sights(anywhere, out, active_virtual);
    }
    if let Some(overlay) = &screen.overlay {
        collect_element_sights(&overlay.body, out, active_virtual);
        if let Some(leg) = &overlay.legend {
            collect_element_sights(leg, out, active_virtual);
        }
    }
}

fn collect_element_sights(
    el: &Element,
    out: &mut Vec<(String, BoxSight, usize)>,
    active_virtual: &mut HashSet<String>,
) {
    match el {
        Element::Scroll {
            part, sight, child, ..
        } => {
            out.push((part.as_str().to_string(), *sight, 0));
            collect_element_sights(child, out, active_virtual);
        }
        Element::List {
            part, sight, items, ..
        } => {
            let id = part.as_str().to_string();
            active_virtual.insert(id.clone());
            out.push((id, *sight, items.len()));
            for item in items {
                collect_element_sights(item, out, active_virtual);
            }
        }
        Element::Stream {
            part, sight, rows, ..
        } => {
            let id = part.as_str().to_string();
            active_virtual.insert(id.clone());
            out.push((id, *sight, rows.len()));
            for row in rows {
                collect_element_sights(row, out, active_virtual);
            }
        }
        Element::Code { part, lines, .. } => {
            active_virtual.insert(part.as_str().to_string());
            for line in lines {
                if let Some(under) = &line.under {
                    collect_element_sights(under, out, active_virtual);
                }
            }
        }
        Element::Stack { children, .. } | Element::Grid { children, .. } => {
            for child in children {
                collect_element_sights(child, out, active_virtual);
            }
        }
        Element::Panel { child, .. }
        | Element::Group { child, .. }
        | Element::Fold { body: child, .. }
        | Element::Pick { content: child, .. } => {
            collect_element_sights(child, out, active_virtual);
        }
        Element::Split {
            primary, secondary, ..
        } => {
            collect_element_sights(primary, out, active_virtual);
            collect_element_sights(secondary, out, active_virtual);
        }
        Element::Memo { child, .. } => collect_element_sights(child, out, active_virtual),
        _ => {}
    }
}

/// Mounts `app` and `performer` onto the DOM element matched by `selector`
/// (falling back to `document.body`).
pub fn mount_selector<A, P>(selector: &str, app: A, performer: P) -> Result<Mounted, String>
where
    A: App + 'static,
    P: Performs<A> + 'static,
{
    let window = web_sys::window().ok_or_else(|| "missing window".to_string())?;
    let document = window
        .document()
        .ok_or_else(|| "missing document".to_string())?;
    let element = document
        .query_selector(selector)
        .ok()
        .flatten()
        .or_else(|| document.body().map(JsCast::unchecked_into))
        .ok_or_else(|| format!("missing mount root `{selector}`"))?;
    mount(app, performer, Root::new(element))
}

/// Mounts `app` with `performer` into `root`, delivering `Input::Posture(Posture::Web)`
/// before the first pulse and patching the live DOM on every update.
pub fn mount<A, P>(app: A, performer: P, root: Root) -> Result<Mounted, String>
where
    A: App + 'static,
    P: Performs<A> + 'static,
{
    let window = web_sys::window().ok_or_else(|| "missing window".to_string())?;
    let document = window
        .document()
        .ok_or_else(|| "missing document".to_string())?;

    let mut listeners: Vec<ListenerRegistration> = Vec::new();

    // Apply custom `Root.dark`/`Root.light` themes via CSSOM (`setProperty`),
    // never injecting CSP-blocked `<style>` elements.
    if root.dark != Theme::dark() || root.light != Theme::light() {
        let dark_theme = root.dark;
        let light_theme = root.light;
        let mql = window
            .match_media("(prefers-color-scheme: dark)")
            .ok()
            .flatten();
        let is_dark = mql.as_ref().is_some_and(|m| m.matches());
        apply_theme_cssom(&document, if is_dark { &dark_theme } else { &light_theme });
        if let Some(mql) = mql {
            let mql_target: web_sys::EventTarget = mql.clone().into();
            let doc_clone = document.clone();
            listeners.push(attach_listener(
                &mql_target,
                "change",
                move |_ev: Event| {
                    let theme = if mql.matches() {
                        &dark_theme
                    } else {
                        &light_theme
                    };
                    apply_theme_cssom(&doc_clone, theme);
                },
            )?);
        }
    }

    let routing = RoutingMode::from_root(&root.element);
    let raf_id: Rc<RefCell<Option<i32>>> = Rc::new(RefCell::new(None));
    let raf_closure: RafClosure = Rc::new(RefCell::new(None));
    let mailbox = Mailbox::new(None);
    let state = Rc::new(RefCell::new(HostState {
        window: window.clone(),
        document: document.clone(),
        root: root.element.clone(),
        routing,
        last_route: String::new(),
        turns: Turns::new(app, performer, mailbox),
        boxes_ctx: Boxes::default(),
        ui: HostUiState::default(),
        last_sights: HashMap::new(),
        last_vdom: None,
        last_title: String::new(),
        composing_part: None,
        last_screen_focus: None,
        last_focused_part: None,
        overlay_open: false,
        overlay_return_part: None,
        last_popover_anchor: None,
        notify_action: None,
        active_drag: None,
        touch_points: HashMap::new(),
        last_pinch_dist: None,
        frame_times: Vec::with_capacity(64),
        pending_event_ts: None,
        raf_id: Rc::clone(&raf_id),
        raf_closure: Rc::clone(&raf_closure),
    }));

    {
        let state_raf = Rc::clone(&state);
        *raf_closure.borrow_mut() = Some(Closure::wrap(Box::new(move |_ts: f64| {
            if let Ok(mut st) = state_raf.try_borrow_mut() {
                st.record_frame_done();
            }
        }) as Box<dyn FnMut(f64)>));
    }

    // 1. Emit Posture::Web followed by initial Pulse before any navigation or user input.
    {
        let mut st = state.borrow_mut();
        let tick = st.current_tick();
        let asks = st.turns.start(Posture::Web, tick);
        for ask in asks {
            st.handle_ask(ask);
        }
        st.render_and_patch();
        if let Some(path) = st.routing.current_route(&window)
            && path != "/"
        {
            st.last_route = path.clone();
            st.dispatch(Input::Navigate(Route::replace(path)), None);
        }
    }

    let root_target: web_sys::EventTarget = root.element.clone().into();
    let win_target: web_sys::EventTarget = window.clone().into();
    let doc_target: web_sys::EventTarget = document.clone().into();

    // Keydown on window so shortcuts work even when focus is on body or a dialog.
    listeners.push(attach_listener(&win_target, "keydown", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let Ok(ke) = ev.dyn_into::<KeyboardEvent>() else {
                return;
            };
            let ts = ke.time_stamp();
            let mut st = state.borrow_mut();
            if ke.is_composing() || st.composing_part.is_some() {
                return;
            }
            let target_el = ke.target().and_then(|t| t.dyn_into::<DomElement>().ok());
            let Some(stroke) = map_keyboard_event(&ke) else {
                return;
            };
            if let Some(el) = &target_el {
                if el.has_attribute("data-select-chip")
                    && let Some(part) = el.get_attribute("data-part")
                {
                    if matches!(
                        stroke,
                        Stroke::Right | Stroke::Down | Stroke::Left | Stroke::Up
                    ) && let Ok(Some(group)) = el.closest("[role='radiogroup']")
                        && let Ok(chips) = group.query_selector_all("[data-select-chip]")
                    {
                        let len = chips.length();
                        if len > 0 {
                            let mut cur_idx = None;
                            for i in 0..len {
                                if let Some(n) = chips.item(i)
                                    && n.is_same_node(Some(el.as_ref()))
                                {
                                    cur_idx = Some(i);
                                    break;
                                }
                            }
                            if let Some(idx) = cur_idx {
                                let forward = matches!(stroke, Stroke::Right | Stroke::Down);
                                let next_idx = if forward {
                                    (idx + 1) % len
                                } else {
                                    (idx + len - 1) % len
                                };
                                if let Some(next_node) = chips.item(next_idx)
                                    && let Ok(next_el) = next_node.dyn_into::<DomElement>()
                                    && let Some(val) = next_el.get_attribute("data-value")
                                {
                                    if st.dispatch(
                                        Input::Select {
                                            field: PartId::new(part),
                                            value: val,
                                        },
                                        Some(ts),
                                    ) {
                                        ke.prevent_default();
                                        if let Ok(html) = next_el.dyn_into::<HtmlElement>() {
                                            focus_no_scroll(&html);
                                        }
                                    }
                                    return;
                                }
                            }
                        }
                    }
                    let is_space = stroke == Stroke::Char(' ');
                    let is_unchecked_enter = stroke == Stroke::Enter
                        && el.get_attribute("aria-checked").as_deref() != Some("true");
                    if (is_space || is_unchecked_enter)
                        && let Some(value) = el.get_attribute("data-value")
                    {
                        if st.dispatch(
                            Input::Select {
                                field: PartId::new(part),
                                value,
                            },
                            Some(ts),
                        ) {
                            ke.prevent_default();
                        }
                        return;
                    }
                }
                if el.has_attribute("data-field") {
                    let tag = el.tag_name();
                    if tag == "TEXTAREA" {
                        if !is_textarea_escape_stroke(stroke) {
                            return;
                        }
                    } else if !is_field_escape_stroke(stroke) {
                        return;
                    }
                } else if el.has_attribute("data-toggle") {
                    if stroke == Stroke::Char(' ') {
                        return;
                    }
                } else if el.has_attribute("data-select") && !is_select_escape_stroke(stroke) {
                    return;
                }
            }
            if st.dispatch(Input::Key(stroke), Some(ts)) {
                ke.prevent_default();
            }
        }
    })?);

    // Click delegation at root (Button, Pick, Copy, Canvas box/edge, Notify, Popover outside click).
    listeners.push(attach_listener(&root_target, "click", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let Ok(me) = ev.dyn_into::<MouseEvent>() else {
                return;
            };
            let ts = me.time_stamp();
            let Some(target) = me.target().and_then(|t| t.dyn_into::<DomElement>().ok()) else {
                return;
            };
            let mut st = state.borrow_mut();

            if target
                .closest("[data-notify-action]")
                .ok()
                .flatten()
                .is_some()
            {
                st.ui.notification = None;
                if let Some(action) = st.notify_action.take() {
                    let input = match action {
                        NotifyAction::Pick(p) => Input::Pick(p),
                        NotifyAction::Navigate(r) => Input::Navigate(r),
                    };
                    st.dispatch(input, Some(ts));
                } else {
                    st.render_and_patch();
                }
                return;
            }

            // Dismiss non-blocking popover when clicking anywhere outside it.
            if st.overlay_open
                && st
                    .root
                    .query_selector("[data-overlay-kind='popover']")
                    .ok()
                    .flatten()
                    .is_some()
                && target
                    .closest("[data-overlay-kind='popover']")
                    .ok()
                    .flatten()
                    .is_none()
            {
                me.prevent_default();
                st.dispatch(Input::Key(Stroke::Decline), Some(ts));
                return;
            }

            if let Ok(Some(copy_el)) = target.closest("[data-copy]")
                && let Some(cmd) = copy_el.get_attribute("data-copy")
            {
                let nav = st.window.navigator();
                let _ = nav.clipboard().write_text(&cmd);
                return;
            }

            if let Ok(Some(btn)) = target.closest("[data-stroke]")
                && let Some(raw) = btn.get_attribute("data-stroke")
                && let Some(stroke) = decode_stroke(&raw)
            {
                st.dispatch(Input::Key(stroke), Some(ts));
                return;
            }

            if let Ok(Some(chip)) = target.closest("[data-select-chip]")
                && let Some(part) = chip.get_attribute("data-part")
                && let Some(value) = chip.get_attribute("data-value")
            {
                st.dispatch(
                    Input::Select {
                        field: PartId::new(part),
                        value,
                    },
                    Some(ts),
                );
                return;
            }

            if let Ok(Some(pick)) = target.closest("[data-pick]")
                && let Some(part) = pick.get_attribute("data-part")
            {
                st.dispatch(Input::Pick(PartId::new(part)), Some(ts));
                return;
            }

            if let Ok(Some(box_el)) = target.closest("[data-canvas-box]")
                && let Some(node_id) = box_el.get_attribute("data-canvas-box")
                && let Ok(Some(wrap)) = box_el.closest("[data-canvas]")
                && let Some(part) = wrap.get_attribute("data-part")
            {
                st.dispatch(
                    Input::Canvas(
                        PartId::new(part),
                        CanvasInput::Pick(Some(surco_core::Chosen::Node(node_id))),
                    ),
                    Some(ts),
                );
                return;
            }

            if let Ok(Some(edge_el)) = target.closest("[data-canvas-edge]")
                && let Some(edge_id) = edge_el.get_attribute("data-canvas-edge")
                && let Ok(Some(wrap)) = edge_el.closest("[data-canvas]")
                && let Some(part) = wrap.get_attribute("data-part")
            {
                st.dispatch(
                    Input::Canvas(
                        PartId::new(part),
                        CanvasInput::Pick(Some(surco_core::Chosen::Edge(edge_id))),
                    ),
                    Some(ts),
                );
            }
        }
    })?);

    // Delegated secondary-click / context menu (`Input::Context(PartId)`).
    // Calls `prevent_default()` ONLY when the application returns `Step::handled()`
    // so unhandled elements keep the browser's native context menu.
    listeners.push(attach_listener(&root_target, "contextmenu", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let ts = ev.time_stamp();
            let target = ev.target().and_then(|t| {
                t.clone()
                    .dyn_into::<DomElement>()
                    .ok()
                    .or_else(|| t.dyn_into::<Node>().ok().and_then(|n| n.parent_element()))
            });
            let Some(target) = target else {
                return;
            };
            let mut st = state.borrow_mut();

            let inside_popover = target
                .closest("[data-overlay-kind='popover']")
                .ok()
                .flatten()
                .is_some();

            if let Ok(Some(part_el)) = target.closest("[data-part]:not([data-memo-rev])")
                && let Some(part) = part_el.get_attribute("data-part")
                && !part.is_empty()
                && st.dispatch(Input::Context(PartId::new(part)), Some(ts))
            {
                ev.prevent_default();
                return;
            }

            // Dismiss an open popover when right-clicking outside it without
            // opening a replacement context menu, while preserving the browser's
            // native context menu on the clicked target.
            if st.overlay_open
                && !inside_popover
                && st
                    .root
                    .query_selector("[data-overlay-kind='popover']")
                    .ok()
                    .flatten()
                    .is_some()
            {
                st.dispatch(Input::Key(Stroke::Decline), Some(ts));
            }
        }
    })?);

    // Controlled Field `input`, `compositionstart`, and `compositionend`.
    listeners.push(attach_listener(&root_target, "compositionstart", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            if let Ok(ce) = ev.dyn_into::<CompositionEvent>()
                && let Some(el) = ce.target().and_then(|t| t.dyn_into::<DomElement>().ok())
                && let Some(part) = el.get_attribute("data-part")
                && let Ok(mut st) = state.try_borrow_mut()
            {
                st.composing_part = Some(part);
            }
        }
    })?);

    listeners.push(attach_listener(&root_target, "compositionend", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let ts = ev.time_stamp();
            let Some(el) = ev.target().and_then(|t| t.dyn_into::<DomElement>().ok()) else {
                return;
            };
            let Ok(mut st) = state.try_borrow_mut() else {
                return;
            };
            st.composing_part = None;
            if let Some((part, value, sel)) = read_field_state(&el) {
                st.dispatch(
                    Input::Edit {
                        field: PartId::new(part),
                        value,
                        selection: sel,
                    },
                    Some(ts),
                );
            }
        }
    })?);

    listeners.push(attach_listener(&root_target, "input", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let ts = ev.time_stamp();
            let Some(el) = ev.target().and_then(|t| t.dyn_into::<DomElement>().ok()) else {
                return;
            };
            let Ok(mut st) = state.try_borrow_mut() else {
                return;
            };
            if st.composing_part.is_some() {
                return;
            }
            if let Some((part, value, sel)) = read_field_state(&el) {
                st.dispatch(
                    Input::Edit {
                        field: PartId::new(part),
                        value,
                        selection: sel,
                    },
                    Some(ts),
                );
            }
        }
    })?);

    // `Select` and `Toggle` change events.
    listeners.push(attach_listener(&root_target, "change", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let ts = ev.time_stamp();
            let Some(el) = ev.target().and_then(|t| t.dyn_into::<DomElement>().ok()) else {
                return;
            };
            let Some(part) = el.get_attribute("data-part") else {
                return;
            };
            let Ok(mut st) = state.try_borrow_mut() else {
                return;
            };
            if el.has_attribute("data-select")
                && let Ok(sel) = el.clone().dyn_into::<HtmlSelectElement>()
            {
                st.dispatch(
                    Input::Select {
                        field: PartId::new(part),
                        value: sel.value(),
                    },
                    Some(ts),
                );
            } else if el.has_attribute("data-toggle")
                && let Ok(inp) = el.dyn_into::<HtmlInputElement>()
            {
                st.dispatch(
                    Input::Toggle {
                        field: PartId::new(part),
                        checked: inp.checked(),
                    },
                    Some(ts),
                );
            }
        }
    })?);

    // Emit `Input::Focus(PartId)` when focus enters an interactive `[data-part]` control.
    listeners.push(attach_listener(&root_target, "focusin", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let ts = ev.time_stamp();
            let Some(target) = ev.target().and_then(|t| t.dyn_into::<DomElement>().ok()) else {
                return;
            };
            let Ok(Some(ctrl)) = target.closest(
                "[data-field],[data-select],[data-select-chip],[data-toggle],[data-pick],[data-stroke],[data-canvas]",
            ) else {
                return;
            };
            let Some(part) = ctrl.get_attribute("data-part") else {
                return;
            };
            let Ok(mut st) = state.try_borrow_mut() else {
                return;
            };
            if st.last_focused_part.as_deref() != Some(part.as_str()) {
                st.last_focused_part = Some(part.clone());
                st.dispatch(Input::Focus(PartId::new(part)), Some(ts));
            }
        }
    })?);

    listeners.push(attach_listener(&root_target, "focusout", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            if let Ok(mut st) = state.try_borrow_mut() {
                st.last_focused_part = None;
                if let Some(target) = ev.target().and_then(|t| t.dyn_into::<DomElement>().ok())
                    && let Some(part) = target.get_attribute("data-part")
                    && st.composing_part.as_deref() == Some(part.as_str())
                {
                    st.composing_part = None;
                }
            }
        }
    })?);

    // Drag and drop (`Input::Drop`).
    listeners.push(attach_listener(&root_target, "dragover", |ev: Event| {
        ev.prevent_default();
    })?);

    listeners.push(attach_listener(&root_target, "drop", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let Ok(de) = ev.dyn_into::<DragEvent>() else {
                return;
            };
            de.prevent_default();
            let ts = de.time_stamp();
            let part = de
                .target()
                .and_then(|t| t.dyn_into::<DomElement>().ok())
                .and_then(|el| el.closest("[data-part]").ok().flatten())
                .and_then(|el| el.get_attribute("data-part"))
                .unwrap_or_else(|| "slot-main".to_string());
            let Some(dt) = de.data_transfer() else {
                return;
            };
            let mut dropped_files = Vec::new();
            if let Some(files) = dt.files() {
                for idx in 0..files.length() {
                    if let Some(file) = files.item(idx) {
                        dropped_files.push(file);
                    }
                }
            }
            if !dropped_files.is_empty() {
                let weak_state = Rc::downgrade(&state);
                spawn_local(async move {
                    let mut items = Vec::new();
                    let mut oversize_name: Option<String> = None;
                    for file in dropped_files {
                        let name = file.name();
                        let size = file.size();
                        if !size.is_finite() || size > MAX_DROP_FILE_BYTES as f64 {
                            if oversize_name.is_none() {
                                oversize_name = Some(name);
                            }
                            continue;
                        }
                        if let Ok(buf) = JsFuture::from(file.array_buffer()).await {
                            let bytes = Uint8Array::new(&buf).to_vec();
                            if bytes.len() <= MAX_DROP_FILE_BYTES {
                                items.push(Dropped::File { name, bytes });
                            } else if oversize_name.is_none() {
                                oversize_name = Some(name);
                            }
                        }
                    }
                    let Some(state) = weak_state.upgrade() else {
                        return;
                    };
                    let Ok(mut st) = state.try_borrow_mut() else {
                        return;
                    };
                    if !items.is_empty() {
                        // Start frame timing at dispatch time (do not bill async file I/O to frame time).
                        st.dispatch(
                            Input::Drop {
                                target: PartId::new(part),
                                items,
                            },
                            None,
                        );
                    }
                    if let Some(name) = oversize_name {
                        st.ui.notification = Some((
                            "File too large".to_string(),
                            format!("{name} exceeds the 16 MiB limit"),
                        ));
                        st.notify_action = None;
                        st.render_and_patch();
                    }
                });
                return;
            }
            if let Ok(text) = dt.get_data("text/plain")
                && !text.is_empty()
            {
                state.borrow_mut().dispatch(
                    Input::Drop {
                        target: PartId::new(part),
                        items: vec![Dropped::Text(text)],
                    },
                    Some(ts),
                );
            }
        }
    })?);

    // Pointer events for Canvas pan/pinch/port-drag and Split divider resize.
    listeners.push(attach_listener(&root_target, "pointerdown", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let Ok(pe) = ev.dyn_into::<PointerEvent>() else {
                return;
            };
            if pe.pointer_type() == "mouse" && pe.button() != 0 {
                return;
            }
            let Some(target) = pe.target().and_then(|t| t.dyn_into::<DomElement>().ok()) else {
                return;
            };
            let mut st = state.borrow_mut();
            let x = pe.client_x() as f32;
            let y = pe.client_y() as f32;
            if pe.pointer_type() == "touch" {
                st.touch_points.insert(pe.pointer_id(), (x, y));
            }
            if let Ok(Some(handle)) = target.closest("[data-split-part]")
                && let Some(part) = handle.get_attribute("data-split-part")
            {
                let _ = handle.set_pointer_capture(pe.pointer_id());
                st.active_drag = Some(ActiveDrag {
                    pointer_id: pe.pointer_id(),
                    kind: DragKind::Split { part },
                });
                return;
            }
            if let Ok(Some(port)) = target.closest("[data-canvas-port]")
                && let Some(from_node) = port.get_attribute("data-canvas-port")
                && let Ok(Some(wrap)) = port.closest("[data-canvas]")
                && let Some(part) = wrap.get_attribute("data-part")
            {
                let _ = wrap.set_pointer_capture(pe.pointer_id());
                let rect = wrap.get_bounding_client_rect();
                let sx = x - rect.left() as f32;
                let sy = y - rect.top() as f32;
                st.ui
                    .canvas_rubber_band
                    .insert(part.clone(), (sx, sy, sx, sy));
                st.active_drag = Some(ActiveDrag {
                    pointer_id: pe.pointer_id(),
                    kind: DragKind::CanvasPort {
                        part,
                        from_node,
                        start_x: sx,
                        start_y: sy,
                    },
                });
                st.render_and_patch();
                return;
            }
            if let Ok(Some(wrap)) = target.closest("[data-canvas]")
                && let Some(part) = wrap.get_attribute("data-part")
            {
                let _ = wrap.set_pointer_capture(pe.pointer_id());
                st.active_drag = Some(ActiveDrag {
                    pointer_id: pe.pointer_id(),
                    kind: DragKind::CanvasPan {
                        part,
                        last_x: x,
                        last_y: y,
                    },
                });
            }
        }
    })?);

    listeners.push(attach_listener(&root_target, "pointermove", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let Ok(pe) = ev.dyn_into::<PointerEvent>() else {
                return;
            };
            let x = pe.client_x() as f32;
            let y = pe.client_y() as f32;
            let mut st = state.borrow_mut();

            // Two-finger touch pinch zoom.
            if pe.pointer_type() == "touch" && st.touch_points.contains_key(&pe.pointer_id()) {
                st.touch_points.insert(pe.pointer_id(), (x, y));
                if st.touch_points.len() == 2 {
                    let pts: Vec<(f32, f32)> = st.touch_points.values().copied().collect();
                    let dist =
                        ((pts[0].0 - pts[1].0).powi(2) + (pts[0].1 - pts[1].1).powi(2)).sqrt();
                    if let Some(prev) = st.last_pinch_dist
                        && prev > 1.0
                        && let Some(ActiveDrag {
                            kind: DragKind::CanvasPan { part, .. },
                            ..
                        }) = &st.active_drag
                    {
                        let part = part.clone();
                        let factor = (dist / prev).clamp(0.5, 2.0);
                        let entry = st
                            .ui
                            .canvas_transforms
                            .entry(part)
                            .or_insert((0.0, 0.0, 1.0));
                        entry.2 = (entry.2 * factor).clamp(0.25, 4.0);
                        st.render_and_patch();
                    }
                    st.last_pinch_dist = Some(dist);
                    return;
                }
            }

            let Some(mut drag) = st.active_drag.take() else {
                return;
            };
            if drag.pointer_id != pe.pointer_id() {
                st.active_drag = Some(drag);
                return;
            }
            match &mut drag.kind {
                DragKind::Split { part } => {
                    let sel = format!("[data-part='{}']", css_escape(part));
                    let part_owned = part.clone();
                    if let Ok(Some(el)) = st.root.query_selector(&sel) {
                        let rect = el.get_bounding_client_rect();
                        if rect.width() > 10.0 {
                            let ratio = (((f64::from(x) - rect.left()) / rect.width()) * 100.0)
                                .clamp(15.0, 85.0) as u8;
                            st.ui.split_ratios.insert(part_owned, ratio);
                            st.render_and_patch();
                        }
                    }
                }
                DragKind::CanvasPort {
                    part,
                    start_x,
                    start_y,
                    ..
                } => {
                    let sel = format!("[data-part='{}']", css_escape(part));
                    let part_owned = part.clone();
                    let (sx, sy) = (*start_x, *start_y);
                    if let Ok(Some(el)) = st.root.query_selector(&sel) {
                        let rect = el.get_bounding_client_rect();
                        let nx = x - rect.left() as f32;
                        let ny = y - rect.top() as f32;
                        st.ui
                            .canvas_rubber_band
                            .insert(part_owned, (sx, sy, nx, ny));
                        st.render_and_patch();
                    }
                }
                DragKind::CanvasPan {
                    part,
                    last_x,
                    last_y,
                } => {
                    let dx = x - *last_x;
                    let dy = y - *last_y;
                    *last_x = x;
                    *last_y = y;
                    let part_owned = part.clone();
                    let entry = st
                        .ui
                        .canvas_transforms
                        .entry(part_owned)
                        .or_insert((0.0, 0.0, 1.0));
                    entry.0 += dx;
                    entry.1 += dy;
                    st.render_and_patch();
                }
            }
            st.active_drag = Some(drag);
        }
    })?);

    listeners.push(attach_listener(&root_target, "pointerup", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let Ok(pe) = ev.dyn_into::<PointerEvent>() else {
                return;
            };
            let ts = pe.time_stamp();
            let mut st = state.borrow_mut();
            st.touch_points.remove(&pe.pointer_id());
            if st.touch_points.len() < 2 {
                st.last_pinch_dist = None;
            }
            let Some(drag) = st.active_drag.take() else {
                return;
            };
            if let DragKind::CanvasPort {
                part, from_node, ..
            } = drag.kind
            {
                st.ui.canvas_rubber_band.remove(&part);
                if let Some(hit) = st
                    .document
                    .element_from_point(pe.client_x() as f32, pe.client_y() as f32)
                    .and_then(|el| el.closest("[data-canvas-box]").ok().flatten())
                    .and_then(|el| el.get_attribute("data-canvas-box"))
                    && hit != from_node
                {
                    st.dispatch(
                        Input::Canvas(
                            PartId::new(part),
                            CanvasInput::Connect {
                                from: from_node,
                                to: hit,
                            },
                        ),
                        Some(ts),
                    );
                    return;
                }
                st.render_and_patch();
            }
        }
    })?);

    // Cancelled pointer ends gesture cleanly without mutating application state.
    listeners.push(attach_listener(&root_target, "pointercancel", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            if let Ok(pe) = ev.dyn_into::<PointerEvent>() {
                let mut st = state.borrow_mut();
                st.touch_points.remove(&pe.pointer_id());
                st.last_pinch_dist = None;
                if let Some(drag) = st.active_drag.take()
                    && let DragKind::CanvasPort { part, .. } = drag.kind
                {
                    st.ui.canvas_rubber_band.remove(&part);
                    st.render_and_patch();
                }
            }
        }
    })?);

    // Wheel / Ctrl+wheel trackpad pinch on Canvas (explicitly non-passive).
    listeners.push(attach_listener_with_options(
        &root_target,
        "wheel",
        false,
        false,
        {
            let state = Rc::clone(&state);
            move |ev: Event| {
                let Ok(we) = ev.dyn_into::<WheelEvent>() else {
                    return;
                };
                let Some(target) = we.target().and_then(|t| t.dyn_into::<DomElement>().ok()) else {
                    return;
                };
                let Ok(Some(wrap)) = target.closest("[data-canvas]") else {
                    return;
                };
                let Some(part) = wrap.get_attribute("data-part") else {
                    return;
                };
                we.prevent_default();
                let mut st = state.borrow_mut();
                let entry = st
                    .ui
                    .canvas_transforms
                    .entry(part)
                    .or_insert((0.0, 0.0, 1.0));
                if we.ctrl_key() {
                    let factor = if we.delta_y() < 0.0 { 1.1 } else { 0.9 };
                    entry.2 = (entry.2 * factor).clamp(0.25, 4.0);
                } else {
                    entry.0 -= we.delta_x() as f32;
                    entry.1 -= we.delta_y() as f32;
                }
                st.render_and_patch();
            }
        },
    )?);

    // Browser Back/Forward (`popstate`) -> `Input::Navigate`.
    listeners.push(attach_listener(&win_target, "popstate", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let ts = ev.time_stamp();
            let mut st = state.borrow_mut();
            let path = st
                .routing
                .current_route(&st.window)
                .unwrap_or_else(|| "/".to_string());
            if st.last_route != path {
                st.last_route = path.clone();
                st.dispatch(Input::Navigate(Route::replace(path)), Some(ts));
            }
        }
    })?);

    if routing == RoutingMode::Hash {
        listeners.push(attach_listener(&win_target, "hashchange", {
            let state = Rc::clone(&state);
            move |ev: Event| {
                let ts = ev.time_stamp();
                let mut st = state.borrow_mut();
                let path = st
                    .routing
                    .current_route(&st.window)
                    .unwrap_or_else(|| "/".to_string());
                if st.last_route != path {
                    st.last_route = path.clone();
                    st.dispatch(Input::Navigate(Route::replace(path)), Some(ts));
                }
            }
        })?);
    }

    // Visibility change -> immediate `Pulse` when tab becomes visible again.
    listeners.push(attach_listener(&doc_target, "visibilitychange", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let ts = ev.time_stamp();
            let mut st = state.borrow_mut();
            if st.document.visibility_state() == VisibilityState::Visible {
                let tick = st.current_tick();
                st.dispatch(Input::Pulse(tick), Some(ts));
            }
        }
    })?);

    // Viewport resize -> re-evaluate `View.beside` and keep open Popover clamped.
    listeners.push(attach_listener(&win_target, "resize", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let ts = ev.time_stamp();
            let mut st = state.borrow_mut();
            let beside = st.current_view().beside;
            st.dispatch(Input::Fits(beside), Some(ts));
            if let Some(anchor) = st.last_popover_anchor.clone() {
                let _ = st.reposition_popover(&anchor);
            }
        }
    })?);

    // Capture-phase passive scroll -> keep anchored Popover clamped AND sync
    // virtualized container scroll offsets into `ui.scroll_rows`.
    listeners.push(attach_listener_with_options(
        &win_target,
        "scroll",
        true,
        true,
        {
            let state = Rc::clone(&state);
            move |ev: Event| {
                if let Ok(mut st) = state.try_borrow_mut() {
                    if let Some(anchor) = st.last_popover_anchor.clone() {
                        let _ = st.reposition_popover(&anchor);
                    }
                    if let Some(target) = ev.target().and_then(|t| t.dyn_into::<DomElement>().ok())
                    {
                        st.handle_container_scroll(&target);
                    }
                }
            }
        },
    )?);

    Ok(Mounted {
        window,
        _listeners: listeners,
        raf_id,
        raf: raf_closure,
    })
}

fn attach_listener<F>(
    target: &web_sys::EventTarget,
    kind: &'static str,
    handler: F,
) -> Result<ListenerRegistration, String>
where
    F: FnMut(Event) + 'static,
{
    let closure = Closure::wrap(Box::new(handler) as Box<dyn FnMut(Event)>);
    target
        .add_event_listener_with_callback(kind, closure.as_ref().unchecked_ref())
        .map_err(|_| format!("addEventListener({kind}) failed"))?;
    Ok(ListenerRegistration {
        target: target.clone(),
        kind,
        capture: false,
        closure,
    })
}

fn attach_listener_with_options<F>(
    target: &web_sys::EventTarget,
    kind: &'static str,
    capture: bool,
    passive: bool,
    handler: F,
) -> Result<ListenerRegistration, String>
where
    F: FnMut(Event) + 'static,
{
    let closure = Closure::wrap(Box::new(handler) as Box<dyn FnMut(Event)>);
    let opts = AddEventListenerOptions::new();
    opts.set_capture(capture);
    opts.set_passive(passive);
    target
        .add_event_listener_with_callback_and_add_event_listener_options(
            kind,
            closure.as_ref().unchecked_ref(),
            &opts,
        )
        .map_err(|_| format!("addEventListener({kind}, options) failed"))?;
    Ok(ListenerRegistration {
        target: target.clone(),
        kind,
        capture,
        closure,
    })
}

fn utf16_to_utf8(text: &str, utf16_idx: usize) -> usize {
    let mut units = 0usize;
    for (byte, ch) in text.char_indices() {
        if units >= utf16_idx {
            return byte;
        }
        units += ch.len_utf16();
    }
    text.len()
}

fn read_field_state(el: &DomElement) -> Option<(String, String, Selection)> {
    let part = el.get_attribute("data-part")?;
    if let Ok(inp) = el.clone().dyn_into::<HtmlInputElement>() {
        if !el.has_attribute("data-field") {
            return None;
        }
        let val = inp.value();
        let start_u16 = inp
            .selection_start()
            .ok()
            .flatten()
            .map_or_else(|| val.encode_utf16().count(), |n| n as usize);
        let end_u16 = inp
            .selection_end()
            .ok()
            .flatten()
            .map_or(start_u16, |n| n as usize);
        return Some((
            part,
            val.clone(),
            Selection {
                anchor: utf16_to_utf8(&val, start_u16),
                head: utf16_to_utf8(&val, end_u16),
            },
        ));
    }
    if let Ok(ta) = el.clone().dyn_into::<HtmlTextAreaElement>() {
        let val = ta.value();
        let start_u16 = ta
            .selection_start()
            .ok()
            .flatten()
            .map_or_else(|| val.encode_utf16().count(), |n| n as usize);
        let end_u16 = ta
            .selection_end()
            .ok()
            .flatten()
            .map_or(start_u16, |n| n as usize);
        return Some((
            part,
            val.clone(),
            Selection {
                anchor: utf16_to_utf8(&val, start_u16),
                head: utf16_to_utf8(&val, end_u16),
            },
        ));
    }
    None
}

fn is_field_escape_stroke(stroke: Stroke) -> bool {
    matches!(
        stroke,
        Stroke::Decline | Stroke::Enter | Stroke::Tab | Stroke::BackTab | Stroke::Interrupt
    )
}

fn is_select_escape_stroke(stroke: Stroke) -> bool {
    matches!(
        stroke,
        Stroke::Decline | Stroke::Tab | Stroke::BackTab | Stroke::Interrupt
    )
}

fn is_textarea_escape_stroke(stroke: Stroke) -> bool {
    matches!(
        stroke,
        Stroke::Decline
            | Stroke::Tab
            | Stroke::BackTab
            | Stroke::Interrupt
            | Stroke::Chord(Mods { control: true, .. }, Key::Enter)
            | Stroke::Chord(Mods { command: true, .. }, Key::Enter)
    )
}

fn map_keyboard_event(ke: &KeyboardEvent) -> Option<Stroke> {
    let mods = Mods {
        control: ke.ctrl_key(),
        alt: ke.alt_key(),
        shift: ke.shift_key(),
        command: ke.meta_key(),
    };
    let key = ke.key();
    if mods.control && !mods.alt && !mods.command && (key == "c" || key == "C") {
        return Some(Stroke::Interrupt);
    }
    match key.as_str() {
        "Enter" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Enter)
        } else {
            Stroke::Enter
        }),
        "Escape" => Some(Stroke::Decline),
        "Tab" => Some(if mods == Mods::SHIFT {
            Stroke::BackTab
        } else if !mods.any() {
            Stroke::Tab
        } else {
            Stroke::Chord(mods, Key::Tab)
        }),
        "Backspace" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Backspace)
        } else {
            Stroke::Backspace
        }),
        "Delete" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Delete)
        } else {
            Stroke::Delete
        }),
        "ArrowLeft" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Left)
        } else {
            Stroke::Left
        }),
        "ArrowRight" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Right)
        } else {
            Stroke::Right
        }),
        "ArrowUp" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Up)
        } else {
            Stroke::Up
        }),
        "ArrowDown" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Down)
        } else {
            Stroke::Down
        }),
        "Home" => Some(if mods.any() {
            Stroke::Chord(mods, Key::Home)
        } else {
            Stroke::Home
        }),
        "End" => Some(if mods.any() {
            Stroke::Chord(mods, Key::End)
        } else {
            Stroke::End
        }),
        "PageUp" => Some(if mods.any() {
            Stroke::Chord(mods, Key::PageUp)
        } else {
            Stroke::PageUp
        }),
        "PageDown" => Some(if mods.any() {
            Stroke::Chord(mods, Key::PageDown)
        } else {
            Stroke::PageDown
        }),
        other => {
            let mut chars = other.chars();
            let ch = chars.next()?;
            if chars.next().is_some() || ch.is_control() {
                return None;
            }
            if !mods.control && !mods.alt && !mods.command {
                Some(Stroke::Char(ch))
            } else {
                Some(Stroke::Chord(mods, Key::Char(ch)))
            }
        }
    }
}

fn create_dom_node(document: &Document, vnode: &VNode) -> Result<Node, JsValue> {
    match vnode {
        VNode::Text(t) => Ok(document.create_text_node(t).into()),
        VNode::Element(el) => {
            let dom = if el.svg {
                document.create_element_ns(Some(SVG_NS), el.tag)?
            } else {
                document.create_element(el.tag)?
            };
            sync_attrs(&dom, &[], &el.attrs, false);
            for child in &el.children {
                let child_node = create_dom_node(document, child)?;
                let _ = dom.append_child(&child_node);
            }
            sync_select_value(&dom, &el.attrs);
            Ok(dom.into())
        }
    }
}

fn sync_select_value(dom: &DomElement, attrs: &[(String, String)]) {
    if let Some((_, want)) = attrs.iter().find(|(k, _)| k == "data-selected")
        && let Ok(sel) = dom.clone().dyn_into::<HtmlSelectElement>()
        && sel.value() != *want
    {
        sel.set_value(want);
    }
}

fn sync_attrs(
    dom: &DomElement,
    old_attrs: &[(String, String)],
    new_attrs: &[(String, String)],
    is_composing: bool,
) {
    for (k, _) in old_attrs {
        if !new_attrs.iter().any(|(nk, _)| nk == k) {
            let _ = dom.remove_attribute(k);
        }
    }
    for (k, v) in new_attrs {
        // Controlled-field Undo/IME invariant: never overwrite live value when equal or composing.
        if k == "value"
            && let Ok(inp) = dom.clone().dyn_into::<HtmlInputElement>()
        {
            if !is_composing && inp.value() != *v {
                inp.set_value(v);
            }
            continue;
        }
        if k == "data-value"
            && let Ok(ta) = dom.clone().dyn_into::<HtmlTextAreaElement>()
        {
            if !is_composing && ta.value() != *v {
                ta.set_value(v);
            }
            continue;
        }
        if dom.get_attribute(k).as_deref() != Some(v.as_str()) {
            let _ = dom.set_attribute(k, v);
        }
    }
    // Always sync controlled checkbox/switch `.checked` so rejected or programmatic
    // updates never drift from VDOM state.
    if new_attrs
        .iter()
        .any(|(k, v)| k == "type" && v == "checkbox")
        && let Ok(inp) = dom.clone().dyn_into::<HtmlInputElement>()
    {
        let want_checked = new_attrs.iter().any(|(k, _)| k == "checked");
        if inp.checked() != want_checked {
            inp.set_checked(want_checked);
        }
    }
}

fn patch_dom_node(
    document: &Document,
    parent: &Node,
    dom_node: &Node,
    old: &VNode,
    new: &VNode,
    focused_part: Option<&str>,
    composing_part: Option<&str>,
) -> Node {
    match (old, new) {
        (VNode::Text(old_t), VNode::Text(new_t)) => {
            if old_t != new_t {
                dom_node.set_text_content(Some(new_t));
            }
            dom_node.clone()
        }
        (VNode::Element(old_el), VNode::Element(new_el))
            if old_el.tag == new_el.tag && old_el.svg == new_el.svg =>
        {
            // O(1) Memo skip.
            if old_el.memo.is_some() && old_el.memo == new_el.memo {
                return dom_node.clone();
            }
            if let Ok(dom_el) = dom_node.clone().dyn_into::<DomElement>() {
                let is_composing =
                    composing_part.is_some() && new_el.part.as_deref() == composing_part;
                sync_attrs(&dom_el, &old_el.attrs, &new_el.attrs, is_composing);
                // Do not replace textarea text child while composing or equal.
                if new_el.tag == "textarea" {
                    return dom_node.clone();
                }
                patch_dom_children(
                    document,
                    dom_node,
                    &old_el.children,
                    &new_el.children,
                    focused_part,
                    composing_part,
                );
                sync_select_value(&dom_el, &new_el.attrs);
            }
            dom_node.clone()
        }
        _ => {
            if let Ok(created) = create_dom_node(document, new) {
                let _ = parent.replace_child(&created, dom_node);
                created
            } else {
                dom_node.clone()
            }
        }
    }
}

fn vnode_reconciliation_key(node: &VNode) -> Option<&str> {
    match node {
        VNode::Element(el) => el.reconciliation_key(),
        VNode::Text(_) => None,
    }
}

fn patch_dom_children(
    document: &Document,
    parent: &Node,
    old_children: &[VNode],
    new_children: &[VNode],
    focused_part: Option<&str>,
    composing_part: Option<&str>,
) {
    let existing_list = parent.child_nodes();
    let mut keyed: HashMap<String, (Node, &VNode)> = HashMap::new();
    let mut unkeyed: Vec<(Node, &VNode)> = Vec::new();
    for (idx, old_v) in old_children.iter().enumerate() {
        if let Some(node) = existing_list.item(idx as u32) {
            if let Some(k) = vnode_reconciliation_key(old_v) {
                keyed.insert(k.to_string(), (node, old_v));
            } else {
                unkeyed.push((node, old_v));
            }
        }
    }
    let mut unkeyed_iter = unkeyed.into_iter();
    let mut desired: Vec<(Node, bool)> = Vec::with_capacity(new_children.len());

    for new_v in new_children {
        let is_focused = focused_part.is_some_and(|fp| vnode_contains_part(new_v, fp));
        if let Some(k) = vnode_reconciliation_key(new_v) {
            if let Some((dom_node, old_v)) = keyed.remove(k) {
                let live = patch_dom_node(
                    document,
                    parent,
                    &dom_node,
                    old_v,
                    new_v,
                    focused_part,
                    composing_part,
                );
                desired.push((live, is_focused));
            } else if let Ok(created) = create_dom_node(document, new_v) {
                desired.push((created, is_focused));
            }
        } else if let Some((dom_node, old_v)) = unkeyed_iter.next() {
            let live = patch_dom_node(
                document,
                parent,
                &dom_node,
                old_v,
                new_v,
                focused_part,
                composing_part,
            );
            desired.push((live, is_focused));
        } else if let Ok(created) = create_dom_node(document, new_v) {
            desired.push((created, is_focused));
        }
    }

    // Remove unused old children before ordering.
    for (_, (node, _)) in keyed {
        let _ = parent.remove_child(&node);
    }
    for (node, _) in unkeyed_iter {
        let _ = parent.remove_child(&node);
    }

    // Order children in the live DOM WITHOUT ever moving the focused node:
    // anchor around the focused child if present, inserting only misplaced siblings.
    if let Some(focus_pos) = desired.iter().position(|(_, f)| *f) {
        let anchor = desired[focus_pos].0.clone();
        // Walk backwards from `anchor` so already-ordered preceding siblings stay untouched.
        let mut next_ref = anchor.clone();
        for (node, _) in desired[..focus_pos].iter().rev() {
            let already_here = next_ref
                .previous_sibling()
                .is_some_and(|p| p.is_same_node(Some(node)));
            if !already_here {
                let _ = parent.insert_before(node, Some(&next_ref));
            }
            next_ref = node.clone();
        }
        // Ensure nodes after `focus_pos` sit after `anchor` in order.
        let mut cursor = anchor.next_sibling();
        for (node, _) in &desired[focus_pos + 1..] {
            let already_here = cursor.as_ref().is_some_and(|c| c.is_same_node(Some(node)));
            if already_here {
                cursor = node.next_sibling();
            } else {
                let _ = parent.insert_before(node, cursor.as_ref());
            }
        }
    } else {
        let mut cursor = parent.first_child();
        for (node, _) in &desired {
            let already_here = cursor.as_ref().is_some_and(|c| c.is_same_node(Some(node)));
            if already_here {
                cursor = node.next_sibling();
            } else {
                let _ = parent.insert_before(node, cursor.as_ref());
            }
        }
    }
}
