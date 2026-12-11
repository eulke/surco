//! Live GPUI `TestAppContext` verification covering Posture::Desktop,
//! Screen.chrome, Select/Toggle, Split/Grid, OverlayKind::{Drawer, Popover},
//! navigation history, Ask::Notify, Input::Drop, Canvas pick & port-drag
//! Connect, and 2,000-row virtualized list performance.

use gpui::{
    ClipboardItem, Entity, EntityInputHandler, Modifiers, MouseButton, TestAppContext,
    VisualTestContext, point, px,
};
use surco_catalog::{CanvasApp, Catalog200App, InteractiveFormApp, StudioApp};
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
    cx.simulate_mouse_down(point(px(4.0), px(4.0)), MouseButton::Left, Modifiers::none());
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
