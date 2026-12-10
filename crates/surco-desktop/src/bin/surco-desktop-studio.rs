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
use surco_desktop::{Menu, MenuItem, Tray, TrayAction, TrayItem, Window};

fn main() {
    let window = Window::new("Surco Studio")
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
        .tray(
            Tray::new(Mark::Done, "Surco Studio")
                .with_item(TrayItem::new(
                    "Open Canvas Story",
                    TrayAction::Navigate(Route::push("/story/drawing/canvas")),
                ))
                .with_item(TrayItem::new(
                    "Toggle Inspector",
                    TrayAction::Stroke(Stroke::Char('i')),
                )),
        );
    surco_desktop::run(StudioApp::new(), NoopPerformer, window);
}
