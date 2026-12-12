//! GPUI desktop host entity driving any [`surco_core::App`] over [`Turns`].
//!
//! Translates Surco's unitless [`Element`] box tree into GPUI elements with
//! AccessKit roles and labels, wires async [`Mailbox`] wakes, zero-idle
//! [`App::pulse`] timers, dynamic window titles, display-clamped geometry and
//! bounds observation, live OS dark/light appearance switching, graceful
//! `Closing::WindowClosed` shutdown, native menu bar actions, and live
//! cross-platform [`TrayHandle`] updates, manages `PartId`-keyed persistent
//! state (scroll, folds, split divider ratios, canvas pan/zoom/port-drag, field
//! IME composing range, overlay focus restoration), tracks in-app navigation
//! history (`Cmd+[` / `Cmd+]`), and records the last 1,000 frame durations.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use accesskit::Role as AkRole;
use async_channel::{Sender, bounded, unbounded};
use gpui::{
    Anchor, AnyElement, AnyWindowHandle, App as GpuiApp, BorderStyle, Bounds, ClipboardItem,
    ContentMask, Context, ElementInputHandler, EntityInputHandler, ExternalPaths, FocusHandle,
    FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, Pixels, Point, Render, ScrollEvent, ScrollStrategy, SharedString, Subscription,
    Task, TextRun, TitlebarOptions, UTF16Selection, UniformListScrollHandle, Window as GpuiWindow,
    WindowAppearance, WindowBounds, WindowHandle, WindowOptions, anchored, canvas, deferred, div,
    point, prelude::*, px, quad, size, uniform_list,
};
use surco_core::boxes::{
    Axis, BoxCodeLine, BoxSight, Boxes, Element, GroupRole, PanelFrame, PlacedBox, PlacedDrawing,
    SelectOption, SelectStyle, TreeBranch,
};
use surco_core::canvas::CanvasInput;
use surco_core::components::{OverlayBoxes, OverlayKind, ScreenBoxes};
use surco_core::glyphs::Glyphs;
use surco_core::line::Line;
use surco_core::link::Target;
use surco_core::prompt::{
    Edit, Key, Mods, Selection, Stroke, TextAreaState, TextField, snap_grapheme,
};
use surco_core::{
    App, Ask, Chosen, Closing, Dropped, Input, Mailbox, Motion, NotifyAction, PartId, Performs,
    Posture, Route, Tick, Timestamp, Turns, View,
};
use surco_tokens::{Space, Theme, Tone, TypeRole};

use crate::paint::{
    BODY_PX, fill_color, hsla, map_keystroke, role_px, space_px, tone_color, utf8_to_utf16,
    utf16_to_utf8,
};
use crate::tray::NativeTray;
use crate::window::{FrameStats, Menu, Tray, TrayAction, TrayHandle, Window, WindowGeometry};

const FRAME_RING_CAP: usize = 1000;
const CANVAS_SCALE: f32 = 9.0;
const MAX_VIRTUAL_ROWS: usize = 120;
const MAX_FIELD_UNDO_DEPTH: usize = 128;
const POPOVER_WIDTH_PX: f32 = 300.0;
const POPOVER_FALLBACK_HEIGHT_PX: f32 = 160.0;
const POPOVER_MARGIN_PX: f32 = 8.0;
const POPOVER_GAP_PX: f32 = 6.0;

/// Private GPUI action carrying a Surco [`Stroke`] from native OS menu bars.
#[derive(Clone, PartialEq, Eq)]
struct MenuStrokeAction {
    stroke: Stroke,
}

impl gpui::Action for MenuStrokeAction {
    fn boxed_clone(&self) -> Box<dyn gpui::Action> {
        Box::new(self.clone())
    }

    fn partial_eq(&self, action: &dyn gpui::Action) -> bool {
        action
            .as_any()
            .downcast_ref::<Self>()
            .is_some_and(|other| other == self)
    }

    fn name(&self) -> &'static str {
        "surco_desktop::MenuStroke"
    }

    fn name_for_type() -> &'static str {
        "surco_desktop::MenuStroke"
    }

    fn build(_value: gpui::private::serde_json::Value) -> gpui::Result<Box<dyn gpui::Action>> {
        Err(gpui::private::anyhow::anyhow!(
            "surco_desktop::MenuStroke is constructed programmatically from Window::menus"
        ))
    }
}

fn theme_for_appearance(appearance: WindowAppearance, dark: Theme, light: Theme) -> Theme {
    match appearance {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => dark,
        WindowAppearance::Light | WindowAppearance::VibrantLight => light,
    }
}

/// Computes initial window bounds from `geom` and available display bounds.
///
/// Honors explicit `(x, y)` coordinates when both are present (clamping onto an
/// available display so off-screen coordinates never open an unreachable window)
/// and centers on the primary display otherwise.
#[must_use]
pub(crate) fn compute_initial_bounds(
    geom: WindowGeometry,
    displays: &[Bounds<Pixels>],
    primary: Option<Bounds<Pixels>>,
) -> Bounds<Pixels> {
    let defaults = WindowGeometry::default();
    let width = if geom.width.is_finite() && geom.width > 0.0 {
        geom.width
    } else {
        defaults.width
    };
    let height = if geom.height.is_finite() && geom.height > 0.0 {
        geom.height
    } else {
        defaults.height
    };

    if let (Some(req_x), Some(req_y)) = (geom.x, geom.y)
        && req_x.is_finite()
        && req_y.is_finite()
    {
        let req_right = req_x + width;
        let req_bottom = req_y + height;

        let overlap_area = |d: Bounds<Pixels>| {
            let dx0 = f32::from(d.origin.x);
            let dy0 = f32::from(d.origin.y);
            let dx1 = dx0 + f32::from(d.size.width);
            let dy1 = dy0 + f32::from(d.size.height);
            let ox = (req_right.min(dx1) - req_x.max(dx0)).max(0.0);
            let oy = (req_bottom.min(dy1) - req_y.max(dy0)).max(0.0);
            ox * oy
        };

        let target = displays
            .iter()
            .copied()
            .max_by(|a, b| overlap_area(*a).total_cmp(&overlap_area(*b)))
            .filter(|d| overlap_area(*d) > 0.0)
            .or(primary)
            .or_else(|| displays.first().copied());

        if let Some(d) = target {
            let dx0 = f32::from(d.origin.x);
            let dy0 = f32::from(d.origin.y);
            let dw = f32::from(d.size.width).max(1.0);
            let dh = f32::from(d.size.height).max(1.0);
            let clamped_w = width.min(dw);
            let clamped_h = height.min(dh);
            let max_x = (dx0 + dw - clamped_w).max(dx0);
            let max_y = (dy0 + dh - clamped_h).max(dy0);
            let clamped_x = req_x.clamp(dx0, max_x);
            let clamped_y = req_y.clamp(dy0, max_y);
            return Bounds::new(
                point(px(clamped_x), px(clamped_y)),
                size(px(clamped_w), px(clamped_h)),
            );
        }

        return Bounds::new(point(px(req_x), px(req_y)), size(px(width), px(height)));
    }

    if let Some(d) = primary.or_else(|| displays.first().copied()) {
        let dx0 = f32::from(d.origin.x);
        let dy0 = f32::from(d.origin.y);
        let dw = f32::from(d.size.width).max(1.0);
        let dh = f32::from(d.size.height).max(1.0);
        let clamped_w = width.min(dw);
        let clamped_h = height.min(dh);
        let cx = dx0 + ((dw - clamped_w) * 0.5).max(0.0);
        let cy = dy0 + ((dh - clamped_h) * 0.5).max(0.0);
        Bounds::new(point(px(cx), px(cy)), size(px(clamped_w), px(clamped_h)))
    } else {
        Bounds::new(point(px(0.0), px(0.0)), size(px(width), px(height)))
    }
}

/// Computes clamped `(left, top)` origin in window coordinates for an anchored
/// [`OverlayKind::Popover`].
///
/// Prefers placing the popover just below `anchor` aligned to its left edge,
/// flips above `anchor` when insufficient space remains below, and clamps both
/// axes inside `viewport`. Falls back to top-right when `anchor` is `None`.
#[must_use]
pub(crate) fn compute_popover_origin(
    anchor: Option<Bounds<Pixels>>,
    popover_size: gpui::Size<Pixels>,
    viewport: gpui::Size<Pixels>,
) -> Point<Pixels> {
    let vw = f32::from(viewport.width).max(1.0);
    let vh = f32::from(viewport.height).max(1.0);
    let pw = f32::from(popover_size.width).clamp(1.0, vw);
    let ph = f32::from(popover_size.height).clamp(1.0, vh);
    let margin_x = POPOVER_MARGIN_PX.min(((vw - pw) * 0.5).max(0.0));
    let margin_y = POPOVER_MARGIN_PX.min(((vh - ph) * 0.5).max(0.0));
    let max_x = (vw - pw - margin_x).max(margin_x);
    let max_y = (vh - ph - margin_y).max(margin_y);

    let valid_anchor = anchor.filter(|a| {
        f32::from(a.origin.x).is_finite()
            && f32::from(a.origin.y).is_finite()
            && f32::from(a.size.height).is_finite()
    });
    let Some(a) = valid_anchor else {
        let fallback_x = (vw - pw - 24.0).clamp(margin_x, max_x);
        let fallback_y = 48.0_f32.clamp(margin_y, max_y);
        return point(px(fallback_x.round()), px(fallback_y.round()));
    };

    let ax = f32::from(a.origin.x);
    let ay = f32::from(a.origin.y);
    let ah = f32::from(a.size.height);

    let left = ax.clamp(margin_x, max_x);
    let below_y = ay + ah + POPOVER_GAP_PX;
    let above_y = ay - POPOVER_GAP_PX - ph;
    let top = if below_y + ph + margin_y <= vh {
        below_y.clamp(margin_y, max_y)
    } else if above_y >= margin_y {
        above_y.min(max_y)
    } else {
        below_y.clamp(margin_y, max_y)
    };
    point(px(left.round()), px(top.round()))
}

/// Installs Surco [`Menu`] definitions into GPUI's native menu bar.
pub(crate) fn install_menus(title: &str, menus: &[Menu], cx: &GpuiApp) {
    if menus.is_empty() {
        return;
    }
    let mut gpui_menus = Vec::with_capacity(menus.len() + 1);
    if cfg!(target_os = "macos")
        && !title.is_empty()
        && menus.first().is_none_or(|m| m.title != title)
    {
        gpui_menus.push(
            gpui::Menu::new(title.to_string()).items([gpui::MenuItem::os_submenu(
                "Services",
                gpui::SystemMenuType::Services,
            )]),
        );
    }
    for menu in menus {
        let items = menu
            .items
            .iter()
            .map(|item| {
                gpui::MenuItem::action(
                    item.label.clone(),
                    MenuStrokeAction {
                        stroke: item.stroke,
                    },
                )
            })
            .collect::<Vec<_>>();
        gpui_menus.push(gpui::Menu::new(menu.title.clone()).items(items));
    }
    cx.set_menus(gpui_menus);
}

fn current_wall_timestamp() -> Timestamp {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .map(Timestamp::from_millis)
        .unwrap_or_default()
}

/// Canvas viewport + live local port-drag state kept under a `PartId`.
#[derive(Debug, Clone)]
pub struct CanvasState {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
    pub hovered: Option<String>,
    pub port_drag_from: Option<(String, f32, f32, f32, f32)>,
    pub bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub last_drawing: Rc<RefCell<Option<PlacedDrawing>>>,
    pan_last: Option<Point<Pixels>>,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            pan_x: 16.0,
            pan_y: 16.0,
            zoom: 1.0,
            hovered: None,
            port_drag_from: None,
            bounds: Rc::default(),
            last_drawing: Rc::default(),
            pan_last: None,
        }
    }
}

impl CanvasState {
    /// Converts a window point into chart coordinates.
    #[must_use]
    pub fn to_chart(&self, pos: Point<Pixels>) -> Option<(f32, f32)> {
        let b = self.bounds.get()?;
        let lx = f32::from(pos.x - b.origin.x);
        let ly = f32::from(pos.y - b.origin.y);
        Some(((lx - self.pan_x) / self.zoom, (ly - self.pan_y) / self.zoom))
    }

    /// Hit-tests the placed chart boxes at `pos`.
    #[must_use]
    pub fn hit_box(&self, pos: Point<Pixels>) -> Option<String> {
        let (cx, cy) = self.to_chart(pos)?;
        let drawing = self.last_drawing.borrow();
        let d = drawing.as_ref()?;
        for bx in d.boxes.iter().rev() {
            let x = bx.x * CANVAS_SCALE;
            let y = bx.y * CANVAS_SCALE;
            let w = (bx.width * CANVAS_SCALE).max(48.0);
            let h = (bx.height * CANVAS_SCALE).max(26.0);
            if cx >= x && cx <= x + w && cy >= y && cy <= y + h {
                return Some(bx.id.clone());
            }
        }
        None
    }

    /// Hit-tests a node output connection port at `pos`.
    #[must_use]
    pub fn hit_port(&self, pos: Point<Pixels>) -> Option<(String, f32, f32)> {
        let (cx, cy) = self.to_chart(pos)?;
        let drawing = self.last_drawing.borrow();
        let d = drawing.as_ref()?;
        for bx in d.boxes.iter().filter(|b| !b.group) {
            let px_x = bx.x * CANVAS_SCALE + (bx.width * CANVAS_SCALE).max(48.0);
            let px_y = bx.y * CANVAS_SCALE + (bx.height * CANVAS_SCALE).max(26.0) * 0.5;
            let dx = cx - px_x;
            let dy = cy - px_y;
            if dx * dx + dy * dy <= 100.0 {
                return Some((bx.id.clone(), px_x, px_y));
            }
        }
        None
    }

    /// Returns window bounds of box `id` for test hit-testing.
    #[must_use]
    pub fn box_bounds(&self, id: &str) -> Option<Bounds<Pixels>> {
        let b = self.bounds.get()?;
        let drawing = self.last_drawing.borrow();
        let bx = drawing.as_ref()?.boxes.iter().find(|n| n.id == id)?;
        let x = bx.x * CANVAS_SCALE * self.zoom + self.pan_x;
        let y = bx.y * CANVAS_SCALE * self.zoom + self.pan_y;
        let w = (bx.width * CANVAS_SCALE).max(48.0) * self.zoom;
        let h = (bx.height * CANVAS_SCALE).max(26.0) * self.zoom;
        Some(Bounds::new(
            point(b.origin.x + px(x), b.origin.y + px(y)),
            size(px(w), px(h)),
        ))
    }

    /// Returns window center of box `id`'s output port for test port-drag.
    #[must_use]
    pub fn port_center(&self, id: &str) -> Option<Point<Pixels>> {
        let r = self.box_bounds(id)?;
        Some(point(
            r.origin.x + r.size.width,
            r.origin.y + r.size.height * 0.5,
        ))
    }
}

/// Active GPUI host entity wrapping [`Turns<A, P>`].
pub struct DesktopHost<A: App, P: Performs<A>> {
    pub turns: Turns<A, P>,
    pub focus: FocusHandle,
    pub theme: Theme,
    pub dark: Theme,
    pub light: Theme,
    started_at: Instant,
    boxes_ctx: Boxes,
    /// Persistent `PartId`-scoped state across redraws and live `News`.
    pub split_ratios: HashMap<String, u8>,
    pub fold_open: HashMap<String, bool>,
    pub scroll_offsets: HashMap<String, usize>,
    list_scroll_handles: HashMap<String, UniformListScrollHandle>,
    last_list_sights: HashMap<String, (BoxSight, usize)>,
    pub canvases: HashMap<String, CanvasState>,
    /// Active text field tracked for `EntityInputHandler` / IME composition.
    pub active_field: Option<String>,
    pub field_values: HashMap<String, String>,
    pub field_selections: HashMap<String, Selection>,
    field_multiline: HashMap<String, bool>,
    field_undo: HashMap<String, Vec<(String, Selection)>>,
    field_redo: HashMap<String, Vec<(String, Selection)>>,
    pub composing_range: Option<Range<usize>>,
    /// Pre-composition `(field_id, value, selection)` snapshot so undo skips ephemeral preedit text.
    composing_origin: Option<(String, String, Selection)>,
    /// Currently open `SelectStyle::Dropdown` menu keyed by `PartId`.
    pub open_select: Option<String>,
    open_select_index: usize,
    rendered_selects: HashMap<String, Vec<SelectOption>>,
    /// In-app navigation history (`Ask::Navigate` + `Cmd+[`/`Cmd+]`).
    pub history: Vec<Route>,
    pub history_index: usize,
    /// Active notification banner from `Ask::Notify`.
    pub notification: Option<(String, String, Option<NotifyAction>)>,
    /// Overlay focus restoration target.
    overlay_open: bool,
    overlay_is_popover: bool,
    overlay_return_part: Option<String>,
    /// Bounded layout-reposition refresh passes for the active popover.
    last_popover_sig: Option<(String, i32, i32)>,
    popover_refresh_budget: Rc<Cell<u8>>,
    last_screen_focus: Option<PartId>,
    pub focused_part: Option<String>,
    /// Last painted part bounds for tests and accessibility probes.
    pub part_bounds: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    /// Per-key frame generation of `part_bounds` so `part_at` ignores scrolled-off virtualized rows.
    part_bounds_gen: Rc<RefCell<HashMap<String, u64>>>,
    frame_gen: u64,
    /// Per-frame monotonic sequence giving every clickable `Span.link` a unique GPUI/AccessKit ID.
    link_seq: Cell<usize>,
    /// Non-overlay real `PartId`s rendered on the current frame (for backdrop hit-testing).
    context_parts: HashSet<String>,
    /// Last 1,000 frame durations.
    pub frame_times: Vec<Duration>,
    pub first_paint: Rc<Cell<Option<Duration>>>,
    /// Fallback window title from [`Window::title`] when `Screen.title` is empty.
    base_title: String,
    last_window_title: String,
    /// Optional geometry observer callback from [`Window::on_geometry`].
    on_geometry: Option<Arc<dyn Fn(WindowGeometry) + Send + Sync>>,
    last_reported_geometry: Option<WindowGeometry>,
    /// Guards idempotent `Closing::WindowClosed` delivery.
    closed: bool,
    window_handle: Option<AnyWindowHandle>,
    /// Coalescing wake trigger for the `App::pulse()` timer task.
    pulse_wake_tx: Sender<()>,
    last_pulse_interval: Option<Duration>,
    /// Coalescing wake trigger notifying the live native tray of dark/light theme changes.
    tray_theme_tx: Option<Sender<()>>,
    /// Live tray handle and latest synced tray snapshot.
    pub tray_handle: Option<TrayHandle>,
    pub last_tray: Option<Tray>,
    /// Live native OS tray icon owned synchronously on the main thread.
    native_tray: Option<NativeTray>,
    /// Foreground async tasks (mailbox wake, pulse timer) dropped with the host.
    _tasks: Vec<Task<()>>,
    /// Dedicated foreground task observing [`TrayHandle`] when no native tray owns updates.
    tray_watch_task: Option<Task<()>>,
    /// Dedicated foreground task bridging [`NativeTray`] updates and menu clicks.
    native_tray_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl<A, P> DesktopHost<A, P>
where
    A: App + 'static,
    P: Performs<A> + 'static,
{
    /// Creates a new [`DesktopHost`], immediately emitting `Input::Posture(Posture::Desktop)`
    /// followed by the initial `Input::Pulse`, and starts background wake loops for
    /// [`Mailbox`] news delivery and [`App::pulse`] ticks.
    pub fn new(app: A, performer: P, dark: Theme, light: Theme, cx: &mut Context<Self>) -> Self {
        let (news_wake_tx, news_wake_rx) = bounded::<()>(1);
        let (pulse_wake_tx, pulse_wake_rx) = bounded::<()>(1);
        let mailbox = Mailbox::new(Some(Arc::new(move || {
            let _ = news_wake_tx.try_send(());
        })));
        let mut turns = Turns::new(app, performer, mailbox);
        let started_at = Instant::now();
        let first_tick = Tick {
            elapsed: Duration::ZERO,
            now: current_wall_timestamp(),
        };
        let mut startup_asks = turns.start(Posture::Desktop, first_tick);
        startup_asks.extend(turns.drain_news());
        let initial_pulse = if turns.leaving().is_some() {
            None
        } else {
            turns.pulse()
        };

        let news_task = cx.spawn(async move |this, cx| {
            while news_wake_rx.recv().await.is_ok() {
                let updated = this.update(cx, |host, cx| {
                    host.drain_pending_news(None, cx);
                });
                if updated.is_err() {
                    break;
                }
            }
        });

        let pulse_task = cx.spawn(async move |this, cx| {
            loop {
                let interval = this.read_with(cx, |host, _| {
                    if host.turns.leaving().is_some() {
                        None
                    } else {
                        host.turns.pulse()
                    }
                });
                let Ok(interval) = interval else {
                    break;
                };
                let Some(dur) = interval else {
                    if pulse_wake_rx.recv().await.is_err() {
                        break;
                    }
                    continue;
                };
                let wait_dur = dur.max(Duration::from_millis(1));
                let timer = cx.background_executor().timer(wait_dur);
                let wake = pulse_wake_rx.recv();
                enum PulseWait {
                    Reconfigure(bool),
                    Tick,
                }
                let wait = futures_lite::future::or(
                    async move { PulseWait::Reconfigure(wake.await.is_ok()) },
                    async move {
                        timer.await;
                        PulseWait::Tick
                    },
                )
                .await;
                match wait {
                    PulseWait::Reconfigure(true) => continue,
                    PulseWait::Reconfigure(false) => break,
                    PulseWait::Tick => {
                        let updated = this.update(cx, |host, cx| {
                            if host.turns.leaving().is_none() && host.turns.pulse().is_some() {
                                let tick = host.current_tick();
                                host.dispatch(Input::Pulse(tick), None, cx);
                            }
                        });
                        if updated.is_err() {
                            break;
                        }
                    }
                }
            }
        });

        let mut host = Self {
            turns,
            focus: cx.focus_handle(),
            theme: dark,
            dark,
            light,
            started_at,
            boxes_ctx: Boxes::default(),
            split_ratios: HashMap::new(),
            fold_open: HashMap::new(),
            scroll_offsets: HashMap::new(),
            list_scroll_handles: HashMap::new(),
            last_list_sights: HashMap::new(),
            canvases: HashMap::new(),
            active_field: None,
            field_values: HashMap::new(),
            field_selections: HashMap::new(),
            field_multiline: HashMap::new(),
            field_undo: HashMap::new(),
            field_redo: HashMap::new(),
            composing_range: None,
            composing_origin: None,
            open_select: None,
            open_select_index: 0,
            rendered_selects: HashMap::new(),
            history: vec![Route::replace("/")],
            history_index: 0,
            notification: None,
            overlay_open: false,
            overlay_is_popover: false,
            overlay_return_part: None,
            last_popover_sig: None,
            popover_refresh_budget: Rc::new(Cell::new(0)),
            last_screen_focus: None,
            focused_part: None,
            part_bounds: Rc::default(),
            part_bounds_gen: Rc::default(),
            frame_gen: 0,
            link_seq: Cell::new(0),
            context_parts: HashSet::new(),
            frame_times: Vec::with_capacity(64),
            first_paint: Rc::default(),
            base_title: String::new(),
            last_window_title: String::new(),
            on_geometry: None,
            last_reported_geometry: None,
            closed: false,
            window_handle: None,
            pulse_wake_tx,
            last_pulse_interval: initial_pulse,
            tray_theme_tx: None,
            tray_handle: None,
            last_tray: None,
            native_tray: None,
            _tasks: vec![news_task, pulse_task],
            tray_watch_task: None,
            native_tray_task: None,
            _subscriptions: Vec::new(),
        };
        for ask in startup_asks {
            host.handle_ask(ask, None, cx);
        }
        host.sync_pulse();
        host
    }

    /// Returns the most recently synchronized native window title.
    #[must_use]
    pub fn window_title(&self) -> &str {
        &self.last_window_title
    }

    /// Wires a [`Window`] configuration onto an open GPUI window: title sync,
    /// initial & live OS appearance switching, geometry observation, graceful
    /// close (`Closing::WindowClosed`), native menu bar installation, and live
    /// [`TrayHandle`] observation.
    pub fn configure_window(
        &mut self,
        config: &Window,
        window: &mut GpuiWindow,
        cx: &mut Context<Self>,
    ) {
        self.base_title = config.title.clone();
        self.dark = config.dark;
        self.light = config.light;
        self.on_geometry = config.on_geometry.clone();
        self.window_handle = Some(window.window_handle());
        self.theme = theme_for_appearance(window.appearance(), self.dark, self.light);

        install_menus(&config.title, &config.menus, cx);

        let appearance_sub = cx.observe_window_appearance(window, |host, window, cx| {
            host.sync_appearance(window.appearance(), cx);
        });
        let bounds_sub = cx.observe_window_bounds(window, |host, window, _cx| {
            host.report_geometry(window);
        });
        self._subscriptions.push(appearance_sub);
        self._subscriptions.push(bounds_sub);

        let entity = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let _ = entity.update(cx, |host, cx| {
                host.handle_window_close(window, cx);
            });
            true
        });

        let view = self.current_view(window);
        let screen = self.turns.view(&view);
        self.sync_window_title(screen.title.as_deref(), window);

        if let Some(handle) = config.effective_tray_handle() {
            self.attach_tray_handle(handle, cx);
        }
    }

    /// Registers a global menu-action fallback on `cx` that routes menu stroke actions
    /// to the window in `window_slot` when no window element handled the action.
    pub fn register_global_menu_action(
        window_slot: Rc<Cell<Option<WindowHandle<Self>>>>,
        cx: &mut GpuiApp,
    ) {
        cx.on_action(move |action: &MenuStrokeAction, cx: &mut GpuiApp| {
            if let Some(wh) = window_slot.get() {
                let stroke = action.stroke;
                let _ = wh.update(cx, |host, window, cx| {
                    host.dispatch(Input::Key(stroke), Some(window), cx);
                });
            }
        });
    }

    /// Observes a live [`TrayHandle`] so [`Self::last_tray`] reflects background updates
    /// without forcing redundant UI repaints.
    pub fn attach_tray_handle(&mut self, handle: TrayHandle, cx: &mut Context<Self>) {
        let (initial, rx) = handle.subscribe_with_current();
        self.last_tray = Some(initial);
        self.tray_handle = Some(handle.clone());
        let task = cx.spawn(async move |this, cx| {
            while rx.recv().await.is_ok() {
                let next = handle.current();
                let updated = this.update(cx, |host, _| {
                    host.last_tray = Some(next);
                });
                if updated.is_err() {
                    break;
                }
            }
        });
        self.tray_watch_task = Some(task);
    }

    fn start_native_tray(
        &mut self,
        handle: TrayHandle,
        window_handle: WindowHandle<Self>,
        cx: &mut Context<Self>,
    ) {
        // Tear down any previous native tray synchronously before registering a new global
        // MenuEvent handler so the old tray's Drop cannot clear the new handler.
        self.native_tray_task = None;
        self.native_tray = None;
        self.tray_theme_tx = None;

        let (initial, update_rx) = handle.subscribe_with_current();
        self.last_tray = Some(initial.clone());
        self.tray_handle = Some(handle.clone());

        let (menu_id_tx, menu_id_rx) = unbounded::<String>();
        let (theme_tx, theme_rx) = bounded::<()>(1);
        let Some(native) = NativeTray::try_new(
            &initial,
            &self.theme,
            Arc::new(move |id| {
                let _ = menu_id_tx.try_send(id);
            }),
        ) else {
            return;
        };

        // Native tray task now owns `last_tray` syncing, so stop any duplicate passive watcher.
        self.tray_watch_task = None;
        self.native_tray = Some(native);
        self.tray_theme_tx = Some(theme_tx);

        let task = cx.spawn(async move |this, cx| {
            loop {
                enum TrayWake {
                    Update(bool),
                    Theme(bool),
                    MenuClick(Option<String>),
                }
                let wake = futures_lite::future::race(
                    futures_lite::future::race(
                        async { TrayWake::Update(update_rx.recv().await.is_ok()) },
                        async { TrayWake::Theme(theme_rx.recv().await.is_ok()) },
                    ),
                    async { TrayWake::MenuClick(menu_id_rx.recv().await.ok()) },
                )
                .await;
                match wake {
                    TrayWake::Update(true) | TrayWake::Theme(true) => {
                        let next = handle.current();
                        let updated = this.update(cx, |host, _| {
                            let theme = host.theme;
                            if let Some(native) = host.native_tray.as_mut() {
                                native.apply(&next, &theme);
                            }
                            host.last_tray = Some(next);
                        });
                        if updated.is_err() {
                            break;
                        }
                    }
                    TrayWake::Update(false) | TrayWake::Theme(false) => break,
                    TrayWake::MenuClick(Some(raw_id)) => {
                        let action = this
                            .read_with(cx, |host, _| {
                                host.native_tray
                                    .as_ref()
                                    .and_then(|native| native.resolve_action(&raw_id))
                            })
                            .ok()
                            .flatten();
                        if let Some(action) = action {
                            let _ = window_handle.update(cx, |host, window, cx| {
                                cx.activate(true);
                                window.activate_window();
                                host.trigger_tray(action, Some(window), cx);
                            });
                        }
                    }
                    TrayWake::MenuClick(None) => break,
                }
            }
        });
        self.native_tray_task = Some(task);
    }

    fn current_tick(&self) -> Tick {
        Tick {
            elapsed: self.started_at.elapsed(),
            now: current_wall_timestamp(),
        }
    }

    fn sync_pulse(&mut self) {
        let next = if self.turns.leaving().is_some() {
            None
        } else {
            self.turns.pulse()
        };
        if next != self.last_pulse_interval {
            self.last_pulse_interval = next;
            let _ = self.pulse_wake_tx.try_send(());
        }
    }

    /// Synchronizes the host theme to an OS [`WindowAppearance`] change.
    pub fn sync_appearance(&mut self, appearance: WindowAppearance, cx: &mut Context<Self>) {
        let next = theme_for_appearance(appearance, self.dark, self.light);
        if next != self.theme {
            self.theme = next;
            if let Some(tx) = &self.tray_theme_tx {
                let _ = tx.try_send(());
            }
            cx.notify();
        }
    }

    fn sync_window_title(&mut self, screen_title: Option<&str>, window: &mut GpuiWindow) {
        let next = screen_title
            .filter(|t| !t.is_empty())
            .unwrap_or(self.base_title.as_str());
        if !next.is_empty() && next != self.last_window_title {
            self.last_window_title = next.to_string();
            window.set_window_title(next);
        }
    }

    fn report_geometry(&mut self, window: &GpuiWindow) {
        let b = window.window_bounds().get_bounds();
        let width = f32::from(b.size.width);
        let height = f32::from(b.size.height);
        let x = f32::from(b.origin.x);
        let y = f32::from(b.origin.y);
        // Ignore degenerate minimized bounds (e.g. Windows reporting 0x0 on minimize).
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return;
        }
        let next = WindowGeometry {
            x: x.is_finite().then_some(x),
            y: y.is_finite().then_some(y),
            width,
            height,
        };
        if self.last_reported_geometry != Some(next) {
            self.last_reported_geometry = Some(next);
            if let Some(cb) = &self.on_geometry {
                cb(next);
            }
        }
    }

    fn teardown_native_tray(&mut self) {
        self.native_tray_task = None;
        self.tray_watch_task = None;
        self.tray_theme_tx = None;
        self.native_tray = None;
    }

    fn handle_window_close(&mut self, window: &mut GpuiWindow, cx: &mut Context<Self>) {
        self.report_geometry(window);
        // Drop any live OS tray icon synchronously on the main thread before shutting down.
        self.teardown_native_tray();
        if !self.closed && self.turns.leaving().is_none() {
            self.closed = true;
            let asks = self.turns.close(Closing::WindowClosed);
            for ask in asks {
                if !matches!(ask, Ask::Leave(_)) {
                    self.handle_ask(ask, Some(window), cx);
                }
            }
            self.sync_pulse();
        }
    }

    fn drain_pending_news(&mut self, window: Option<&mut GpuiWindow>, cx: &mut Context<Self>) {
        if self.turns.leaving().is_some() {
            return;
        }
        let news_asks = self.turns.drain_news();
        let mut win = window;
        for ask in news_asks {
            self.handle_ask(ask, win.as_deref_mut(), cx);
        }
        self.sync_pulse();
        cx.notify();
    }

    /// Returns computed percentiles over the recorded frame-time ring buffer.
    #[must_use]
    pub fn frame_stats(&self) -> FrameStats {
        FrameStats::from_samples(&self.frame_times)
    }

    /// Returns the last laid-out bounds for `part_id`, if painted.
    #[must_use]
    pub fn bounds_of(&self, part_id: &str) -> Option<Bounds<Pixels>> {
        self.part_bounds.borrow().get(part_id).copied()
    }

    /// Scrolls a virtualized `List`, `Stream`, or `Code` container so row `index`
    /// is brought into the visible viewport.
    pub fn scroll_list_to(&mut self, part_id: &str, index: usize, cx: &mut Context<Self>) {
        let handle = self
            .list_scroll_handles
            .entry(part_id.to_string())
            .or_default()
            .clone();
        self.scroll_offsets.insert(part_id.to_string(), index);
        handle.scroll_to_item(index, ScrollStrategy::Center);
        cx.notify();
    }

    fn sync_virtual_list_scroll(
        &mut self,
        part_id: &str,
        sight: Option<BoxSight>,
        count: usize,
    ) -> UniformListScrollHandle {
        let handle = self
            .list_scroll_handles
            .entry(part_id.to_string())
            .or_default()
            .clone();
        if let Some(sight) = sight {
            let prev = self.last_list_sights.get(part_id).copied();
            let sight_changed = prev.map(|(s, _)| s) != Some(sight);
            let grew_while_tailing = sight == BoxSight::End
                && prev.is_some_and(|(_, prev_count)| count > prev_count)
                && handle.is_scrolled_to_end().unwrap_or(true);
            self.last_list_sights
                .insert(part_id.to_string(), (sight, count));
            if count > 0 && (sight_changed || grew_while_tailing) {
                let row = match sight {
                    BoxSight::Start => {
                        handle.scroll_to_item(0, ScrollStrategy::Top);
                        0
                    }
                    BoxSight::End => {
                        handle.scroll_to_bottom();
                        count - 1
                    }
                    BoxSight::Row(r) => {
                        let target = r.min(count - 1);
                        handle.scroll_to_item(target, ScrollStrategy::Top);
                        target
                    }
                    BoxSight::Pointer(p) => {
                        let target = p.min(count - 1);
                        handle.scroll_to_item(target, ScrollStrategy::Nearest);
                        target
                    }
                };
                self.scroll_offsets.insert(part_id.to_string(), row);
            }
        }
        handle
    }

    /// Dispatches one [`Input`] to the underlying [`App`], drains news, handles asks,
    /// and notifies GPUI to re-render when handled or asks were emitted.
    pub fn dispatch(
        &mut self,
        input: Input<A::News>,
        window: Option<&mut GpuiWindow>,
        cx: &mut Context<Self>,
    ) {
        let _ = self.dispatch_checked(input, window, cx);
    }

    /// Dispatches one [`Input`] and returns `true` when the application reported `Step::handled()`.
    pub fn dispatch_checked(
        &mut self,
        input: Input<A::News>,
        window: Option<&mut GpuiWindow>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.turns.leaving().is_some() {
            return false;
        }
        let outcome = self.turns.turn(input);
        let news_asks = self.turns.drain_news();
        let has_asks = !outcome.asks.is_empty() || !news_asks.is_empty();
        let mut win = window;
        for ask in outcome.asks.into_iter().chain(news_asks) {
            self.handle_ask(ask, win.as_deref_mut(), cx);
        }
        self.sync_pulse();
        if outcome.handled || has_asks {
            cx.notify();
        }
        outcome.handled
    }

    fn dispatch_context(
        &mut self,
        part: PartId,
        window: Option<&mut GpuiWindow>,
        cx: &mut Context<Self>,
    ) -> bool {
        let handled = self.dispatch_checked(Input::Context(part.clone()), window, cx);
        if handled {
            self.open_select = None;
            if self.active_field.as_deref() != Some(part.as_str()) {
                self.active_field = None;
                self.composing_range = None;
            }
            self.focused_part = Some(part.as_str().to_string());
        }
        handled
    }

    /// Finds the deepest (smallest-area) non-overlay [`PartId`] whose painted bounds contain `pos`.
    fn part_at(&self, pos: Point<Pixels>) -> Option<PartId> {
        let map = self.part_bounds.borrow();
        let gens = self.part_bounds_gen.borrow();
        let filter_by_gen = !gens.is_empty();
        let mut best: Option<(&str, f32)> = None;
        for (key, bounds) in map.iter() {
            if !self.context_parts.contains(key) || !bounds.contains(&pos) {
                continue;
            }
            if filter_by_gen && gens.get(key).copied() != Some(self.frame_gen) {
                continue;
            }
            let area =
                f32::from(bounds.size.width).max(0.0) * f32::from(bounds.size.height).max(0.0);
            let replace = match best {
                None => true,
                Some((best_key, best_area)) => {
                    area < best_area
                        || ((area - best_area).abs() <= f32::EPSILON
                            && (key.len() > best_key.len()
                                || (key.len() == best_key.len() && key.as_str() < best_key)))
                }
            };
            if replace {
                best = Some((key.as_str(), area));
            }
        }
        best.map(|(k, _)| PartId::new(k.to_string()))
    }

    /// Triggers a system-tray [`TrayAction`] on the running application.
    pub fn trigger_tray(
        &mut self,
        action: TrayAction,
        window: Option<&mut GpuiWindow>,
        cx: &mut Context<Self>,
    ) {
        match action {
            TrayAction::Stroke(s) => self.dispatch(Input::Key(s), window, cx),
            TrayAction::Navigate(r) => self.dispatch(Input::Navigate(r), window, cx),
        }
    }

    /// Simulates or delivers a drag-and-drop payload (`Input::Drop`) onto `target`.
    pub fn deliver_drop(
        &mut self,
        target: PartId,
        items: Vec<Dropped>,
        window: Option<&mut GpuiWindow>,
        cx: &mut Context<Self>,
    ) {
        self.dispatch(Input::Drop { target, items }, window, cx);
    }

    /// Activates the currently displayed notification banner's [`NotifyAction`].
    pub fn activate_notification(
        &mut self,
        window: Option<&mut GpuiWindow>,
        cx: &mut Context<Self>,
    ) {
        if let Some((_, _, action)) = self.notification.take() {
            match action {
                Some(NotifyAction::Pick(part)) => self.dispatch(Input::Pick(part), window, cx),
                Some(NotifyAction::Navigate(route)) => {
                    self.dispatch(Input::Navigate(route), window, cx)
                }
                None => cx.notify(),
            }
        }
    }

    /// Navigates backward in in-app history (`Cmd+[`).
    pub fn navigate_back(&mut self, window: Option<&mut GpuiWindow>, cx: &mut Context<Self>) {
        if self.history_index > 0 {
            self.history_index -= 1;
            if let Some(route) = self.history.get(self.history_index).cloned() {
                self.dispatch(Input::Navigate(route), window, cx);
            }
        }
    }

    /// Navigates forward in in-app history (`Cmd+]`).
    pub fn navigate_forward(&mut self, window: Option<&mut GpuiWindow>, cx: &mut Context<Self>) {
        if self.history_index + 1 < self.history.len() {
            self.history_index += 1;
            if let Some(route) = self.history.get(self.history_index).cloned() {
                self.dispatch(Input::Navigate(route), window, cx);
            }
        }
    }

    fn handle_ask(&mut self, ask: Ask, window: Option<&mut GpuiWindow>, cx: &mut Context<Self>) {
        match ask {
            Ask::Copy(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            Ask::Navigate(route) => {
                if route.replace {
                    if let Some(slot) = self.history.get_mut(self.history_index) {
                        *slot = route;
                    }
                } else {
                    self.history.truncate(self.history_index + 1);
                    if self.history.last().map(|r| r.path.as_str()) != Some(route.path.as_str()) {
                        self.history.push(route);
                        self.history_index = self.history.len().saturating_sub(1);
                    }
                }
            }
            Ask::Notify {
                title,
                body,
                action,
                ..
            } => {
                self.notification = Some((title, body, action));
            }
            Ask::Bell => {
                if let Some(w) = window {
                    w.activate_window();
                } else if let Some(wh) = self.window_handle {
                    cx.defer(move |cx| {
                        let _ = wh.update(cx, |_, window, _| {
                            window.activate_window();
                        });
                    });
                }
            }
            Ask::Leave(_) => {
                self.closed = true;
                if let Some(w) = window {
                    self.report_geometry(w);
                }
                self.teardown_native_tray();
                self.sync_pulse();
                cx.quit();
            }
        }
    }

    fn push_field_undo(&mut self, field_id: &str, prev_val: String, prev_sel: Selection) {
        let stack = self.field_undo.entry(field_id.to_string()).or_default();
        if stack.len() >= MAX_FIELD_UNDO_DEPTH {
            stack.remove(0);
        }
        stack.push((prev_val, prev_sel));
        self.field_redo.remove(field_id);
    }

    fn apply_field_edit_raw(
        &mut self,
        field_id: &str,
        value: String,
        selection: Selection,
        record_undo: bool,
        window: &mut GpuiWindow,
        cx: &mut Context<Self>,
    ) {
        if record_undo {
            let prev_val = self.field_values.get(field_id).cloned().unwrap_or_default();
            if prev_val != value {
                let prev_sel = self
                    .field_selections
                    .get(field_id)
                    .copied()
                    .unwrap_or_else(|| Selection::collapsed(prev_val.len()));
                self.push_field_undo(field_id, prev_val, prev_sel);
            }
        }
        self.composing_range = None;
        self.field_values
            .insert(field_id.to_string(), value.clone());
        self.field_selections
            .insert(field_id.to_string(), selection);
        self.dispatch(
            Input::Edit {
                field: PartId::new(field_id.to_string()),
                value,
                selection,
            },
            Some(window),
            cx,
        );
    }

    fn apply_field_edit(
        &mut self,
        field_id: &str,
        value: String,
        selection: Selection,
        window: &mut GpuiWindow,
        cx: &mut Context<Self>,
    ) {
        self.apply_field_edit_raw(field_id, value, selection, true, window, cx);
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut GpuiWindow, cx: &mut Context<Self>) {
        // Handle open Dropdown menu keyboard navigation (Up/Down/Enter/Escape).
        if let Some(open_id) = self.open_select.clone() {
            if ev.keystroke.key == "escape" {
                self.open_select = None;
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if let Some(opts) = self.rendered_selects.get(&open_id).cloned()
                && !opts.is_empty()
            {
                match ev.keystroke.key.as_str() {
                    "down" => {
                        self.open_select_index = (self.open_select_index + 1) % opts.len();
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    "up" => {
                        self.open_select_index =
                            (self.open_select_index + opts.len() - 1) % opts.len();
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    "enter" => {
                        let chosen = &opts[self.open_select_index.min(opts.len() - 1)];
                        let val = chosen.value.clone();
                        self.open_select = None;
                        cx.stop_propagation();
                        self.dispatch(
                            Input::Select {
                                field: PartId::new(open_id),
                                value: val,
                            },
                            Some(window),
                            cx,
                        );
                        return;
                    }
                    _ => {}
                }
            }
        }

        // Handle Cmd+[ / Cmd+] desktop navigation history.
        if ev.keystroke.modifiers.platform && !ev.keystroke.modifiers.control {
            if ev.keystroke.key == "[" {
                cx.stop_propagation();
                self.navigate_back(Some(window), cx);
                return;
            }
            if ev.keystroke.key == "]" {
                cx.stop_propagation();
                self.navigate_forward(Some(window), cx);
                return;
            }
        }

        // Handle Paste (Cmd+V on macOS, Ctrl+V on Linux/Windows).
        let primary_mod = (ev.keystroke.modifiers.platform && !ev.keystroke.modifiers.control)
            || (ev.keystroke.modifiers.control && !ev.keystroke.modifiers.platform);
        if primary_mod
            && !ev.keystroke.modifiers.alt
            && ev.keystroke.key.eq_ignore_ascii_case("v")
            && let Some(item) = cx.read_from_clipboard()
            && let Some(text) = item.text()
        {
            cx.stop_propagation();
            if let Some(field_id) = self.active_field.clone() {
                let is_multiline = self
                    .field_multiline
                    .get(&field_id)
                    .copied()
                    .unwrap_or(false);
                let cur_val = self
                    .field_values
                    .get(&field_id)
                    .cloned()
                    .unwrap_or_default();
                let cur_sel = self
                    .field_selections
                    .get(&field_id)
                    .copied()
                    .unwrap_or_else(|| Selection::collapsed(cur_val.len()));
                if is_multiline {
                    let mut area = TextAreaState::default();
                    area.set(&cur_val, cur_sel);
                    area.paste(&text);
                    let next_val = area.value().to_string();
                    let next_sel = area.selection();
                    self.apply_field_edit(&field_id, next_val, next_sel, window, cx);
                } else {
                    let mut tf = TextField::default();
                    tf.set(&cur_val, cur_sel);
                    tf.paste(&text);
                    let next_val = tf.value().to_string();
                    let next_sel = tf.selection();
                    self.apply_field_edit(&field_id, next_val, next_sel, window, cx);
                }
            } else {
                self.dispatch(Input::Paste(text), Some(window), cx);
            }
            return;
        }

        if let Some(field_id) = self.active_field.clone() {
            // While an OS IME composition is active, let the input handler drive commits.
            if self.composing_range.is_some() {
                return;
            }

            // Select All (Cmd+A / Ctrl+A) inside active field.
            if primary_mod
                && !ev.keystroke.modifiers.alt
                && !ev.keystroke.modifiers.shift
                && ev.keystroke.key.eq_ignore_ascii_case("a")
            {
                cx.stop_propagation();
                let cur_val = self
                    .field_values
                    .get(&field_id)
                    .cloned()
                    .unwrap_or_default();
                let len = cur_val.len();
                self.apply_field_edit(
                    &field_id,
                    cur_val,
                    Selection {
                        anchor: 0,
                        head: len,
                    },
                    window,
                    cx,
                );
                return;
            }

            // Copy (Cmd+C on macOS, Ctrl+C with active selection or on non-macOS).
            let copy_chord = primary_mod
                && !ev.keystroke.modifiers.alt
                && !ev.keystroke.modifiers.shift
                && ev.keystroke.key.eq_ignore_ascii_case("c");
            if copy_chord {
                let cur_val = self
                    .field_values
                    .get(&field_id)
                    .cloned()
                    .unwrap_or_default();
                let cur_sel = self
                    .field_selections
                    .get(&field_id)
                    .copied()
                    .unwrap_or_else(|| Selection::collapsed(cur_val.len()));
                let start = snap_grapheme(&cur_val, cur_sel.anchor.min(cur_sel.head));
                let end = snap_grapheme(&cur_val, cur_sel.anchor.max(cur_sel.head));
                let mac_ctrl_empty = cfg!(target_os = "macos")
                    && ev.keystroke.modifiers.control
                    && !ev.keystroke.modifiers.platform
                    && start == end;
                if !mac_ctrl_empty {
                    cx.stop_propagation();
                    if start < end {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            cur_val[start..end].to_string(),
                        ));
                    }
                    return;
                }
            }

            // Cut (Cmd+X / Ctrl+X) inside active field.
            if primary_mod
                && !ev.keystroke.modifiers.alt
                && !ev.keystroke.modifiers.shift
                && ev.keystroke.key.eq_ignore_ascii_case("x")
            {
                cx.stop_propagation();
                let mut cur_val = self
                    .field_values
                    .get(&field_id)
                    .cloned()
                    .unwrap_or_default();
                let cur_sel = self
                    .field_selections
                    .get(&field_id)
                    .copied()
                    .unwrap_or_else(|| Selection::collapsed(cur_val.len()));
                let start = snap_grapheme(&cur_val, cur_sel.anchor.min(cur_sel.head));
                let end = snap_grapheme(&cur_val, cur_sel.anchor.max(cur_sel.head));
                if start < end {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        cur_val[start..end].to_string(),
                    ));
                    cur_val.replace_range(start..end, "");
                    self.apply_field_edit(
                        &field_id,
                        cur_val,
                        Selection::collapsed(start),
                        window,
                        cx,
                    );
                }
                return;
            }

            // Undo (Cmd+Z / Ctrl+Z) and Redo (Cmd/Ctrl+Shift+Z or Cmd/Ctrl+Y) inside active field.
            let is_undo = primary_mod
                && !ev.keystroke.modifiers.alt
                && !ev.keystroke.modifiers.shift
                && ev.keystroke.key.eq_ignore_ascii_case("z");
            let is_redo = primary_mod
                && !ev.keystroke.modifiers.alt
                && ((ev.keystroke.modifiers.shift && ev.keystroke.key.eq_ignore_ascii_case("z"))
                    || (!ev.keystroke.modifiers.shift
                        && ev.keystroke.key.eq_ignore_ascii_case("y")));
            if is_undo {
                cx.stop_propagation();
                if let Some((prev_val, prev_sel)) =
                    self.field_undo.get_mut(&field_id).and_then(Vec::pop)
                {
                    let cur_val = self
                        .field_values
                        .get(&field_id)
                        .cloned()
                        .unwrap_or_default();
                    let cur_sel = self
                        .field_selections
                        .get(&field_id)
                        .copied()
                        .unwrap_or_else(|| Selection::collapsed(cur_val.len()));
                    let redo = self.field_redo.entry(field_id.clone()).or_default();
                    if redo.len() >= MAX_FIELD_UNDO_DEPTH {
                        redo.remove(0);
                    }
                    redo.push((cur_val, cur_sel));
                    self.apply_field_edit_raw(&field_id, prev_val, prev_sel, false, window, cx);
                }
                return;
            }
            if is_redo {
                cx.stop_propagation();
                if let Some((next_val, next_sel)) =
                    self.field_redo.get_mut(&field_id).and_then(Vec::pop)
                {
                    let cur_val = self
                        .field_values
                        .get(&field_id)
                        .cloned()
                        .unwrap_or_default();
                    let cur_sel = self
                        .field_selections
                        .get(&field_id)
                        .copied()
                        .unwrap_or_else(|| Selection::collapsed(cur_val.len()));
                    let undo = self.field_undo.entry(field_id.clone()).or_default();
                    if undo.len() >= MAX_FIELD_UNDO_DEPTH {
                        undo.remove(0);
                    }
                    undo.push((cur_val, cur_sel));
                    self.apply_field_edit_raw(&field_id, next_val, next_sel, false, window, cx);
                }
                return;
            }

            // Leave plain printable keys to GPUI's EntityInputHandler so OS IME and
            // simulated text input deliver characters through `replace_text_in_range`.
            if !ev.keystroke.modifiers.control
                && !ev.keystroke.modifiers.platform
                && !ev.keystroke.modifiers.alt
                && ev.keystroke.key_char.is_some()
                && !matches!(
                    ev.keystroke.key.as_str(),
                    "enter" | "escape" | "tab" | "backspace" | "delete"
                )
            {
                return;
            }

            let Some(stroke) = map_keystroke(&ev.keystroke) else {
                return;
            };
            let is_multiline = self
                .field_multiline
                .get(&field_id)
                .copied()
                .unwrap_or(false);

            // Escape hatches forward directly to the application as `Input::Key`.
            let escapes_field = matches!(
                stroke,
                Stroke::Decline | Stroke::Tab | Stroke::BackTab | Stroke::Interrupt
            ) || (!is_multiline && stroke == Stroke::Enter)
                || (is_multiline
                    && matches!(
                        stroke,
                        Stroke::Chord(Mods { control: true, .. }, Key::Enter)
                            | Stroke::Chord(Mods { command: true, .. }, Key::Enter)
                    ));
            if escapes_field {
                cx.stop_propagation();
                self.dispatch(Input::Key(stroke), Some(window), cx);
                return;
            }

            // Grapheme-safe local editing for Backspace, Delete, Left, Right, Home, End, etc.
            let is_field_edit_stroke = matches!(
                stroke,
                Stroke::Backspace
                    | Stroke::Delete
                    | Stroke::Left
                    | Stroke::Right
                    | Stroke::Home
                    | Stroke::End
            ) || (is_multiline
                && matches!(stroke, Stroke::Enter | Stroke::Up | Stroke::Down))
                || matches!(
                    stroke,
                    Stroke::Chord(
                        _,
                        Key::Left
                            | Key::Right
                            | Key::Home
                            | Key::End
                            | Key::Backspace
                            | Key::Delete
                    )
                )
                || (is_multiline && matches!(stroke, Stroke::Chord(_, Key::Up | Key::Down)));

            if is_field_edit_stroke {
                cx.stop_propagation();
                let cur_val = self
                    .field_values
                    .get(&field_id)
                    .cloned()
                    .unwrap_or_default();
                let cur_sel = self
                    .field_selections
                    .get(&field_id)
                    .copied()
                    .unwrap_or_else(|| Selection::collapsed(cur_val.len()));
                if is_multiline {
                    let mut area = TextAreaState::default();
                    area.set(&cur_val, cur_sel);
                    if area.press(stroke) {
                        let next_val = area.value().to_string();
                        let next_sel = area.selection();
                        self.apply_field_edit(&field_id, next_val, next_sel, window, cx);
                    }
                } else {
                    let mut tf = TextField::default();
                    tf.set(&cur_val, cur_sel);
                    if matches!(tf.press(stroke), Edit::Editing) {
                        let next_val = tf.value().to_string();
                        let next_sel = tf.selection();
                        self.apply_field_edit(&field_id, next_val, next_sel, window, cx);
                    }
                }
                return;
            }
        }

        if let Some(stroke) = map_keystroke(&ev.keystroke) {
            cx.stop_propagation();
            self.dispatch(Input::Key(stroke), Some(window), cx);
        }
    }

    fn record_frame(&mut self, duration: Duration) {
        if self.first_paint.get().is_none() {
            self.first_paint.set(Some(self.started_at.elapsed()));
        }
        if self.frame_times.len() >= FRAME_RING_CAP {
            self.frame_times.remove(0);
        }
        self.frame_times.push(duration);
    }

    fn current_view(&self, window: &GpuiWindow) -> View {
        let width = f32::from(window.viewport_size().width);
        View {
            posture: Posture::Desktop,
            beside: width >= 900.0,
            glyphs: Glyphs::Unicode,
            motion: Motion::Moves,
        }
    }

    fn render_element(
        &mut self,
        el: &Element,
        window: &mut GpuiWindow,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        match el {
            Element::Text { role, lines, .. } => {
                let mut col = div().flex().flex_col();
                let font_size = role_px(&theme, *role);
                let bold = matches!(
                    role,
                    TypeRole::Title1 | TypeRole::Title2 | TypeRole::Title3 | TypeRole::Label
                );
                let line_ctx = self.line_render_ctx();
                for line in lines {
                    col = col.child(render_line(line, &theme, font_size, bold, line_ctx));
                }
                col.into_any_element()
            }
            Element::Stack {
                axis,
                gap,
                children,
                ..
            } => {
                let mut container = div().flex().gap(px(space_px(&theme, *gap)));
                container = match axis {
                    Axis::Vertical => container.flex_col(),
                    Axis::Horizontal => container.flex_row().items_center(),
                };
                for child in children {
                    container = container.child(self.render_element(child, window, cx));
                }
                container.into_any_element()
            }
            Element::Table {
                columns,
                show_head,
                rows,
                accessible_only,
                ..
            } => {
                if *accessible_only {
                    return div().w(px(0.0)).h(px(0.0)).into_any_element();
                }
                let mut table = div().flex().flex_col().gap(px(4.0));
                if *show_head && !columns.is_empty() {
                    let mut head = div()
                        .flex()
                        .flex_row()
                        .gap(px(12.0))
                        .border_b_1()
                        .border_color(hsla(theme.page.rule))
                        .pb(px(4.0));
                    for col in columns {
                        head = head.child(
                            div()
                                .flex_1()
                                .text_size(px(role_px(&theme, TypeRole::Caption)))
                                .text_color(hsla(theme.tones.muted))
                                .child(col.title.clone()),
                        );
                    }
                    table = table.child(head);
                }
                let line_ctx = self.line_render_ctx();
                for row in rows {
                    let mut tr = div().flex().flex_row().gap(px(12.0));
                    for cell in row {
                        tr = tr.child(
                            div()
                                .flex_1()
                                .child(render_line(cell, &theme, BODY_PX, false, line_ctx)),
                        );
                    }
                    table = table.child(tr);
                }
                table.into_any_element()
            }
            Element::Panel {
                title,
                frame,
                padding,
                child,
            } => {
                let bg = match frame {
                    PanelFrame::Tinted => hsla(theme.fills.tint),
                    PanelFrame::Plain => hsla(theme.page.ground),
                    PanelFrame::Bordered | PanelFrame::Accent(_) => hsla(theme.page.panel),
                };
                let mut panel = div()
                    .flex()
                    .flex_col()
                    .gap(px(space_px(&theme, Space::Sm)))
                    .p(px(space_px(&theme, *padding)))
                    .bg(bg)
                    .rounded(px(6.0));
                if !matches!(frame, PanelFrame::Plain) {
                    panel = panel.border_1().border_color(hsla(theme.page.rule));
                }
                if let Some(t) = title {
                    panel = panel.child(
                        div()
                            .text_size(px(role_px(&theme, TypeRole::Label)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hsla(theme.tones.muted))
                            .child(t.clone()),
                    );
                }
                panel
                    .child(self.render_element(child, window, cx))
                    .into_any_element()
            }
            Element::Rule { label, .. } => {
                let mut r = div()
                    .w_full()
                    .border_t_1()
                    .border_color(hsla(theme.page.rule))
                    .my(px(4.0));
                if let Some(lbl) = label {
                    r = r.child(
                        div()
                            .text_size(px(role_px(&theme, TypeRole::Caption)))
                            .text_color(hsla(theme.tones.muted))
                            .child(lbl.clone()),
                    );
                }
                r.into_any_element()
            }
            Element::Pill { label, tone } => div()
                .px(px(8.0))
                .py(px(2.0))
                .rounded(px(999.0))
                .bg(hsla(theme.page.wash))
                .text_color(tone_color(&theme, *tone))
                .text_size(px(role_px(&theme, TypeRole::Caption)))
                .child(label.clone())
                .into_any_element(),
            Element::Status { mark, label } => div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .text_color(tone_color(&theme, mark.tone()))
                .child(format!("{} {label}", Glyphs::Unicode.mark(*mark)))
                .into_any_element(),
            Element::Bar { label, segments } => {
                let total = segments.iter().map(|s| s.count).sum::<u64>().max(1);
                let mut bar = div()
                    .id(SharedString::from(format!("bar-{label}")))
                    .flex()
                    .flex_row()
                    .w_full()
                    .h(px(10.0))
                    .gap(px(1.0))
                    .rounded(px(3.0))
                    .bg(hsla(theme.page.wash))
                    .role(AkRole::Image)
                    .aria_label(label.clone());
                for seg in segments {
                    let frac = (seg.count as f32 / total as f32).max(0.02);
                    bar = bar.child(
                        div()
                            .h_full()
                            .flex_grow(1.0)
                            .w(px(frac * 200.0))
                            .bg(tone_color(&theme, seg.tone)),
                    );
                }
                bar.into_any_element()
            }
            Element::Spark {
                label,
                values,
                tone,
            } => {
                let vals = values.clone();
                let color = tone_color(&theme, *tone);
                div()
                    .id(SharedString::from(format!("spark-{label}")))
                    .w(px((vals.len().max(2) as f32) * 8.0))
                    .h(px(24.0))
                    .role(AkRole::Image)
                    .aria_label(label.clone())
                    .child(canvas(
                        move |_, _, _| {},
                        move |bounds, _, window, _| {
                            let max_v = vals
                                .iter()
                                .copied()
                                .fold(0.0f64, f64::max)
                                .max(f64::EPSILON);
                            let mut path = PathBuilder::stroke(px(2.0));
                            for (i, v) in vals.iter().enumerate() {
                                let x = bounds.origin.x + px((i as f32) * 8.0 + 4.0);
                                let y = bounds.origin.y + bounds.size.height
                                    - px((*v / max_v) as f32 * 20.0 + 2.0);
                                if i == 0 {
                                    path.move_to(point(x, y));
                                } else {
                                    path.line_to(point(x, y));
                                }
                            }
                            if let Ok(built) = path.build() {
                                window.paint_path(built, color);
                            }
                        },
                    ))
                    .into_any_element()
            }
            Element::SummaryStrip {
                part,
                label,
                denominator,
                segments,
                ..
            } => {
                let denom = (*denominator).max(1);
                let mut wrap = div()
                    .id(SharedString::from(part.as_str().to_string()))
                    .role(AkRole::Group)
                    .aria_label(format!("{label} (total {denominator})"))
                    .flex()
                    .flex_col()
                    .gap(px(4.0));
                let mut track = div().flex().flex_row().w_full().h(px(12.0)).gap(px(2.0));
                for (i, seg) in segments.iter().enumerate() {
                    let seg_part = seg
                        .part
                        .clone()
                        .unwrap_or_else(|| part.child(&format!("s{i}")));
                    let frac = (seg.count as f32 / denom as f32).max(0.03);
                    let click_part = seg_part.clone();
                    let mut seg_el = div()
                        .id(SharedString::from(seg_part.as_str().to_string()))
                        .role(AkRole::Button)
                        .aria_label(format!("{}: {}", seg.label, seg.count))
                        .h_full()
                        .w(px(frac * 240.0))
                        .bg(tone_color(&theme, seg.tone))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, win, cx| {
                                cx.stop_propagation();
                                this.active_field = None;
                                this.composing_range = None;
                                this.open_select = None;
                                this.dispatch(Input::Pick(click_part.clone()), Some(win), cx);
                            }),
                        );
                    if let Some(real_part) = &seg.part {
                        seg_el = self.attach_context_click(real_part.clone(), seg_el, cx);
                        seg_el = self.track_bounds(real_part.as_str(), seg_el);
                    }
                    track = track.child(seg_el);
                }
                wrap = wrap
                    .child(
                        div()
                            .text_size(px(role_px(&theme, TypeRole::Caption)))
                            .text_color(hsla(theme.tones.muted))
                            .child(format!("{label} (total {denominator})")),
                    )
                    .child(track);
                wrap = self.attach_context_click(part.clone(), wrap, cx);
                wrap = self.track_bounds(part.as_str(), wrap);
                wrap.into_any_element()
            }
            Element::Chart {
                part,
                label,
                unit,
                denominator,
                data,
                ..
            } => {
                let max_v = data
                    .iter()
                    .map(|d| d.value)
                    .fold(0.0f64, f64::max)
                    .max(f64::EPSILON);
                let mut fig = div()
                    .id(SharedString::from(part.as_str().to_string()))
                    .role(AkRole::Figure)
                    .aria_label(format!("{label} ({unit}, n={denominator})"))
                    .flex()
                    .flex_col()
                    .gap(px(4.0));
                fig = fig.child(
                    div()
                        .text_size(px(role_px(&theme, TypeRole::Label)))
                        .child(format!("{label} ({unit}, n={denominator})")),
                );
                for (i, d) in data.iter().enumerate() {
                    let row_part = d
                        .part
                        .clone()
                        .unwrap_or_else(|| part.child(&format!("d{i}")));
                    let bar_w = ((d.value / max_v) as f32 * 180.0).max(6.0);
                    let click_part = row_part.clone();
                    let mut row_el = div()
                        .id(SharedString::from(row_part.as_str().to_string()))
                        .role(AkRole::Button)
                        .aria_label(format!("{}: {}", d.label, d.detail))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, win, cx| {
                                cx.stop_propagation();
                                this.active_field = None;
                                this.composing_range = None;
                                this.open_select = None;
                                this.dispatch(Input::Pick(click_part.clone()), Some(win), cx);
                            }),
                        )
                        .child(div().w(px(96.0)).child(d.label.clone()))
                        .child(
                            div()
                                .h(px(10.0))
                                .w(px(bar_w))
                                .bg(tone_color(&theme, d.tone)),
                        )
                        .child(
                            div()
                                .text_size(px(role_px(&theme, TypeRole::Caption)))
                                .text_color(hsla(theme.tones.muted))
                                .child(d.detail.clone()),
                        );
                    if let Some(real_part) = &d.part {
                        row_el = self.attach_context_click(real_part.clone(), row_el, cx);
                        row_el = self.track_bounds(real_part.as_str(), row_el);
                    }
                    fig = fig.child(row_el);
                }
                fig = self.attach_context_click(part.clone(), fig, cx);
                fig = self.track_bounds(part.as_str(), fig);
                fig.into_any_element()
            }
            Element::Tree { branches } => render_tree(branches, &theme, 0, self.line_render_ctx()),
            Element::Code {
                part,
                title,
                caption,
                lines,
                ..
            } => {
                let mut fig = div()
                    .id(SharedString::from(part.as_str().to_string()))
                    .w_full()
                    .flex()
                    .flex_col()
                    .bg(hsla(theme.fills.code))
                    .border_1()
                    .border_color(hsla(theme.page.rule))
                    .rounded(px(4.0))
                    .p(px(8.0));
                if let Some(hdr) = title.as_ref().or(caption.as_ref()) {
                    fig = fig.child(
                        div()
                            .text_size(px(role_px(&theme, TypeRole::Caption)))
                            .text_color(hsla(theme.tones.muted))
                            .mb(px(4.0))
                            .child(hdr.clone()),
                    );
                }
                let has_under = lines.iter().any(|r| r.under.is_some());
                if lines.len() > MAX_VIRTUAL_ROWS && !has_under {
                    let count = lines.len();
                    let list_id = SharedString::from(format!("{}/lines", part.as_str()));
                    let lines_owned = lines.clone();
                    let handle = self.sync_virtual_list_scroll(part.as_str(), None, count);
                    let list = uniform_list(
                        list_id,
                        count,
                        cx.processor(move |this, range: Range<usize>, window, cx| {
                            let cur_theme = this.theme;
                            range
                                .filter_map(|idx| {
                                    lines_owned.get(idx).map(|row| {
                                        this.render_code_row(row, &cur_theme, window, cx)
                                    })
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(&handle)
                    .w_full()
                    .h(px(420.0));
                    fig = fig.child(list);
                } else {
                    let mut body = div()
                        .id(SharedString::from(format!("{}/lines", part.as_str())))
                        .flex()
                        .flex_col();
                    if lines.len() > MAX_VIRTUAL_ROWS {
                        body = body.overflow_y_scroll().max_h(px(480.0));
                    }
                    for row in lines {
                        body = body.child(self.render_code_row(row, &theme, window, cx));
                    }
                    fig = fig.child(body);
                }
                fig = self.attach_context_click(part.clone(), fig, cx);
                fig = self.track_bounds(part.as_str(), fig);
                fig.into_any_element()
            }
            Element::Drawing { drawing } => {
                self.render_canvas_widget(PartId::new("drawing"), drawing, false, cx)
            }
            Element::Canvas { part, drawing, .. } => {
                self.render_canvas_widget(part.clone(), drawing, true, cx)
            }
            Element::Art { label, rows } => div()
                .id(SharedString::from(format!("art-{label}")))
                .role(AkRole::Image)
                .aria_label(label.clone())
                .text_size(px(role_px(&theme, TypeRole::Code)))
                .child(rows.join("\n"))
                .into_any_element(),
            Element::Group { role, label, child } => {
                let ak = match role {
                    GroupRole::Region => AkRole::Region,
                    GroupRole::Navigation => AkRole::Navigation,
                    GroupRole::Status => AkRole::Status,
                    GroupRole::Alert => AkRole::Alert,
                    GroupRole::List => AkRole::List,
                    GroupRole::Item => AkRole::ListItem,
                    GroupRole::Dialog => AkRole::Dialog,
                    GroupRole::Note => AkRole::Note,
                    GroupRole::Figure => AkRole::Figure,
                    GroupRole::Heading(_) => AkRole::Heading,
                };
                let mut g = div()
                    .id(SharedString::from(format!("group-{label}")))
                    .role(ak);
                if !label.is_empty() {
                    g = g.aria_label(label.clone());
                }
                g.child(self.render_element(child, window, cx))
                    .into_any_element()
            }
            Element::Fold {
                part,
                summary,
                open,
                body,
            } => {
                let default_open = *open;
                let is_open = self
                    .fold_open
                    .get(part.as_str())
                    .copied()
                    .unwrap_or(default_open);
                let toggle_key = part.as_str().to_string();
                let mut wrap = div()
                    .id(SharedString::from(part.as_str().to_string()))
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(hsla(theme.page.rule))
                    .rounded(px(4.0))
                    .p(px(6.0));
                let glyph = if is_open { "▾" } else { "▸" };
                wrap = wrap.child(
                    div()
                        .id(SharedString::from(format!("{}/summary", part.as_str())))
                        .role(AkRole::Button)
                        .aria_label(summary.clone())
                        .font_weight(FontWeight::SEMIBOLD)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.active_field = None;
                                this.composing_range = None;
                                this.open_select = None;
                                let cur = this
                                    .fold_open
                                    .get(&toggle_key)
                                    .copied()
                                    .unwrap_or(default_open);
                                this.fold_open.insert(toggle_key.clone(), !cur);
                                cx.notify();
                            }),
                        )
                        .child(format!("{glyph} {summary}")),
                );
                if is_open {
                    wrap = wrap.child(self.render_element(body, window, cx));
                }
                wrap = self.attach_context_click(part.clone(), wrap, cx);
                wrap = self.track_bounds(part.as_str(), wrap);
                wrap.into_any_element()
            }
            Element::Scroll {
                part, label, child, ..
            } => {
                let mut scroll = div()
                    .id(SharedString::from(part.as_str().to_string()))
                    .role(AkRole::Region)
                    .aria_label(label.clone())
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .child(self.render_element(child, window, cx));
                scroll = self.attach_context_click(part.clone(), scroll, cx);
                scroll = self.track_bounds(part.as_str(), scroll);
                scroll.into_any_element()
            }
            Element::List {
                part,
                label,
                sight,
                items,
            } => {
                // Windowed `uniform_list` for long lists while preserving real row
                // rendering, selection styling, click/context handlers, and `part_bounds`.
                if items.len() > MAX_VIRTUAL_ROWS {
                    let count = items.len();
                    let list_id = SharedString::from(part.as_str().to_string());
                    let items_owned = items.clone();
                    let handle = self.sync_virtual_list_scroll(part.as_str(), Some(*sight), count);
                    let list = uniform_list(
                        list_id,
                        count,
                        cx.processor(move |this, range: Range<usize>, window, cx| {
                            range
                                .filter_map(|idx| {
                                    items_owned
                                        .get(idx)
                                        .map(|item| this.render_element(item, window, cx))
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(&handle)
                    .w_full()
                    .h(px(420.0));
                    let mut wrap = div()
                        .id(SharedString::from(format!("{}-wrap", part.as_str())))
                        .role(AkRole::List)
                        .aria_label(label.clone())
                        .w_full()
                        .child(list);
                    wrap = self.attach_context_click(part.clone(), wrap, cx);
                    wrap = self.track_bounds(part.as_str(), wrap);
                    return wrap.into_any_element();
                }
                let mut list = div()
                    .id(SharedString::from(part.as_str().to_string()))
                    .role(AkRole::List)
                    .aria_label(label.clone())
                    .flex()
                    .flex_col()
                    .gap(px(2.0));
                for item in items {
                    list = list.child(self.render_element(item, window, cx));
                }
                list = self.attach_context_click(part.clone(), list, cx);
                list = self.track_bounds(part.as_str(), list);
                list.into_any_element()
            }
            Element::Stream {
                part,
                label,
                sight,
                rows,
            } => {
                if rows.len() > MAX_VIRTUAL_ROWS {
                    let count = rows.len();
                    let list_id = SharedString::from(part.as_str().to_string());
                    let rows_owned = rows.clone();
                    let handle = self.sync_virtual_list_scroll(part.as_str(), Some(*sight), count);
                    let list = uniform_list(
                        list_id,
                        count,
                        cx.processor(move |this, range: Range<usize>, window, cx| {
                            range
                                .filter_map(|idx| {
                                    rows_owned
                                        .get(idx)
                                        .map(|row| this.render_element(row, window, cx))
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(&handle)
                    .w_full()
                    .h(px(420.0));
                    let mut wrap = div()
                        .id(SharedString::from(format!("{}-wrap", part.as_str())))
                        .role(AkRole::Log)
                        .aria_label(label.clone())
                        .w_full()
                        .child(list);
                    wrap = self.attach_context_click(part.clone(), wrap, cx);
                    wrap = self.track_bounds(part.as_str(), wrap);
                    return wrap.into_any_element();
                }
                let mut stream = div()
                    .id(SharedString::from(part.as_str().to_string()))
                    .role(AkRole::Log)
                    .aria_label(label.clone())
                    .flex()
                    .flex_col()
                    .gap(px(2.0));
                for row in rows {
                    stream = stream.child(self.render_element(row, window, cx));
                }
                stream = self.attach_context_click(part.clone(), stream, cx);
                stream = self.track_bounds(part.as_str(), stream);
                stream.into_any_element()
            }
            Element::Split {
                part,
                ratio_percent,
                collapse_at_ch,
                primary,
                secondary,
                ..
            } => {
                let vw = f32::from(window.viewport_size().width);
                let collapse_px = f32::from(*collapse_at_ch) * 8.0;
                let ratio = self
                    .split_ratios
                    .get(part.as_str())
                    .copied()
                    .unwrap_or(*ratio_percent)
                    .clamp(15, 85);
                let mut split = div()
                    .id(SharedString::from(part.as_str().to_string()))
                    .flex()
                    .gap(px(12.0));
                if vw < collapse_px {
                    split = split.flex_col();
                } else {
                    split = split.flex_row();
                }
                let p_el = self.render_element(primary, window, cx);
                let s_el = self.render_element(secondary, window, cx);
                let split = split
                    .child(
                        div()
                            .flex_grow(1.0)
                            .w(px(vw * (f32::from(ratio) / 100.0)))
                            .child(p_el),
                    )
                    .child(div().flex_1().child(s_el));
                let split = self.attach_context_click(part.clone(), split, cx);
                let split = self.track_bounds(part.as_str(), split);
                split.into_any_element()
            }
            Element::Grid { gap, children, .. } => {
                let mut grid = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(space_px(&theme, *gap)));
                for child in children {
                    grid = grid.child(self.render_element(child, window, cx));
                }
                grid.into_any_element()
            }
            Element::Button {
                part,
                label,
                stroke,
                primary,
            } => {
                let s = *stroke;
                let key_text = s.label(Glyphs::Unicode);
                let pid = part.as_str().to_string();
                let mut btn = div()
                    .id(SharedString::from(pid.clone()))
                    .role(AkRole::Button)
                    .aria_label(label.clone())
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(hsla(if *primary {
                        theme.tones.needs_you
                    } else {
                        theme.page.rule
                    }))
                    .bg(hsla(if *primary {
                        theme.fills.tint
                    } else {
                        theme.page.panel
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, win, cx| {
                            cx.stop_propagation();
                            this.active_field = None;
                            this.composing_range = None;
                            this.open_select = None;
                            this.focused_part = Some(pid.clone());
                            this.dispatch(Input::Key(s), Some(win), cx);
                        }),
                    )
                    .child(format!("[{key_text}] {label}"));
                btn = self.attach_context_click(part.clone(), btn, cx);
                btn = self.track_bounds(part.as_str(), btn);
                btn.into_any_element()
            }
            Element::Pick {
                part,
                label,
                selected,
                content,
            } => {
                let pid = part.clone();
                let pid_str = part.as_str().to_string();
                let inner = self.render_element(content, window, cx);
                let mut row = div()
                    .id(SharedString::from(pid_str.clone()))
                    .role(AkRole::ListItem)
                    .aria_label(label.clone())
                    .px(px(6.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, win, cx| {
                            cx.stop_propagation();
                            this.active_field = None;
                            this.composing_range = None;
                            this.open_select = None;
                            this.focused_part = Some(pid.as_str().to_string());
                            this.dispatch(Input::Pick(pid.clone()), Some(win), cx);
                        }),
                    )
                    .child(inner);
                if *selected {
                    row = row.bg(hsla(theme.fills.selection));
                }
                row = self.attach_context_click(part.clone(), row, cx);
                row = self.track_bounds(&pid_str, row);
                row.into_any_element()
            }
            Element::Field {
                part,
                label,
                value,
                selection,
                hint,
                multiline,
            } => {
                let pid = part.as_str().to_string();
                let is_active = self.active_field.as_deref() == Some(pid.as_str());
                let is_composing_this = is_active && self.composing_range.is_some();
                // IME composition invariant: never overwrite the live preedit buffer
                // during render while composition is active on this field.
                if !is_composing_this {
                    let prev_val = self.field_values.get(&pid).map(String::as_str);
                    let prev_same_value = prev_val == Some(value.as_str());
                    if prev_val.is_some() && !prev_same_value {
                        // External reset or record switch on the same PartId invalidates
                        // prior host-local undo/redo snapshots.
                        self.field_undo.remove(&pid);
                        self.field_redo.remove(&pid);
                    }
                    let prev_sel = self.field_selections.get(&pid).copied();
                    self.field_values.insert(pid.clone(), value.clone());
                    let preserve_non_empty_sel = is_active
                        && prev_same_value
                        && selection.is_empty()
                        && prev_sel.is_some_and(|ps| !ps.is_empty() && ps.head == selection.head);
                    if !preserve_non_empty_sel {
                        self.field_selections.insert(pid.clone(), *selection);
                    }
                }
                let live_value = self
                    .field_values
                    .get(&pid)
                    .cloned()
                    .unwrap_or_else(|| value.clone());
                let live_selection = self
                    .field_selections
                    .get(&pid)
                    .copied()
                    .unwrap_or(*selection);

                let content_el = render_field_content(
                    &live_value,
                    live_selection,
                    hint,
                    *multiline,
                    is_active,
                    &theme,
                );
                let click_pid = pid.clone();
                let mut field_box = div()
                    .id(SharedString::from(pid.clone()))
                    .role(if *multiline {
                        AkRole::MultilineTextInput
                    } else {
                        AkRole::TextInput
                    })
                    .aria_label(label.clone())
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .p(px(6.0))
                    .min_h(px(if *multiline { 72.0 } else { 42.0 }))
                    .bg(hsla(theme.page.panel))
                    .border_1()
                    .border_color(hsla(if is_active {
                        theme.page.focus
                    } else {
                        theme.page.rule
                    }))
                    .rounded(px(4.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, win, cx| {
                            cx.stop_propagation();
                            this.open_select = None;
                            this.composing_range = None;
                            this.active_field = Some(click_pid.clone());
                            this.focused_part = Some(click_pid.clone());
                            this.dispatch(
                                Input::Focus(PartId::new(click_pid.clone())),
                                Some(win),
                                cx,
                            );
                        }),
                    )
                    .child(
                        div()
                            .text_size(px(role_px(&theme, TypeRole::Caption)))
                            .text_color(hsla(theme.tones.muted))
                            .child(label.clone()),
                    )
                    .child(content_el);
                let map = Rc::clone(&self.part_bounds);
                let gens = Rc::clone(&self.part_bounds_gen);
                let frame_gen = self.frame_gen;
                let key = pid.clone();
                let focus_for_ime = self.focus.clone();
                let entity_for_ime = cx.entity();
                field_box = self.attach_context_click(part.clone(), field_box, cx);
                field_box = field_box.relative().child(
                    canvas(
                        move |bounds, _, _| {
                            map.borrow_mut().insert(key.clone(), bounds);
                            gens.borrow_mut().insert(key.clone(), frame_gen);
                        },
                        move |bounds, _, window, cx| {
                            if is_active {
                                window.handle_input(
                                    &focus_for_ime,
                                    ElementInputHandler::new(bounds, entity_for_ime.clone()),
                                    cx,
                                );
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                );
                field_box.into_any_element()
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
                let pid_str = part.as_str().to_string();
                let has_selection =
                    !selected.is_empty() && options.iter().any(|o| o.value == *selected);
                let mut wrap = div().flex().flex_col().gap(px(4.0)).child(
                    div()
                        .text_size(px(role_px(&theme, TypeRole::Label)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hsla(theme.page.ink))
                        .child(label.clone()),
                );

                match style {
                    SelectStyle::Chips => {
                        let is_focused = self.focused_part.as_deref() == Some(pid_str.as_str());
                        let mut group = div()
                            .id(SharedString::from(pid_str.clone()))
                            .role(AkRole::RadioGroup)
                            .aria_label(label.clone())
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(6.0))
                            .p(px(2.0))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(if is_focused {
                                hsla(theme.page.focus)
                            } else {
                                gpui::transparent_black()
                            });
                        for (idx, opt) in options.iter().enumerate() {
                            let is_sel = has_selection && opt.value == *selected;
                            let chip_pid = format!("{pid_str}/opt-{idx}");
                            let click_part = part.clone();
                            let click_pid_str = pid_str.clone();
                            let click_val = opt.value.clone();
                            let mut chip = div()
                                .id(SharedString::from(chip_pid.clone()))
                                .role(AkRole::RadioButton)
                                .aria_label(opt.label.clone())
                                .px(px(10.0))
                                .py(px(4.0))
                                .rounded(px(999.0))
                                .border_1()
                                .border_color(hsla(if is_sel {
                                    theme.page.focus
                                } else {
                                    theme.page.rule
                                }))
                                .bg(hsla(if is_sel {
                                    theme.fills.selection
                                } else {
                                    theme.page.panel
                                }))
                                .text_color(hsla(if is_sel {
                                    theme.tones.strong
                                } else {
                                    theme.page.ink
                                }))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, win, cx| {
                                        cx.stop_propagation();
                                        this.active_field = None;
                                        this.composing_range = None;
                                        this.open_select = None;
                                        this.focused_part = Some(click_pid_str.clone());
                                        this.dispatch(
                                            Input::Select {
                                                field: click_part.clone(),
                                                value: click_val.clone(),
                                            },
                                            Some(win),
                                            cx,
                                        );
                                    }),
                                )
                                .child(opt.label.clone());
                            if is_sel {
                                chip = chip.font_weight(FontWeight::SEMIBOLD);
                            }
                            chip = self.track_bounds(&chip_pid, chip);
                            group = group.child(chip);
                        }
                        group = self.attach_context_click(part.clone(), group, cx);
                        group = self.track_bounds(&pid_str, group);
                        wrap = wrap.child(group);
                        if !has_selection
                            && let Some(p) = placeholder.as_deref().filter(|s| !s.is_empty())
                        {
                            wrap = wrap.child(
                                div()
                                    .text_size(px(role_px(&theme, TypeRole::Caption)))
                                    .text_color(hsla(theme.tones.muted))
                                    .child(p.to_string()),
                            );
                        }
                    }
                    SelectStyle::Dropdown => {
                        let is_open = self.open_select.as_deref() == Some(pid_str.as_str());
                        let is_focused = self.focused_part.as_deref() == Some(pid_str.as_str());
                        let selected_idx = options
                            .iter()
                            .position(|o| has_selection && o.value == *selected)
                            .unwrap_or(0);
                        let shown_label = if has_selection {
                            options
                                .iter()
                                .find(|o| o.value == *selected)
                                .map_or_else(|| selected.clone(), |o| o.label.clone())
                        } else {
                            placeholder
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .unwrap_or("—")
                                .to_string()
                        };
                        let chevron = if is_open { "▴" } else { "▾" };
                        let toggle_pid = pid_str.clone();
                        let mut trigger = div()
                            .id(SharedString::from(pid_str.clone()))
                            .role(AkRole::ComboBox)
                            .aria_label(label.clone())
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .px(px(8.0))
                            .py(px(5.0))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(hsla(if is_open || is_focused {
                                theme.page.focus
                            } else {
                                theme.page.rule
                            }))
                            .bg(hsla(theme.page.panel))
                            .text_color(hsla(if has_selection {
                                theme.page.ink
                            } else {
                                theme.tones.muted
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, win, cx| {
                                    cx.stop_propagation();
                                    this.active_field = None;
                                    this.composing_range = None;
                                    this.focused_part = Some(toggle_pid.clone());
                                    if this.open_select.as_deref() == Some(toggle_pid.as_str()) {
                                        this.open_select = None;
                                    } else {
                                        this.open_select = Some(toggle_pid.clone());
                                        this.open_select_index = selected_idx;
                                    }
                                    this.dispatch(
                                        Input::Focus(PartId::new(toggle_pid.clone())),
                                        Some(win),
                                        cx,
                                    );
                                }),
                            )
                            .child(shown_label)
                            .child(div().text_color(hsla(theme.tones.muted)).child(chevron));
                        trigger = self.attach_context_click(part.clone(), trigger, cx);
                        trigger = self.track_bounds(&pid_str, trigger);
                        wrap = wrap.child(trigger);

                        if is_open {
                            let mut menu = div()
                                .id(SharedString::from(format!("{pid_str}/menu")))
                                .role(AkRole::ListBox)
                                .aria_label(format!("{label} options"))
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .p(px(4.0))
                                .rounded(px(4.0))
                                .border_1()
                                .border_color(hsla(theme.page.focus))
                                .bg(hsla(theme.page.panel))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
                            for (idx, opt) in options.iter().enumerate() {
                                let is_sel = has_selection && opt.value == *selected;
                                let is_highlighted = idx == self.open_select_index;
                                let opt_pid = format!("{pid_str}/opt-{idx}");
                                let click_part = part.clone();
                                let click_pid_str = pid_str.clone();
                                let click_val = opt.value.clone();
                                let mut row = div()
                                    .id(SharedString::from(opt_pid.clone()))
                                    .role(AkRole::ListBoxOption)
                                    .aria_label(opt.label.clone())
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .rounded(px(3.0))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, win, cx| {
                                            cx.stop_propagation();
                                            this.active_field = None;
                                            this.composing_range = None;
                                            this.open_select = None;
                                            this.focused_part = Some(click_pid_str.clone());
                                            this.dispatch(
                                                Input::Select {
                                                    field: click_part.clone(),
                                                    value: click_val.clone(),
                                                },
                                                Some(win),
                                                cx,
                                            );
                                        }),
                                    )
                                    .child(opt.label.clone());
                                if is_sel || is_highlighted {
                                    row = row
                                        .bg(hsla(theme.fills.selection))
                                        .text_color(hsla(theme.tones.strong));
                                }
                                if is_sel {
                                    row = row.font_weight(FontWeight::SEMIBOLD);
                                }
                                row = self.track_bounds(&opt_pid, row);
                                menu = menu.child(row);
                            }
                            // Float the open menu in a `deferred()` anchored overlay so opening
                            // a dropdown causes zero flow layout shift to elements below.
                            let overlay_menu =
                                if let Some(trigger_bounds) = self.bounds_of(&pid_str) {
                                    anchored()
                                        .anchor(Anchor::TopLeft)
                                        .attach(trigger_bounds, Anchor::BottomLeft)
                                        .offset(point(px(0.0), px(4.0)))
                                        .child(menu.min_w(trigger_bounds.size.width))
                                } else {
                                    anchored()
                                        .anchor(Anchor::TopLeft)
                                        .snap_to_window_with_margin(px(8.0))
                                        .child(menu)
                                };
                            wrap = wrap.child(deferred(overlay_menu).with_priority(2));
                        }
                    }
                }

                if let Some(h) = hint.as_deref().filter(|s| !s.is_empty()) {
                    wrap = wrap.child(
                        div()
                            .text_size(px(role_px(&theme, TypeRole::Caption)))
                            .text_color(hsla(theme.tones.muted))
                            .child(h.to_string()),
                    );
                }
                wrap.into_any_element()
            }
            Element::Toggle {
                part,
                label,
                hint,
                checked,
            } => {
                let pid = part.clone();
                let pid_str = part.as_str().to_string();
                let next_checked = !*checked;
                let thumb =
                    div()
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded(px(999.0))
                        .bg(hsla(if *checked {
                            theme.fills.pill_ink
                        } else {
                            theme.tones.muted
                        }));
                let mut track = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w(px(36.0))
                    .h(px(20.0))
                    .p(px(2.0))
                    .rounded(px(999.0))
                    .border_1()
                    .border_color(hsla(if *checked {
                        theme.tones.done
                    } else {
                        theme.page.rule
                    }))
                    .bg(hsla(if *checked {
                        theme.tones.done
                    } else {
                        theme.page.wash
                    }));
                track = if *checked {
                    track.justify_end()
                } else {
                    track.justify_start()
                };
                track = track.child(thumb);

                let mut text_col = div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(div().text_color(hsla(theme.page.ink)).child(label.clone()));
                if let Some(h) = hint.as_deref().filter(|s| !s.is_empty()) {
                    text_col = text_col.child(
                        div()
                            .text_size(px(role_px(&theme, TypeRole::Caption)))
                            .text_color(hsla(theme.tones.muted))
                            .child(h.to_string()),
                    );
                }

                let is_focused = self.focused_part.as_deref() == Some(pid_str.as_str());
                let click_pid_str = pid_str.clone();
                let mut tog = div()
                    .id(SharedString::from(pid_str.clone()))
                    .role(AkRole::Switch)
                    .aria_label(label.clone())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(if is_focused {
                        hsla(theme.page.focus)
                    } else {
                        gpui::transparent_black()
                    });
                tog = tog
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, win, cx| {
                            cx.stop_propagation();
                            this.active_field = None;
                            this.composing_range = None;
                            this.open_select = None;
                            this.focused_part = Some(click_pid_str.clone());
                            this.dispatch(
                                Input::Toggle {
                                    field: pid.clone(),
                                    checked: next_checked,
                                },
                                Some(win),
                                cx,
                            );
                        }),
                    )
                    .child(track)
                    .child(text_col);
                tog = self.attach_context_click(part.clone(), tog, cx);
                tog = self.track_bounds(&pid_str, tog);
                tog.into_any_element()
            }
            Element::Copy { part, command } => {
                let cmd = command.clone();
                let mut copy_el = div()
                    .id(SharedString::from(part.as_str().to_string()))
                    .role(AkRole::Button)
                    .aria_label(format!("copy {command}"))
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .p(px(6.0))
                    .bg(hsla(theme.fills.code))
                    .rounded(px(4.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.active_field = None;
                            this.composing_range = None;
                            this.open_select = None;
                            cx.write_to_clipboard(ClipboardItem::new_string(cmd.clone()));
                        }),
                    )
                    .child(command.clone());
                copy_el = self.attach_context_click(part.clone(), copy_el, cx);
                copy_el = self.track_bounds(part.as_str(), copy_el);
                copy_el.into_any_element()
            }
            Element::Memo { child, .. } => self.render_element(child, window, cx),
        }
    }

    fn render_code_row(
        &mut self,
        row: &BoxCodeLine,
        theme: &Theme,
        window: &mut GpuiWindow,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let num = row.number.map_or_else(String::new, |n| format!("{n:>4} "));
        let num_el = div()
            .text_color(hsla(theme.tones.muted))
            .text_size(px(role_px(theme, TypeRole::Code)))
            .child(num);
        let line_el = render_line(
            &row.line,
            theme,
            role_px(theme, TypeRole::Code),
            false,
            self.line_render_ctx(),
        );
        let row_el: AnyElement = if let Some(row_part) = &row.part {
            let click_part = row_part.clone();
            let mut r = div()
                .id(SharedString::from(row_part.as_str().to_string()))
                .flex()
                .flex_row()
                .gap(px(6.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, win, cx| {
                        cx.stop_propagation();
                        this.active_field = None;
                        this.composing_range = None;
                        this.open_select = None;
                        this.focused_part = Some(click_part.as_str().to_string());
                        this.dispatch(Input::Pick(click_part.clone()), Some(win), cx);
                    }),
                );
            if row.marked {
                r = r.border_l_2().border_color(hsla(theme.tones.needs_you));
            }
            r = r.child(num_el).child(line_el);
            r = self.attach_context_click(row_part.clone(), r, cx);
            r = self.track_bounds(row_part.as_str(), r);
            r.into_any_element()
        } else {
            let mut r = div().flex().flex_row().gap(px(6.0));
            if row.marked {
                r = r.border_l_2().border_color(hsla(theme.tones.needs_you));
            }
            r.child(num_el).child(line_el).into_any_element()
        };
        if let Some(under) = &row.under {
            div()
                .flex()
                .flex_col()
                .child(row_el)
                .child(
                    div()
                        .pl(px(20.0))
                        .child(self.render_element(under, window, cx)),
                )
                .into_any_element()
        } else {
            row_el
        }
    }

    fn attach_context_click(
        &self,
        part: PartId,
        el: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        el.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _, win, cx| {
                cx.stop_propagation();
                let _ = this.dispatch_context(part.clone(), Some(win), cx);
            }),
        )
    }

    fn line_render_ctx(&self) -> LineRenderCtx<'_> {
        LineRenderCtx {
            part_bounds: &self.part_bounds,
            part_bounds_gen: &self.part_bounds_gen,
            frame_gen: self.frame_gen,
            link_seq: &self.link_seq,
        }
    }

    fn track_bounds(&self, part: &str, el: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
        let map = Rc::clone(&self.part_bounds);
        let gens = Rc::clone(&self.part_bounds_gen);
        let frame_gen = self.frame_gen;
        let key = part.to_string();
        el.relative().child(
            canvas(
                move |bounds, _, _| {
                    map.borrow_mut().insert(key.clone(), bounds);
                    gens.borrow_mut().insert(key.clone(), frame_gen);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
    }

    fn render_canvas_widget(
        &mut self,
        part: PartId,
        drawing: &PlacedDrawing,
        interactive: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = part.as_str().to_string();
        let entry = self.canvases.entry(key.clone()).or_default();
        *entry.last_drawing.borrow_mut() = Some(drawing.clone());
        let pan_x = entry.pan_x;
        let pan_y = entry.pan_y;
        let zoom = entry.zoom;
        let hovered = entry.hovered.clone();
        let rubber = entry.port_drag_from.clone();
        let bounds_cell = Rc::clone(&entry.bounds);
        let drawing_owned = drawing.clone();
        let theme = self.theme;
        let h_px = (drawing.height * CANVAS_SCALE + 60.0).clamp(180.0, 460.0);

        let down_key = key.clone();
        let move_key = key.clone();
        let up_key = key.clone();
        let wheel_key = key.clone();
        let down_part = part.clone();
        let up_part = part.clone();

        let bounds_map = Rc::clone(&self.part_bounds);
        let bounds_gens = Rc::clone(&self.part_bounds_gen);
        let frame_gen = self.frame_gen;
        let bounds_key = key.clone();
        let mut wrap = div()
            .id(SharedString::from(key))
            .role(AkRole::Region)
            .aria_label(drawing.summary.clone())
            .w_full()
            .h(px(h_px))
            .bg(hsla(theme.page.panel))
            .border_1()
            .border_color(hsla(theme.page.rule))
            .rounded(px(6.0))
            .child(
                canvas(
                    move |bounds, _, _| {
                        bounds_cell.set(Some(bounds));
                        bounds_map.borrow_mut().insert(bounds_key.clone(), bounds);
                        bounds_gens
                            .borrow_mut()
                            .insert(bounds_key.clone(), frame_gen);
                    },
                    move |bounds, _, window, cx| {
                        paint_placed_drawing(
                            &drawing_owned,
                            bounds,
                            pan_x,
                            pan_y,
                            zoom,
                            hovered.as_deref(),
                            rubber
                                .as_ref()
                                .map(|(_, x1, y1, x2, y2)| (*x1, *y1, *x2, *y2)),
                            &theme,
                            window,
                            cx,
                        );
                    },
                )
                .size_full(),
            );

        if interactive {
            wrap = self.attach_context_click(part.clone(), wrap, cx);
            wrap = wrap
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, win, cx| {
                        let Some(st) = this.canvases.get_mut(&down_key) else {
                            return;
                        };
                        if let Some((from_id, px_x, px_y)) = st.hit_port(ev.position) {
                            st.port_drag_from = Some((from_id, px_x, px_y, px_x, px_y));
                            cx.notify();
                            return;
                        }
                        if let Some(node_id) = st.hit_box(ev.position) {
                            this.dispatch(
                                Input::Canvas(
                                    down_part.clone(),
                                    CanvasInput::Pick(Some(Chosen::Node(node_id))),
                                ),
                                Some(win),
                                cx,
                            );
                        } else {
                            st.pan_last = Some(ev.position);
                        }
                    }),
                )
                .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                    let Some(st) = this.canvases.get_mut(&move_key) else {
                        return;
                    };
                    if let Some((from_id, sx, sy, _, _)) = st.port_drag_from.clone() {
                        if let Some((nx, ny)) = st.to_chart(ev.position) {
                            st.port_drag_from = Some((from_id, sx, sy, nx, ny));
                            cx.notify();
                        }
                        return;
                    }
                    if let Some(last) = st.pan_last {
                        st.pan_x += f32::from(ev.position.x - last.x);
                        st.pan_y += f32::from(ev.position.y - last.y);
                        st.pan_last = Some(ev.position);
                        cx.notify();
                    } else {
                        let next_hover = st.hit_box(ev.position);
                        if st.hovered != next_hover {
                            st.hovered = next_hover;
                            cx.notify();
                        }
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseUpEvent, win, cx| {
                        let (port_from, hit) = {
                            let Some(st) = this.canvases.get_mut(&up_key) else {
                                return;
                            };
                            st.pan_last = None;
                            let pf = st.port_drag_from.take();
                            let hit = st.hit_box(ev.position);
                            (pf, hit)
                        };
                        if let (Some((from_id, ..)), Some(to_id)) = (port_from, hit)
                            && from_id != to_id
                        {
                            this.dispatch(
                                Input::Canvas(
                                    up_part.clone(),
                                    CanvasInput::Connect {
                                        from: from_id,
                                        to: to_id,
                                    },
                                ),
                                Some(win),
                                cx,
                            );
                        } else {
                            cx.notify();
                        }
                    }),
                )
                .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _, cx| {
                    let Some(st) = this.canvases.get_mut(&wheel_key) else {
                        return;
                    };
                    let delta = ev.delta.pixel_delta(px(16.0));
                    let dy = f32::from(delta.y);
                    let factor = if dy > 0.0 { 1.1 } else { 0.9 };
                    st.zoom = (st.zoom * factor).clamp(0.25, 4.0);
                    cx.notify();
                }));
        }

        wrap.into_any_element()
    }

    fn render_overlay(
        &mut self,
        overlay: &OverlayBoxes,
        window: &mut GpuiWindow,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let body = self.render_element(&overlay.body, window, cx);
        let legend = overlay
            .legend
            .as_ref()
            .map(|l| self.render_element(l, window, cx));

        let mut card = div()
            .id(SharedString::from(format!("overlay-{}", overlay.title)))
            .role(AkRole::Dialog)
            .aria_label(overlay.title.clone())
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(16.0))
            .bg(hsla(theme.page.panel))
            .border_1()
            .border_color(hsla(theme.page.focus))
            .rounded(px(8.0))
            .child(
                div()
                    .text_size(px(role_px(&theme, TypeRole::Title2)))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(overlay.title.clone()),
            )
            .child(body);
        if let Some(leg) = legend {
            card = card.child(leg);
        }

        match &overlay.kind {
            OverlayKind::Drawer => div()
                .absolute()
                .top_0()
                .right_0()
                .bottom_0()
                .w(px(360.0))
                .child(card.size_full())
                .into_any_element(),
            OverlayKind::Popover { anchor } => {
                let viewport = window.viewport_size();
                let vw = f32::from(viewport.width).max(1.0);
                let vh = f32::from(viewport.height).max(1.0);
                let pop_w = POPOVER_WIDTH_PX.min((vw - 16.0).max(120.0));
                let pop_max_h = (vh - 16.0).max(80.0);
                let anchor_key = anchor.as_str().to_string();
                let sig = (anchor_key.clone(), vw.round() as i32, vh.round() as i32);
                if self.last_popover_sig.as_ref() != Some(&sig) {
                    self.last_popover_sig = Some(sig);
                    self.popover_refresh_budget.set(2);
                }
                let anchor_bounds = self.bounds_of(&anchor_key);
                let popover_size = self.bounds_of("overlay-popover").map_or_else(
                    || size(px(pop_w), px(POPOVER_FALLBACK_HEIGHT_PX.min(pop_max_h))),
                    |b| b.size,
                );
                let origin = compute_popover_origin(anchor_bounds, popover_size, viewport);

                let map = Rc::clone(&self.part_bounds);
                let gens = Rc::clone(&self.part_bounds_gen);
                let frame_gen = self.frame_gen;
                let refresh_budget = Rc::clone(&self.popover_refresh_budget);
                let tracked_card = card
                    .relative()
                    .max_h(px(pop_max_h))
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .child(
                        canvas(
                            move |bounds, window, _| {
                                let fresh_anchor = {
                                    let mut guard = map.borrow_mut();
                                    guard.insert("overlay-popover".to_string(), bounds);
                                    gens.borrow_mut()
                                        .insert("overlay-popover".to_string(), frame_gen);
                                    guard.get(&anchor_key).copied()
                                };
                                let recomputed =
                                    compute_popover_origin(fresh_anchor, bounds.size, viewport);
                                let shifted = (f32::from(recomputed.x - origin.x)).abs() > 1.0
                                    || (f32::from(recomputed.y - origin.y)).abs() > 1.0;
                                if shifted && refresh_budget.get() > 0 {
                                    refresh_budget.set(refresh_budget.get().saturating_sub(1));
                                    window.refresh();
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    );

                let backdrop = div()
                    .id("overlay-popover-backdrop")
                    .absolute()
                    .inset_0()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, win, cx| {
                            cx.stop_propagation();
                            this.dispatch(Input::Key(Stroke::Decline), Some(win), cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, ev: &MouseDownEvent, win, cx| {
                            cx.stop_propagation();
                            if let Some(part) = this.part_at(ev.position)
                                && this.dispatch_context(part, Some(win), cx)
                            {
                                return;
                            }
                            this.dispatch(Input::Key(Stroke::Decline), Some(win), cx);
                        }),
                    );

                div()
                    .absolute()
                    .inset_0()
                    .child(backdrop)
                    .child(
                        div()
                            .absolute()
                            .left(origin.x)
                            .top(origin.y)
                            .w(px(pop_w))
                            .child(tracked_card),
                    )
                    .into_any_element()
            }
            OverlayKind::Box | OverlayKind::Confirmation => div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(card.w(px(520.0)))
                .into_any_element(),
        }
    }
}

impl<A, P> EntityInputHandler for DesktopHost<A, P>
where
    A: App + 'static,
    P: Performs<A> + 'static,
{
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut GpuiWindow,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let field = self.active_field.as_ref()?;
        let text = self.field_values.get(field)?;
        let a = utf16_to_utf8(text, range_utf16.start);
        let b = utf16_to_utf8(text, range_utf16.end);
        let (start, end) = (a.min(b), a.max(b));
        *adjusted_range = Some(utf8_to_utf16(text, start)..utf8_to_utf16(text, end));
        Some(text[start..end].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut GpuiWindow,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let field = self.active_field.as_ref()?;
        let text = self.field_values.get(field)?;
        let sel = self
            .field_selections
            .get(field)
            .copied()
            .unwrap_or_else(|| Selection::collapsed(text.len()));
        let a = utf8_to_utf16(text, sel.anchor);
        let h = utf8_to_utf16(text, sel.head);
        Some(UTF16Selection {
            range: a.min(h)..a.max(h),
            reversed: h < a,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut GpuiWindow,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.composing_range.clone()
    }

    fn unmark_text(&mut self, window: &mut GpuiWindow, cx: &mut Context<Self>) {
        if self.composing_range.take().is_some()
            && let Some(field) = self.active_field.clone()
        {
            let value = self.field_values.get(&field).cloned().unwrap_or_default();
            let selection = self
                .field_selections
                .get(&field)
                .copied()
                .unwrap_or_else(|| Selection::collapsed(value.len()));
            if let Some((_, orig_val, orig_sel)) = self
                .composing_origin
                .take()
                .filter(|(id, _, _)| id == &field)
                && orig_val != value
            {
                self.push_field_undo(&field, orig_val, orig_sel);
            }
            self.dispatch(
                Input::Edit {
                    field: PartId::new(field),
                    value,
                    selection,
                },
                Some(window),
                cx,
            );
        } else {
            self.composing_origin = None;
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut GpuiWindow,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.active_field.clone() else {
            return;
        };
        let is_multiline = self.field_multiline.get(&field).copied().unwrap_or(false);
        let mut text = self.field_values.get(&field).cloned().unwrap_or_default();
        let sel = self
            .field_selections
            .get(&field)
            .copied()
            .unwrap_or_else(|| Selection::collapsed(text.len()));
        let (a, b) = match range_utf16 {
            Some(r) => (utf16_to_utf8(&text, r.start), utf16_to_utf8(&text, r.end)),
            None => match self.composing_range.take() {
                Some(mark) => (
                    utf16_to_utf8(&text, mark.start),
                    utf16_to_utf8(&text, mark.end),
                ),
                None => (
                    snap_grapheme(&text, sel.anchor.min(sel.head)),
                    snap_grapheme(&text, sel.anchor.max(sel.head)),
                ),
            },
        };
        let (start, end) = (a.min(b), a.max(b));
        let inserted = if is_multiline {
            new_text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            new_text.replace("\r\n", "\n").replace(['\r', '\n'], " ")
        };
        let prev_val = text.clone();
        text.replace_range(start..end, &inserted);
        let caret = snap_grapheme(&text, start + inserted.len());
        let (undo_val, undo_sel) = self
            .composing_origin
            .take()
            .filter(|(id, _, _)| id == &field)
            .map_or((prev_val, sel), |(_, ov, os)| (ov, os));
        if undo_val != text {
            self.push_field_undo(&field, undo_val, undo_sel);
        }
        self.composing_range = None;
        self.field_values.insert(field.clone(), text.clone());
        self.field_selections
            .insert(field.clone(), Selection::collapsed(caret));
        self.dispatch(
            Input::Edit {
                field: PartId::new(field),
                value: text,
                selection: Selection::collapsed(caret),
            },
            Some(window),
            cx,
        );
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut GpuiWindow,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.active_field.clone() else {
            return;
        };
        let mut text = self.field_values.get(&field).cloned().unwrap_or_default();
        let sel = self
            .field_selections
            .get(&field)
            .copied()
            .unwrap_or_else(|| Selection::collapsed(text.len()));
        if self.composing_range.is_none()
            || self
                .composing_origin
                .as_ref()
                .is_none_or(|(id, _, _)| id != &field)
        {
            self.composing_origin = Some((field.clone(), text.clone(), sel));
        }
        let (a, b) = match range_utf16 {
            Some(r) => (utf16_to_utf8(&text, r.start), utf16_to_utf8(&text, r.end)),
            None => match &self.composing_range {
                Some(mark) => (
                    utf16_to_utf8(&text, mark.start),
                    utf16_to_utf8(&text, mark.end),
                ),
                None => (
                    snap_grapheme(&text, sel.anchor.min(sel.head)),
                    snap_grapheme(&text, sel.anchor.max(sel.head)),
                ),
            },
        };
        let (start, end) = (a.min(b), a.max(b));
        text.replace_range(start..end, new_text);
        let mark_start = utf8_to_utf16(&text, start);
        let mark_end = utf8_to_utf16(&text, start + new_text.len());
        self.composing_range = (!new_text.is_empty()).then_some(mark_start..mark_end);
        if self.composing_range.is_none() {
            self.composing_origin = None;
        }
        let caret = new_selected_range_utf16.map_or(start + new_text.len(), |r| {
            snap_grapheme(&text, start + utf16_to_utf8(new_text, r.end))
        });
        self.field_values.insert(field.clone(), text);
        self.field_selections
            .insert(field, Selection::collapsed(caret));
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut GpuiWindow,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut GpuiWindow,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(0)
    }
}

impl<A, P> Render for DesktopHost<A, P>
where
    A: App + 'static,
    P: Performs<A> + 'static,
{
    fn render(&mut self, window: &mut GpuiWindow, cx: &mut Context<Self>) -> impl IntoElement {
        let frame_start = Instant::now();
        self.frame_gen = self.frame_gen.wrapping_add(1);
        self.link_seq.set(0);
        let view = self.current_view(window);
        let screen = self.turns.view(&view);
        self.sync_window_title(screen.title.as_deref(), window);
        let screen_boxes = screen.boxes(&self.boxes_ctx);
        let theme = self.theme;

        // Track rendered fields/selects/live bounds and honor programmatic `Screen.focus` changes.
        let controls = collect_screen_controls(&screen_boxes);
        self.field_multiline = controls.fields;
        self.rendered_selects = controls.selects;
        self.context_parts = controls.context_parts;
        let next_is_popover = matches!(
            screen_boxes.overlay.as_ref().map(|o| &o.kind),
            Some(OverlayKind::Popover { .. })
        );
        self.part_bounds.borrow_mut().retain(|key, _| {
            controls.live_bounds.contains(key) || (next_is_popover && key == "overlay-popover")
        });
        self.part_bounds_gen.borrow_mut().retain(|key, _| {
            controls.live_bounds.contains(key) || (next_is_popover && key == "overlay-popover")
        });
        self.list_scroll_handles
            .retain(|key, _| controls.live_bounds.contains(key));
        self.last_list_sights
            .retain(|key, _| controls.live_bounds.contains(key));
        self.scroll_offsets
            .retain(|key, _| controls.live_bounds.contains(key));
        self.field_undo
            .retain(|key, _| self.field_multiline.contains_key(key));
        self.field_redo
            .retain(|key, _| self.field_multiline.contains_key(key));
        if self.composing_range.is_none() {
            self.composing_origin = None;
        }
        if screen_boxes.focus != self.last_screen_focus {
            self.last_screen_focus = screen_boxes.focus.clone();
            if let Some(target) = &screen_boxes.focus {
                let pid = target.as_str().to_string();
                self.focused_part = Some(pid.clone());
                if self.field_multiline.contains_key(&pid) {
                    self.active_field = Some(pid);
                    self.composing_range = None;
                } else {
                    self.active_field = None;
                    self.composing_range = None;
                }
            } else {
                self.active_field = None;
                self.composing_range = None;
            }
        }
        if let Some(active) = &self.active_field
            && !self.field_multiline.contains_key(active)
        {
            self.active_field = None;
            self.composing_range = None;
        }
        if let Some(open) = &self.open_select
            && !self.rendered_selects.contains_key(open)
        {
            self.open_select = None;
        }

        // Track overlay open/close for strict focus restoration.
        if let Some(ov) = &screen_boxes.overlay {
            let popover_anchor = match &ov.kind {
                OverlayKind::Popover { anchor } => Some(anchor.as_str().to_string()),
                _ => None,
            };
            self.overlay_is_popover = popover_anchor.is_some();
            if !self.overlay_is_popover {
                self.last_popover_sig = None;
            }
            if !self.overlay_open {
                self.overlay_open = true;
                self.open_select = None;
                self.active_field = None;
                self.composing_range = None;
                self.overlay_return_part = popover_anchor.or_else(|| self.focused_part.clone());
            } else if let Some(anchor) = popover_anchor {
                self.overlay_return_part = Some(anchor);
            }
        } else if self.overlay_open {
            self.overlay_open = false;
            self.overlay_is_popover = false;
            self.last_popover_sig = None;
            self.popover_refresh_budget.set(0);
            self.part_bounds.borrow_mut().remove("overlay-popover");
            self.part_bounds_gen.borrow_mut().remove("overlay-popover");
            if let Some(saved) = self.overlay_return_part.take() {
                if self.field_multiline.contains_key(&saved) {
                    self.active_field = Some(saved.clone());
                }
                self.focused_part = Some(saved);
            }
        }

        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .px(px(12.0))
            .py(px(8.0))
            .bg(hsla(theme.page.panel))
            .border_b_1()
            .border_color(hsla(theme.page.rule));

        if !screen_boxes.trail.is_empty() {
            header = header.child(
                div()
                    .text_size(px(role_px(&theme, TypeRole::Caption)))
                    .text_color(hsla(theme.tones.muted))
                    .child(screen_boxes.trail.join(" / ")),
            );
        }
        if let Some(chrome) = &screen_boxes.chrome {
            header = header.child(self.render_element(chrome, window, cx));
        }

        let mut workspace = div().flex().flex_row().flex_1().gap(px(16.0)).p(px(12.0));
        if let Some(side) = &screen_boxes.side {
            let side_el = self.render_element(side, window, cx);
            workspace = workspace.child(
                div()
                    .w(px(280.0))
                    .border_r_1()
                    .border_color(hsla(theme.page.rule))
                    .pr(px(12.0))
                    .child(side_el),
            );
        }

        let mut main_col = div().flex().flex_col().flex_1().gap(px(10.0));
        if let Some(about) = &screen_boxes.about {
            main_col = main_col.child(self.render_element(about, window, cx));
        }
        main_col = main_col.child(self.render_element(&screen_boxes.main, window, cx));
        if let Some(meter) = &screen_boxes.meter {
            main_col = main_col.child(self.render_element(meter, window, cx));
        }
        if let Some(notice) = &screen_boxes.notice {
            main_col = main_col.child(self.render_element(notice, window, cx));
        }
        workspace = workspace.child(main_col);

        let mut footer = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_t_1()
            .border_color(hsla(theme.page.rule));
        if let Some(leg) = &screen_boxes.legend {
            footer = footer.child(self.render_element(leg, window, cx));
        }
        if let Some(any) = &screen_boxes.anywhere {
            footer = footer.child(self.render_element(any, window, cx));
        }

        let mut root = div()
            .id("surco-desktop-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(hsla(theme.page.ground))
            .text_color(hsla(theme.page.ink))
            .text_size(px(BODY_PX))
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, action: &MenuStrokeAction, window, cx| {
                cx.stop_propagation();
                this.dispatch(Input::Key(action.stroke), Some(window), cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, win, cx| {
                    if this.overlay_is_popover {
                        this.dispatch(Input::Key(Stroke::Decline), Some(win), cx);
                        return;
                    }
                    let cleared_field = this.active_field.take().is_some();
                    let cleared_select = this.open_select.take().is_some();
                    this.composing_range = None;
                    if cleared_field || cleared_select {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, win, cx| {
                    if this.overlay_is_popover {
                        this.dispatch(Input::Key(Stroke::Decline), Some(win), cx);
                    }
                }),
            )
            .on_key_down(cx.listener(Self::on_key_down))
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let items: Vec<Dropped> = paths
                    .paths()
                    .iter()
                    .map(|p| Dropped::Path(p.clone()))
                    .collect();
                if items.is_empty() {
                    return;
                }
                let target = this
                    .part_at(window.mouse_position())
                    .unwrap_or_else(|| PartId::new("main"));
                this.dispatch(Input::Drop { target, items }, Some(window), cx);
            }))
            .child(header)
            .child(workspace)
            .child(footer);

        if let Some((title, body, _)) = &self.notification {
            root = root.child(
                div()
                    .id("surco-desktop-notify")
                    .role(AkRole::Status)
                    .aria_label(format!("{title}: {body}"))
                    .absolute()
                    .right(px(16.0))
                    .bottom(px(16.0))
                    .p(px(10.0))
                    .bg(hsla(theme.page.panel))
                    .border_1()
                    .border_color(hsla(theme.tones.needs_you))
                    .rounded(px(6.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, win, cx| {
                            this.activate_notification(Some(win), cx);
                        }),
                    )
                    .child(format!("{title} — {body}")),
            );
        }

        if let Some(overlay) = &screen_boxes.overlay {
            root = root.child(self.render_overlay(overlay, window, cx));
        }

        self.record_frame(frame_start.elapsed());
        root
    }
}

struct ScreenControls {
    fields: HashMap<String, bool>,
    selects: HashMap<String, Vec<SelectOption>>,
    live_bounds: HashSet<String>,
    context_parts: HashSet<String>,
}

fn collect_screen_controls(screen: &ScreenBoxes) -> ScreenControls {
    let mut out = ScreenControls {
        fields: HashMap::new(),
        selects: HashMap::new(),
        live_bounds: HashSet::new(),
        context_parts: HashSet::new(),
    };
    if let Some(el) = &screen.chrome {
        collect_element_controls(el, false, &mut out);
    }
    if let Some(el) = &screen.about {
        collect_element_controls(el, false, &mut out);
    }
    collect_element_controls(&screen.main, false, &mut out);
    if let Some(el) = &screen.side {
        collect_element_controls(el, false, &mut out);
    }
    if let Some(el) = &screen.meter {
        collect_element_controls(el, false, &mut out);
    }
    if let Some(el) = &screen.notice {
        collect_element_controls(el, false, &mut out);
    }
    if let Some(el) = &screen.legend {
        collect_element_controls(el, false, &mut out);
    }
    if let Some(el) = &screen.anywhere {
        collect_element_controls(el, false, &mut out);
    }
    if let Some(ov) = &screen.overlay {
        collect_element_controls(&ov.body, true, &mut out);
        if let Some(leg) = &ov.legend {
            collect_element_controls(leg, true, &mut out);
        }
    }
    out
}

fn record_tracked_part(part: &PartId, in_overlay: bool, out: &mut ScreenControls) {
    let key = part.as_str().to_string();
    if !in_overlay {
        out.context_parts.insert(key.clone());
    }
    out.live_bounds.insert(key);
}

fn collect_line_links(line: &Line, live_bounds: &mut HashSet<String>) {
    for span in line.spans() {
        if let Some(url) = span.link.as_ref().and_then(resolve_desktop_link_url) {
            live_bounds.insert(format!("link:{url}"));
        }
    }
}

fn collect_tree_links(branches: &[TreeBranch], live_bounds: &mut HashSet<String>) {
    for b in branches {
        collect_line_links(&b.label, live_bounds);
        if !b.children.is_empty() {
            collect_tree_links(&b.children, live_bounds);
        }
    }
}

fn collect_element_controls(el: &Element, in_overlay: bool, out: &mut ScreenControls) {
    match el {
        Element::Text { lines, .. } => {
            for line in lines {
                collect_line_links(line, &mut out.live_bounds);
            }
        }
        Element::Table { rows, .. } => {
            for row in rows {
                for cell in row {
                    collect_line_links(cell, &mut out.live_bounds);
                }
            }
        }
        Element::Tree { branches } => {
            collect_tree_links(branches, &mut out.live_bounds);
        }
        Element::Field {
            part, multiline, ..
        } => {
            out.fields.insert(part.as_str().to_string(), *multiline);
            record_tracked_part(part, in_overlay, out);
        }
        Element::Select {
            part,
            options,
            style,
            ..
        } => {
            if matches!(style, SelectStyle::Dropdown) {
                out.selects
                    .insert(part.as_str().to_string(), options.clone());
            }
            record_tracked_part(part, in_overlay, out);
            for idx in 0..options.len() {
                out.live_bounds
                    .insert(format!("{}/opt-{idx}", part.as_str()));
            }
        }
        Element::Stack { children, .. } | Element::Grid { children, .. } => {
            for c in children {
                collect_element_controls(c, in_overlay, out);
            }
        }
        Element::Panel { child, .. } | Element::Group { child, .. } => {
            collect_element_controls(child, in_overlay, out);
        }
        Element::Scroll { part, child, .. } => {
            record_tracked_part(part, in_overlay, out);
            collect_element_controls(child, in_overlay, out);
        }
        Element::Fold { part, body, .. } => {
            record_tracked_part(part, in_overlay, out);
            collect_element_controls(body, in_overlay, out);
        }
        Element::List { part, items, .. } => {
            record_tracked_part(part, in_overlay, out);
            for i in items {
                collect_element_controls(i, in_overlay, out);
            }
        }
        Element::Stream { part, rows, .. } => {
            record_tracked_part(part, in_overlay, out);
            for r in rows {
                collect_element_controls(r, in_overlay, out);
            }
        }
        Element::Split {
            part,
            primary,
            secondary,
            ..
        } => {
            record_tracked_part(part, in_overlay, out);
            collect_element_controls(primary, in_overlay, out);
            collect_element_controls(secondary, in_overlay, out);
        }
        Element::Pick { part, content, .. } => {
            record_tracked_part(part, in_overlay, out);
            collect_element_controls(content, in_overlay, out);
        }
        Element::Code { part, lines, .. } => {
            record_tracked_part(part, in_overlay, out);
            for l in lines {
                collect_line_links(&l.line, &mut out.live_bounds);
                if let Some(row_part) = &l.part {
                    record_tracked_part(row_part, in_overlay, out);
                }
                if let Some(under) = &l.under {
                    collect_element_controls(under, in_overlay, out);
                }
            }
        }
        Element::SummaryStrip { part, segments, .. } => {
            record_tracked_part(part, in_overlay, out);
            for seg in segments {
                if let Some(seg_part) = &seg.part {
                    record_tracked_part(seg_part, in_overlay, out);
                }
            }
        }
        Element::Chart { part, data, .. } => {
            record_tracked_part(part, in_overlay, out);
            for d in data {
                if let Some(row_part) = &d.part {
                    record_tracked_part(row_part, in_overlay, out);
                }
            }
        }
        Element::Button { part, .. }
        | Element::Toggle { part, .. }
        | Element::Copy { part, .. }
        | Element::Canvas { part, .. } => {
            record_tracked_part(part, in_overlay, out);
        }
        Element::Memo { child, .. } => collect_element_controls(child, in_overlay, out),
        Element::Rule { .. }
        | Element::Pill { .. }
        | Element::Status { .. }
        | Element::Bar { .. }
        | Element::Spark { .. }
        | Element::Drawing { .. }
        | Element::Art { .. } => {}
    }
}

fn caret_bar(theme: &Theme) -> AnyElement {
    div()
        .w(px(2.0))
        .h(px(BODY_PX * 1.15))
        .bg(hsla(theme.page.focus))
        .into_any_element()
}

fn render_field_line(
    line_str: &str,
    sel_local: Option<(usize, usize)>,
    caret_local: Option<usize>,
    theme: &Theme,
) -> AnyElement {
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .min_h(px(BODY_PX * 1.2));
    if let Some((s0, s1)) = sel_local
        && s1 > s0
    {
        let s0 = snap_grapheme(line_str, s0);
        let s1 = snap_grapheme(line_str, s1);
        if s0 > 0 {
            row = row.child(
                div()
                    .text_color(hsla(theme.tones.strong))
                    .child(line_str[..s0].to_string()),
            );
        }
        if caret_local == Some(s0) {
            row = row.child(caret_bar(theme));
        }
        row = row.child(
            div()
                .bg(hsla(theme.fills.selection))
                .text_color(hsla(theme.tones.strong))
                .child(line_str[s0..s1].to_string()),
        );
        if caret_local == Some(s1) {
            row = row.child(caret_bar(theme));
        }
        if s1 < line_str.len() {
            row = row.child(
                div()
                    .text_color(hsla(theme.tones.strong))
                    .child(line_str[s1..].to_string()),
            );
        }
        return row.into_any_element();
    }

    if let Some(pos) = caret_local {
        let pos = snap_grapheme(line_str, pos);
        if pos > 0 {
            row = row.child(
                div()
                    .text_color(hsla(theme.tones.strong))
                    .child(line_str[..pos].to_string()),
            );
        }
        row = row.child(caret_bar(theme));
        if pos < line_str.len() {
            row = row.child(
                div()
                    .text_color(hsla(theme.tones.strong))
                    .child(line_str[pos..].to_string()),
            );
        }
    } else if !line_str.is_empty() {
        row = row.child(
            div()
                .text_color(hsla(theme.tones.strong))
                .child(line_str.to_string()),
        );
    }
    row.into_any_element()
}

fn render_field_content(
    value: &str,
    selection: Selection,
    hint: &str,
    multiline: bool,
    focused: bool,
    theme: &Theme,
) -> AnyElement {
    if value.is_empty() {
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .min_h(px(BODY_PX * 1.2));
        if focused {
            row = row.child(caret_bar(theme));
        }
        if !hint.is_empty() {
            row = row.child(
                div()
                    .text_color(hsla(theme.tones.muted))
                    .child(hint.to_string()),
            );
        }
        return row.into_any_element();
    }

    let (sel_start, sel_end) = selection.range();
    let head = snap_grapheme(value, selection.head);

    if !multiline {
        let sel_local = (focused && sel_end > sel_start).then_some((sel_start, sel_end));
        let caret_local = focused.then_some(head);
        return render_field_line(value, sel_local, caret_local, theme);
    }

    let mut col = div().flex().flex_col().gap(px(2.0));
    let mut byte_cursor = 0usize;
    for line_str in value.split('\n') {
        let line_start = byte_cursor;
        let line_end = line_start + line_str.len();
        byte_cursor = line_end + 1;
        let sel_local =
            if focused && sel_end > sel_start && sel_end > line_start && sel_start < line_end {
                Some((
                    sel_start.saturating_sub(line_start).min(line_str.len()),
                    sel_end.saturating_sub(line_start).min(line_str.len()),
                ))
            } else {
                None
            };
        let caret_local = if focused && head >= line_start && head <= line_end {
            Some(head - line_start)
        } else {
            None
        };
        col = col.child(render_field_line(line_str, sel_local, caret_local, theme));
    }
    col.into_any_element()
}

#[derive(Clone, Copy)]
struct LineRenderCtx<'a> {
    part_bounds: &'a Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    part_bounds_gen: &'a Rc<RefCell<HashMap<String, u64>>>,
    frame_gen: u64,
    link_seq: &'a Cell<usize>,
}

fn resolve_desktop_link_url(link: &surco_core::Link) -> Option<String> {
    match link.target() {
        Target::Web(u) => {
            let trimmed = u.trim();
            let lower = trimmed.to_ascii_lowercase();
            if (lower.starts_with("https://") || lower.starts_with("http://"))
                && !trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f)
            {
                Some(trimmed.to_string())
            } else {
                None
            }
        }
        Target::Mail(u) => {
            let trimmed = u.trim();
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("mailto:")
                && trimmed.len() > "mailto:".len()
                && !trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f)
            {
                Some(trimmed.to_string())
            } else {
                None
            }
        }
        Target::File(p) => Some(surco_core::Link::file_url(p)),
        Target::Within(_) => None,
    }
}

fn render_line(
    line: &Line,
    theme: &Theme,
    font_px: f32,
    bold: bool,
    ctx: LineRenderCtx<'_>,
) -> AnyElement {
    let mut row = div().flex().flex_row().flex_wrap().text_size(px(font_px));
    if let Some(fill) = line.fill()
        && let Some(bg) = fill_color(theme, fill)
    {
        row = row.bg(bg);
    }
    for span in line.spans() {
        let link_url = span.link.as_ref().and_then(resolve_desktop_link_url);
        let color = if link_url.is_some() && span.tone == Tone::Plain {
            hsla(theme.tones.running)
        } else {
            tone_color(theme, span.tone)
        };
        if let Some(url) = link_url {
            let seq = ctx.link_seq.get();
            ctx.link_seq.set(seq.wrapping_add(1));
            let click_url = url.clone();
            let bounds_key = format!("link:{url}");
            let map = Rc::clone(ctx.part_bounds);
            let gens = Rc::clone(ctx.part_bounds_gen);
            let frame_gen = ctx.frame_gen;
            let mut s = div()
                .id(("link", seq))
                .role(AkRole::Link)
                .aria_label(span.text.clone())
                .cursor_pointer()
                .underline()
                .text_color(color)
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    cx.stop_propagation();
                    cx.open_url(&click_url);
                })
                .relative()
                .child(span.text.clone())
                .child(
                    canvas(
                        move |bounds, _, _| {
                            map.borrow_mut().insert(bounds_key.clone(), bounds);
                            gens.borrow_mut().insert(bounds_key.clone(), frame_gen);
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                );
            if bold || matches!(span.tone, Tone::Strong | Tone::Command) {
                s = s.font_weight(FontWeight::SEMIBOLD);
            }
            if let Some(fill) = span.fill
                && let Some(bg) = fill_color(theme, fill)
            {
                s = s.bg(bg);
            }
            row = row.child(s);
        } else {
            let mut s = div().text_color(color).child(span.text.clone());
            if bold || matches!(span.tone, Tone::Strong | Tone::Command) {
                s = s.font_weight(FontWeight::SEMIBOLD);
            }
            if let Some(fill) = span.fill
                && let Some(bg) = fill_color(theme, fill)
            {
                s = s.bg(bg);
            }
            row = row.child(s);
        }
    }
    row.into_any_element()
}

fn render_tree(
    branches: &[TreeBranch],
    theme: &Theme,
    depth: usize,
    ctx: LineRenderCtx<'_>,
) -> AnyElement {
    let mut col = div()
        .flex()
        .flex_col()
        .pl(px((depth as f32) * 14.0))
        .gap(px(2.0));
    for b in branches {
        col = col.child(render_line(&b.label, theme, BODY_PX, false, ctx));
        if !b.children.is_empty() {
            col = col.child(render_tree(&b.children, theme, depth + 1, ctx));
        }
    }
    col.into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn paint_placed_drawing(
    drawing: &PlacedDrawing,
    bounds: Bounds<Pixels>,
    pan_x: f32,
    pan_y: f32,
    zoom: f32,
    hovered: Option<&str>,
    rubber: Option<(f32, f32, f32, f32)>,
    theme: &Theme,
    window: &mut GpuiWindow,
    cx: &mut GpuiApp,
) {
    let to_win = |x: f32, y: f32| {
        point(
            bounds.origin.x + px(pan_x + x * zoom),
            bounds.origin.y + px(pan_y + y * zoom),
        )
    };
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        for edge in &drawing.edges {
            let mut path = PathBuilder::stroke(px(if edge.thick { 2.5 } else { 1.5 }));
            if edge.dotted {
                path = path.dash_array(&[px(4.0), px(3.0)]);
            }
            for (i, (x, y)) in edge.points.iter().enumerate() {
                let pt = to_win(*x * CANVAS_SCALE, *y * CANVAS_SCALE);
                if i == 0 {
                    path.move_to(pt);
                } else {
                    path.line_to(pt);
                }
            }
            if let Ok(built) = path.build() {
                window.paint_path(
                    built,
                    hsla(if edge.selected {
                        theme.page.focus
                    } else {
                        theme.tones.muted
                    }),
                );
            }
        }
        for bx in &drawing.boxes {
            paint_box(
                bx,
                to_win,
                zoom,
                hovered == Some(bx.id.as_str()),
                theme,
                window,
                cx,
            );
        }
        if let Some((x1, y1, x2, y2)) = rubber {
            let mut path = PathBuilder::stroke(px(2.0)).dash_array(&[px(4.0), px(4.0)]);
            path.move_to(to_win(x1, y1));
            path.line_to(to_win(x2, y2));
            if let Ok(built) = path.build() {
                window.paint_path(built, hsla(theme.page.focus));
            }
        }
    });
}

fn paint_box(
    bx: &PlacedBox,
    to_win: impl Fn(f32, f32) -> Point<Pixels>,
    zoom: f32,
    is_hovered: bool,
    theme: &Theme,
    window: &mut GpuiWindow,
    cx: &mut GpuiApp,
) {
    let x = bx.x * CANVAS_SCALE;
    let y = bx.y * CANVAS_SCALE;
    let w = (bx.width * CANVAS_SCALE).max(48.0);
    let h = (bx.height * CANVAS_SCALE).max(26.0);
    let origin = to_win(x, y);
    let rect = Bounds::new(origin, size(px(w * zoom), px(h * zoom)));
    let bg = hsla(if bx.group {
        theme.fills.tint
    } else if bx.selected || is_hovered {
        theme.fills.selection
    } else {
        theme.page.panel
    });
    let border = hsla(if bx.selected || is_hovered {
        theme.page.focus
    } else {
        theme.page.rule
    });
    window.paint_quad(quad(
        rect,
        px(if bx.rounded { 8.0 } else { 3.0 } * zoom),
        bg,
        px(1.5),
        border,
        BorderStyle::Solid,
    ));

    let font_px = (12.0 * zoom).max(8.0);
    let run = TextRun {
        len: bx.label.len(),
        font: window.text_style().font(),
        color: hsla(theme.page.ink),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(
        SharedString::from(bx.label.clone()),
        px(font_px),
        &[run],
        None,
    );
    let text_origin = point(origin.x + px(8.0 * zoom), origin.y + px(6.0 * zoom));
    let _ = shaped.paint(
        text_origin,
        px(font_px * 1.3),
        gpui::TextAlign::Left,
        None,
        window,
        cx,
    );
}

/// Opens a native desktop window running `app` and `performer` configured by `config`.
pub fn run<A, P>(app: A, performer: P, config: Window)
where
    A: App + 'static,
    P: Performs<A> + 'static,
{
    let hold_ms = std::env::var("SURCO_DESKTOP_QUIT_AFTER_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok());
    let ready_file = std::env::var("SURCO_DESKTOP_READY_FILE").ok();

    gpui_platform::application().run(move |cx: &mut GpuiApp| {
        let displays: Vec<Bounds<Pixels>> = cx.displays().iter().map(|d| d.bounds()).collect();
        let primary = cx.primary_display().map(|d| d.bounds());
        let bounds = compute_initial_bounds(config.geometry, &displays, primary);
        let title = if config.title.is_empty() {
            None
        } else {
            Some(SharedString::from(config.title.clone()))
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title,
                ..Default::default()
            }),
            focus: true,
            ..Default::default()
        };

        type ActiveWindowSlot<A, P> = Rc<Cell<Option<WindowHandle<DesktopHost<A, P>>>>>;
        let active_window: ActiveWindowSlot<A, P> = Rc::default();
        DesktopHost::register_global_menu_action(Rc::clone(&active_window), cx);

        let quit_window = Rc::clone(&active_window);
        cx.on_app_quit(move |cx| {
            if let Some(wh) = quit_window.get() {
                let _ = wh.update(cx, |host, window, cx| {
                    host.handle_window_close(window, cx);
                });
            }
            async {}
        })
        .detach();

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let dark = config.dark;
        let light = config.light;
        cx.activate(true);
        let task = cx.open_window(options, move |window, cx| {
            let entity = cx.new(|cx| {
                let mut host = DesktopHost::new(app, performer, dark, light, cx);
                host.configure_window(&config, window, cx);
                host
            });
            let focus = entity.read(cx).focus.clone();
            window.focus(&focus, cx);
            entity
        });
        let active_window_slot = Rc::clone(&active_window);
        cx.spawn(async move |cx: &mut gpui::AsyncApp| match task.await {
            Ok(handle) => {
                active_window_slot.set(Some(handle));
                let tray_handle = handle
                    .read_with(cx, |host, _| host.tray_handle.clone())
                    .ok()
                    .flatten();
                if let Some(tray) = tray_handle {
                    let _ = handle.update(cx, |host, _window, cx| {
                        host.start_native_tray(tray, handle, cx);
                    });
                }
                if let Some(path) = ready_file {
                    let _ = std::fs::write(path, "ready\n");
                }
                if let Some(ms) = hold_ms {
                    cx.background_executor()
                        .timer(Duration::from_millis(ms))
                        .await;
                    if let Ok(stats) = handle.update(cx, |host, window, cx| {
                        host.handle_window_close(window, cx);
                        host.frame_stats()
                    }) {
                        println!(
                            "desktop_frames={} p50_us={} p95_us={} max_us={}",
                            stats.count,
                            stats.median.as_micros(),
                            stats.p95.as_micros(),
                            stats.max.as_micros(),
                        );
                    }
                    cx.update(|cx| cx.quit());
                }
            }
            Err(err) => {
                eprintln!("surco-desktop open_window failed: {err:#}");
                if hold_ms.is_some() {
                    cx.update(|cx| cx.quit());
                }
            }
        })
        .detach();
    });
}

#[cfg(test)]
mod unit_tests {
    use super::{compute_initial_bounds, compute_popover_origin, resolve_desktop_link_url};
    use crate::window::WindowGeometry;
    use gpui::{Bounds, point, px, size};
    use surco_core::Link;

    #[test]
    fn initial_bounds_honors_explicit_onscreen_and_clamps_offscreen() {
        let primary = Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1080.0)));
        let secondary = Bounds::new(point(px(1920.0), px(0.0)), size(px(1920.0), px(1080.0)));
        let displays = [primary, secondary];

        // Exact on-screen position on primary monitor is preserved verbatim.
        let b = compute_initial_bounds(
            WindowGeometry {
                x: Some(120.0),
                y: Some(80.0),
                width: 900.0,
                height: 600.0,
            },
            &displays,
            Some(primary),
        );
        assert_eq!(f32::from(b.origin.x), 120.0);
        assert_eq!(f32::from(b.origin.y), 80.0);
        assert_eq!(f32::from(b.size.width), 900.0);
        assert_eq!(f32::from(b.size.height), 600.0);

        // Explicit position on secondary monitor is preserved verbatim.
        let b2 = compute_initial_bounds(
            WindowGeometry {
                x: Some(2100.0),
                y: Some(100.0),
                width: 800.0,
                height: 600.0,
            },
            &displays,
            Some(primary),
        );
        assert_eq!(f32::from(b2.origin.x), 2100.0);
        assert_eq!(f32::from(b2.origin.y), 100.0);

        // Completely off-screen position clamps back onto primary display.
        let b3 = compute_initial_bounds(
            WindowGeometry {
                x: Some(8000.0),
                y: Some(-500.0),
                width: 800.0,
                height: 600.0,
            },
            &displays,
            Some(primary),
        );
        assert_eq!(f32::from(b3.origin.x), 1120.0);
        assert_eq!(f32::from(b3.origin.y), 0.0);

        // Missing x/y centers cleanly on primary display.
        let b4 = compute_initial_bounds(
            WindowGeometry {
                x: None,
                y: None,
                width: 1000.0,
                height: 600.0,
            },
            &displays,
            Some(primary),
        );
        assert_eq!(f32::from(b4.origin.x), 460.0);
        assert_eq!(f32::from(b4.origin.y), 240.0);

        // Negative monitor coordinates (display positioned left of primary) are preserved.
        let left_display = Bounds::new(point(px(-1920.0), px(0.0)), size(px(1920.0), px(1080.0)));
        let b5 = compute_initial_bounds(
            WindowGeometry {
                x: Some(-1600.0),
                y: Some(120.0),
                width: 800.0,
                height: 600.0,
            },
            &[left_display, primary],
            Some(primary),
        );
        assert_eq!(f32::from(b5.origin.x), -1600.0);
        assert_eq!(f32::from(b5.origin.y), 120.0);

        // Oversized window clamps dimensions to the target display.
        let b6 = compute_initial_bounds(
            WindowGeometry {
                x: Some(50.0),
                y: Some(50.0),
                width: 4000.0,
                height: 3000.0,
            },
            &[primary],
            Some(primary),
        );
        assert_eq!(f32::from(b6.origin.x), 0.0);
        assert_eq!(f32::from(b6.origin.y), 0.0);
        assert_eq!(f32::from(b6.size.width), 1920.0);
        assert_eq!(f32::from(b6.size.height), 1080.0);

        // NaN/Inf/0 dimensions fall back to defaults, and empty display list never panics.
        let b7 = compute_initial_bounds(
            WindowGeometry {
                x: Some(f32::NAN),
                y: Some(f32::INFINITY),
                width: 0.0,
                height: f32::NAN,
            },
            &[],
            None,
        );
        assert_eq!(f32::from(b7.size.width), WindowGeometry::default().width);
        assert_eq!(f32::from(b7.size.height), WindowGeometry::default().height);
    }

    #[test]
    fn popover_origin_anchors_below_flips_above_and_clamps_to_viewport() {
        let viewport = size(px(1280.0), px(820.0));
        let pop = size(px(300.0), px(160.0));

        // Normal anchor: placed directly below anchor aligned to its left edge.
        let anchor = Bounds::new(point(px(40.0), px(120.0)), size(px(220.0), px(28.0)));
        let p = compute_popover_origin(Some(anchor), pop, viewport);
        assert_eq!(f32::from(p.x), 40.0);
        assert_eq!(f32::from(p.y), 154.0);

        // Anchor near right edge: clamped left so popover never clips past right edge.
        let right_anchor = Bounds::new(point(px(1140.0), px(100.0)), size(px(120.0), px(28.0)));
        let p_right = compute_popover_origin(Some(right_anchor), pop, viewport);
        assert_eq!(f32::from(p_right.x), 1280.0 - 300.0 - 8.0);
        assert_eq!(f32::from(p_right.y), 134.0);

        // Anchor near bottom edge: flips cleanly above anchor.
        let bottom_anchor = Bounds::new(point(px(40.0), px(740.0)), size(px(220.0), px(28.0)));
        let p_bottom = compute_popover_origin(Some(bottom_anchor), pop, viewport);
        assert_eq!(f32::from(p_bottom.x), 40.0);
        assert_eq!(f32::from(p_bottom.y), 740.0 - 6.0 - 160.0);

        // Off-bottom anchor (`a.origin.y > vh`): clamped inside viewport instead of drifting off-screen.
        let off_bottom = Bounds::new(point(px(40.0), px(900.0)), size(px(220.0), px(28.0)));
        let p_off_bottom =
            compute_popover_origin(Some(off_bottom), pop, size(px(1280.0), px(500.0)));
        assert_eq!(f32::from(p_off_bottom.x), 40.0);
        assert!(
            f32::from(p_off_bottom.y) >= 8.0 && f32::from(p_off_bottom.y) + 160.0 <= 500.0 - 8.0
        );

        // Off-top anchor (`a.origin.y + height < 0`): clamped to top margin.
        let off_top = Bounds::new(point(px(40.0), px(-80.0)), size(px(220.0), px(28.0)));
        let p_off_top = compute_popover_origin(Some(off_top), pop, size(px(1280.0), px(500.0)));
        assert_eq!(f32::from(p_off_top.x), 40.0);
        assert_eq!(f32::from(p_off_top.y), 8.0);

        // Tight viewport where popover exactly matches viewport size: adaptive margin drops to 0.
        let tight = compute_popover_origin(
            Some(Bounds::new(
                point(px(120.0), px(80.0)),
                size(px(80.0), px(24.0)),
            )),
            size(px(300.0), px(200.0)),
            size(px(300.0), px(200.0)),
        );
        assert_eq!(f32::from(tight.x), 0.0);
        assert_eq!(f32::from(tight.y), 0.0);

        // Missing anchor falls back cleanly near top-right.
        let p_fallback = compute_popover_origin(None, pop, viewport);
        assert_eq!(f32::from(p_fallback.x), 1280.0 - 300.0 - 24.0);
        assert_eq!(f32::from(p_fallback.y), 48.0);
    }

    #[test]
    fn resolve_desktop_link_url_encodes_files_and_validates_schemes_case_insensitively() {
        // Case-insensitive web and mailto schemes stay clickable.
        assert_eq!(
            resolve_desktop_link_url(&Link::parse("HTTPS://example.com/Docs").expect("web")),
            Some(String::from("HTTPS://example.com/Docs"))
        );
        assert_eq!(
            resolve_desktop_link_url(&Link::parse("MAILTO:ops@example.com").expect("mail")),
            Some(String::from("MAILTO:ops@example.com"))
        );
        // Local files use percent-encoding and triple-slash root (never SMB/UNC host authority).
        assert_eq!(
            resolve_desktop_link_url(&Link::file("/tmp/my doc #1.txt")),
            Some(String::from("file:///tmp/my%20doc%20%231.txt"))
        );
        assert_eq!(
            resolve_desktop_link_url(&Link::file("attacker.example/share/x")),
            Some(String::from("file:///attacker.example/share/x"))
        );
        assert_eq!(
            resolve_desktop_link_url(&Link::file(r"C:\Users\demo\report 1.md")),
            Some(String::from("file:///C:/Users/demo/report%201.md"))
        );
        // Within-document anchors do not invoke external OS URL handlers.
        assert_eq!(resolve_desktop_link_url(&Link::within("section-1")), None);
    }
}
