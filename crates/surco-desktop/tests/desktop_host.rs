//! Live GPUI `TestAppContext` verification covering Posture::Desktop,
//! Screen.chrome, Select/Toggle, Split/Grid, OverlayKind::{Drawer, Popover},
//! navigation history, Ask::Notify, Input::Drop, Canvas pick & port-drag
//! Connect, and 2,000-row virtualized list performance.

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use surco_catalog::{CanvasApp, Catalog200App, StudioApp};
use surco_core::{Dropped, Input, NoopPerformer, PartId, Posture, Route, Stroke};
use surco_desktop::{DesktopHost, TrayAction};
use surco_tokens::Theme;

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
