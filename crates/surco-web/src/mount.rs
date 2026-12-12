//! WebAssembly browser application host (`mount`, `Root`, `Mounted`).
//!
//! Compiles exclusively for `wasm32-unknown-unknown`. Drives any [`surco_core::App`]
//! over [`surco_core::Turns`], patches the live DOM by `PartId` with `O(1)` `Memo`
//! skipping and focused-node stability, preserves native browser Undo (`⌘Z`) and
//! Safari IME composition carets, and records event-to-rAF timings in a 1,000-entry
//! ring buffer on `window.__surcoFrameTimes`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use js_sys::{Array, Function, Reflect};
use surco_core::boxes::Boxes;
use surco_core::canvas::CanvasInput;
use surco_core::components::OverlayKind;
use surco_core::prompt::{Key, Mods, Selection, Stroke};
use surco_core::{
    App, Ask, Dropped, Glyphs, Input, Mailbox, Motion, NotifyAction, PartId, Performs, Posture,
    Route, Tick, Timestamp, Turns, View,
};
use surco_tokens::Theme;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::{Closure, JsValue};
use web_sys::{
    CompositionEvent, Document, DragEvent, Element as DomElement, Event, FocusOptions,
    HtmlDialogElement, HtmlElement, HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement,
    KeyboardEvent, MouseEvent, Node, PointerEvent, VisibilityState, WheelEvent, Window,
};

use crate::style::adaptive_stylesheet;
use crate::vdom::{
    HostUiState, VNode, build_screen_vdom, clamp_popover_position, decode_stroke,
    vnode_contains_part,
};

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const FRAME_RING_CAP: usize = 1000;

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

/// Active browser mount handle. Dropping it detaches event listeners.
pub struct Mounted {
    _closures: Vec<Closure<dyn FnMut(Event)>>,
    _raf: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>,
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
    turns: Turns<A, P>,
    boxes_ctx: Boxes,
    ui: HostUiState,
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
    raf_scheduled: bool,
    raf_closure: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>,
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
                    let current = self.window.location().pathname().unwrap_or_default();
                    if current != route.path {
                        let _ = if route.replace {
                            history.replace_state_with_url(&JsValue::NULL, "", Some(&route.path))
                        } else {
                            history.push_state_with_url(&JsValue::NULL, "", Some(&route.path))
                        };
                    }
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

        // Manage `<dialog>` modal/drawer open state, Popover anchor positioning, and focus restoration.
        self.sync_overlay(next_overlay, focus_target.as_deref());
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
        if self.raf_scheduled {
            return;
        }
        if let Some(cb) = self.raf_closure.borrow().as_ref() {
            let func: &Function = cb.as_ref().unchecked_ref();
            if self.window.request_animation_frame(func).is_ok() {
                self.raf_scheduled = true;
            }
        }
    }

    fn record_frame_done(&mut self) {
        self.raf_scheduled = false;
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

    // Inject adaptive stylesheet if none is linked or embedded.
    if document
        .query_selector("link[href$='surco.css'], style[data-surco-style]")
        .ok()
        .flatten()
        .is_none()
        && let Some(head) = document.head()
        && let Ok(style_el) = document.create_element("style")
    {
        let _ = style_el.set_attribute("data-surco-style", "1");
        style_el.set_text_content(Some(&adaptive_stylesheet()));
        let _ = head.append_child(&style_el);
    }

    let raf_closure: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::new(RefCell::new(None));
    let mailbox = Mailbox::new(None);
    let state = Rc::new(RefCell::new(HostState {
        window: window.clone(),
        document: document.clone(),
        root: root.element.clone(),
        turns: Turns::new(app, performer, mailbox),
        boxes_ctx: Boxes::default(),
        ui: HostUiState::default(),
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
        raf_scheduled: false,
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
        if let Ok(path) = window.location().pathname()
            && !path.is_empty()
            && path != "/"
        {
            st.dispatch(Input::Navigate(Route::replace(path)), None);
        }
    }

    let mut closures: Vec<Closure<dyn FnMut(Event)>> = Vec::new();
    let root_target: web_sys::EventTarget = root.element.clone().into();
    let win_target: web_sys::EventTarget = window.clone().into();
    let doc_target: web_sys::EventTarget = document.clone().into();

    // Keydown on window so shortcuts work even when focus is on body or a dialog.
    closures.push(attach_listener(&win_target, "keydown", {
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
                                    ke.prevent_default();
                                    if let Ok(html) = next_el.dyn_into::<HtmlElement>() {
                                        focus_no_scroll(&html);
                                    }
                                    st.dispatch(
                                        Input::Select {
                                            field: PartId::new(part),
                                            value: val,
                                        },
                                        Some(ts),
                                    );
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
                        ke.prevent_default();
                        st.dispatch(
                            Input::Select {
                                field: PartId::new(part),
                                value,
                            },
                            Some(ts),
                        );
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
            ke.prevent_default();
            st.dispatch(Input::Key(stroke), Some(ts));
        }
    })?);

    // Click delegation at root (Button, Pick, Copy, Canvas box/edge, Notify, Popover outside click).
    closures.push(attach_listener(&root_target, "click", {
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
                return;
            }
        }
    })?);

    // Delegated secondary-click / context menu (`Input::Context(PartId)`).
    // Calls `prevent_default()` ONLY when the application returns `Step::handled()`
    // so unhandled elements keep the browser's native context menu.
    closures.push(attach_listener(&root_target, "contextmenu", {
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
    closures.push(attach_listener(&root_target, "compositionstart", {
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

    closures.push(attach_listener(&root_target, "compositionend", {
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

    closures.push(attach_listener(&root_target, "input", {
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
    closures.push(attach_listener(&root_target, "change", {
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
    closures.push(attach_listener(&root_target, "focusin", {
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

    closures.push(attach_listener(&root_target, "focusout", {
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
    closures.push(attach_listener(&root_target, "dragover", |ev: Event| {
        ev.prevent_default();
    })?);

    closures.push(attach_listener(&root_target, "drop", {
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
            if let Some(files) = dt.files()
                && files.length() > 0
                && let Some(file) = files.item(0)
            {
                let dropped = Dropped::File {
                    name: file.name(),
                    bytes: Vec::new(),
                };
                state.borrow_mut().dispatch(
                    Input::Drop {
                        target: PartId::new(part),
                        items: vec![dropped],
                    },
                    Some(ts),
                );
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
    closures.push(attach_listener(&root_target, "pointerdown", {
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

    closures.push(attach_listener(&root_target, "pointermove", {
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

    closures.push(attach_listener(&root_target, "pointerup", {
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
    closures.push(attach_listener(&root_target, "pointercancel", {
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

    // Wheel / Ctrl+wheel trackpad pinch on Canvas.
    closures.push(attach_listener(&root_target, "wheel", {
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
    })?);

    // Browser Back/Forward (`popstate`) -> `Input::Navigate`.
    closures.push(attach_listener(&win_target, "popstate", {
        let state = Rc::clone(&state);
        move |ev: Event| {
            let ts = ev.time_stamp();
            let mut st = state.borrow_mut();
            if let Ok(path) = st.window.location().pathname() {
                st.dispatch(Input::Navigate(Route::replace(path)), Some(ts));
            }
        }
    })?);

    // Visibility change -> immediate `Pulse` when tab becomes visible again.
    closures.push(attach_listener(&doc_target, "visibilitychange", {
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
    closures.push(attach_listener(&win_target, "resize", {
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

    // Capture-phase scroll -> keep fixed-position Popover anchored to its scrolled trigger.
    closures.push(attach_capture_listener(&win_target, "scroll", {
        let state = Rc::clone(&state);
        move |_ev: Event| {
            if let Ok(st) = state.try_borrow()
                && let Some(anchor) = st.last_popover_anchor.as_deref()
            {
                let _ = st.reposition_popover(anchor);
            }
        }
    })?);

    Ok(Mounted {
        _closures: closures,
        _raf: raf_closure,
    })
}

fn attach_listener<F>(
    target: &web_sys::EventTarget,
    kind: &str,
    handler: F,
) -> Result<Closure<dyn FnMut(Event)>, String>
where
    F: FnMut(Event) + 'static,
{
    let cb = Closure::wrap(Box::new(handler) as Box<dyn FnMut(Event)>);
    target
        .add_event_listener_with_callback(kind, cb.as_ref().unchecked_ref())
        .map_err(|_| format!("addEventListener({kind}) failed"))?;
    Ok(cb)
}

fn attach_capture_listener<F>(
    target: &web_sys::EventTarget,
    kind: &str,
    handler: F,
) -> Result<Closure<dyn FnMut(Event)>, String>
where
    F: FnMut(Event) + 'static,
{
    let cb = Closure::wrap(Box::new(handler) as Box<dyn FnMut(Event)>);
    target
        .add_event_listener_with_callback_and_bool(kind, cb.as_ref().unchecked_ref(), true)
        .map_err(|_| format!("addEventListener({kind}, capture) failed"))?;
    Ok(cb)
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
