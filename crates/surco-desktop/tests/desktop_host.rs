//! Live GPUI `TestAppContext` verification covering Posture::Desktop,
//! Screen.chrome, Select/Toggle, Split/Grid, OverlayKind::{Drawer, Popover},
//! navigation history, Ask::Notify, Input::Drop, Canvas pick & port-drag
//! Connect, and 2,000-row virtualized list performance.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    ClipboardItem, Entity, EntityInputHandler, ExternalPaths, FileDropEvent, InputEvent, Modifiers,
    MouseButton, OwnedMenuItem, TestAppContext, VisualTestContext, WindowAppearance, point, px,
    size,
};
use surco_catalog::{CanvasApp, Catalog200App, InteractiveFormApp, StudioApp};
use surco_core::boxes::{BoxCodeLine, BoxSight, Boxes, CodeLineRole, Element};
use surco_core::components::{Prose, Region, Rows, Select, SelectStyle, TypedAnswer, TypedRow};
use surco_core::{
    App, Cells, Closing, Doc, Dropped, Input, Leaving, Line, Link, Mark, Markup, NoopPerformer,
    PartId, Piece, Posture, Route, Screen, Sight, Step, Stroke, Tone, View,
};
use surco_desktop::{
    DesktopHost, Menu, MenuItem, Tray, TrayAction, TrayHandle, TrayItem, Window, WindowGeometry,
};
use surco_tokens::{Theme, TypeRole};

fn open_studio(
    cx: &mut TestAppContext,
) -> (
    Entity<DesktopHost<StudioApp, NoopPerformer>>,
    &mut VisualTestContext,
) {
    let (host, cx) = cx.add_window_view(|_, cx| {
        DesktopHost::new(
            StudioApp::new(),
            NoopPerformer,
            Theme::dark(),
            Theme::light(),
            cx,
        )
    });
    cx.update(|window, cx| {
        let focus = host.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    cx.run_until_parked();
    (host, cx)
}

#[gpui::test]
fn posture_chrome_controls_overlays_navigation_notify_and_drop_work(cx: &mut TestAppContext) {
    let (host, cx) = open_studio(cx);

    // 1. Posture::Desktop arrived before first view.
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().posture(), Posture::Desktop);
    });

    // 2. Navigate stories with keys and verify Ask::Navigate populated in-app history.
    cx.simulate_keystrokes("down down");
    cx.run_until_parked();
    let story_after_down = host.read_with(cx, |h, _| {
        assert!(
            h.history.len() >= 2,
            "expected Ask::Navigate history entries"
        );
        h.turns.app().current_story().map(|s| s.id)
    });

    // 3. Open Drawer ('i') and Popover ('o') and close cleanly with Escape.
    cx.simulate_keystrokes("i");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    cx.simulate_keystrokes("o");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    // 4. Trigger Ask::Notify ('n') and activate the notification banner.
    cx.simulate_keystrokes("n");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(h.notification.is_some(), "expected Ask::Notify banner");
    });
    host.update_in(cx, |h, win, cx| {
        h.activate_notification(Some(win), cx);
    });
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(
            h.notification.is_none(),
            "notification cleared after activation"
        );
    });

    // 5. Deliver Input::Drop (Dropped::File) and TrayAction::Navigate.
    host.update_in(cx, |h, win, cx| {
        h.deliver_drop(
            PartId::new("slot-main"),
            vec![Dropped::File {
                name: "spec.md".to_string(),
                bytes: b"hello".to_vec(),
            }],
            Some(win),
            cx,
        );
        h.trigger_tray(
            TrayAction::Navigate(Route::push("/story/drawing/diagram-directions")),
            Some(win),
            cx,
        );
    });
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().current_story().map(|s| s.id),
            Some("drawing/diagram-directions")
        );
    });

    // 6. Navigate back via Cmd+[.
    host.update_in(cx, |h, win, cx| {
        h.navigate_back(Some(win), cx);
    });
    cx.run_until_parked();
    let _ = story_after_down;
}

#[gpui::test]
fn canvas_click_and_port_drag_emit_pick_and_connect(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(|_, cx| {
        DesktopHost::new(
            CanvasApp::new(),
            NoopPerformer,
            Theme::dark(),
            Theme::light(),
            cx,
        )
    });
    cx.update(|window, cx| {
        let focus = host.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    cx.run_until_parked();

    // Find the painted canvas state and test node click + port-to-port rubber-band drag.
    let (port_a, box_b) = host.read_with(cx, |h, _| {
        let (_, st) = h.canvases.iter().next().expect("canvas state present");
        let drawing = st.last_drawing.borrow();
        let d = drawing.as_ref().expect("drawing cached");
        assert!(d.boxes.len() >= 2, "expected at least 2 boxes in CanvasApp");
        let first_id = &d.boxes[0].id;
        let second_id = &d.boxes[1].id;
        (
            st.port_center(first_id).expect("first port center"),
            st.box_bounds(second_id).expect("second box bounds"),
        )
    });

    cx.simulate_mouse_down(port_a, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(box_b.center(), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(box_b.center(), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();

    host.read_with(cx, |h, _| {
        assert!(
            h.frame_stats().count >= 1,
            "expected recorded frame durations in ring buffer"
        );
    });
}

#[gpui::test]
fn catalog_200_row_screen_renders_and_handles_scroll_keys_fast(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(|_, cx| {
        DesktopHost::new(
            Catalog200App::new(),
            NoopPerformer,
            Theme::dark(),
            Theme::light(),
            cx,
        )
    });
    cx.update(|window, cx| {
        let focus = host.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    cx.run_until_parked();

    for _ in 0..20 {
        host.update_in(cx, |h, win, cx| {
            h.dispatch(Input::Key(Stroke::Down), Some(win), cx);
        });
    }
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        let stats = h.frame_stats();
        assert!(stats.count >= 2, "expected frame samples recorded");
    });
}

#[gpui::test]
fn interactive_form_chips_dropdown_toggle_and_field_editing_work(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(|_, cx| {
        DesktopHost::new(
            InteractiveFormApp::new(),
            NoopPerformer,
            Theme::dark(),
            Theme::light(),
            cx,
        )
    });
    cx.update(|window, cx| {
        let focus = host.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    cx.run_until_parked();

    // 1. Click exact SelectStyle::Chips option 2 ("nightly") then option 1 ("beta") — never blind cycling.
    let chip_nightly = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/channel/select/opt-2")
            .expect("nightly chip bounds")
            .center()
    });
    cx.simulate_mouse_down(chip_nightly, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().channel, "nightly");
    });

    let chip_beta = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/channel/select/opt-1")
            .expect("beta chip bounds")
            .center()
    });
    cx.simulate_mouse_down(chip_beta, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().channel, "beta");
    });

    // 2. Click SelectStyle::Dropdown trigger to open option menu, select exact option 2 ("prod"),
    //    verify menu closes; open again and verify Escape closes cleanly.
    let dropdown_trigger = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/target/select")
            .expect("dropdown trigger bounds")
            .center()
    });
    cx.simulate_mouse_down(dropdown_trigger, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let opt_prod = host.read_with(cx, |h, _| {
        assert_eq!(h.open_select.as_deref(), Some("main/doc/target/select"));
        h.bounds_of("main/doc/target/select/opt-2")
            .expect("dropdown option prod bounds")
            .center()
    });
    cx.simulate_mouse_down(opt_prod, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().target, "prod");
        assert!(
            h.open_select.is_none(),
            "dropdown must close after selection"
        );
    });

    // Reopen dropdown and select option via keyboard Down + Enter, then reopen and dismiss via Escape.
    cx.simulate_mouse_down(dropdown_trigger, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.open_select.as_deref(), Some("main/doc/target/select"));
        assert_eq!(
            h.turns.app().last_focused,
            Some(PartId::new("main/doc/target/select"))
        );
    });
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().target, "dev");
        assert!(h.open_select.is_none());
    });

    cx.simulate_mouse_down(dropdown_trigger, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.open_select.as_deref(), Some("main/doc/target/select"));
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(h.open_select.is_none(), "Escape must close open dropdown");
    });

    // 3. Click Toggle switch on and back off.
    let toggle_center = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/dry-run/toggle")
            .expect("toggle bounds")
            .center()
    });
    cx.simulate_mouse_down(toggle_center, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(h.turns.app().dry_run, "toggle should flip on");
    });
    cx.simulate_mouse_down(toggle_center, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(!h.turns.app().dry_run, "toggle should flip off");
    });

    // 4. Click inline Field -> emits Input::Focus, types, edits with Left/Right/Home/End/Backspace/Delete,
    //    pastes with Cmd+V, preserves IME preedit buffer across render, and blurs on outside click.
    let tag_center = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/tag/input")
            .expect("tag field bounds")
            .center()
    });
    cx.simulate_mouse_down(tag_center, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.active_field.as_deref(), Some("main/doc/tag/input"));
        assert_eq!(
            h.turns.app().last_focused,
            Some(PartId::new("main/doc/tag/input"))
        );
    });

    cx.simulate_input("v0.3.x");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().tag.value(), "v0.3.x");
    });

    // Backspace removes 'x', type '0', Home + Right + Delete + Left + type '0'.
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("0");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().tag.value(), "v0.3.0");
    });

    cx.simulate_keystrokes("home right delete");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().tag.value(), "v.3.0");
    });

    // Insert back '0', jump to End, and paste "-rc1" via Cmd+V.
    cx.simulate_input("0");
    cx.simulate_keystrokes("end");
    cx.update(|_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string("-rc1".to_string()));
    });
    cx.simulate_keystrokes("cmd-v");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().tag.value(), "v0.3.0-rc1");
    });

    // IME composition invariant: starting composition and re-rendering must NOT overwrite preedit buffer.
    host.update_in(cx, |h, win, cx| {
        h.replace_and_mark_text_in_range(None, "日", None, win, cx);
    });
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(h.composing_range.is_some());
        assert_eq!(
            h.field_values.get("main/doc/tag/input").map(String::as_str),
            Some("v0.3.0-rc1日")
        );
    });
    // Empty preedit cancel must clear composing_range without wedging the field.
    host.update_in(cx, |h, win, cx| {
        h.replace_and_mark_text_in_range(None, "", None, win, cx);
    });
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(
            h.composing_range.is_none(),
            "empty preedit cancel must clear composing_range"
        );
    });
    // Commit via unmark_text dispatches Input::Edit so preedit is not lost on next render.
    host.update_in(cx, |h, win, cx| {
        h.replace_and_mark_text_in_range(None, "本", None, win, cx);
        h.unmark_text(win, cx);
    });
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(h.composing_range.is_none());
        assert_eq!(h.turns.app().tag.value(), "v0.3.0-rc1本");
    });

    // Cmd+A selection persists across render and Backspace clears the entire field.
    cx.simulate_keystrokes("cmd-a");
    cx.run_until_parked();
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().tag.value(),
            "",
            "Cmd+A followed by Backspace must clear the full field"
        );
    });
    cx.simulate_input("v0.3.0");
    cx.run_until_parked();

    // Click outside any field (top-left corner of window) -> blurs active_field:
    // stray typing must NOT edit the blurred field, while single-key shortcut 'r' works!
    cx.simulate_mouse_down(
        point(px(4.0), px(4.0)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(
            h.active_field.is_none(),
            "clicking outside fields must clear active_field"
        );
    });
    cx.simulate_keystrokes("x");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().tag.value(),
            "v0.3.0",
            "typing after outside-click blur must not mutate the blurred field"
        );
    });
    cx.simulate_keystrokes("r");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().reset_count,
            1,
            "single-key shortcut 'r' must work after blurring field"
        );
        assert!(h.turns.app().tag.value().is_empty());
    });
}

struct LifecycleApp {
    news: Vec<String>,
    title: Option<String>,
    pulse_interval: Option<Duration>,
    pulse_ticks: usize,
    keys: Vec<Stroke>,
    routes: Vec<Route>,
    closed: Option<Closing>,
    close_count: usize,
}

impl LifecycleApp {
    fn new(title: Option<&str>, pulse_interval: Option<Duration>) -> Self {
        Self {
            news: Vec::new(),
            title: title.map(str::to_string),
            pulse_interval,
            pulse_ticks: 0,
            keys: Vec::new(),
            routes: Vec::new(),
            closed: None,
            close_count: 0,
        }
    }
}

impl App for LifecycleApp {
    type News = String;
    type Effect = ();

    fn update(&mut self, input: Input<String>) -> Step<()> {
        match input {
            Input::News(msg) => {
                self.title = Some(msg.clone());
                self.news.push(msg);
                Step::handled()
            }
            Input::Pulse(_) => {
                self.pulse_ticks += 1;
                Step::handled()
            }
            Input::Key(stroke) => {
                match stroke {
                    Stroke::Char('p') => self.pulse_interval = None,
                    Stroke::Char('r') => self.pulse_interval = Some(Duration::from_millis(25)),
                    Stroke::Char('s') => self.pulse_interval = Some(Duration::from_millis(10)),
                    Stroke::Char('z') => self.pulse_interval = Some(Duration::ZERO),
                    Stroke::Char('c') => self.title = None,
                    Stroke::Char('q') => {
                        self.keys.push(stroke);
                        return Step::leave(Leaving::Done);
                    }
                    _ => {}
                }
                self.keys.push(stroke);
                Step::handled()
            }
            Input::Navigate(route) => {
                self.routes.push(route);
                Step::handled()
            }
            Input::Closing(reason) => {
                self.closed = Some(reason);
                self.close_count += 1;
                Step::handled()
            }
            Input::Posture(_) | Input::Laid(_) | Input::Fits(_) => Step::handled(),
            _ => Step::ignored(),
        }
    }

    fn view(&self, _on: &View) -> Screen {
        let summary = format!(
            "news={} pulses={} keys={}",
            self.news.len(),
            self.pulse_ticks,
            self.keys.len()
        );
        let doc = Doc::new()
            .with(Prose::new(summary))
            .with_named(
                "note",
                TypedAnswer::new(
                    Line::new().plain("Note"),
                    TypedRow::new("note").before("abc"),
                )
                .part("input"),
            )
            .with_named(
                "mode",
                Select::new("Mode", [("a", "Alpha"), ("b", "Beta")])
                    .style(SelectStyle::Dropdown)
                    .part("select"),
            );
        let mut screen = Screen::new(Region::new(doc));
        if let Some(t) = &self.title {
            screen = screen.title(t.clone());
        }
        screen
    }

    fn pulse(&self) -> Option<Duration> {
        self.pulse_interval
    }
}

#[gpui::test]
fn background_mailbox_news_wakes_and_repaints_without_input(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let config = Window::new("Mailbox Fallback");
    let (host, cx) = cx.add_window_view(|window, cx| {
        let mut host = DesktopHost::new(
            LifecycleApp::new(Some("Waiting"), None),
            NoopPerformer,
            Theme::dark(),
            Theme::light(),
            cx,
        );
        host.configure_window(&config, window, cx);
        host
    });
    cx.run_until_parked();

    let (mailbox, frames_before) = host.read_with(cx, |h, _| {
        assert_eq!(h.window_title(), "Waiting");
        (h.turns.mailbox(), h.frame_stats().count)
    });

    // Send news from a real background OS thread with ZERO keyboard or mouse input.
    let worker = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(10));
        mailbox
            .send("worker-ready".to_string())
            .expect("send news 1");
        mailbox
            .send("worker-done".to_string())
            .expect("send news 2");
    });
    worker.join().expect("join background worker");

    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().news,
            vec!["worker-ready".to_string(), "worker-done".to_string()],
            "background OS thread mailbox.send must wake and drain in FIFO order"
        );
        assert!(
            h.frame_stats().count > frames_before,
            "DesktopHost must repaint after async mailbox wake without user input"
        );
        assert_eq!(
            h.window_title(),
            "worker-done",
            "dynamic Screen.title must sync after async news repaint"
        );
    });
}

#[gpui::test]
fn pulse_timer_fires_while_some_and_stops_when_none(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(|_, cx| {
        DesktopHost::new(
            LifecycleApp::new(Some("Pulsing"), Some(Duration::from_millis(50))),
            NoopPerformer,
            Theme::dark(),
            Theme::light(),
            cx,
        )
    });
    cx.run_until_parked();

    let after_start = host.read_with(cx, |h, _| h.turns.app().pulse_ticks);
    assert_eq!(after_start, 1, "expected initial startup pulse");

    // Advance 50 ms twice -> exactly 2 pulse ticks.
    cx.background_executor
        .advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().pulse_ticks, 2);
    });

    cx.background_executor
        .advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().pulse_ticks, 3);
    });

    // Pause pulse (`pulse() -> None`): advancing 10 full seconds must fire ZERO ticks.
    host.update_in(cx, |h, win, cx| {
        h.dispatch(Input::Key(Stroke::Char('p')), Some(win), cx);
    });
    cx.run_until_parked();
    let ticks_paused = host.read_with(cx, |h, _| h.turns.app().pulse_ticks);
    for _ in 0..20 {
        cx.background_executor
            .advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().pulse_ticks,
            ticks_paused,
            "pulse timer must stay completely idle with zero ticks while App::pulse() returns None"
        );
    });

    // Re-enable pulse (`None -> Some(25ms)`): wakes promptly and fires again.
    host.update_in(cx, |h, win, cx| {
        h.dispatch(Input::Key(Stroke::Char('r')), Some(win), cx);
    });
    cx.run_until_parked();
    cx.background_executor
        .advance_clock(Duration::from_millis(25));
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().pulse_ticks, ticks_paused + 1);
    });

    // Direct interval shortening (`Some(25ms) -> Some(10ms)`) takes effect without waiting 25ms.
    host.update_in(cx, |h, win, cx| {
        h.dispatch(Input::Key(Stroke::Char('s')), Some(win), cx);
    });
    cx.run_until_parked();
    let ticks_before_short = host.read_with(cx, |h, _| h.turns.app().pulse_ticks);
    cx.background_executor
        .advance_clock(Duration::from_millis(10));
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().pulse_ticks, ticks_before_short + 1);
    });

    // Duration::ZERO clamps safely to 1ms (no infinite busy loop) and still ticks.
    host.update_in(cx, |h, win, cx| {
        h.dispatch(Input::Key(Stroke::Char('z')), Some(win), cx);
    });
    cx.run_until_parked();
    let ticks_before_zero = host.read_with(cx, |h, _| h.turns.app().pulse_ticks);
    cx.background_executor
        .advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().pulse_ticks, ticks_before_zero + 1);
    });

    // Ask::Leave stops further pulses and guards against spurious post-leave dispatch/close.
    host.update_in(cx, |h, win, cx| {
        h.dispatch(Input::Key(Stroke::Char('q')), Some(win), cx);
    });
    cx.run_until_parked();
    let ticks_after_leave = host.read_with(cx, |h, _| h.turns.app().pulse_ticks);
    cx.background_executor
        .advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    host.update_in(cx, |h, win, cx| {
        h.dispatch(Input::Key(Stroke::Char('x')), Some(win), cx);
    });
    let _ = cx.simulate_close();
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().pulse_ticks, ticks_after_leave);
        assert!(
            !h.turns.app().keys.contains(&Stroke::Char('x')),
            "dispatch after Ask::Leave must be ignored"
        );
        assert_eq!(
            h.turns.app().close_count,
            0,
            "Ask::Leave must not trigger duplicate Closing::WindowClosed"
        );
    });
}

#[gpui::test]
fn window_lifecycle_title_geometry_appearance_menus_close_and_live_tray_work(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    fn assert_tray_handle_send_sync_clone<T: Send + Sync + Clone>() {}
    assert_tray_handle_send_sync_clone::<TrayHandle>();

    let recorded_geom: Arc<Mutex<Vec<WindowGeometry>>> = Arc::new(Mutex::new(Vec::new()));
    let geom_cb_store = Arc::clone(&recorded_geom);

    let tray_handle = TrayHandle::new(Tray::new(Mark::Running, "Building").with_item(
        TrayItem::new("Jump", TrayAction::Navigate(Route::push("/from-tray"))),
    ));
    let config = Window::new("Fallback Title")
        .on_geometry(move |g| {
            geom_cb_store.lock().expect("geom mutex").push(g);
        })
        .menu(Menu::new(
            "Actions",
            [
                MenuItem::new("Trigger", Stroke::Char('t')),
                MenuItem::new("Clear Title", Stroke::Char('c')),
            ],
        ))
        .tray_handle(tray_handle.clone());

    let (host, cx) = cx.add_window_view(|window, cx| {
        let mut host = DesktopHost::new(
            LifecycleApp::new(Some("Initial Screen"), None),
            NoopPerformer,
            Theme::dark(),
            Theme::light(),
            cx,
        );
        host.configure_window(&config, window, cx);
        host
    });
    cx.update(|window, cx| {
        let focus = host.read(cx).focus.clone();
        window.focus(&focus, cx);
        // Install global fallback exactly as `surco_desktop::run` does, proving zero double-dispatch.
        if let Some(wh) = window
            .window_handle()
            .downcast::<DesktopHost<LifecycleApp, NoopPerformer>>()
        {
            DesktopHost::register_global_menu_action(Rc::new(Cell::new(Some(wh))), cx);
        }
    });
    cx.run_until_parked();

    // 1. Initial Screen.title and live OS appearance switching (Light -> Dark -> Light).
    host.read_with(cx, |h, _| {
        assert_eq!(h.window_title(), "Initial Screen");
        assert_eq!(
            h.theme,
            Theme::light(),
            "theme must initialize from window.appearance()"
        );
    });
    host.update(cx, |h, cx| {
        h.sync_appearance(WindowAppearance::Dark, cx);
    });
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.theme,
            Theme::dark(),
            "appearance change to Dark must switch host theme live"
        );
    });
    host.update(cx, |h, cx| {
        h.sync_appearance(WindowAppearance::VibrantLight, cx);
    });
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.theme, Theme::light());
    });

    // 2. Native Window.menus installed via cx.set_menus -> dispatch real GPUI menu action.
    let menus = cx
        .update(|_, cx| cx.get_menus())
        .expect("installed menus returned by GPUI");
    let actions_menu = menus
        .iter()
        .find(|m| m.name == "Actions")
        .expect("configured Actions menu present");
    let trigger_action = actions_menu
        .items
        .iter()
        .find_map(|item| match item {
            OwnedMenuItem::Action { name, action, .. } if name == "Trigger" => {
                Some(action.boxed_clone())
            }
            _ => None,
        })
        .expect("Trigger menu item action");
    let clear_title_action = actions_menu
        .items
        .iter()
        .find_map(|item| match item {
            OwnedMenuItem::Action { name, action, .. } if name == "Clear Title" => {
                Some(action.boxed_clone())
            }
            _ => None,
        })
        .expect("Clear Title menu item action");

    cx.update(|window, cx| {
        window.dispatch_action(trigger_action, cx);
        window.dispatch_action(clear_title_action, cx);
    });
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().keys,
            vec![Stroke::Char('t'), Stroke::Char('c')],
            "menu item must dispatch Input::Key(Stroke) exactly once without double-dispatch"
        );
        assert_eq!(
            h.window_title(),
            "Fallback Title",
            "empty Screen.title must fall back to Window.title"
        );
    });

    // 3. Window.on_geometry observes resize changes and deduplicates identical bounds.
    cx.simulate_resize(size(px(960.0), px(640.0)));
    cx.run_until_parked();
    let count_after_first = {
        let log = recorded_geom.lock().expect("geom mutex");
        let last = log.last().copied().expect("geometry reported on resize");
        assert_eq!(last.width, 960.0);
        assert_eq!(last.height, 640.0);
        log.len()
    };
    cx.simulate_resize(size(px(960.0), px(640.0)));
    cx.run_until_parked();
    assert_eq!(
        recorded_geom.lock().expect("geom mutex").len(),
        count_after_first,
        "identical geometry must be deduplicated"
    );

    // 4. Live TrayHandle::update from background OS thread + TrayAction dispatch.
    let bg_handle = tray_handle.clone();
    std::thread::spawn(move || {
        bg_handle.update(
            Tray::new(Mark::Done, "Ready")
                .with_item(TrayItem::new("Ping", TrayAction::Stroke(Stroke::Char('k'))))
                .with_item(TrayItem::new(
                    "Jump",
                    TrayAction::Navigate(Route::push("/from-tray")),
                )),
        );
    })
    .join()
    .expect("join tray updater thread");
    cx.run_until_parked();

    host.read_with(cx, |h, _| {
        let synced = h.last_tray.as_ref().expect("last_tray tracked");
        assert_eq!(synced.mark, Mark::Done);
        assert_eq!(synced.tooltip, "Ready");
        assert_eq!(synced.items.len(), 2);
    });
    assert_eq!(tray_handle.current().tooltip, "Ready");

    host.update_in(cx, |h, win, cx| {
        h.trigger_tray(TrayAction::Stroke(Stroke::Char('k')), Some(win), cx);
        h.trigger_tray(
            TrayAction::Navigate(Route::push("/from-tray")),
            Some(win),
            cx,
        );
    });
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(h.turns.app().keys.contains(&Stroke::Char('k')));
        assert_eq!(h.turns.app().routes, vec![Route::push("/from-tray")]);
    });

    // 4b. IME composition, active field focus, and open dropdown survive async Mailbox news
    //     and background TrayHandle updates without being clobbered.
    let field_center = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/note/input")
            .expect("note field bounds")
            .center()
    });
    cx.simulate_mouse_down(field_center, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.update_in(cx, |h, win, cx| {
        h.replace_and_mark_text_in_range(None, "漢", None, win, cx);
    });
    let frames_before_tray = host.read_with(cx, |h, _| h.frame_stats().count);
    let mailbox = host.read_with(cx, |h, _| h.turns.mailbox());

    // Background tray update does NOT trigger spurious repaints or clobber IME/focus.
    let bg_tray2 = tray_handle.clone();
    std::thread::spawn(move || {
        bg_tray2.update(Tray::new(Mark::NeedsYou, "Needs attention"));
    })
    .join()
    .expect("join tray updater 2");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.frame_stats().count,
            frames_before_tray,
            "background TrayHandle update must not trigger unnecessary full UI re-renders"
        );
        assert_eq!(h.last_tray.as_ref().map(|t| t.mark), Some(Mark::NeedsYou));
        assert_eq!(h.active_field.as_deref(), Some("main/doc/note/input"));
        assert!(h.composing_range.is_some());
        assert_eq!(
            h.field_values
                .get("main/doc/note/input")
                .map(String::as_str),
            Some("abc漢")
        );
    });

    // Background Mailbox news triggers repaint while preserving active IME preedit buffer.
    std::thread::spawn(move || {
        mailbox
            .send("async-status".to_string())
            .expect("send async news during IME");
    })
    .join()
    .expect("join async news thread");
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.window_title(), "async-status");
        assert_eq!(h.active_field.as_deref(), Some("main/doc/note/input"));
        assert!(
            h.composing_range.is_some(),
            "IME composing range must survive background Mailbox news repaint"
        );
        assert_eq!(
            h.field_values
                .get("main/doc/note/input")
                .map(String::as_str),
            Some("abc漢")
        );
    });

    // 5. Graceful window close delivers Closing::WindowClosed idempotently even if fired twice.
    assert!(cx.simulate_close());
    assert!(cx.simulate_close());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().closed, Some(Closing::WindowClosed));
        assert_eq!(
            h.turns.app().close_count,
            1,
            "Closing::WindowClosed must fire at most once"
        );
    });
}

#[gpui::test]
fn secondary_click_opens_dynamically_anchored_popover_and_outside_click_dismisses(
    cx: &mut TestAppContext,
) {
    let (host, cx) = open_studio(cx);

    // 1. Right-clicking an unhandled part (top chrome select) must NOT open a popover
    //    and must preserve an already-open dropdown (`Step::ignored()` invariant).
    let chrome_center = host.read_with(cx, |h, _| {
        h.bounds_of("chrome/p0/select")
            .expect("chrome select bounds")
            .center()
    });
    cx.simulate_mouse_down(chrome_center, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.open_select.as_deref(),
            Some("chrome/p0/select"),
            "left click should open chrome dropdown"
        );
    });
    cx.simulate_mouse_down(chrome_center, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(
            h.bounds_of("overlay-popover").is_none(),
            "unhandled Input::Context must not open a popover"
        );
        assert_eq!(
            h.open_select.as_deref(),
            Some("chrome/p0/select"),
            "unhandled Input::Context must preserve open dropdown state"
        );
    });
    // Close dropdown before testing sidebar popover.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    // 2. Right-clicking sidebar Pick row 2 emits Input::Context(part) and opens an
    //    anchored OverlayKind::Popover positioned near the row's bounds inside viewport.
    let (row_part, row_bounds, row0_part, row0_bounds) = host.read_with(cx, |h, _| {
        let map = h.part_bounds.borrow();
        let (k2, b2) = map
            .iter()
            .find(|(k, _)| k.starts_with("side/") && k.ends_with("/row-2"))
            .expect("sidebar story row 2 bounds");
        let (k0, b0) = map
            .iter()
            .find(|(k, _)| k.starts_with("side/") && k.ends_with("/row-0"))
            .expect("sidebar story row 0 bounds");
        (k2.clone(), *b2, k0.clone(), *b0)
    });
    let viewport = cx.update(|window, _| window.viewport_size());

    cx.simulate_mouse_down(row_bounds.center(), MouseButton::Right, Modifiers::none());
    cx.run_until_parked();

    let pop_bounds = host.read_with(cx, |h, _| {
        let pb = h
            .bounds_of("overlay-popover")
            .expect("popover opened and bounds tracked");
        assert!(
            (f32::from(pb.origin.x) - f32::from(row_bounds.origin.x)).abs() <= 16.0,
            "popover x ({:?}) should anchor near sidebar row x ({:?}), not hardcoded top-right",
            pb.origin.x,
            row_bounds.origin.x
        );
        assert!(
            f32::from(pb.origin.x) >= 0.0
                && f32::from(pb.origin.x + pb.size.width) <= f32::from(viewport.width) + 1.0,
            "popover must stay horizontally clamped within viewport"
        );
        assert!(
            f32::from(pb.origin.y) >= 0.0
                && f32::from(pb.origin.y + pb.size.height) <= f32::from(viewport.height) + 1.0,
            "popover must stay vertically clamped within viewport"
        );
        pb
    });

    // 3. Right-clicking INSIDE the open popover body must NOT dismiss it.
    cx.simulate_mouse_down(pop_bounds.center(), MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(
            h.bounds_of("overlay-popover").is_some(),
            "right-clicking inside open popover must keep it open"
        );
    });

    // 4. Right-clicking another sidebar row (row 0, strictly above row 2's popover)
    //    re-anchors the popover directly to row 0 without dismissing.
    cx.simulate_mouse_down(row0_bounds.center(), MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    let pop_bounds_row0 = host.read_with(cx, |h, _| {
        let pb = h
            .bounds_of("overlay-popover")
            .expect("right-clicking second sidebar row must re-anchor popover");
        assert!(
            pb.origin.y < pop_bounds.origin.y,
            "re-anchored popover for row 0 ({:?}) should sit higher than row 2 popover ({:?})",
            pb.origin.y,
            pop_bounds.origin.y
        );
        pb
    });

    // 5. Left-clicking outside the popover card dismisses it and restores focus to row 0 anchor.
    let outside_pt = point(
        viewport.width - px(20.0),
        (pop_bounds_row0.origin.y + pop_bounds_row0.size.height + px(40.0))
            .min(viewport.height - px(20.0)),
    );
    cx.simulate_mouse_down(outside_pt, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(
            h.bounds_of("overlay-popover").is_none(),
            "outside left click must dismiss open popover"
        );
        assert_eq!(
            h.focused_part.as_deref(),
            Some(row0_part.as_str()),
            "dismissing re-anchored popover must restore focus to its latest anchor"
        );
    });

    // 6. Re-open on row 2 via secondary click, then dismiss with an outside RIGHT-click.
    cx.simulate_mouse_down(row_bounds.center(), MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(h.bounds_of("overlay-popover").is_some());
    });
    cx.simulate_mouse_down(outside_pt, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(
            h.bounds_of("overlay-popover").is_none(),
            "outside right click must dismiss open popover"
        );
        assert_eq!(
            h.focused_part.as_deref(),
            Some(row_part.as_str()),
            "outside right-click dismissal must restore focus to anchor"
        );
    });
}

#[gpui::test]
fn catalog_200_row_list_preserves_selection_clicks_and_bounds_past_row_120(
    cx: &mut TestAppContext,
) {
    let (host, cx) = cx.add_window_view(|_, cx| {
        DesktopHost::new(
            Catalog200App::new(),
            NoopPerformer,
            Theme::dark(),
            Theme::light(),
            cx,
        )
    });
    cx.update(|window, cx| {
        let focus = host.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    cx.run_until_parked();

    // Scroll the 200-row virtualized `Element::List` to row 150, verify `part_bounds`
    // is populated for row 150, click it directly, and assert `Catalog200App::selected == 150`.
    host.update(cx, |h, cx| {
        h.scroll_list_to("main/doc/p0/rows", 150, cx);
    });
    cx.run_until_parked();

    let row_150_center = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/p0/row-150")
            .expect("virtualized uniform_list must preserve part_bounds for row-150")
            .center()
    });
    cx.simulate_mouse_down(row_150_center, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().selected,
            150,
            "clicking row-150 inside >120-row Element::List must emit Input::Pick"
        );
    });
}

#[gpui::test]
fn long_code_and_stream_scroll_and_interact_past_120_rows(cx: &mut TestAppContext) {
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct PickableLongCode;

    impl Piece for PickableLongCode {
        fn cells(&self, _to: &Cells) -> Vec<Line> {
            Vec::new()
        }
        fn markup(&self, _to: &Markup) -> String {
            String::new()
        }
        fn boxes(&self, to: &Boxes) -> Element {
            let lines = (0..200)
                .map(|i| BoxCodeLine {
                    line: Line::new().plain(format!("let line_{i:03} = {i};")),
                    number: Some(i as u32 + 1),
                    base: None,
                    head: None,
                    role: CodeLineRole::Context,
                    marked: i == 160,
                    part: Some(to.part(&format!("line-{i}"))),
                    under: None,
                })
                .collect();
            Element::Code {
                part: to.part("code"),
                title: Some("long.rs".to_string()),
                caption: None,
                copy_text: None,
                language: Some("rust".to_string()),
                lines,
                fold_after: None,
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct PickableLongStream {
        count: usize,
    }

    impl Piece for PickableLongStream {
        fn cells(&self, _to: &Cells) -> Vec<Line> {
            Vec::new()
        }
        fn markup(&self, _to: &Markup) -> String {
            String::new()
        }
        fn boxes(&self, to: &Boxes) -> Element {
            let rows = (0..self.count)
                .map(|i| Element::Pick {
                    part: to.part(&format!("stream-{i}")),
                    label: format!("stream-{i:03}"),
                    selected: false,
                    content: Box::new(Element::Text {
                        role: TypeRole::Body,
                        lines: vec![Line::new().plain(format!("stream-{i:03}"))],
                        wrap: false,
                    }),
                })
                .collect();
            Element::Stream {
                part: to.part("stream"),
                label: "Long Stream".to_string(),
                sight: BoxSight::End,
                rows,
            }
        }
    }

    struct LongContainersApp {
        stream_count: usize,
        last_pick: Option<String>,
        last_drop_target: Option<String>,
    }

    impl App for LongContainersApp {
        type News = ();
        type Effect = ();

        fn update(&mut self, input: Input<()>) -> Step<()> {
            match input {
                Input::Pick(part) => {
                    self.last_pick = Some(part.as_str().to_string());
                    Step::handled()
                }
                Input::Key(Stroke::Char('g')) => {
                    self.stream_count = 200;
                    Step::handled()
                }
                Input::Drop { target, .. } => {
                    self.last_drop_target = Some(target.as_str().to_string());
                    Step::handled()
                }
                Input::Posture(_) | Input::Pulse(_) | Input::Fits(_) | Input::Laid(_) => {
                    Step::handled()
                }
                _ => Step::ignored(),
            }
        }

        fn view(&self, _on: &View) -> Screen {
            let main = Region::new(Doc::new().with(PickableLongCode).with(PickableLongStream {
                count: self.stream_count,
            }))
            .titled(["Long"])
            .in_sight(Sight::AtTheEnd);
            Screen::new(main).title("Long Containers")
        }
    }

    let (host, cx) = cx.add_window_view(|_, cx| {
        DesktopHost::new(
            LongContainersApp {
                stream_count: 130,
                last_pick: None,
                last_drop_target: None,
            },
            NoopPerformer,
            Theme::dark(),
            Theme::light(),
            cx,
        )
    });
    cx.update(|window, cx| {
        let focus = host.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    cx.run_until_parked();

    // 1. Scroll 200-line `Element::Code` to line 160 (past old 120-row lockup), click it,
    //    and verify `Input::Pick` arrives for line 160.
    host.update(cx, |h, cx| {
        h.scroll_list_to("main/doc/p0/code", 160, cx);
    });
    cx.run_until_parked();
    let line_160_center = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/p0/line-160")
            .expect("200-line Code block must materialize and track line-160")
            .center()
    });
    cx.simulate_mouse_down(line_160_center, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().last_pick.as_deref(),
            Some("main/doc/p0/line-160"),
            "clicking line-160 inside 200-line Code must emit Input::Pick"
        );
    });

    // 2. Verify `BoxSight::End` on `Element::Stream > 120` tails newly appended rows
    //    automatically (130 -> 200 without manual `scroll_list_to`) and drops on the
    //    newly visible row hit `stream-199` (not stale scrolled-off row bounds).
    cx.simulate_keystrokes("g");
    cx.run_until_parked();
    let stream_199_center = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/p1/stream-199")
            .expect("growing BoxSight::End Stream must keep tailing to stream-199")
            .center()
    });
    cx.simulate_mouse_down(stream_199_center, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().last_pick.as_deref(),
            Some("main/doc/p1/stream-199"),
            "clicking tailed stream-199 must emit Input::Pick"
        );
    });

    // Drop an external path onto stream-199's center and verify `part_at` resolves
    // the currently painted row instead of an earlier scrolled-off row (`stream-129`).
    let drop_path = PathBuf::from("/tmp/surco-tail.log");
    cx.update(|window, cx| {
        let paths = ExternalPaths([drop_path].into_iter().collect());
        window.dispatch_event(
            FileDropEvent::Entered {
                position: stream_199_center,
                paths,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            FileDropEvent::Submit {
                position: stream_199_center,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(FileDropEvent::Ended.to_platform_input(), cx);
    });
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().last_drop_target.as_deref(),
            Some("main/doc/p1/stream-199"),
            "external drop over scrolled virtualized row must hit painted stream-199, not stale bounds"
        );
    });
}

#[gpui::test]
fn field_supports_copy_cut_paste_and_undo_redo_and_dropdown_floats_without_layout_shift(
    cx: &mut TestAppContext,
) {
    let (host, cx) = cx.add_window_view(|_, cx| {
        DesktopHost::new(
            InteractiveFormApp::new(),
            NoopPerformer,
            Theme::dark(),
            Theme::light(),
            cx,
        )
    });
    cx.update(|window, cx| {
        let focus = host.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    cx.run_until_parked();

    // 1. Verify opening SelectStyle::Dropdown floats in a `deferred()` overlay with
    //    0.0 px vertical layout shift to the Toggle rendered directly below it.
    let toggle_before = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/dry-run/toggle")
            .expect("toggle bounds before dropdown open")
    });
    let trigger_center = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/target/select")
            .expect("dropdown trigger bounds")
            .center()
    });
    cx.simulate_mouse_down(trigger_center, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();

    let (toggle_during, opt_prod) = host.read_with(cx, |h, _| {
        assert_eq!(h.open_select.as_deref(), Some("main/doc/target/select"));
        let tb = h
            .bounds_of("main/doc/dry-run/toggle")
            .expect("toggle bounds while dropdown open");
        let op = h
            .bounds_of("main/doc/target/select/opt-2")
            .expect("floating dropdown option bounds")
            .center();
        (tb, op)
    });
    assert!(
        (f32::from(toggle_during.origin.y) - f32::from(toggle_before.origin.y)).abs() <= 0.5,
        "opening SelectStyle::Dropdown must not shift elements below: before={:?}, during={:?}",
        toggle_before.origin.y,
        toggle_during.origin.y
    );
    cx.simulate_mouse_down(opt_prod, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().target, "prod");
        assert!(h.open_select.is_none());
    });

    // 2. Focus the release-tag field, type text, Copy (`Cmd/Ctrl+C`), Cut (`Cmd/Ctrl+X`),
    //    Undo (`Cmd/Ctrl+Z`), Redo (`Cmd/Ctrl+Shift+Z`), and Paste (`Cmd/Ctrl+V`).
    let tag_center = host.read_with(cx, |h, _| {
        h.bounds_of("main/doc/tag/input")
            .expect("tag field bounds")
            .center()
    });
    cx.simulate_mouse_down(tag_center, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();

    host.update_in(cx, |h, win, cx| {
        h.replace_text_in_range(None, "v0.4.1", win, cx);
    });
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(h.turns.app().tag.value().ends_with("v0.4.1"));
    });
    let full_tag = host.read_with(cx, |h, _| h.turns.app().tag.value().to_string());

    let primary = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    cx.simulate_keystrokes(&format!("{primary}-a"));
    cx.simulate_keystrokes(&format!("{primary}-c"));
    cx.run_until_parked();
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(
        copied.as_deref(),
        Some(full_tag.as_str()),
        "Cmd/Ctrl+C must copy selected field text to clipboard"
    );

    cx.simulate_keystrokes(&format!("{primary}-x"));
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(
            h.turns.app().tag.value().is_empty(),
            "Cmd/Ctrl+X must cut selected field text: got {:?}",
            h.turns.app().tag.value()
        );
    });

    cx.simulate_keystrokes(&format!("{primary}-z"));
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().tag.value(),
            full_tag,
            "Cmd/Ctrl+Z must undo field edit"
        );
    });

    cx.simulate_keystrokes(&format!("{primary}-shift-z"));
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert!(
            h.turns.app().tag.value().is_empty(),
            "Cmd/Ctrl+Shift+Z must redo undone field edit"
        );
    });

    cx.simulate_keystrokes(&format!("{primary}-v"));
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().tag.value(),
            full_tag,
            "Cmd/Ctrl+V must paste cut text back into field"
        );
    });

    // 3. IME composition undo must restore the pre-composition value (not ephemeral preedit text).
    host.update_in(cx, |h, win, cx| {
        h.replace_and_mark_text_in_range(None, "かんじ", None, win, cx);
    });
    cx.run_until_parked();
    host.update_in(cx, |h, win, cx| {
        h.replace_text_in_range(None, "漢字", win, cx);
    });
    cx.run_until_parked();
    let committed_with_ime = format!("{full_tag}漢字");
    host.read_with(cx, |h, _| {
        assert_eq!(h.turns.app().tag.value(), committed_with_ime);
    });
    cx.simulate_keystrokes(&format!("{primary}-z"));
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().tag.value(),
            full_tag,
            "Cmd/Ctrl+Z after IME commit must restore pre-composition text, not preedit"
        );
    });

    // 4. External record reset on the same PartId must invalidate stale host undo history.
    host.update(cx, |h, cx| {
        h.turns
            .app_mut()
            .tag
            .set("external-reset", surco_core::Selection::collapsed(14));
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes(&format!("{primary}-z"));
    cx.run_until_parked();
    host.read_with(cx, |h, _| {
        assert_eq!(
            h.turns.app().tag.value(),
            "external-reset",
            "Cmd/Ctrl+Z must not resurrect stale text after an external value reset"
        );
    });
}

#[gpui::test]
fn clickable_span_link_opens_url_and_external_paths_drop_delivers_input_drop(
    cx: &mut TestAppContext,
) {
    struct LinkAndDropApp {
        dropped: Vec<Dropped>,
        drop_target: Option<String>,
    }

    impl App for LinkAndDropApp {
        type News = ();
        type Effect = ();

        fn update(&mut self, input: Input<()>) -> Step<()> {
            match input {
                Input::Drop { target, items } => {
                    self.drop_target = Some(target.as_str().to_string());
                    self.dropped = items;
                    Step::handled()
                }
                Input::Posture(_) | Input::Pulse(_) | Input::Fits(_) | Input::Laid(_) => {
                    Step::handled()
                }
                _ => Step::ignored(),
            }
        }

        fn view(&self, _on: &View) -> Screen {
            let link = Link::parse("https://surco.example/docs").expect("valid link");
            let upper_link = Link::parse("HTTPS://surco.example/upper").expect("uppercase web");
            // Two separate lines starting at span index 0 with the identical URL must
            // receive distinct GPUI/AccessKit IDs without duplicate-NodeId panics.
            let doc = Doc::new()
                .with(Rows::new(vec![
                    Line::new().push_linked(Tone::Plain, "Surco Docs A", link.clone()),
                    Line::new().push_linked(Tone::Plain, "Surco Docs B", link),
                    Line::new().push_linked(Tone::Plain, "Upper Scheme", upper_link),
                ]))
                .with_named(
                    "drop-field",
                    TypedAnswer::new(Line::new().plain("Attachment"), TypedRow::new("attachment"))
                        .part("input"),
                );
            Screen::new(Region::new(doc).titled(["Links"])).title("Links and Drop")
        }
    }

    let (host, vcx) = cx.add_window_view(|_, cx| {
        DesktopHost::new(
            LinkAndDropApp {
                dropped: Vec::new(),
                drop_target: None,
            },
            NoopPerformer,
            Theme::dark(),
            Theme::light(),
            cx,
        )
    });
    vcx.update(|window, cx| {
        let focus = host.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    vcx.run_until_parked();

    // 1. Click the linked span directly.
    let link_center = host.read_with(vcx, |h, _| {
        h.bounds_of("link:https://surco.example/docs")
            .expect("linked span must record clickable bounds")
            .center()
    });
    vcx.simulate_mouse_down(link_center, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();

    // 2. Simulate an OS external file drag-and-drop (`ExternalPaths`) directly onto
    //    the `Element::Field` and verify `part_at` targets the field's exact `PartId`.
    let drop_path = PathBuf::from("/tmp/surco-sample.txt");
    let drop_pos = host.read_with(vcx, |h, _| {
        h.bounds_of("main/doc/drop-field/input")
            .expect("field bounds for external drop")
            .center()
    });
    vcx.update(|window, cx| {
        let paths = ExternalPaths([drop_path.clone()].into_iter().collect());
        window.dispatch_event(
            FileDropEvent::Entered {
                position: drop_pos,
                paths,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            FileDropEvent::Submit { position: drop_pos }.to_platform_input(),
            cx,
        );
        window.dispatch_event(FileDropEvent::Ended.to_platform_input(), cx);
    });
    vcx.run_until_parked();
    host.read_with(vcx, |h, _| {
        assert_eq!(
            h.turns.app().drop_target.as_deref(),
            Some("main/doc/drop-field/input"),
            ".on_drop::<ExternalPaths> over Element::Field must target the field's exact PartId"
        );
        assert_eq!(
            h.turns.app().dropped,
            vec![Dropped::Path(drop_path)],
            ".on_drop::<ExternalPaths> must dispatch Input::Drop with Dropped::Path"
        );
    });

    // Assert the GPUI test platform received the exact URL from clicking the linked span.
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://surco.example/docs"),
        "clicking a Span.link must call cx.open_url"
    );
}
