//! Live WebAssembly browser host for [`surco_core::v1::App`] + [`Session`].
//!
//! Compiles exclusively on `wasm32-unknown-unknown`. Features:
//! - Unified [`build_shell_vnode`] DOM patcher with `O(1)` `Node::Memo` skipping,
//!   unconditional controlled form property sync, and Safari-safe focused-node
//!   stability (without `moveBefore`);
//! - Deferred post-patch DOM action queue executed strictly *after* releasing
//!   all `RefCell` borrows (zero re-entrancy panics or dropped synchronous events);
//! - CSSOM custom theme & `HostEffect::SetAppearance` updates (zero `<style>` tags);
//! - Configurable `data-routing="history|hash"` preserving `?query` and `#fragment`;
//! - `ResizeObserver` + `matchMedia` `Env` synchronization;
//! - `rAF`-coalesced `pointermove` / `wheel` / `scroll` handling;
//! - Zero-allocation ES5 `Object.defineProperty` getter on `window.__surcoFrameTimes`;
//! - Full WAI-ARIA APG keyboard, modal, anchored, roving-tabindex, and copy behavior;
//! - Clean `Drop` teardown on [`Mounted`] holding strong state ownership while
//!   every callback holds only `Weak` references (zero `Rc` cycles).

use std::any::Any;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use surco_core::v1::{
    App, Capabilities, ColorScheme, ContrastPreference, DroppedItem, EffectHandler, Env,
    FlowChosen, FlowEvent, HostEffect, Input, InstantTick, KeyCode, KeyLabelStyle, LayerKind,
    Location, Modifiers, MotionPreference, NodeId, ScrollAnchor, Session, Shell, Shortcut,
    SortDirection, Strings, TextSelection, Timestamp, ViewportClass, is_safe_external_link,
};
use surco_tokens::v2::{Density, Theme};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::{Closure, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AddEventListenerOptions, CompositionEvent, Document, DragEvent, Element as DomElement, Event,
    EventTarget, FocusOptions, HtmlDetailsElement, HtmlDialogElement, HtmlElement,
    HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement, KeyboardEvent, MediaQueryList,
    MouseEvent, Node as DomNode, PointerEvent, ResizeObserver, ResizeObserverEntry,
    ResizeObserverSize, WheelEvent, Window,
};

use super::style::{theme_color_scheme, theme_css_properties};
use super::vdom::{
    VElement, VNode, WebUiState, build_shell_vnode, clamp_anchored_position, row_rem_for_density,
    vnode_contains_id,
};

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const FRAME_RING_CAP: usize = 1000;
/// Maximum per-file byte size read during browser drag-and-drop (`16 MiB`).
const MAX_DROP_FILE_BYTES: usize = 16 * 1024 * 1024;

type RafClosure = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;
type VoidTimerClosure = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;
type ResizeObserverHandle = (Option<ResizeObserver>, Option<Closure<dyn FnMut(Array)>>);

static NEXT_MOUNT_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static WAKE_REGISTRY: RefCell<HashMap<u64, Rc<dyn Fn()>>> = RefCell::new(HashMap::new());
}

/// Mount target and theme set passed to [`mount`].
#[derive(Debug, Clone)]
pub struct Root {
    pub element: DomElement,
    pub dark: Theme,
    pub light: Theme,
    pub high_contrast_dark: Theme,
    pub high_contrast_light: Theme,
    pub strings: Strings,
}

impl Root {
    /// Creates a [`Root`] around `element` using Surco's four built-in v2 themes.
    #[must_use]
    pub fn new(element: DomElement) -> Self {
        Self {
            element,
            dark: Theme::dark(),
            light: Theme::light(),
            high_contrast_dark: Theme::high_contrast_dark(),
            high_contrast_light: Theme::high_contrast_light(),
            strings: Strings::english(),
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

    fn current_location(self, window: &Window) -> Option<Location> {
        let loc = window.location();
        match self {
            Self::History => {
                let mut raw = loc.pathname().ok()?;
                if let Ok(search) = loc.search()
                    && !search.is_empty()
                {
                    raw.push_str(&search);
                }
                if let Ok(hash) = loc.hash()
                    && !hash.is_empty()
                {
                    raw.push_str(&hash);
                }
                Some(Location::parse(&raw))
            }
            Self::Hash => {
                let raw = loc.hash().ok()?;
                let trimmed = raw.strip_prefix('#').unwrap_or(&raw);
                if trimmed.is_empty() {
                    Some(Location::parse("/"))
                } else if trimmed.starts_with('/') {
                    Some(Location::parse(trimmed))
                } else {
                    // Ignore in-page fragment anchors (e.g. `#surco-main`) in hash routing mode.
                    None
                }
            }
        }
    }

    fn format_url(self, location: &Location) -> String {
        let path = location.to_path_string();
        match self {
            Self::History => path,
            Self::Hash => format!("#{path}"),
        }
    }
}

struct ListenerRegistration {
    target: EventTarget,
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

struct FrameRing {
    samples: VecDeque<f64>,
}

impl FrameRing {
    fn new() -> Self {
        Self {
            samples: VecDeque::with_capacity(FRAME_RING_CAP),
        }
    }

    fn push(&mut self, ms: f64) {
        if self.samples.len() >= FRAME_RING_CAP {
            let _ = self.samples.pop_front();
        }
        self.samples.push_back(ms);
    }
}

/// Active browser mount handle. Holds the sole strong `Rc` to host state while
/// every registered callback holds a `Weak` reference, ensuring zero `Rc` cycles
/// and complete teardown on `Drop`.
pub struct Mounted {
    mount_id: u64,
    window: Window,
    _state: Rc<dyn Any>,
    _listeners: Vec<ListenerRegistration>,
    resize_observer: Option<ResizeObserver>,
    _resize_cb: Option<Closure<dyn FnMut(Array)>>,
    raf_id: Rc<RefCell<Option<i32>>>,
    raf_closure: RafClosure,
    tick_interval_id: Option<i32>,
    _tick_cb: Option<Closure<dyn FnMut()>>,
    copy_timer_id: Rc<RefCell<Option<i32>>>,
    _copy_cb: VoidTimerClosure,
    _frame_getter: Option<Closure<dyn FnMut() -> JsValue>>,
}

impl Drop for Mounted {
    fn drop(&mut self) {
        WAKE_REGISTRY.with(|reg| {
            let _ = reg.borrow_mut().remove(&self.mount_id);
        });
        let _ = Reflect::delete_property(
            self.window.as_ref(),
            &JsValue::from_str("__surcoFrameTimes"),
        );
        if let Some(id) = self.raf_id.borrow_mut().take() {
            let _ = self.window.cancel_animation_frame(id);
        }
        *self.raf_closure.borrow_mut() = None;
        if let Some(id) = self.tick_interval_id.take() {
            self.window.clear_interval_with_handle(id);
        }
        if let Some(id) = self.copy_timer_id.borrow_mut().take() {
            self.window.clear_timeout_with_handle(id);
        }
        *self._copy_cb.borrow_mut() = None;
        if let Some(ro) = self.resize_observer.take() {
            ro.disconnect();
        }
    }
}

enum PostPatchAction {
    OpenModal(String),
    CloseModal(String),
    PromoteNoticesPopover {
        force_retop: bool,
    },
    PositionAnchored {
        layer_id: String,
        anchor_id: String,
        focus: bool,
    },
    FocusNode(String),
    FocusElement(HtmlElement),
    RestoreFocus(Option<String>),
    SyncScrollAnchor {
        id: String,
        anchor: ScrollAnchor,
    },
    ScrollToNode(String),
    SyncTextSelection {
        id: String,
        anchor: usize,
        head: usize,
    },
}

struct ActiveDrag {
    pointer_id: i32,
    kind: DragKind,
}

enum DragKind {
    Split {
        id: String,
        vertical: bool,
    },
    CanvasPan {
        id: String,
        last_x: f32,
        last_y: f32,
    },
    CanvasPort {
        id: String,
        from_node: String,
        start_x: f32,
        start_y: f32,
    },
}

struct HostState<A: App, H: EffectHandler<A>> {
    window: Window,
    document: Document,
    root: DomElement,
    themes: Root,
    routing: RoutingMode,
    is_apple: bool,
    last_location: String,
    session: Session<A, H>,
    ui: WebUiState,
    env: Env,
    override_scheme: Option<ColorScheme>,
    override_contrast: Option<ContrastPreference>,
    override_density: Option<Density>,
    measured_width: f32,
    last_vdom: Option<VNode>,
    last_title: String,
    composing_id: Option<String>,
    last_composition_commit: Option<(String, String, TextSelection)>,
    last_shell_focus: Option<String>,
    last_focused_id: Option<String>,
    open_modal_ids: Vec<String>,
    open_anchored_ids: HashMap<String, String>,
    layer_return_stack: Vec<(String, Option<String>)>,
    last_scroll_anchors: HashMap<String, ScrollAnchor>,
    last_text_selections: HashMap<String, TextSelection>,
    select_values: HashMap<String, Vec<String>>,
    disclosure_open: HashMap<String, bool>,
    active_drag: Option<ActiveDrag>,
    dirty_render: bool,
    pending_scroll_targets: Vec<DomElement>,
    pending_split_emit: Option<(String, u8)>,
    pending_event_ts: Option<f64>,
    frame_ring: Rc<RefCell<FrameRing>>,
    raf_id: Rc<RefCell<Option<i32>>>,
    raf_closure: RafClosure,
    copy_timer_id: Rc<RefCell<Option<i32>>>,
    copy_cb: VoidTimerClosure,
}

impl<A, H> HostState<A, H>
where
    A: App + 'static,
    H: EffectHandler<A> + 'static,
{
    fn now_ms(&self) -> f64 {
        self.window.performance().map_or(0.0, |p| p.now())
    }

    fn current_tick(&self) -> InstantTick {
        let ms = self.now_ms().max(0.0) as u64;
        InstantTick {
            elapsed: Duration::from_millis(ms),
            now: Timestamp::from_millis(ms as i64),
        }
    }

    fn compute_env(&self) -> Env {
        let media_dark = query_media(&self.window, "(prefers-color-scheme: dark)");
        let media_high_contrast = query_media(&self.window, "(prefers-contrast: more)");
        let media_reduced = query_media(&self.window, "(prefers-reduced-motion: reduce)");
        let media_coarse = query_media(&self.window, "(pointer: coarse)");

        let color_scheme = self.override_scheme.unwrap_or(if media_dark {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        });
        let contrast = self.override_contrast.unwrap_or(if media_high_contrast {
            ContrastPreference::High
        } else {
            ContrastPreference::Standard
        });
        let motion = if media_reduced {
            MotionPreference::Reduced
        } else {
            MotionPreference::Full
        };
        let density = self.override_density.unwrap_or(Density::Default);
        let mut capabilities = Capabilities::web();
        capabilities.touch = media_coarse;

        Env {
            viewport: ViewportClass::from_logical_width(self.measured_width),
            color_scheme,
            contrast,
            motion,
            density,
            capabilities,
        }
    }

    fn active_theme(&self) -> &Theme {
        match (self.env.color_scheme, self.env.contrast) {
            (ColorScheme::Dark, ContrastPreference::High) => &self.themes.high_contrast_dark,
            (ColorScheme::Light, ContrastPreference::High) => &self.themes.high_contrast_light,
            (ColorScheme::Dark, ContrastPreference::Standard) => &self.themes.dark,
            (ColorScheme::Light, ContrastPreference::Standard) => &self.themes.light,
        }
    }

    /// Applies active theme custom properties and `data-*` attributes strictly
    /// through CSSOM (zero `<style>` tag injection).
    fn apply_appearance_cssom(&self) {
        let Some(html_el) = self.document.document_element() else {
            return;
        };
        let theme = self.active_theme();
        let scheme = theme_color_scheme(theme);
        let contrast_attr = match self.env.contrast {
            ContrastPreference::High => "high",
            ContrastPreference::Standard => "standard",
        };
        let density_attr = match self.env.density {
            Density::Compact => "compact",
            Density::Default => "default",
            Density::Comfortable => "comfortable",
        };
        let _ = html_el.set_attribute("data-theme", scheme);
        let _ = html_el.set_attribute("data-contrast", contrast_attr);
        let _ = html_el.set_attribute("data-density", density_attr);
        if let Ok(html) = html_el.dyn_into::<HtmlElement>() {
            let style = html.style();
            let _ = style.set_property("color-scheme", scheme);
            for (name, value) in theme_css_properties(theme) {
                let _ = style.set_property(name, &value);
            }
        }
    }

    fn sync_env_and_dispatch(&mut self, event_ts: Option<f64>) -> Vec<PostPatchAction> {
        let next_env = self.compute_env();
        if next_env == self.env {
            return Vec::new();
        }
        self.env = next_env;
        self.apply_appearance_cssom();
        let (_, actions) = self.dispatch(Input::EnvChanged(next_env), event_ts);
        actions
    }

    fn active_node_id(&self) -> Option<String> {
        self.document
            .active_element()
            .and_then(|el| el.get_attribute("data-node-id"))
    }

    fn process_effects(&mut self, effects: Vec<HostEffect>, actions: &mut Vec<PostPatchAction>) {
        let mut appearance_changed = false;
        for effect in effects {
            if self.handle_host_effect(effect, actions) {
                appearance_changed = true;
            }
        }
        if appearance_changed {
            let next_env = self.compute_env();
            if next_env != self.env {
                self.env = next_env;
                self.apply_appearance_cssom();
                let env_out = self.session.step(Input::EnvChanged(next_env));
                let env_drained = self.session.drain_messages();
                for eff in env_out.host_effects.into_iter().chain(env_drained) {
                    let _ = self.handle_host_effect(eff, actions);
                }
            }
        }
    }

    fn dispatch(
        &mut self,
        input: Input<A::Message>,
        event_ts: Option<f64>,
    ) -> (bool, Vec<PostPatchAction>) {
        self.dispatch_inner(input, event_ts, false)
    }

    fn dispatch_controlled(
        &mut self,
        input: Input<A::Message>,
        event_ts: Option<f64>,
    ) -> (bool, Vec<PostPatchAction>) {
        self.dispatch_inner(input, event_ts, true)
    }

    fn dispatch_inner(
        &mut self,
        input: Input<A::Message>,
        event_ts: Option<f64>,
        force_reconcile: bool,
    ) -> (bool, Vec<PostPatchAction>) {
        let outcome = self.session.step(input);
        let drained = self.session.drain_messages();
        let has_effects = !outcome.host_effects.is_empty() || !drained.is_empty();
        if !outcome.handled && !has_effects {
            if !force_reconcile {
                return (false, Vec::new());
            }
            let mut actions = Vec::new();
            self.render_and_patch(&mut actions);
            return (false, actions);
        }
        if self.pending_event_ts.is_none() {
            self.pending_event_ts = event_ts.or_else(|| Some(self.now_ms()));
        }
        let mut actions = Vec::new();
        let all_effects: Vec<HostEffect> =
            outcome.host_effects.into_iter().chain(drained).collect();
        self.process_effects(all_effects, &mut actions);
        self.render_and_patch(&mut actions);
        self.schedule_raf();
        (outcome.handled, actions)
    }

    /// Returns `true` if `HostEffect::SetAppearance` modified an appearance override.
    fn handle_host_effect(
        &mut self,
        effect: HostEffect,
        actions: &mut Vec<PostPatchAction>,
    ) -> bool {
        match effect {
            HostEffect::AlertCue | HostEffect::Leave(_) => false,
            HostEffect::CopyText(text) => {
                copy_to_clipboard(&self.window, &text);
                false
            }
            HostEffect::OpenLocation(loc) => {
                let path = loc.to_path_string();
                if path != self.last_location
                    && let Ok(history) = self.window.history()
                {
                    let target = self.routing.format_url(&loc);
                    let _ = if loc.replace {
                        history.replace_state_with_url(&JsValue::NULL, "", Some(&target))
                    } else {
                        history.push_state_with_url(&JsValue::NULL, "", Some(&target))
                    };
                    self.last_location = path;
                }
                false
            }
            HostEffect::OpenExternal(link) => {
                if is_safe_external_link(&link)
                    && let Some(url) = match link.target() {
                        surco_core::v1::Target::Web(u) | surco_core::v1::Target::Mail(u) => Some(u),
                        _ => None,
                    }
                {
                    let _ = self.window.open_with_url_and_target_and_features(
                        url,
                        "_blank",
                        "noopener,noreferrer",
                    );
                }
                false
            }
            HostEffect::SetAppearance {
                color_scheme,
                contrast,
                density,
            } => {
                if let Some(cs) = color_scheme {
                    self.override_scheme = Some(cs);
                }
                if let Some(c) = contrast {
                    self.override_contrast = Some(c);
                }
                if let Some(d) = density {
                    self.override_density = Some(d);
                }
                true
            }
            HostEffect::FocusNode(id) => {
                actions.push(PostPatchAction::FocusNode(id.as_str().to_string()));
                false
            }
            HostEffect::ScrollTo(id) => {
                actions.push(PostPatchAction::ScrollToNode(id.as_str().to_string()));
                false
            }
        }
    }

    fn render_and_patch(&mut self, actions: &mut Vec<PostPatchAction>) {
        let was_first_render = self.last_vdom.is_none();
        let shell = self.session.view(&self.env);
        if !shell.title.is_empty() && self.last_title != shell.title {
            self.document.set_title(&shell.title);
            self.last_title = shell.title.clone();
        }
        if let Some(loc) = &shell.location {
            let path = loc.to_path_string();
            if path != self.last_location
                && let Ok(history) = self.window.history()
            {
                let target = self.routing.format_url(loc);
                let _ = if loc.replace {
                    history.replace_state_with_url(&JsValue::NULL, "", Some(&target))
                } else {
                    history.push_state_with_url(&JsValue::NULL, "", Some(&target))
                };
                self.last_location = path;
            }
        }

        // Collect live metadata (ScrollArea anchors, TextInput selections,
        // authoritative Select values, and Disclosure states).
        let mut meta = ShellMetadata::default();
        collect_shell_metadata(&shell, &mut meta);
        self.select_values = meta.select_values;
        self.disclosure_open = meta.disclosure_open;

        // Save focus return targets for newly opened layers.
        let active_before = self.active_node_id();
        let mut next_modal_ids = Vec::new();
        let mut next_anchored_ids = HashMap::new();
        for layer in &shell.layers {
            let lid = layer.id.as_str().to_string();
            match &layer.kind {
                LayerKind::Dialog | LayerKind::Confirm | LayerKind::Sheet { .. } => {
                    if !self.open_modal_ids.contains(&lid) {
                        self.layer_return_stack
                            .push((lid.clone(), active_before.clone()));
                    }
                    next_modal_ids.push(lid);
                }
                LayerKind::Anchored { anchor } => {
                    if !self.open_anchored_ids.contains_key(&lid) {
                        self.layer_return_stack
                            .push((lid.clone(), Some(anchor.as_str().to_string())));
                    }
                    next_anchored_ids.insert(lid, anchor.as_str().to_string());
                }
            }
        }

        let next_vdom = build_shell_vnode(&shell, &self.ui);
        let focused_id = self.composing_id.clone().or_else(|| active_before.clone());

        if let Some(prev) = self.last_vdom.take() {
            if let Some(first_child) = self.root.first_child() {
                let _ = patch_dom_node(
                    &self.document,
                    &self.root,
                    &first_child,
                    &prev,
                    &next_vdom,
                    focused_id.as_deref(),
                    self.composing_id.as_deref(),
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

        // Queue modal opens/closes and anchored positioning strictly post-borrow.
        let mut opened_any_modal = false;
        for old_id in &self.open_modal_ids {
            if !next_modal_ids.contains(old_id) {
                actions.push(PostPatchAction::CloseModal(old_id.clone()));
            }
        }
        for new_id in &next_modal_ids {
            if !self.open_modal_ids.contains(new_id) {
                self.composing_id = None;
                actions.push(PostPatchAction::OpenModal(new_id.clone()));
                opened_any_modal = true;
            }
        }
        for (lid, anchor) in &next_anchored_ids {
            let is_new = self.open_anchored_ids.get(lid) != Some(anchor);
            if is_new {
                self.composing_id = None;
            }
            actions.push(PostPatchAction::PositionAnchored {
                layer_id: lid.clone(),
                anchor_id: anchor.clone(),
                focus: is_new,
            });
        }

        // Restore focus whenever a top layer closes (including nested layers).
        let active_layer_set: HashSet<&str> = shell.layers.iter().map(|l| l.id.as_str()).collect();
        let mut restore_target: Option<Option<String>> = None;
        while let Some((lid, _)) = self.layer_return_stack.last() {
            if active_layer_set.contains(lid.as_str()) {
                break;
            }
            if let Some((_, ret)) = self.layer_return_stack.pop() {
                restore_target = Some(ret);
            }
        }
        if let Some(ret) = restore_target {
            actions.push(PostPatchAction::RestoreFocus(ret));
        }
        self.open_modal_ids = next_modal_ids;
        self.open_anchored_ids = next_anchored_ids;

        // Promote persistent aria-live notices popover on initial mount, when
        // notices exist, or after a modal opens so notices stay above `<dialog>`.
        if was_first_render || !shell.notices.is_empty() || opened_any_modal {
            actions.push(PostPatchAction::PromoteNoticesPopover {
                force_retop: opened_any_modal,
            });
        }

        // Programmatic Shell.focus
        let focus_target = shell.focus.as_ref().map(|f| f.as_str().to_string());
        if self.last_shell_focus != focus_target {
            self.last_shell_focus = focus_target.clone();
            if let Some(target) = focus_target {
                actions.push(PostPatchAction::FocusNode(target));
            }
        }

        // Queue ScrollArea anchor sync for changed anchors.
        for (id, anchor) in &meta.scroll_anchors {
            let prev = self.last_scroll_anchors.get(id);
            if prev != Some(anchor) && (prev.is_some() || !matches!(anchor, ScrollAnchor::Start)) {
                actions.push(PostPatchAction::SyncScrollAnchor {
                    id: id.clone(),
                    anchor: anchor.clone(),
                });
            }
        }
        self.last_scroll_anchors = meta.scroll_anchors;

        // Sync controlled TextInput selection ONLY when app-requested selection changed.
        for (id, sel) in &meta.text_selections {
            let changed = self.last_text_selections.get(id) != Some(sel);
            if changed
                && self.composing_id.as_deref() != Some(id.as_str())
                && self.last_focused_id.as_deref() == Some(id.as_str())
            {
                actions.push(PostPatchAction::SyncTextSelection {
                    id: id.clone(),
                    anchor: sel.anchor,
                    head: sel.head,
                });
            }
        }
        self.last_text_selections = meta.text_selections;
    }

    fn schedule_raf(&mut self) {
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

    fn flush_raf(&mut self) -> Vec<PostPatchAction> {
        *self.raf_id.borrow_mut() = None;
        let mut actions = Vec::new();

        // Flush coalesced SplitResized emission.
        if let Some((id, ratio)) = self.pending_split_emit.take() {
            let (_, mut a) = self.dispatch(
                Input::SplitResized {
                    id: NodeId::new(id),
                    ratio_percent: ratio,
                },
                None,
            );
            actions.append(&mut a);
        }

        // Flush coalesced virtual scroll targets.
        let scroll_els = std::mem::take(&mut self.pending_scroll_targets);
        for scroller in scroll_els {
            let mut a = self.process_virtual_scroll(&scroller);
            actions.append(&mut a);
        }

        if self.dirty_render {
            self.dirty_render = false;
            self.render_and_patch(&mut actions);
        }

        if let Some(start) = self.pending_event_ts.take() {
            let elapsed = (self.now_ms() - start).max(0.0);
            self.frame_ring.borrow_mut().push(elapsed);
        }
        actions
    }

    fn process_virtual_scroll(&mut self, scroller: &DomElement) -> Vec<PostPatchAction> {
        if !self.root.contains(Some(scroller.as_ref())) {
            return Vec::new();
        }
        if scroller.scroll_height() <= scroller.client_height() {
            return Vec::new();
        }
        let mut virtual_els = Vec::new();
        if scroller.has_attribute("data-virtual-id") {
            virtual_els.push(scroller.clone());
        } else if let Ok(nodes) = scroller.query_selector_all("[data-virtual-id]") {
            for idx in 0..nodes.length() {
                if let Some(n) = nodes.item(idx)
                    && let Ok(el) = n.dyn_into::<DomElement>()
                {
                    virtual_els.push(el);
                }
            }
        }
        let mut all_actions = Vec::new();
        let scroller_rect = scroller.get_bounding_client_rect();
        let client_h = f64::from(scroller.client_height()).max(1.0);
        for vel in virtual_els {
            let Some(vid) = vel.get_attribute("data-virtual-id") else {
                continue;
            };
            let Some(total) = vel
                .get_attribute("data-total-rows")
                .and_then(|s| s.parse::<usize>().ok())
            else {
                continue;
            };
            if total == 0 {
                continue;
            }
            let row_rem = vel
                .get_attribute("data-row-rem")
                .and_then(|s| s.parse::<f32>().ok())
                .filter(|r| r.is_finite() && *r > 0.2)
                .unwrap_or_else(|| match vel.get_attribute("data-row-density").as_deref() {
                    Some("compact") => row_rem_for_density(Density::Compact),
                    Some("comfortable") => row_rem_for_density(Density::Comfortable),
                    _ => row_rem_for_density(Density::Default),
                });
            let row_px = f64::from(row_rem) * 16.0;
            let visible_count = ((client_h / row_px).ceil() as usize).clamp(10, total);
            let scroll_offset = if scroller.is_same_node(Some(vel.as_ref())) {
                f64::from(scroller.scroll_top()).max(0.0)
            } else {
                (scroller_rect.top() - vel.get_bounding_client_rect().top()).max(0.0)
            };
            let scroll_h = if scroller.is_same_node(Some(vel.as_ref())) {
                f64::from(scroller.scroll_height()).max(1.0)
            } else {
                vel.get_bounding_client_rect().height().max(1.0)
            };
            let first_index = ((scroll_offset / scroll_h) * (total as f64))
                .floor()
                .clamp(0.0, total.saturating_sub(1) as f64) as usize;
            let cur_start = vel
                .get_attribute("data-window-start")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
            let cur_end = vel
                .get_attribute("data-window-end")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(total);
            let moved_enough = cur_start.abs_diff(first_index) >= 8;
            let reached_top = first_index == 0 && cur_start != 0;
            let near_bottom =
                cur_end < total && first_index.saturating_add(visible_count) >= cur_end;
            if moved_enough || reached_top || near_bottom {
                self.ui.scroll_rows.insert(vid.clone(), first_index);
                let (_, mut acts) = self.dispatch(
                    Input::ViewportScrolled {
                        id: NodeId::new(vid),
                        first_index,
                        visible_count,
                    },
                    None,
                );
                all_actions.append(&mut acts);
            }
        }
        all_actions
    }

    fn set_copied_transient(&mut self, copy_id: String, weak_state: Weak<RefCell<Self>>) {
        self.ui.copied_id = Some(copy_id);
        self.dirty_render = true;
        self.schedule_raf();
        if let Some(old_timer) = self.copy_timer_id.borrow_mut().take() {
            self.window.clear_timeout_with_handle(old_timer);
        }
        let timer_slot = Rc::clone(&self.copy_timer_id);
        let cb = Closure::<dyn FnMut()>::new(move || {
            *timer_slot.borrow_mut() = None;
            if let Some(st_rc) = weak_state.upgrade() {
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    st.ui.copied_id = None;
                    let mut a = Vec::new();
                    st.render_and_patch(&mut a);
                    a
                };
                run_post_patch(&st_rc, actions);
            }
        });
        let func: &Function = cb.as_ref().unchecked_ref();
        if let Ok(tid) = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(func, 1600)
        {
            *self.copy_timer_id.borrow_mut() = Some(tid);
        }
        *self.copy_cb.borrow_mut() = Some(cb);
    }
}

/// Executes queued imperative DOM actions strictly *after* cloning JS handles
/// and dropping every `RefCell` borrow on `st_rc`.
fn run_post_patch<A: App + 'static, H: EffectHandler<A> + 'static>(
    st_rc: &Rc<RefCell<HostState<A, H>>>,
    actions: Vec<PostPatchAction>,
) {
    if actions.is_empty() {
        return;
    }
    let handles = {
        let Ok(st) = st_rc.try_borrow() else {
            return;
        };
        (st.document.clone(), st.root.clone(), st.window.clone())
    };
    execute_post_patch_actions(&handles.0, &handles.1, &handles.2, actions);
}

/// Mounts `app` + `handler` onto `root` with full v1 browser interactivity.
pub fn mount<A, H>(root: Root, app: A, handler: H) -> Result<Mounted, String>
where
    A: App + 'static,
    H: EffectHandler<A> + 'static,
{
    let window = web_sys::window().ok_or_else(|| "missing browser Window".to_string())?;
    let document = window
        .document()
        .ok_or_else(|| "missing browser Document".to_string())?;
    let routing = RoutingMode::from_root(&root.element);
    let is_apple = detect_apple_platform(&window);
    let initial_loc = routing
        .current_location(&window)
        .unwrap_or_else(|| Location::parse("/"));
    let initial_width = root.element.get_bounding_client_rect().width() as f32;
    let initial_width = if initial_width > 1.0 {
        initial_width
    } else {
        window
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(1280.0) as f32
    };

    let mut ui = WebUiState {
        key_label_style: if is_apple {
            KeyLabelStyle::Apple
        } else {
            KeyLabelStyle::Standard
        },
        strings: root.strings.clone(),
        ..WebUiState::default()
    };
    ui.static_mode = false;

    let frame_ring = Rc::new(RefCell::new(FrameRing::new()));
    let frame_getter = install_frame_times_getter(&window, Rc::clone(&frame_ring));

    let raf_id: Rc<RefCell<Option<i32>>> = Rc::new(RefCell::new(None));
    let raf_closure: RafClosure = Rc::new(RefCell::new(None));
    let copy_timer_id: Rc<RefCell<Option<i32>>> = Rc::new(RefCell::new(None));
    let copy_cb: VoidTimerClosure = Rc::new(RefCell::new(None));

    let session = Session::new(app, handler);
    let mailbox = session.mailbox();
    let tick_interval = session.tick_interval();

    let mut initial_state = HostState {
        window: window.clone(),
        document: document.clone(),
        root: root.element.clone(),
        themes: root,
        routing,
        is_apple,
        last_location: initial_loc.to_path_string(),
        session,
        ui,
        env: Env::default(),
        override_scheme: None,
        override_contrast: None,
        override_density: None,
        measured_width: initial_width,
        last_vdom: None,
        last_title: String::new(),
        composing_id: None,
        last_composition_commit: None,
        last_shell_focus: None,
        last_focused_id: None,
        open_modal_ids: Vec::new(),
        open_anchored_ids: HashMap::new(),
        layer_return_stack: Vec::new(),
        last_scroll_anchors: HashMap::new(),
        last_text_selections: HashMap::new(),
        select_values: HashMap::new(),
        disclosure_open: HashMap::new(),
        active_drag: None,
        dirty_render: false,
        pending_scroll_targets: Vec::new(),
        pending_split_emit: None,
        pending_event_ts: None,
        frame_ring,
        raf_id: Rc::clone(&raf_id),
        raf_closure: Rc::clone(&raf_closure),
        copy_timer_id: Rc::clone(&copy_timer_id),
        copy_cb: Rc::clone(&copy_cb),
    };

    initial_state.env = initial_state.compute_env();
    initial_state.apply_appearance_cssom();

    let state = Rc::new(RefCell::new(initial_state));

    // Install weak rAF callback (zero Rc cycle on Drop).
    {
        let weak_state = Rc::downgrade(&state);
        let cb = Closure::<dyn FnMut(f64)>::new(move |_ts: f64| {
            let Some(st_rc) = weak_state.upgrade() else {
                return;
            };
            let actions = {
                let Ok(mut st) = st_rc.try_borrow_mut() else {
                    return;
                };
                st.flush_raf()
            };
            run_post_patch(&st_rc, actions);
        });
        *raf_closure.borrow_mut() = Some(cb);
    }

    // Wake browser loop when background tasks push into Mailbox.
    // Register an `Rc<dyn Fn()>` cloned out before invocation so re-entrant
    // mount/drop never conflicts with `WAKE_REGISTRY.borrow()`.
    let mount_id = NEXT_MOUNT_ID.fetch_add(1, Ordering::Relaxed);
    {
        let weak_state = Rc::downgrade(&state);
        let wake_fn: Rc<dyn Fn()> = Rc::new(move || {
            let Some(st_rc) = weak_state.upgrade() else {
                return;
            };
            let actions = {
                let Ok(mut st) = st_rc.try_borrow_mut() else {
                    return;
                };
                let effects = st.session.drain_messages();
                let mut acts = Vec::new();
                st.process_effects(effects, &mut acts);
                st.render_and_patch(&mut acts);
                st.schedule_raf();
                acts
            };
            run_post_patch(&st_rc, actions);
        });
        WAKE_REGISTRY.with(|reg| {
            reg.borrow_mut().insert(mount_id, wake_fn);
        });
        mailbox.on_wake(move || {
            let cb = WAKE_REGISTRY.with(|reg| reg.borrow().get(&mount_id).cloned());
            if let Some(f) = cb {
                f();
            }
        });
    }

    // Deliver initial Env and Location, processing all startup HostEffects and
    // synchronous Mailbox messages before rendering frame 1.
    let initial_actions = {
        let mut st = state.borrow_mut();
        let env = st.env;
        let out_env = st.session.step(Input::EnvChanged(env));
        let out_loc = st.session.step(Input::LocationChanged(initial_loc));
        let drained = st.session.drain_messages();
        let mut acts = Vec::new();
        let all_effects: Vec<HostEffect> = out_env
            .host_effects
            .into_iter()
            .chain(out_loc.host_effects)
            .chain(drained)
            .collect();
        st.process_effects(all_effects, &mut acts);
        st.render_and_patch(&mut acts);
        acts
    };
    run_post_patch(&state, initial_actions);

    let mut listeners: Vec<ListenerRegistration> = Vec::new();
    let root_target: EventTarget = state.borrow().root.clone().into();
    let window_target: EventTarget = window.clone().into();
    let doc_target: EventTarget = document.clone().into();

    // ResizeObserver for ViewportClass updates.
    let (resize_observer, resize_cb) = attach_resize_observer(&state)?;

    // matchMedia listeners for color-scheme, contrast, motion, pointer.
    for query in [
        "(prefers-color-scheme: dark)",
        "(prefers-contrast: more)",
        "(prefers-reduced-motion: reduce)",
        "(pointer: coarse)",
    ] {
        if let Ok(Some(mql)) = window.match_media(query) {
            let mql_target: EventTarget = mql.into();
            let weak_state = Rc::downgrade(&state);
            listeners.push(attach_listener(
                &mql_target,
                "change",
                false,
                move |ev: Event| {
                    let ts = ev.time_stamp();
                    let Some(st_rc) = weak_state.upgrade() else {
                        return;
                    };
                    let actions = {
                        let Ok(mut st) = st_rc.try_borrow_mut() else {
                            return;
                        };
                        st.sync_env_and_dispatch(Some(ts))
                    };
                    run_post_patch(&st_rc, actions);
                },
            )?);
        }
    }

    // Routing listeners (`popstate` + `hashchange`).
    for ev_name in ["popstate", "hashchange"] {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &window_target,
            ev_name,
            false,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    let Some(loc) = st.routing.current_location(&st.window) else {
                        return;
                    };
                    let path = loc.to_path_string();
                    if path == st.last_location {
                        return;
                    }
                    st.last_location = path;
                    st.dispatch(Input::LocationChanged(loc), Some(ts)).1
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Window resize fallback (updates anchored popover positions cleanly).
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &window_target,
            "resize",
            false,
            move |_ev: Event| {
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    let w = st.root.get_bounding_client_rect().width() as f32;
                    if w > 1.0 {
                        st.measured_width = w;
                    }
                    let mut acts = st.sync_env_and_dispatch(None);
                    for (lid, anchor) in &st.open_anchored_ids {
                        acts.push(PostPatchAction::PositionAnchored {
                            layer_id: lid.clone(),
                            anchor_id: anchor.clone(),
                            focus: false,
                        });
                    }
                    acts
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Document-level outside pointerdown for non-modal Anchored layers.
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &doc_target,
            "pointerdown",
            true,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let target_el = event_element(&ev);
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    if st.open_anchored_ids.is_empty() {
                        return;
                    }
                    let to_dismiss: Vec<String> = st
                        .open_anchored_ids
                        .iter()
                        .filter(|(lid, anchor)| {
                            let inside_layer = target_el.as_ref().is_some_and(|t| {
                                t.closest(&format!("[data-layer-id='{}']", css_escape(lid)))
                                    .ok()
                                    .flatten()
                                    .is_some()
                            });
                            let on_anchor = target_el.as_ref().is_some_and(|t| {
                                t.closest(&format!("[data-node-id='{}']", css_escape(anchor)))
                                    .ok()
                                    .flatten()
                                    .is_some()
                            });
                            if inside_layer || on_anchor {
                                return false;
                            }
                            st.root
                                .query_selector(&format!("[data-layer-id='{}']", css_escape(lid)))
                                .ok()
                                .flatten()
                                .and_then(|el| el.get_attribute("data-dismissible"))
                                .as_deref()
                                == Some("true")
                        })
                        .map(|(lid, _)| lid.clone())
                        .collect();
                    let mut acts = Vec::new();
                    for lid in to_dismiss {
                        acts.extend(
                            st.dispatch(Input::LayerDismissed(NodeId::new(lid)), Some(ts))
                                .1,
                        );
                    }
                    acts
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Global guarded `keydown` handler (only calls `prevent_default()` when handled!).
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &window_target,
            "keydown",
            false,
            move |ev: Event| {
                let Ok(ke) = ev.dyn_into::<KeyboardEvent>() else {
                    return;
                };
                if ke.is_composing() {
                    return;
                }
                let ts = ke.time_stamp();
                let target_el = ke.target().and_then(|t| t.dyn_into::<DomElement>().ok());
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let (handled, actions) = handle_keydown(&st_rc, &ke, target_el.as_ref(), ts);
                if handled {
                    ke.prevent_default();
                }
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Delegated `click` handler on `root`.
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "click",
            false,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(target) = event_element(&ev) else {
                    return;
                };
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = handle_click(&st_rc, &ev, &target, ts);
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Delegated `dblclick` -> `Input::Inspect` or `FlowEvent::Inspect`.
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "dblclick",
            false,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(target) = event_element(&ev) else {
                    return;
                };
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    if let Ok(Some(node_el)) = target.closest("[data-canvas-node]")
                        && let Some(nid) = node_el.get_attribute("data-canvas-node")
                        && let Ok(Some(wrap)) = node_el.closest("[data-canvas]")
                        && let Some(cid) = wrap.get_attribute("data-node-id")
                    {
                        st.dispatch(
                            Input::Flow(
                                NodeId::new(cid),
                                FlowEvent::Inspect(FlowChosen::Node(nid)),
                            ),
                            Some(ts),
                        )
                        .1
                    } else if let Ok(Some(insp)) = target.closest("[data-inspect]")
                        && let Some(id) = insp.get_attribute("data-inspect")
                    {
                        st.dispatch(Input::Inspect(NodeId::new(id)), Some(ts)).1
                    } else {
                        Vec::new()
                    }
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Delegated `contextmenu` -> `Input::SecondaryAction` (prevent_default ONLY when handled).
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "contextmenu",
            false,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(target) = event_element(&ev) else {
                    return;
                };
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let (handled, actions) = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    if let Ok(Some(el)) = target.closest("[data-node-id]")
                        && let Some(id) = el.get_attribute("data-node-id")
                        && !id.is_empty()
                    {
                        st.dispatch(Input::SecondaryAction(NodeId::new(id)), Some(ts))
                    } else {
                        (false, Vec::new())
                    }
                };
                if handled {
                    ev.prevent_default();
                }
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Native `<dialog>` `cancel` and `close` (capture phase since they don't bubble).
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "cancel",
            true,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(el) = event_element(&ev) else {
                    return;
                };
                let Some(lid) = el.get_attribute("data-layer-id") else {
                    return;
                };
                ev.prevent_default();
                if el.get_attribute("data-dismissible").as_deref() != Some("true") {
                    return;
                }
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    st.dispatch(Input::LayerDismissed(NodeId::new(lid)), Some(ts))
                        .1
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "close",
            true,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(el) = event_element(&ev) else {
                    return;
                };
                let Some(lid) = el.get_attribute("data-layer-id") else {
                    return;
                };
                let dismissible = el.get_attribute("data-dismissible").as_deref() == Some("true");
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    if !st.open_modal_ids.contains(&lid) {
                        return;
                    }
                    if !dismissible {
                        // Re-open non-dismissible modal if Chromium double-Escape force-closed it.
                        vec![PostPatchAction::OpenModal(lid)]
                    } else {
                        st.dispatch(Input::LayerDismissed(NodeId::new(lid)), Some(ts))
                            .1
                    }
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Native `<details>` `toggle` event -> `Input::DisclosureChanged`.
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "toggle",
            true,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(el) = event_element(&ev) else {
                    return;
                };
                let Some(id) = el.get_attribute("data-disclosure") else {
                    return;
                };
                let Ok(details) = el.clone().dyn_into::<HtmlDetailsElement>() else {
                    return;
                };
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                if el.get_attribute("data-disabled").as_deref() == Some("true") {
                    if let Ok(st) = st_rc.try_borrow()
                        && let Some(&expected) = st.disclosure_open.get(&id)
                        && details.open() != expected
                    {
                        details.set_open(expected);
                    }
                    return;
                }
                let open = details.open();
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    if st.disclosure_open.get(&id).copied() == Some(open) {
                        return;
                    }
                    st.dispatch_controlled(
                        Input::DisclosureChanged {
                            id: NodeId::new(id),
                            open,
                        },
                        Some(ts),
                    )
                    .1
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Controlled TextInput & Searchable Select IME composition + `input` events.
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "compositionstart",
            false,
            move |ev: Event| {
                if let Ok(ce) = ev.dyn_into::<CompositionEvent>()
                    && let Some(el) = ce.target().and_then(|t| t.dyn_into::<DomElement>().ok())
                    && let Some(id) = el
                        .get_attribute("data-node-id")
                        .or_else(|| el.get_attribute("data-select-filter"))
                    && let Some(st_rc) = weak_state.upgrade()
                    && let Ok(mut st) = st_rc.try_borrow_mut()
                {
                    st.composing_id = Some(id);
                    st.last_composition_commit = None;
                }
            },
        )?);
    }

    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "compositioncancel",
            false,
            move |_ev: Event| {
                if let Some(st_rc) = weak_state.upgrade()
                    && let Ok(mut st) = st_rc.try_borrow_mut()
                {
                    st.composing_id = None;
                }
            },
        )?);
    }

    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "compositionend",
            false,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(el) = event_element(&ev) else {
                    return;
                };
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    st.composing_id = None;
                    if let Some(sel_id) = el.get_attribute("data-select-filter")
                        && let Ok(inp) = el.clone().dyn_into::<HtmlInputElement>()
                    {
                        st.dispatch_controlled(
                            Input::SelectFilterChanged {
                                id: NodeId::new(sel_id),
                                filter: inp.value(),
                            },
                            Some(ts),
                        )
                        .1
                    } else if let Some((id, value, sel)) = read_text_input_state(&el) {
                        st.last_composition_commit = Some((id.clone(), value.clone(), sel));
                        st.dispatch_controlled(
                            Input::TextChanged {
                                id: NodeId::new(id),
                                value,
                                selection: sel,
                            },
                            Some(ts),
                        )
                        .1
                    } else {
                        Vec::new()
                    }
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "input",
            false,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(el) = event_element(&ev) else {
                    return;
                };
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    if st.composing_id.is_some() {
                        return;
                    }
                    if let Some(sel_id) = el.get_attribute("data-select-filter")
                        && let Ok(inp) = el.clone().dyn_into::<HtmlInputElement>()
                    {
                        st.dispatch_controlled(
                            Input::SelectFilterChanged {
                                id: NodeId::new(sel_id),
                                filter: inp.value(),
                            },
                            Some(ts),
                        )
                        .1
                    } else if let Some((id, value, sel)) = read_text_input_state(&el) {
                        // Deduplicate Safari post-compositionend duplicate `input`.
                        if let Some((cid, cval, csel)) = st.last_composition_commit.take()
                            && cid == id
                            && cval == value
                            && csel == sel
                        {
                            return;
                        }
                        st.dispatch_controlled(
                            Input::TextChanged {
                                id: NodeId::new(id),
                                value,
                                selection: sel,
                            },
                            Some(ts),
                        )
                        .1
                    } else {
                        Vec::new()
                    }
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Native `<select>` & `<input type="checkbox">` `change` events.
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "change",
            false,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(el) = event_element(&ev) else {
                    return;
                };
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    if let Some(sid) = el.get_attribute("data-select")
                        && let Ok(sel) = el.clone().dyn_into::<HtmlSelectElement>()
                    {
                        let values = read_select_values(&sel);
                        st.dispatch_controlled(
                            Input::SelectChanged {
                                id: NodeId::new(sid),
                                values,
                            },
                            Some(ts),
                        )
                        .1
                    } else if let Some(tid) = el.get_attribute("data-toggle")
                        && let Ok(inp) = el.dyn_into::<HtmlInputElement>()
                    {
                        st.dispatch_controlled(
                            Input::ToggleChanged {
                                id: NodeId::new(tid),
                                checked: inp.checked(),
                            },
                            Some(ts),
                        )
                        .1
                    } else {
                        Vec::new()
                    }
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Focus / Blur tracking.
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "focusin",
            false,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(el) = event_element(&ev) else {
                    return;
                };
                let Ok(Some(ctrl)) = el.closest("[data-node-id]") else {
                    return;
                };
                let Some(id) = ctrl.get_attribute("data-node-id") else {
                    return;
                };
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    if st.last_focused_id.as_deref() == Some(id.as_str()) {
                        return;
                    }
                    st.last_focused_id = Some(id.clone());
                    st.dispatch(Input::Focus(NodeId::new(id)), Some(ts)).1
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "focusout",
            false,
            move |ev: Event| {
                let ts = ev.time_stamp();
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    if let Some(el) = event_element(&ev)
                        && let Some(id) = el
                            .get_attribute("data-node-id")
                            .or_else(|| el.get_attribute("data-select-filter"))
                        && st.composing_id.as_deref() == Some(id.as_str())
                    {
                        st.composing_id = None;
                    }
                    if let Some(prev_id) = st.last_focused_id.take() {
                        st.dispatch(Input::Blur(NodeId::new(prev_id)), Some(ts)).1
                    } else {
                        Vec::new()
                    }
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Drag & drop with real async `Blob::array_buffer()` reading (16 MiB cap).
    listeners.push(attach_listener(
        &root_target,
        "dragover",
        false,
        |ev: Event| {
            if let Some(el) = event_element(&ev)
                && let Ok(Some(dt)) = el.closest("[data-drop-target]")
            {
                ev.prevent_default();
                let _ = dt.set_attribute("data-drag-over", "true");
            }
        },
    )?);

    listeners.push(attach_listener(
        &root_target,
        "dragleave",
        false,
        |ev: Event| {
            if let Some(el) = event_element(&ev)
                && let Ok(Some(dt)) = el.closest("[data-drop-target]")
            {
                let still_inside = ev
                    .dyn_into::<MouseEvent>()
                    .ok()
                    .and_then(|me| me.related_target())
                    .and_then(|rt| rt.dyn_into::<DomNode>().ok())
                    .is_some_and(|node| dt.contains(Some(&node)));
                if !still_inside {
                    let _ = dt.remove_attribute("data-drag-over");
                }
            }
        },
    )?);

    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "drop",
            false,
            move |ev: Event| {
                let Ok(de) = ev.dyn_into::<DragEvent>() else {
                    return;
                };
                let target_el = de
                    .target()
                    .and_then(|t| t.dyn_into::<DomElement>().ok())
                    .and_then(|el| el.closest("[data-drop-target]").ok().flatten());
                let Some(drop_el) = target_el else {
                    return;
                };
                de.prevent_default();
                let _ = drop_el.remove_attribute("data-drag-over");
                let Some(target_id) = drop_el.get_attribute("data-drop-target") else {
                    return;
                };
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
                    let weak_inner = weak_state.clone();
                    spawn_local(async move {
                        let mut items = Vec::with_capacity(dropped_files.len());
                        for file in dropped_files {
                            let name = file.name();
                            let size = file.size();
                            if !size.is_finite() || size > MAX_DROP_FILE_BYTES as f64 {
                                let size_bytes = if size.is_finite() && size >= 0.0 {
                                    size as u64
                                } else {
                                    u64::MAX
                                };
                                items.push(DroppedItem::FileTooLarge { name, size_bytes });
                                continue;
                            }
                            if let Ok(buf) = JsFuture::from(file.array_buffer()).await {
                                let bytes = Uint8Array::new(&buf).to_vec();
                                if bytes.len() <= MAX_DROP_FILE_BYTES {
                                    items.push(DroppedItem::File { name, bytes });
                                } else {
                                    items.push(DroppedItem::FileTooLarge {
                                        name,
                                        size_bytes: bytes.len() as u64,
                                    });
                                }
                            }
                        }
                        let Some(st_rc) = weak_inner.upgrade() else {
                            return;
                        };
                        let actions = {
                            let Ok(mut st) = st_rc.try_borrow_mut() else {
                                return;
                            };
                            if items.is_empty() {
                                return;
                            }
                            st.dispatch(
                                Input::Drop {
                                    target: NodeId::new(target_id),
                                    items,
                                },
                                None,
                            )
                            .1
                        };
                        run_post_patch(&st_rc, actions);
                    });
                    return;
                }
                if let Ok(text) = dt.get_data("text/plain")
                    && !text.is_empty()
                    && let Some(st_rc) = weak_state.upgrade()
                {
                    let ts = de.time_stamp();
                    let actions = {
                        let Ok(mut st) = st_rc.try_borrow_mut() else {
                            return;
                        };
                        st.dispatch(
                            Input::Drop {
                                target: NodeId::new(target_id),
                                items: vec![DroppedItem::Text(text)],
                            },
                            Some(ts),
                        )
                        .1
                    };
                    run_post_patch(&st_rc, actions);
                }
            },
        )?);
    }

    // Pointer drag (Split resize + FlowCanvas pan & port wiring) with rAF coalescing.
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "pointerdown",
            false,
            move |ev: Event| {
                let Ok(pe) = ev.dyn_into::<PointerEvent>() else {
                    return;
                };
                if pe.pointer_type() == "mouse" && pe.button() != 0 {
                    return;
                }
                let Some(target) = event_element(&pe) else {
                    return;
                };
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let Ok(mut st) = st_rc.try_borrow_mut() else {
                    return;
                };
                let x = pe.client_x() as f32;
                let y = pe.client_y() as f32;
                if let Ok(Some(handle)) = target.closest("[data-split-handle]")
                    && let Some(sid) = handle.get_attribute("data-split-handle")
                {
                    let vertical = handle.get_attribute("data-split-axis").as_deref() == Some("v");
                    let _ = handle.set_pointer_capture(pe.pointer_id());
                    st.active_drag = Some(ActiveDrag {
                        pointer_id: pe.pointer_id(),
                        kind: DragKind::Split { id: sid, vertical },
                    });
                    return;
                }
                if let Ok(Some(port)) = target.closest("[data-canvas-port]")
                    && let Some(from_node) = port.get_attribute("data-canvas-port")
                    && let Ok(Some(wrap)) = port.closest("[data-canvas]")
                    && let Some(cid) = wrap.get_attribute("data-node-id")
                {
                    let _ = wrap.set_pointer_capture(pe.pointer_id());
                    let rect = wrap.get_bounding_client_rect();
                    let (pan_x, pan_y, zoom) = st
                        .ui
                        .canvas_transforms
                        .get(&cid)
                        .copied()
                        .unwrap_or((0.0, 0.0, 1.0));
                    let z = zoom.max(0.1);
                    let gx = (x - rect.left() as f32 - pan_x) / z;
                    let gy = (y - rect.top() as f32 - pan_y) / z;
                    st.ui
                        .canvas_rubber_band
                        .insert(cid.clone(), (gx, gy, gx, gy));
                    st.active_drag = Some(ActiveDrag {
                        pointer_id: pe.pointer_id(),
                        kind: DragKind::CanvasPort {
                            id: cid,
                            from_node,
                            start_x: gx,
                            start_y: gy,
                        },
                    });
                    st.dirty_render = true;
                    st.schedule_raf();
                    return;
                }
                let on_canvas_child = target
                    .closest("[data-canvas-controls],[data-canvas-node],[data-canvas-edge]")
                    .ok()
                    .flatten()
                    .is_some();
                if !on_canvas_child
                    && let Ok(Some(wrap)) = target.closest("[data-canvas]")
                    && let Some(cid) = wrap.get_attribute("data-node-id")
                {
                    let _ = wrap.set_pointer_capture(pe.pointer_id());
                    st.active_drag = Some(ActiveDrag {
                        pointer_id: pe.pointer_id(),
                        kind: DragKind::CanvasPan {
                            id: cid,
                            last_x: x,
                            last_y: y,
                        },
                    });
                }
            },
        )?);
    }

    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            "pointermove",
            false,
            move |ev: Event| {
                let Ok(pe) = ev.dyn_into::<PointerEvent>() else {
                    return;
                };
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let Ok(mut st) = st_rc.try_borrow_mut() else {
                    return;
                };
                let Some(mut drag) = st.active_drag.take() else {
                    return;
                };
                if drag.pointer_id != pe.pointer_id() {
                    st.active_drag = Some(drag);
                    return;
                }
                let x = pe.client_x() as f32;
                let y = pe.client_y() as f32;
                match &mut drag.kind {
                    DragKind::Split { id, vertical } => {
                        let sel = format!("[data-node-id='{}']", css_escape(id));
                        if let Ok(Some(el)) = st.root.query_selector(&sel) {
                            let rect = el.get_bounding_client_rect();
                            let ratio = if *vertical && rect.height() > 10.0 {
                                Some(
                                    (((f64::from(y) - rect.top()) / rect.height()) * 100.0)
                                        .clamp(15.0, 85.0)
                                        as u8,
                                )
                            } else if !*vertical && rect.width() > 10.0 {
                                Some(
                                    (((f64::from(x) - rect.left()) / rect.width()) * 100.0)
                                        .clamp(15.0, 85.0)
                                        as u8,
                                )
                            } else {
                                None
                            };
                            if let Some(r) = ratio {
                                st.ui.split_ratios.insert(id.clone(), r);
                                st.pending_split_emit = Some((id.clone(), r));
                                st.dirty_render = true;
                                st.schedule_raf();
                            }
                        }
                    }
                    DragKind::CanvasPan { id, last_x, last_y } => {
                        let dx = x - *last_x;
                        let dy = y - *last_y;
                        *last_x = x;
                        *last_y = y;
                        let entry = st
                            .ui
                            .canvas_transforms
                            .entry(id.clone())
                            .or_insert((0.0, 0.0, 1.0));
                        entry.0 += dx;
                        entry.1 += dy;
                        st.dirty_render = true;
                        st.schedule_raf();
                    }
                    DragKind::CanvasPort {
                        id,
                        start_x,
                        start_y,
                        ..
                    } => {
                        let sel = format!("[data-node-id='{}']", css_escape(id));
                        if let Ok(Some(el)) = st.root.query_selector(&sel) {
                            let rect = el.get_bounding_client_rect();
                            let (pan_x, pan_y, zoom) = st
                                .ui
                                .canvas_transforms
                                .get(id)
                                .copied()
                                .unwrap_or((0.0, 0.0, 1.0));
                            let z = zoom.max(0.1);
                            let gx = (x - rect.left() as f32 - pan_x) / z;
                            let gy = (y - rect.top() as f32 - pan_y) / z;
                            st.ui
                                .canvas_rubber_band
                                .insert(id.clone(), (*start_x, *start_y, gx, gy));
                            st.dirty_render = true;
                            st.schedule_raf();
                        }
                    }
                }
                st.active_drag = Some(drag);
            },
        )?);
    }

    for end_ev in ["pointerup", "pointercancel"] {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener(
            &root_target,
            end_ev,
            false,
            move |ev: Event| {
                let Ok(pe) = ev.dyn_into::<PointerEvent>() else {
                    return;
                };
                let ts = pe.time_stamp();
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let actions = {
                    let Ok(mut st) = st_rc.try_borrow_mut() else {
                        return;
                    };
                    let Some(drag) = st.active_drag.take() else {
                        return;
                    };
                    if drag.pointer_id != pe.pointer_id() {
                        st.active_drag = Some(drag);
                        return;
                    }
                    match drag.kind {
                        DragKind::CanvasPort { id, from_node, .. } => {
                            st.ui.canvas_rubber_band.remove(&id);
                            let target_node = st
                                .document
                                .element_from_point(pe.client_x() as f32, pe.client_y() as f32)
                                .and_then(|el| el.closest("[data-canvas-node]").ok().flatten())
                                .and_then(|el| el.get_attribute("data-canvas-node"));
                            if let Some(to_node) = target_node
                                && to_node != from_node
                            {
                                st.dispatch(
                                    Input::Flow(
                                        NodeId::new(id),
                                        FlowEvent::Connect {
                                            from: from_node,
                                            to: to_node,
                                        },
                                    ),
                                    Some(ts),
                                )
                                .1
                            } else {
                                st.dirty_render = true;
                                st.schedule_raf();
                                Vec::new()
                            }
                        }
                        DragKind::Split { id, .. } => {
                            st.pending_split_emit = None;
                            if let Some(&ratio) = st.ui.split_ratios.get(&id) {
                                st.dispatch(
                                    Input::SplitResized {
                                        id: NodeId::new(id),
                                        ratio_percent: ratio,
                                    },
                                    Some(ts),
                                )
                                .1
                            } else {
                                Vec::new()
                            }
                        }
                        DragKind::CanvasPan { .. } => Vec::new(),
                    }
                };
                run_post_patch(&st_rc, actions);
            },
        )?);
    }

    // Non-passive `wheel` zoom on FlowCanvas (coalesced via rAF).
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener_opts(
            &root_target,
            "wheel",
            false,
            Some(false),
            move |ev: Event| {
                let Ok(we) = ev.dyn_into::<WheelEvent>() else {
                    return;
                };
                let Some(target) = event_element(&we) else {
                    return;
                };
                let Ok(Some(wrap)) = target.closest("[data-canvas]") else {
                    return;
                };
                let Some(cid) = wrap.get_attribute("data-node-id") else {
                    return;
                };
                we.prevent_default();
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let Ok(mut st) = st_rc.try_borrow_mut() else {
                    return;
                };
                let rect = wrap.get_bounding_client_rect();
                let mx = we.client_x() as f32 - rect.left() as f32;
                let my = we.client_y() as f32 - rect.top() as f32;
                let factor = if we.delta_y() < 0.0 { 1.1_f32 } else { 0.9_f32 };
                let entry = st
                    .ui
                    .canvas_transforms
                    .entry(cid)
                    .or_insert((0.0, 0.0, 1.0));
                let old_z = entry.2.max(0.1);
                let new_z = (old_z * factor).clamp(0.25, 4.0);
                entry.0 = mx - (mx - entry.0) * (new_z / old_z);
                entry.1 = my - (my - entry.1) * (new_z / old_z);
                entry.2 = new_z;
                st.dirty_render = true;
                st.schedule_raf();
            },
        )?);
    }

    // Passive capture `scroll` listener for virtualized containers (coalesced via rAF).
    {
        let weak_state = Rc::downgrade(&state);
        listeners.push(attach_listener_opts(
            &root_target,
            "scroll",
            true,
            Some(true),
            move |ev: Event| {
                let Some(el) = event_element(&ev) else {
                    return;
                };
                let Some(st_rc) = weak_state.upgrade() else {
                    return;
                };
                let Ok(mut st) = st_rc.try_borrow_mut() else {
                    return;
                };
                if !st
                    .pending_scroll_targets
                    .iter()
                    .any(|e| e.is_same_node(Some(el.as_ref())))
                {
                    st.pending_scroll_targets.push(el);
                }
                st.schedule_raf();
            },
        )?);
    }

    // Optional periodic timer for `App::tick_interval()`.
    let (tick_interval_id, tick_cb) = if let Some(interval) = tick_interval {
        let ms = interval.as_millis().clamp(16, i32::MAX as u128) as i32;
        let weak_state = Rc::downgrade(&state);
        let cb = Closure::<dyn FnMut()>::new(move || {
            let Some(st_rc) = weak_state.upgrade() else {
                return;
            };
            let actions = {
                let Ok(mut st) = st_rc.try_borrow_mut() else {
                    return;
                };
                let tick = st.current_tick();
                st.dispatch(Input::Tick(tick), None).1
            };
            run_post_patch(&st_rc, actions);
        });
        let func: &Function = cb.as_ref().unchecked_ref();
        let id = window
            .set_interval_with_callback_and_timeout_and_arguments_0(func, ms)
            .ok();
        (id, Some(cb))
    } else {
        (None, None)
    };

    Ok(Mounted {
        mount_id,
        window,
        _state: state,
        _listeners: listeners,
        resize_observer,
        _resize_cb: resize_cb,
        raf_id,
        raf_closure,
        tick_interval_id,
        _tick_cb: tick_cb,
        copy_timer_id,
        _copy_cb: copy_cb,
        _frame_getter: frame_getter,
    })
}

/// Convenience helper locating `selector` (falling back to `document.body`) and
/// calling [`mount`].
pub fn mount_selector<A, H>(selector: &str, app: A, handler: H) -> Result<Mounted, String>
where
    A: App + 'static,
    H: EffectHandler<A> + 'static,
{
    let window = web_sys::window().ok_or_else(|| "missing browser Window".to_string())?;
    let document = window
        .document()
        .ok_or_else(|| "missing browser Document".to_string())?;
    let el = document
        .query_selector(selector)
        .ok()
        .flatten()
        .or_else(|| document.body().map(Into::into))
        .ok_or_else(|| format!("mount selector `{selector}` not found"))?;
    mount(Root::new(el), app, handler)
}

// ---------------------------------------------------------------------------
// Event Dispatch Helpers
// ---------------------------------------------------------------------------

fn handle_keydown<A: App + 'static, H: EffectHandler<A> + 'static>(
    st_rc: &Rc<RefCell<HostState<A, H>>>,
    ke: &KeyboardEvent,
    target: Option<&DomElement>,
    ts: f64,
) -> (bool, Vec<PostPatchAction>) {
    // Guard against Safari IME composition keystrokes (`Escape`/`Enter`) while composing.
    if let Ok(st) = st_rc.try_borrow()
        && st.composing_id.is_some()
    {
        return (false, Vec::new());
    }

    let key = ke.key();
    let in_text_input = target.is_some_and(|el| {
        let tag = el.tag_name();
        tag.eq_ignore_ascii_case("INPUT")
            || tag.eq_ignore_ascii_case("TEXTAREA")
            || el.has_attribute("contenteditable")
    });

    // Shift+F10 or ContextMenu key -> Input::SecondaryAction
    if (key == "F10" && ke.shift_key()) || key == "ContextMenu" {
        let target_id = target.and_then(|el| {
            el.closest("[data-node-id]")
                .ok()
                .flatten()
                .and_then(|n| n.get_attribute("data-node-id"))
        });
        if let Some(id) = target_id
            && let Ok(mut st) = st_rc.try_borrow_mut()
        {
            return st.dispatch(Input::SecondaryAction(NodeId::new(id)), Some(ts));
        }
    }

    // Keyboard resize on Split handle (`role="separator"`).
    if let Some(el) = target
        && let Some(sid) = el.get_attribute("data-split-handle")
    {
        let vertical = el.get_attribute("data-split-axis").as_deref() == Some("v");
        let delta: Option<i16> = match (vertical, key.as_str()) {
            (false, "ArrowLeft") | (true, "ArrowUp") => Some(-5),
            (false, "ArrowRight") | (true, "ArrowDown") => Some(5),
            (_, "Home") => Some(-100),
            (_, "End") => Some(100),
            _ => None,
        };
        if let Some(d) = delta
            && let Ok(mut st) = st_rc.try_borrow_mut()
        {
            let cur = st
                .ui
                .split_ratios
                .get(&sid)
                .copied()
                .or_else(|| {
                    el.get_attribute("aria-valuenow")
                        .and_then(|s| s.parse::<u8>().ok())
                })
                .unwrap_or(50);
            let next = (i16::from(cur) + d).clamp(15, 85) as u8;
            st.ui.split_ratios.insert(sid.clone(), next);
            return st.dispatch(
                Input::SplitResized {
                    id: NodeId::new(sid),
                    ratio_percent: next,
                },
                Some(ts),
            );
        }
    }

    // Enter/Space activation for non-`<button>` ARIA interactive widgets (Card, List, Tree).
    if !in_text_input
        && matches!(key.as_str(), "Enter" | " ")
        && let Some(el) = target
        && !el.tag_name().eq_ignore_ascii_case("BUTTON")
        && !el.tag_name().eq_ignore_ascii_case("A")
        && matches!(
            el.get_attribute("role").as_deref(),
            Some("button" | "option" | "treeitem")
        )
        && el.get_attribute("aria-disabled").as_deref() != Some("true")
        && let Some(act_id) = el.get_attribute("data-activate")
        && let Ok(mut st) = st_rc.try_borrow_mut()
    {
        let (_, actions) = st.dispatch(Input::Activate(NodeId::new(act_id)), Some(ts));
        return (true, actions);
    }

    // WAI-ARIA roving tabindex navigation (Tabs, Radiogroup, Inline multi-select, List, Tree, Menu).
    if !in_text_input
        && let Some(el) = target
        && let Some(next_el) = roving_tabindex_target(el, &key)
    {
        return (true, vec![PostPatchAction::FocusElement(next_el)]);
    }

    // Escape dismisses the topmost dismissible Layer (LIFO).
    if key == "Escape"
        && let Ok(mut st) = st_rc.try_borrow_mut()
        && let Some(lid) = topmost_dismissible_layer(&st.root)
    {
        return st.dispatch(Input::LayerDismissed(NodeId::new(lid)), Some(ts));
    }

    // Do not hijack native text editing keys inside focused text inputs.
    if in_text_input && !ke.meta_key() && !ke.ctrl_key() && !ke.alt_key() {
        return (false, Vec::new());
    }
    if in_text_input
        && (ke.meta_key() || ke.ctrl_key())
        && matches!(
            key.to_ascii_lowercase().as_str(),
            "a" | "c" | "v" | "x" | "z" | "y" | "arrowleft" | "arrowright" | "backspace" | "delete"
        )
    {
        return (false, Vec::new());
    }

    let Ok(mut st) = st_rc.try_borrow_mut() else {
        return (false, Vec::new());
    };
    let Some(shortcut) = decode_keyboard_event(ke, st.is_apple) else {
        return (false, Vec::new());
    };
    st.dispatch(Input::Key(shortcut), Some(ts))
}

fn handle_click<A: App + 'static, H: EffectHandler<A> + 'static>(
    st_rc: &Rc<RefCell<HostState<A, H>>>,
    ev: &Event,
    target: &DomElement,
    ts: f64,
) -> Vec<PostPatchAction> {
    // Intercept skip-to-content link so it focuses `#surco-main` without mutating hash routing.
    if target.closest(".s-skip-link").ok().flatten().is_some() {
        ev.prevent_default();
        if let Ok(st) = st_rc.try_borrow()
            && let Some(main) = st.document.get_element_by_id("surco-main")
            && let Ok(html) = main.dyn_into::<HtmlElement>()
        {
            return vec![PostPatchAction::FocusElement(html)];
        }
        return Vec::new();
    }

    // Block mouse/keyboard toggles on disabled `<details data-disabled="true">`.
    if let Ok(Some(_)) = target.closest("summary")
        && let Ok(Some(det)) = target.closest("details[data-disabled='true']")
    {
        let _ = det;
        ev.prevent_default();
        return Vec::new();
    }

    // Backdrop click on `<dialog>` (pointer click with detail > 0 outside the dialog rect).
    if target.tag_name().eq_ignore_ascii_case("DIALOG")
        && let Some(lid) = target.get_attribute("data-layer-id")
        && target.get_attribute("data-dismissible").as_deref() == Some("true")
        && let Ok(me) = ev.clone().dyn_into::<MouseEvent>()
        && me.detail() > 0
    {
        let rect = target.get_bounding_client_rect();
        let x = f64::from(me.client_x());
        let y = f64::from(me.client_y());
        let outside = x < rect.left() || x > rect.right() || y < rect.top() || y > rect.bottom();
        if outside && let Ok(mut st) = st_rc.try_borrow_mut() {
            return st
                .dispatch(Input::LayerDismissed(NodeId::new(lid)), Some(ts))
                .1;
        }
    }

    let Ok(mut st) = st_rc.try_borrow_mut() else {
        return Vec::new();
    };

    if let Ok(Some(btn)) = target.closest("[data-dismiss-layer]")
        && let Some(lid) = btn.get_attribute("data-dismiss-layer")
    {
        return st
            .dispatch(Input::LayerDismissed(NodeId::new(lid)), Some(ts))
            .1;
    }

    if let Ok(Some(btn)) = target.closest("[data-dismiss-notice]")
        && let Some(nid) = btn.get_attribute("data-dismiss-notice")
    {
        return st
            .dispatch(Input::NoticeDismissed(NodeId::new(nid)), Some(ts))
            .1;
    }

    if let Ok(Some(btn)) = target.closest("[data-dismiss-callout]")
        && let Some(cid) = btn.get_attribute("data-dismiss-callout")
    {
        return st.dispatch(Input::Activate(NodeId::new(cid)), Some(ts)).1;
    }

    if let Ok(Some(btn)) = target.closest("[data-clear-input]")
        && let Some(id) = btn.get_attribute("data-clear-input")
    {
        return st
            .dispatch(
                Input::TextChanged {
                    id: NodeId::new(id),
                    value: String::new(),
                    selection: TextSelection::collapsed(0),
                },
                Some(ts),
            )
            .1;
    }

    if let Ok(Some(copy_btn)) = target.closest("[data-copy]")
        && let Some(text) = copy_btn.get_attribute("data-copy")
    {
        copy_to_clipboard(&st.window, &text);
        if let Some(cid) = copy_btn.get_attribute("data-copy-id") {
            st.set_copied_transient(cid, Rc::downgrade(st_rc));
        }
        if let Some(act_id) = copy_btn.get_attribute("data-activate") {
            return st
                .dispatch(Input::Activate(NodeId::new(act_id)), Some(ts))
                .1;
        }
        return Vec::new();
    }

    if let Ok(Some(sort_btn)) = target.closest("[data-sort-table]")
        && let Some(tid) = sort_btn.get_attribute("data-sort-table")
        && let Some(col) = sort_btn.get_attribute("data-sort-col")
    {
        let dir = match sort_btn.get_attribute("data-sort-dir").as_deref() {
            Some("desc") => SortDirection::Descending,
            _ => SortDirection::Ascending,
        };
        return st
            .dispatch(
                Input::SortChanged {
                    id: NodeId::new(tid),
                    column: col,
                    direction: dir,
                },
                Some(ts),
            )
            .1;
    }

    if let Ok(Some(opt_el)) = target.closest("[data-select-option]")
        && !opt_el.has_attribute("disabled")
        && let Some(sid) = opt_el.get_attribute("data-select-option")
        && let Some(val) = opt_el.get_attribute("data-value")
    {
        let multiple = opt_el.get_attribute("data-multiple").as_deref() == Some("true");
        let values = if multiple {
            // Toggle against authoritative model selection so filtered-out options
            // in Searchable multi-select are preserved cleanly.
            let mut next = st.select_values.get(&sid).cloned().unwrap_or_default();
            if let Some(pos) = next.iter().position(|v| v == &val) {
                next.remove(pos);
            } else {
                next.push(val);
            }
            next
        } else {
            vec![val]
        };
        return st
            .dispatch(
                Input::SelectChanged {
                    id: NodeId::new(sid),
                    values,
                },
                Some(ts),
            )
            .1;
    }

    if let Ok(Some(cbtn)) = target.closest("[data-canvas-action]")
        && let Some(act) = cbtn.get_attribute("data-canvas-action")
        && let Some(cid) = cbtn.get_attribute("data-canvas-target")
    {
        match act.as_str() {
            "zoom-in" => {
                let entry = st
                    .ui
                    .canvas_transforms
                    .entry(cid)
                    .or_insert((0.0, 0.0, 1.0));
                entry.2 = (entry.2 * 1.2).clamp(0.25, 4.0);
                st.dirty_render = true;
                st.schedule_raf();
                return Vec::new();
            }
            "zoom-out" => {
                let entry = st
                    .ui
                    .canvas_transforms
                    .entry(cid)
                    .or_insert((0.0, 0.0, 1.0));
                entry.2 = (entry.2 / 1.2).clamp(0.25, 4.0);
                st.dirty_render = true;
                st.schedule_raf();
                return Vec::new();
            }
            "zoom-reset" => {
                st.ui.canvas_transforms.insert(cid, (0.0, 0.0, 1.0));
                st.dirty_render = true;
                st.schedule_raf();
                return Vec::new();
            }
            "auto-layout" => {
                return st
                    .dispatch(
                        Input::Flow(NodeId::new(cid), FlowEvent::AutoLayout),
                        Some(ts),
                    )
                    .1;
            }
            _ => return Vec::new(),
        }
    }

    if let Ok(Some(node_el)) = target.closest("[data-canvas-node]")
        && let Some(nid) = node_el.get_attribute("data-canvas-node")
        && let Ok(Some(wrap)) = node_el.closest("[data-canvas]")
        && let Some(cid) = wrap.get_attribute("data-node-id")
    {
        return st
            .dispatch(
                Input::Flow(
                    NodeId::new(cid),
                    FlowEvent::Select(vec![FlowChosen::Node(nid)]),
                ),
                Some(ts),
            )
            .1;
    }

    if let Ok(Some(edge_el)) = target.closest("[data-canvas-edge]")
        && let Some(eid) = edge_el.get_attribute("data-canvas-edge")
        && let Ok(Some(wrap)) = edge_el.closest("[data-canvas]")
        && let Some(cid) = wrap.get_attribute("data-node-id")
    {
        return st
            .dispatch(
                Input::Flow(
                    NodeId::new(cid),
                    FlowEvent::Select(vec![FlowChosen::Edge(eid)]),
                ),
                Some(ts),
            )
            .1;
    }

    if let Ok(Some(act)) = target.closest("[data-activate]")
        && !act.has_attribute("disabled")
        && act.get_attribute("aria-disabled").as_deref() != Some("true")
        && let Some(id) = act.get_attribute("data-activate")
    {
        return st.dispatch(Input::Activate(NodeId::new(id)), Some(ts)).1;
    }

    Vec::new()
}

fn topmost_dismissible_layer(root: &DomElement) -> Option<String> {
    let nodes = root.query_selector_all("[data-layer-id]").ok()?;
    let len = nodes.length();
    for i in (0..len).rev() {
        if let Some(n) = nodes.item(i)
            && let Ok(el) = n.dyn_into::<DomElement>()
        {
            if el.get_attribute("data-dismissible").as_deref() == Some("true") {
                return el.get_attribute("data-layer-id");
            }
            if el.get_attribute("data-layer-kind").as_deref() != Some("anchored") {
                return None;
            }
        }
    }
    None
}

fn roving_tabindex_target(el: &DomElement, key: &str) -> Option<HtmlElement> {
    let role = el.get_attribute("role");
    let (container_sel, item_sel, horizontal) = match role.as_deref() {
        Some("tab") => ("[role='tablist']", "[role='tab']:not([disabled])", true),
        Some("radio") => (
            "[role='radiogroup']",
            "[role='radio']:not([disabled])",
            true,
        ),
        Some("checkbox") if el.has_attribute("data-select-option") => (
            "[data-select-inline]",
            "[role='checkbox']:not([disabled])",
            true,
        ),
        Some("option") => (
            "[role='listbox']",
            "[role='option']:not([disabled]):not([aria-disabled='true'])",
            false,
        ),
        Some("treeitem") => ("[role='tree']", "[role='treeitem']", false),
        Some("menuitem" | "menuitemcheckbox") => (
            "[role='menu']",
            "[role='menuitem']:not([disabled]),[role='menuitemcheckbox']:not([disabled])",
            false,
        ),
        _ => return None,
    };

    let delta: Option<isize> = match (horizontal, key) {
        (true, "ArrowRight") | (false, "ArrowDown") => Some(1),
        (true, "ArrowLeft") | (false, "ArrowUp") => Some(-1),
        (_, "Home") => Some(isize::MIN),
        (_, "End") => Some(isize::MAX),
        _ => None,
    };
    let step = delta?;
    let container = el.closest(container_sel).ok().flatten()?;
    let list = container.query_selector_all(item_sel).ok()?;
    let len = list.length() as usize;
    if len <= 1 {
        return None;
    }
    let mut items = Vec::with_capacity(len);
    let mut cur_idx = None;
    for i in 0..len {
        if let Some(n) = list.item(i as u32)
            && let Ok(h) = n.dyn_into::<HtmlElement>()
        {
            if h.is_same_node(Some(el.as_ref())) {
                cur_idx = Some(items.len());
            }
            items.push(h);
        }
    }
    let cur = cur_idx?;
    let next_idx = if step == isize::MIN {
        0
    } else if step == isize::MAX {
        items.len() - 1
    } else if step > 0 {
        (cur + 1) % items.len()
    } else {
        (cur + items.len() - 1) % items.len()
    };
    let _ = items[cur].set_attribute("tabindex", "-1");
    let _ = items[next_idx].set_attribute("tabindex", "0");
    Some(items[next_idx].clone())
}

// ---------------------------------------------------------------------------
// Post-Patch Imperative DOM Actions (Executed Strictly Outside RefCell Borrow)
// ---------------------------------------------------------------------------

fn execute_post_patch_actions(
    document: &Document,
    root: &DomElement,
    window: &Window,
    actions: Vec<PostPatchAction>,
) {
    for action in actions {
        match action {
            PostPatchAction::OpenModal(lid) => {
                let sel = format!("[data-layer-id='{}']", css_escape(&lid));
                if let Ok(Some(el)) = root.query_selector(&sel)
                    && let Ok(dlg) = el.dyn_into::<HtmlDialogElement>()
                    && !dlg.open()
                {
                    let _ = dlg.show_modal();
                }
            }
            PostPatchAction::CloseModal(lid) => {
                let sel = format!("[data-layer-id='{}']", css_escape(&lid));
                if let Ok(Some(el)) = root.query_selector(&sel)
                    && let Ok(dlg) = el.dyn_into::<HtmlDialogElement>()
                    && dlg.open()
                {
                    dlg.close();
                }
            }
            PostPatchAction::PromoteNoticesPopover { force_retop } => {
                if let Ok(Some(el)) = root.query_selector(".s-notices") {
                    let already_open = el.matches(":popover-open").unwrap_or(false);
                    if already_open && !force_retop {
                        continue;
                    }
                    if already_open
                        && force_retop
                        && let Ok(hide_fn) =
                            Reflect::get(el.as_ref(), &JsValue::from_str("hidePopover"))
                        && let Ok(f) = hide_fn.dyn_into::<Function>()
                    {
                        let _ = f.call0(el.as_ref());
                    }
                    if let Ok(show_fn) =
                        Reflect::get(el.as_ref(), &JsValue::from_str("showPopover"))
                        && let Ok(f) = show_fn.dyn_into::<Function>()
                    {
                        let _ = f.call0(el.as_ref());
                    }
                }
            }
            PostPatchAction::PositionAnchored {
                layer_id,
                anchor_id,
                focus,
            } => {
                let sel = format!("[data-layer-id='{}']", css_escape(&layer_id));
                let Ok(Some(pop)) = root.query_selector(&sel) else {
                    continue;
                };
                let Ok(pop_html) = pop.dyn_into::<HtmlElement>() else {
                    continue;
                };
                let style = pop_html.style();
                let _ = style.set_property("left", "0px");
                let _ = style.set_property("top", "0px");
                let anchor_sel = format!("[data-node-id='{}']", css_escape(&anchor_id));
                let anchor_rect = root.query_selector(&anchor_sel).ok().flatten().map(|el| {
                    let r = el.get_bounding_client_rect();
                    (r.left(), r.top(), r.right(), r.bottom())
                });
                let pop_rect = pop_html.get_bounding_client_rect();
                let vw = window
                    .inner_width()
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1024.0);
                let vh = window
                    .inner_height()
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(768.0);
                let (left, top) = clamp_anchored_position(
                    anchor_rect,
                    pop_rect.width(),
                    pop_rect.height(),
                    vw,
                    vh,
                );
                let _ = style.set_property("left", &format!("{left:.0}px"));
                let _ = style.set_property("top", &format!("{top:.0}px"));
                if focus {
                    // If anchored wraps a Menu/Listbox, focus its first focusable item.
                    let inner_item = pop_html
                        .query_selector(
                            "[role='menuitem'][tabindex='0'],[role='menuitemcheckbox'][tabindex='0'],[role='option'][tabindex='0']",
                        )
                        .ok()
                        .flatten()
                        .and_then(|el| el.dyn_into::<HtmlElement>().ok());
                    if let Some(item) = inner_item {
                        focus_no_scroll(&item);
                    } else if pop_html.has_attribute("tabindex") {
                        focus_no_scroll(&pop_html);
                    }
                }
            }
            PostPatchAction::FocusNode(id) => {
                focus_node_by_id(root, &id);
            }
            PostPatchAction::FocusElement(el) => {
                focus_no_scroll(&el);
            }
            PostPatchAction::RestoreFocus(maybe_id) => {
                let restored = maybe_id
                    .as_deref()
                    .is_some_and(|id| focus_node_by_id(root, id));
                if !restored
                    && let Some(main) = document.get_element_by_id("surco-main")
                    && let Ok(html) = main.dyn_into::<HtmlElement>()
                {
                    focus_no_scroll(&html);
                }
            }
            PostPatchAction::SyncScrollAnchor { id, anchor } => {
                let body_sel = format!("[data-scroll-body='{}']", css_escape(&id));
                let Ok(Some(scroller)) = root.query_selector(&body_sel) else {
                    continue;
                };
                match anchor {
                    ScrollAnchor::Start => scroller.set_scroll_top(0),
                    ScrollAnchor::End => scroller.set_scroll_top(scroller.scroll_height()),
                    ScrollAnchor::Item(target) => {
                        let tsel = format!("[data-node-id='{}']", css_escape(target.as_str()));
                        if let Ok(Some(el)) = scroller.query_selector(&tsel) {
                            el.scroll_into_view();
                        }
                    }
                    ScrollAnchor::Index(idx) => {
                        let y = (idx as f64 * 36.0).round() as i32;
                        scroller.set_scroll_top(y);
                    }
                }
            }
            PostPatchAction::ScrollToNode(id) => {
                let sel = format!("[data-node-id='{}']", css_escape(&id));
                if let Ok(Some(el)) = root.query_selector(&sel) {
                    el.scroll_into_view();
                }
            }
            PostPatchAction::SyncTextSelection { id, anchor, head } => {
                let sel = format!("[data-text-input='{}']", css_escape(&id));
                let Ok(Some(el)) = root.query_selector(&sel) else {
                    continue;
                };
                sync_dom_text_selection(&el, anchor, head);
            }
        }
    }
}

fn focus_node_by_id(root: &DomElement, id: &str) -> bool {
    let sel = format!("[data-node-id='{}']", css_escape(id));
    let Ok(Some(el)) = root.query_selector(&sel) else {
        return false;
    };
    if matches!(
        el.get_attribute("role").as_deref(),
        Some("radiogroup" | "group" | "listbox" | "menu" | "tree")
    ) && let Ok(Some(child)) = el.query_selector("[tabindex='0'],input,select,textarea,button")
        && let Ok(html) = child.dyn_into::<HtmlElement>()
    {
        focus_no_scroll(&html);
        return true;
    }
    if el.class_list().contains("s-select-searchable")
        && let Ok(Some(inp)) = el.query_selector("[data-select-filter]")
        && let Ok(html) = inp.dyn_into::<HtmlElement>()
    {
        focus_no_scroll(&html);
        return true;
    }
    if let Ok(html) = el.dyn_into::<HtmlElement>() {
        focus_no_scroll(&html);
        return true;
    }
    false
}

fn focus_no_scroll(el: &HtmlElement) {
    let opts = FocusOptions::new();
    opts.set_prevent_scroll(true);
    let _ = el.focus_with_options(&opts);
}

fn copy_to_clipboard(window: &Window, text: &str) {
    let nav = window.navigator();
    if Reflect::get(nav.as_ref(), &JsValue::from_str("clipboard"))
        .ok()
        .is_none_or(|v| v.is_undefined() || v.is_null())
    {
        return;
    }
    let promise: Promise = nav.clipboard().write_text(text);
    spawn_local(async move {
        let _ = JsFuture::from(promise).await;
    });
}

// ---------------------------------------------------------------------------
// Live Browser DOM Creation & Keyed Patcher
// ---------------------------------------------------------------------------

fn create_dom_node(doc: &Document, vnode: &VNode) -> Result<DomNode, JsValue> {
    match vnode {
        VNode::Text(text) => Ok(doc.create_text_node(text).into()),
        VNode::Element(el) => {
            let dom_el = if el.svg {
                doc.create_element_ns(Some(SVG_NS), el.tag)?
            } else {
                doc.create_element(el.tag)?
            };
            let is_password = el.tag == "input" && el.attr_value("type") == Some("password");
            for (k, v) in &el.attrs {
                apply_dom_attr(&dom_el, k, v, false, is_password);
            }
            for child in &el.children {
                let child_dom = create_dom_node(doc, child)?;
                dom_el.append_child(&child_dom)?;
            }
            sync_controlled_dom_props(&dom_el, el, false);
            Ok(dom_el.into())
        }
    }
}

fn patch_dom_node(
    doc: &Document,
    parent: &DomElement,
    existing: &DomNode,
    prev: &VNode,
    next: &VNode,
    focused_id: Option<&str>,
    composing_id: Option<&str>,
) -> Result<DomNode, JsValue> {
    match (prev, next) {
        (VNode::Text(a), VNode::Text(b)) => {
            if a != b {
                existing.set_text_content(Some(b));
            }
            Ok(existing.clone())
        }
        (VNode::Element(pe), VNode::Element(ne)) if pe.tag == ne.tag && pe.svg == ne.svg => {
            if let (Some(pm), Some(nm)) = (&pe.memo, &ne.memo)
                && pm == nm
            {
                return Ok(existing.clone());
            }
            let Ok(dom_el) = existing.clone().dyn_into::<DomElement>() else {
                let created = create_dom_node(doc, next)?;
                parent.replace_child(&created, existing)?;
                return Ok(created);
            };
            let is_composing = composing_id.is_some()
                && (ne.node_id.as_deref() == composing_id
                    || ne.attr_value("data-select-filter") == composing_id);
            let is_password = ne.tag == "input" && ne.attr_value("type") == Some("password");
            if pe.attrs != ne.attrs {
                patch_dom_attrs(&dom_el, &pe.attrs, &ne.attrs, is_composing, is_password);
            }
            // Unconditionally reconcile controlled DOM properties even when VDOM
            // attrs are unchanged (e.g. app rejected/clamped user input or click).
            sync_controlled_dom_props(&dom_el, ne, is_composing);
            if pe.tag == "textarea" {
                return Ok(existing.clone());
            }
            patch_dom_children(
                doc,
                &dom_el,
                &pe.children,
                &ne.children,
                focused_id,
                composing_id,
            )?;
            Ok(existing.clone())
        }
        _ => {
            let created = create_dom_node(doc, next)?;
            parent.replace_child(&created, existing)?;
            Ok(created)
        }
    }
}

fn sync_controlled_dom_props(dom_el: &DomElement, ne: &VElement, is_composing: bool) {
    match ne.tag {
        "input" => {
            if let Ok(inp) = dom_el.clone().dyn_into::<HtmlInputElement>() {
                if ne.attr_value("type") == Some("checkbox") {
                    let want_checked = ne.attr_value("checked").is_some();
                    if inp.checked() != want_checked {
                        inp.set_checked(want_checked);
                    }
                    let want_indet = ne.attr_value("data-indeterminate") == Some("true");
                    if inp.indeterminate() != want_indet {
                        inp.set_indeterminate(want_indet);
                    }
                } else {
                    if ne.attr_value("type") == Some("password") && dom_el.has_attribute("value") {
                        let _ = dom_el.remove_attribute("value");
                    }
                    if !is_composing {
                        let want_val = ne.attr_value("value").unwrap_or("");
                        if inp.value() != want_val {
                            inp.set_value(want_val);
                        }
                    }
                }
            }
        }
        "textarea" => {
            if !is_composing && let Ok(ta) = dom_el.clone().dyn_into::<HtmlTextAreaElement>() {
                let next_val = match ne.children.first() {
                    Some(VNode::Text(s)) => s.as_str(),
                    _ => "",
                };
                if ta.value() != next_val {
                    ta.set_value(next_val);
                }
            }
        }
        "option" => {
            let want_sel = ne.attr_value("selected").is_some();
            let cur_sel = Reflect::get(dom_el.as_ref(), &JsValue::from_str("selected"))
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if cur_sel != want_sel {
                let _ = Reflect::set(
                    dom_el.as_ref(),
                    &JsValue::from_str("selected"),
                    &JsValue::from_bool(want_sel),
                );
            }
        }
        "details" => {
            if let Ok(det) = dom_el.clone().dyn_into::<HtmlDetailsElement>() {
                let want_open = ne.attr_value("open").is_some();
                if det.open() != want_open {
                    det.set_open(want_open);
                }
            }
        }
        _ => {}
    }
}

fn patch_dom_attrs(
    el: &DomElement,
    prev: &[(String, String)],
    next: &[(String, String)],
    is_composing: bool,
    is_password: bool,
) {
    let next_map: HashMap<&str, &str> =
        next.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let prev_map: HashMap<&str, &str> =
        prev.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();

    for (k, _) in prev {
        if !next_map.contains_key(k.as_str()) {
            remove_dom_attr(el, k);
        }
    }
    for (k, v) in next {
        if prev_map.get(k.as_str()).copied() != Some(v.as_str()) {
            apply_dom_attr(el, k, v, is_composing, is_password);
        }
    }
}

fn apply_dom_attr(el: &DomElement, name: &str, value: &str, is_composing: bool, is_password: bool) {
    match name {
        "value" => {
            if is_composing {
                return;
            }
            if let Ok(inp) = el.clone().dyn_into::<HtmlInputElement>() {
                if inp.value() != value {
                    inp.set_value(value);
                }
                if is_password {
                    // Never reflect plaintext secrets into the HTML `value` attribute.
                    if el.has_attribute("value") {
                        let _ = el.remove_attribute("value");
                    }
                    return;
                }
            } else if let Ok(sel) = el.clone().dyn_into::<HtmlSelectElement>()
                && sel.value() != value
            {
                sel.set_value(value);
            }
            let _ = el.set_attribute(name, value);
        }
        "selected" if el.tag_name().eq_ignore_ascii_case("OPTION") => {
            let _ = Reflect::set(el.as_ref(), &JsValue::from_str("selected"), &JsValue::TRUE);
            let _ = el.set_attribute(name, value);
        }
        "checked" => {
            if let Ok(inp) = el.clone().dyn_into::<HtmlInputElement>() {
                inp.set_checked(true);
            }
            let _ = el.set_attribute(name, value);
        }
        "data-indeterminate" => {
            if let Ok(inp) = el.clone().dyn_into::<HtmlInputElement>() {
                inp.set_indeterminate(value == "true");
            }
            let _ = el.set_attribute(name, value);
        }
        "open" if el.tag_name().eq_ignore_ascii_case("DETAILS") => {
            if let Ok(det) = el.clone().dyn_into::<HtmlDetailsElement>() {
                det.set_open(true);
            }
            let _ = el.set_attribute(name, value);
        }
        _ => {
            let _ = el.set_attribute(name, value);
        }
    }
}

fn remove_dom_attr(el: &DomElement, name: &str) {
    match name {
        "checked" => {
            if let Ok(inp) = el.clone().dyn_into::<HtmlInputElement>() {
                inp.set_checked(false);
            }
        }
        "data-indeterminate" => {
            if let Ok(inp) = el.clone().dyn_into::<HtmlInputElement>() {
                inp.set_indeterminate(false);
            }
        }
        "selected" if el.tag_name().eq_ignore_ascii_case("OPTION") => {
            let _ = Reflect::set(el.as_ref(), &JsValue::from_str("selected"), &JsValue::FALSE);
        }
        "open" if el.tag_name().eq_ignore_ascii_case("DETAILS") => {
            if let Ok(det) = el.clone().dyn_into::<HtmlDetailsElement>() {
                det.set_open(false);
            }
        }
        _ => {}
    }
    let _ = el.remove_attribute(name);
}

fn patch_dom_children(
    doc: &Document,
    parent: &DomElement,
    prev: &[VNode],
    next: &[VNode],
    focused_id: Option<&str>,
    composing_id: Option<&str>,
) -> Result<(), JsValue> {
    let any_keyed = next.iter().any(|n| match n {
        VNode::Element(e) => e.reconciliation_key().is_some(),
        VNode::Text(_) => false,
    });
    if !any_keyed {
        let live_nodes: Vec<DomNode> = snapshot_child_nodes(parent);
        let common = prev.len().min(next.len()).min(live_nodes.len());
        for i in 0..common {
            let _ = patch_dom_node(
                doc,
                parent,
                &live_nodes[i],
                &prev[i],
                &next[i],
                focused_id,
                composing_id,
            )?;
        }
        for old in live_nodes.iter().skip(common) {
            let _ = parent.remove_child(old);
        }
        for item in &next[common..] {
            let created = create_dom_node(doc, item)?;
            parent.append_child(&created)?;
        }
        return Ok(());
    }

    let live_nodes = snapshot_child_nodes(parent);
    let mut keyed_old: HashMap<String, (DomNode, &VNode)> = HashMap::new();
    let mut unkeyed_old: VecDeque<(DomNode, &VNode)> = VecDeque::new();
    for (idx, p) in prev.iter().enumerate() {
        let Some(dom) = live_nodes.get(idx).cloned() else {
            break;
        };
        if let VNode::Element(pe) = p
            && let Some(k) = pe.reconciliation_key()
        {
            if let Some((dup_dom, _)) = keyed_old.insert(k.to_string(), (dom, p)) {
                let _ = parent.remove_child(&dup_dom);
            }
        } else {
            unkeyed_old.push_back((dom, p));
        }
    }
    for stray in live_nodes.iter().skip(prev.len()) {
        let _ = parent.remove_child(stray);
    }

    let mut desired: Vec<DomNode> = Vec::with_capacity(next.len());
    for target in next {
        let matched = match target {
            VNode::Element(e) => e.reconciliation_key().and_then(|k| keyed_old.remove(k)),
            VNode::Text(_) => None,
        };
        if let Some((dom, old_vn)) = matched {
            let live = patch_dom_node(doc, parent, &dom, old_vn, target, focused_id, composing_id)?;
            desired.push(live);
        } else if matches!(target, VNode::Element(e) if e.reconciliation_key().is_some()) {
            desired.push(create_dom_node(doc, target)?);
        } else if let Some((dom, old_vn)) = unkeyed_old.pop_front() {
            let live = patch_dom_node(doc, parent, &dom, old_vn, target, focused_id, composing_id)?;
            desired.push(live);
        } else {
            desired.push(create_dom_node(doc, target)?);
        }
    }

    // Remove unused old nodes.
    for (_, (dom, _)) in keyed_old {
        let _ = parent.remove_child(&dom);
    }
    for (dom, _) in unkeyed_old {
        let _ = parent.remove_child(&dom);
    }

    // Reorder siblings WITHOUT detaching an already-attached focused node (Safari-safe).
    // Both loops walk backward so every `ref_node` passed to `insert_before` is
    // guaranteed to already be a child of `parent` (or `None` to append).
    let focused_idx =
        focused_id.and_then(|fid| next.iter().position(|vn| vnode_contains_id(vn, fid)));
    if let Some(fi) = focused_idx
        && let Some(anchor_dom) = desired.get(fi)
        && anchor_dom.parent_node().is_some()
    {
        for idx in (0..fi).rev() {
            let cur = &desired[idx];
            let next_ref = &desired[idx + 1];
            let already_in_place = cur.parent_node().is_some()
                && cur
                    .next_sibling()
                    .as_ref()
                    .is_some_and(|ns| ns.is_same_node(Some(next_ref)));
            if !already_in_place {
                let _ = parent.insert_before(cur, Some(next_ref));
            }
        }
        for idx in ((fi + 1)..desired.len()).rev() {
            let cur = &desired[idx];
            let next_ref = desired.get(idx + 1);
            let already_in_place = cur.parent_node().is_some()
                && match (cur.next_sibling().as_ref(), next_ref) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.is_same_node(Some(b)),
                    _ => false,
                };
            if !already_in_place {
                let _ = parent.insert_before(cur, next_ref);
            }
        }
    } else {
        for idx in (0..desired.len()).rev() {
            let cur = &desired[idx];
            let next_ref = desired.get(idx + 1);
            let already_in_place = cur.parent_node().is_some()
                && match (cur.next_sibling().as_ref(), next_ref) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.is_same_node(Some(b)),
                    _ => false,
                };
            if !already_in_place {
                let _ = parent.insert_before(cur, next_ref);
            }
        }
    }
    Ok(())
}

fn snapshot_child_nodes(parent: &DomElement) -> Vec<DomNode> {
    let list = parent.child_nodes();
    let len = list.length();
    let mut out = Vec::with_capacity(len as usize);
    for i in 0..len {
        if let Some(n) = list.item(i) {
            out.push(n);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Utility Helpers (FrameRing, ResizeObserver, Shortcuts, UTF-16 Selection)
// ---------------------------------------------------------------------------

fn install_frame_times_getter(
    window: &Window,
    ring: Rc<RefCell<FrameRing>>,
) -> Option<Closure<dyn FnMut() -> JsValue>> {
    let getter = Closure::<dyn FnMut() -> JsValue>::new(move || {
        let borrow = ring.borrow();
        let arr = Array::new_with_length(borrow.samples.len() as u32);
        for (i, &ms) in borrow.samples.iter().enumerate() {
            arr.set(i as u32, JsValue::from_f64(ms));
        }
        arr.into()
    });
    let desc = Object::new();
    let _ = Reflect::set(&desc, &JsValue::from_str("configurable"), &JsValue::TRUE);
    let _ = Reflect::set(&desc, &JsValue::from_str("enumerable"), &JsValue::TRUE);
    let _ = Reflect::set(&desc, &JsValue::from_str("get"), getter.as_ref());
    let _ = Object::define_property(
        window.as_ref(),
        &JsValue::from_str("__surcoFrameTimes"),
        &desc,
    );
    Some(getter)
}

fn attach_resize_observer<A: App + 'static, H: EffectHandler<A> + 'static>(
    state: &Rc<RefCell<HostState<A, H>>>,
) -> Result<ResizeObserverHandle, String> {
    let weak_state = Rc::downgrade(state);
    let cb = Closure::<dyn FnMut(Array)>::new(move |entries: Array| {
        let Some(st_rc) = weak_state.upgrade() else {
            return;
        };
        let mut new_width: Option<f32> = None;
        for idx in 0..entries.length() {
            if let Ok(entry) = entries.get(idx).dyn_into::<ResizeObserverEntry>() {
                let sizes = entry.content_box_size();
                if let Ok(first) = sizes.get(0).dyn_into::<ResizeObserverSize>() {
                    let w = first.inline_size() as f32;
                    if w.is_finite() && w > 1.0 {
                        new_width = Some(w);
                    }
                } else {
                    let w = entry.content_rect().width() as f32;
                    if w.is_finite() && w > 1.0 {
                        new_width = Some(w);
                    }
                }
            }
        }
        let Some(width) = new_width else {
            return;
        };
        let actions = {
            let Ok(mut st) = st_rc.try_borrow_mut() else {
                return;
            };
            st.measured_width = width;
            st.sync_env_and_dispatch(None)
        };
        run_post_patch(&st_rc, actions);
    });
    let func: &Function = cb.as_ref().unchecked_ref();
    let Ok(ro) = ResizeObserver::new(func) else {
        return Ok((None, None));
    };
    ro.observe(&state.borrow().root);
    Ok((Some(ro), Some(cb)))
}

fn attach_listener<F>(
    target: &EventTarget,
    kind: &'static str,
    capture: bool,
    f: F,
) -> Result<ListenerRegistration, String>
where
    F: FnMut(Event) + 'static,
{
    attach_listener_opts(target, kind, capture, None, f)
}

fn attach_listener_opts<F>(
    target: &EventTarget,
    kind: &'static str,
    capture: bool,
    passive: Option<bool>,
    f: F,
) -> Result<ListenerRegistration, String>
where
    F: FnMut(Event) + 'static,
{
    let closure = Closure::<dyn FnMut(Event)>::new(f);
    let opts = AddEventListenerOptions::new();
    opts.set_capture(capture);
    if let Some(p) = passive {
        opts.set_passive(p);
    }
    target
        .add_event_listener_with_callback_and_add_event_listener_options(
            kind,
            closure.as_ref().unchecked_ref(),
            &opts,
        )
        .map_err(|e| format!("attach {kind}: {e:?}"))?;
    Ok(ListenerRegistration {
        target: target.clone(),
        kind,
        capture,
        closure,
    })
}

fn query_media(window: &Window, query: &str) -> bool {
    window
        .match_media(query)
        .ok()
        .flatten()
        .is_some_and(|m: MediaQueryList| m.matches())
}

fn detect_apple_platform(window: &Window) -> bool {
    let nav = window.navigator();
    let plat = nav.platform().unwrap_or_default().to_ascii_lowercase();
    let ua = nav.user_agent().unwrap_or_default().to_ascii_lowercase();
    plat.contains("mac")
        || plat.contains("iphone")
        || plat.contains("ipad")
        || ua.contains("mac os x")
}

fn event_element(ev: &Event) -> Option<DomElement> {
    let t = ev.target()?;
    t.clone().dyn_into::<DomElement>().ok().or_else(|| {
        t.dyn_into::<DomNode>()
            .ok()
            .and_then(|n| n.parent_element())
    })
}

fn read_text_input_state(el: &DomElement) -> Option<(String, String, TextSelection)> {
    let id = el.get_attribute("data-text-input")?;
    if let Ok(inp) = el.clone().dyn_into::<HtmlInputElement>() {
        let value = inp.value();
        let start = inp.selection_start().ok().flatten().unwrap_or(0) as usize;
        let end = inp.selection_end().ok().flatten().unwrap_or(start as u32) as usize;
        let anchor = utf16_to_utf8_offset(&value, start);
        let head = utf16_to_utf8_offset(&value, end);
        return Some((id, value, TextSelection::range(anchor, head)));
    }
    if let Ok(ta) = el.clone().dyn_into::<HtmlTextAreaElement>() {
        let value = ta.value();
        let start = ta.selection_start().ok().flatten().unwrap_or(0) as usize;
        let end = ta.selection_end().ok().flatten().unwrap_or(start as u32) as usize;
        let anchor = utf16_to_utf8_offset(&value, start);
        let head = utf16_to_utf8_offset(&value, end);
        return Some((id, value, TextSelection::range(anchor, head)));
    }
    None
}

fn sync_dom_text_selection(el: &DomElement, anchor: usize, head: usize) {
    let (start_b, end_b) = TextSelection::range(anchor, head).ordered();
    if let Ok(inp) = el.clone().dyn_into::<HtmlInputElement>() {
        let val = inp.value();
        let s16 = utf8_to_utf16_offset(&val, start_b) as u32;
        let e16 = utf8_to_utf16_offset(&val, end_b) as u32;
        if inp.selection_start().ok().flatten() != Some(s16)
            || inp.selection_end().ok().flatten() != Some(e16)
        {
            let _ = inp.set_selection_range(s16, e16);
        }
    } else if let Ok(ta) = el.clone().dyn_into::<HtmlTextAreaElement>() {
        let val = ta.value();
        let s16 = utf8_to_utf16_offset(&val, start_b) as u32;
        let e16 = utf8_to_utf16_offset(&val, end_b) as u32;
        if ta.selection_start().ok().flatten() != Some(s16)
            || ta.selection_end().ok().flatten() != Some(e16)
        {
            let _ = ta.set_selection_range(s16, e16);
        }
    }
}

fn utf16_to_utf8_offset(s: &str, utf16_idx: usize) -> usize {
    let mut u16_acc = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if u16_acc >= utf16_idx {
            return byte_idx;
        }
        u16_acc += ch.len_utf16();
    }
    s.len()
}

fn utf8_to_utf16_offset(s: &str, byte_idx: usize) -> usize {
    let clamped = byte_idx.min(s.len());
    let mut u16_acc = 0usize;
    for (b, ch) in s.char_indices() {
        if b >= clamped {
            break;
        }
        u16_acc += ch.len_utf16();
    }
    u16_acc
}

fn read_select_values(sel: &HtmlSelectElement) -> Vec<String> {
    if !sel.multiple() {
        let v = sel.value();
        return if v.is_empty() { Vec::new() } else { vec![v] };
    }
    let Ok(opts) = sel.query_selector_all("option:checked") else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(opts.length() as usize);
    for i in 0..opts.length() {
        if let Some(node) = opts.item(i)
            && let Ok(el) = node.dyn_into::<DomElement>()
            && let Some(val) = el.get_attribute("value")
        {
            out.push(val);
        }
    }
    out
}

fn decode_keyboard_event(ke: &KeyboardEvent, is_apple: bool) -> Option<Shortcut> {
    let mut mods = Modifiers::NONE;
    if is_apple {
        if ke.meta_key() {
            mods = mods.union(Modifiers::PRIMARY);
        }
        if ke.ctrl_key() {
            mods = mods.union(Modifiers::CONTROL);
        }
    } else {
        if ke.ctrl_key() {
            mods = mods.union(Modifiers::PRIMARY);
        }
        if ke.meta_key() {
            mods = mods.union(Modifiers::META);
        }
    }
    if ke.alt_key() {
        mods = mods.union(Modifiers::ALT);
    }
    if ke.shift_key() {
        mods = mods.union(Modifiers::SHIFT);
    }

    let key = match ke.key().as_str() {
        "Enter" => KeyCode::Enter,
        "Escape" => KeyCode::Escape,
        "Tab" => KeyCode::Tab,
        " " => KeyCode::Space,
        "Backspace" => KeyCode::Backspace,
        "Delete" => KeyCode::Delete,
        "Home" => KeyCode::Home,
        "End" => KeyCode::End,
        "PageUp" => KeyCode::PageUp,
        "PageDown" => KeyCode::PageDown,
        "ArrowUp" => KeyCode::Up,
        "ArrowDown" => KeyCode::Down,
        "ArrowLeft" => KeyCode::Left,
        "ArrowRight" => KeyCode::Right,
        s if s.starts_with('F') && s.len() <= 3 => {
            let n = s[1..].parse::<u8>().ok()?;
            if (1..=12).contains(&n) {
                KeyCode::F(n)
            } else {
                return None;
            }
        }
        s => {
            let mut chars = s.chars();
            let ch = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            KeyCode::Char(ch)
        }
    };
    Some(Shortcut::new(mods, key))
}

#[derive(Default)]
struct ShellMetadata {
    scroll_anchors: HashMap<String, ScrollAnchor>,
    text_selections: HashMap<String, TextSelection>,
    select_values: HashMap<String, Vec<String>>,
    disclosure_open: HashMap<String, bool>,
}

fn collect_shell_metadata(shell: &Shell, meta: &mut ShellMetadata) {
    if let Some(h) = &shell.header {
        collect_node_metadata(h, meta);
    }
    if let Some(l) = &shell.panes.left {
        collect_node_metadata(&l.body, meta);
    }
    collect_node_metadata(&shell.panes.primary.body, meta);
    if let Some(r) = &shell.panes.right {
        collect_node_metadata(&r.body, meta);
    }
    if let Some(f) = &shell.footer {
        collect_node_metadata(f, meta);
    }
    for layer in &shell.layers {
        collect_node_metadata(&layer.title, meta);
        collect_node_metadata(&layer.body, meta);
        if let Some(lf) = &layer.footer {
            collect_node_metadata(lf, meta);
        }
    }
}

fn collect_node_metadata(node: &surco_core::v1::Node, meta: &mut ShellMetadata) {
    use surco_core::v1::Node;
    match node {
        Node::ScrollArea {
            id,
            anchor,
            sticky_header,
            sticky_footer,
            child,
            ..
        } => {
            meta.scroll_anchors
                .insert(id.as_str().to_string(), anchor.clone());
            if let Some(h) = sticky_header {
                collect_node_metadata(h, meta);
            }
            collect_node_metadata(child, meta);
            if let Some(f) = sticky_footer {
                collect_node_metadata(f, meta);
            }
        }
        Node::TextInput { id, selection, .. } => {
            meta.text_selections
                .insert(id.as_str().to_string(), *selection);
        }
        Node::Select { id, selected, .. } => {
            meta.select_values
                .insert(id.as_str().to_string(), selected.clone());
        }
        Node::Disclosure {
            id,
            open,
            summary,
            body,
            ..
        } => {
            meta.disclosure_open.insert(id.as_str().to_string(), *open);
            collect_node_metadata(summary, meta);
            collect_node_metadata(body, meta);
        }
        Node::Stack { children, .. } => {
            for item in children {
                collect_node_metadata(&item.node, meta);
            }
        }
        Node::Grid { items, .. } => {
            for item in items {
                collect_node_metadata(&item.node, meta);
            }
        }
        Node::Split {
            primary, secondary, ..
        } => {
            collect_node_metadata(primary, meta);
            collect_node_metadata(secondary, meta);
        }
        Node::Frame { child, .. } | Node::AtDepth { child, .. } => {
            collect_node_metadata(child, meta);
        }
        Node::Memo { child, .. } => collect_node_metadata(child, meta),
        Node::Card {
            header,
            body,
            footer,
            ..
        } => {
            if let Some(h) = header {
                collect_node_metadata(h, meta);
            }
            collect_node_metadata(body, meta);
            if let Some(f) = footer {
                collect_node_metadata(f, meta);
            }
        }
        Node::Tabs { tabs, panel, .. } => {
            for t in tabs {
                collect_node_metadata(&t.label, meta);
                if let Some(b) = &t.badge {
                    collect_node_metadata(b, meta);
                }
            }
            collect_node_metadata(panel, meta);
        }
        Node::Callout {
            title,
            body,
            actions,
            ..
        } => {
            if let Some(t) = title {
                collect_node_metadata(t, meta);
            }
            collect_node_metadata(body, meta);
            for a in actions {
                collect_node_metadata(a, meta);
            }
        }
        Node::DataTable { rows, .. } => {
            for r in rows {
                for c in &r.cells {
                    collect_node_metadata(c, meta);
                }
            }
        }
        Node::List { items, .. } => {
            for it in items {
                collect_node_metadata(&it.content, meta);
            }
        }
        Node::Tree { nodes, .. } => {
            for tn in nodes {
                collect_tree_metadata(tn, meta);
            }
        }
        Node::CodeBlock { lines, .. } => {
            for cl in lines {
                if let Some(u) = &cl.under {
                    collect_node_metadata(u, meta);
                }
            }
        }
        _ => {}
    }
}

fn collect_tree_metadata(node: &surco_core::v1::TreeNode, meta: &mut ShellMetadata) {
    collect_node_metadata(&node.label, meta);
    for ch in &node.children {
        collect_tree_metadata(ch, meta);
    }
}

fn css_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(ch, '\\' | '\'' | '"' | ']' | '\n' | '\r') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}
