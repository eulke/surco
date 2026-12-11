//! Standalone desktop Studio binary opened by `surco desktop` or CI's desktop job.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]

use surco_catalog::StudioApp;
use surco_core::{Mark, NoopPerformer, Route, Stroke};
use surco_desktop::{Menu, MenuItem, Tray, TrayAction, TrayHandle, TrayItem, Window};

fn main() {
    let tray_handle = TrayHandle::new(
        Tray::new(Mark::Done, "Surco Studio")
            .with_item(TrayItem::new(
                "Open Canvas Story",
                TrayAction::Navigate(Route::push("/story/drawing/canvas")),
            ))
            .with_item(TrayItem::new(
                "Open Interactive Form",
                TrayAction::Navigate(Route::push("/story/applications/interactive-form")),
            ))
            .with_item(TrayItem::new(
                "Toggle Inspector",
                TrayAction::Stroke(Stroke::Char('i')),
            )),
    );
    let tray_for_geom = tray_handle.clone();

    let window = Window::new("Surco Studio")
        .on_geometry(move |geom| {
            let mut next = tray_for_geom.current();
            next.tooltip = format!(
                "Surco Studio ({}x{})",
                geom.width.round() as i32,
                geom.height.round() as i32
            );
            tray_for_geom.update(next);
        })
        .menu(Menu::new(
            "Catalog",
            [
                MenuItem::new("Next Story", Stroke::Down),
                MenuItem::new("Previous Story", Stroke::Up),
                MenuItem::new("Toggle Source", Stroke::Char('s')),
                MenuItem::new("Help", Stroke::Char('?')),
                MenuItem::new("Quit", Stroke::Char('q')),
            ],
        ))
        .tray_handle(tray_handle);
    surco_desktop::run(StudioApp::new(), NoopPerformer, window);
}
