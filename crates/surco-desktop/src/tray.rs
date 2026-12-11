//! Native cross-platform system-tray bridge for [`crate::Tray`] and [`crate::TrayHandle`].
//!
//! Uses `tray-icon` (native `NSStatusItem` on macOS, Win32 `Shell_NotifyIcon` on
//! Windows, pure-Rust D-Bus StatusNotifierItem via `ksni` on Linux) so zero GTK
//! headers or `unsafe` blocks are needed and zero platform types leak into
//! `surco-desktop`'s public API. Degrades cleanly without panicking in headless
//! environments where no system tray host is available.

use std::sync::Arc;

use surco_core::Mark;
use surco_tokens::{Rgb, Theme};
use tray_icon::menu::{Menu as NativeMenu, MenuEvent, MenuItem as NativeMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::paint::tone_rgb;
use crate::window::{Tray, TrayAction};

const TRAY_ICON_DIM: u32 = 22;
const MENU_ID_PREFIX: &str = "surco-tray:";

/// Generation-tagged tray menu dispatch table shared with tests and the live OS tray.
#[derive(Debug, Clone)]
pub(crate) struct TrayMenuState {
    generation: u64,
    actions: Vec<TrayAction>,
}

impl TrayMenuState {
    #[must_use]
    pub(crate) fn new(tray: &Tray) -> Self {
        Self {
            generation: 1,
            actions: tray.items.iter().map(|i| i.action.clone()).collect(),
        }
    }

    pub(crate) fn advance(&mut self, tray: &Tray) {
        self.generation = self.generation.wrapping_add(1).max(1);
        self.actions = tray.items.iter().map(|i| i.action.clone()).collect();
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// Formats the stable generation-scoped menu identifier for item `index`.
    #[must_use]
    pub(crate) fn item_id(&self, index: usize) -> String {
        format_menu_id(self.generation, index)
    }

    /// Resolves a native menu identifier back to a [`TrayAction`] if and only if
    /// it belongs to the live menu generation (preventing stale clicks across updates).
    #[must_use]
    pub(crate) fn resolve(&self, raw_id: &str) -> Option<TrayAction> {
        let (generation, idx) = parse_menu_id(raw_id)?;
        if generation != self.generation {
            return None;
        }
        self.actions.get(idx).cloned()
    }
}

/// Formats a generation-scoped tray menu item identifier.
#[must_use]
pub(crate) fn format_menu_id(generation: u64, index: usize) -> String {
    format!("{MENU_ID_PREFIX}{generation}:{index}")
}

/// Parses a generation-scoped tray menu item identifier.
#[must_use]
pub(crate) fn parse_menu_id(raw: &str) -> Option<(u64, usize)> {
    let rest = raw.strip_prefix(MENU_ID_PREFIX)?;
    let (gen_str, idx_str) = rest.split_once(':')?;
    let generation = gen_str.parse::<u64>().ok()?;
    let idx = idx_str.parse::<usize>().ok()?;
    Some((generation, idx))
}

/// Renders a crisp 22x22 RGBA status badge for `mark` using `theme`'s semantic tokens.
#[must_use]
pub(crate) fn render_tray_rgba(mark: Mark, theme: &Theme) -> (Vec<u8>, u32, u32) {
    let size = TRAY_ICON_DIM as usize;
    let mut buf = vec![0u8; size * size * 4];
    let Rgb(fr, fg, fb) = tone_rgb(theme, mark.tone());
    let Rgb(ir, ig, ib) = theme.page.ground;
    let center = (size as f32 - 1.0) * 0.5;
    let outer_r = (size as f32) * 0.44;
    let inner_r = outer_r - 2.1;

    let set_px = |buf: &mut [u8], x: usize, y: usize, r: u8, g: u8, b: u8, a: u8| {
        if x < size && y < size {
            let i = (y * size + x) * 4;
            buf[i] = r;
            buf[i + 1] = g;
            buf[i + 2] = b;
            buf[i + 3] = a;
        }
    };

    let hollow = matches!(mark, Mark::Absent | Mark::Skipped);

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > outer_r + 0.7 {
                continue;
            }
            let edge_alpha = ((outer_r + 0.5 - dist).clamp(0.0, 1.0) * 255.0).round() as u8;
            if edge_alpha == 0 {
                continue;
            }
            if hollow && dist < inner_r {
                continue;
            }
            set_px(&mut buf, x, y, fr, fg, fb, edge_alpha);
        }
    }

    // Paint an unmistakable inner glyph so status is distinguishable beyond color alone.
    let paint_glyph = |buf: &mut [u8], gx: i32, gy: i32| {
        if gx >= 0 && gy >= 0 {
            let (ux, uy) = (gx as usize, gy as usize);
            if ux < size && uy < size {
                let (r, g, b) = if hollow { (fr, fg, fb) } else { (ir, ig, ib) };
                set_px(buf, ux, uy, r, g, b, 255);
            }
        }
    };

    match mark {
        Mark::Done => {
            // Checkmark stroke.
            for &(x, y) in &[
                (6, 11),
                (7, 12),
                (8, 13),
                (9, 14),
                (10, 13),
                (11, 12),
                (12, 11),
                (13, 10),
                (14, 9),
                (15, 8),
                (7, 11),
                (8, 12),
                (9, 13),
                (10, 12),
                (11, 11),
                (12, 10),
                (13, 9),
                (14, 8),
            ] {
                paint_glyph(&mut buf, x, y);
            }
        }
        Mark::Failed => {
            // Centered crisp X mark on 22x22 canvas (center 10.5 -> 7..=14).
            for d in -3..=3 {
                let cx = 10 + d;
                let cy1 = 10 + d;
                let cy2 = 11 - d;
                paint_glyph(&mut buf, cx, cy1);
                paint_glyph(&mut buf, cx + 1, cy1);
                paint_glyph(&mut buf, cx, cy2);
                paint_glyph(&mut buf, cx + 1, cy2);
            }
        }
        Mark::Running => {
            // Centered inner ring / activity dot.
            for y in 8..=13 {
                for x in 8..=13 {
                    let dx = x as f32 - 10.5;
                    let dy = y as f32 - 10.5;
                    let d = (dx * dx + dy * dy).sqrt();
                    if (1.5..=2.8).contains(&d) {
                        paint_glyph(&mut buf, x, y);
                    }
                }
            }
        }
        Mark::NeedsYou => {
            // Distinct centered diamond (`◆`) matching Surco's canonical NeedsYou glyph.
            for y in 6..=15 {
                for x in 6..=15 {
                    let manhattan = (x as f32 - 10.5).abs() + (y as f32 - 10.5).abs();
                    if manhattan <= 4.5 {
                        paint_glyph(&mut buf, x, y);
                    }
                }
            }
        }
        Mark::Caution => {
            // Exclamation stem + dot (`!`) distinct from NeedsYou diamond.
            for y in 6..=11 {
                paint_glyph(&mut buf, 10, y);
                paint_glyph(&mut buf, 11, y);
            }
            for y in 14..=15 {
                paint_glyph(&mut buf, 10, y);
                paint_glyph(&mut buf, 11, y);
            }
        }
        Mark::Reroute => {
            // Right arrow.
            for x in 6..=14 {
                paint_glyph(&mut buf, x, 10);
                paint_glyph(&mut buf, x, 11);
            }
            for d in 1..=3 {
                paint_glyph(&mut buf, 14 - d, 10 - d);
                paint_glyph(&mut buf, 14 - d, 11 + d);
            }
        }
        Mark::Stopped => {
            // Solid stop square.
            for y in 8..=13 {
                for x in 8..=13 {
                    paint_glyph(&mut buf, x, y);
                }
            }
        }
        Mark::Skipped => {
            // Diagonal slash across hollow ring.
            for d in -4..=4 {
                paint_glyph(&mut buf, 11 + d, 11 - d);
                paint_glyph(&mut buf, 10 + d, 11 - d);
            }
        }
        Mark::Absent => {
            // Hollow ring with subtle center dash.
            for x in 8..=13 {
                paint_glyph(&mut buf, x, 10);
                paint_glyph(&mut buf, x, 11);
            }
        }
    }

    (buf, TRAY_ICON_DIM, TRAY_ICON_DIM)
}

fn build_native_icon(mark: Mark, theme: &Theme) -> Option<Icon> {
    let (rgba, width, height) = render_tray_rgba(mark, theme);
    Icon::from_rgba(rgba, width, height).ok()
}

fn build_native_menu(tray: &Tray, state: &TrayMenuState) -> NativeMenu {
    let menu = NativeMenu::new();
    for (idx, item) in tray.items.iter().enumerate() {
        let native_item = NativeMenuItem::with_id(state.item_id(idx), &item.label, true, None);
        let _ = menu.append(&native_item);
    }
    menu
}

/// Live OS system-tray owner kept on the main thread for the lifetime of a desktop window.
pub(crate) struct NativeTray {
    icon: TrayIcon,
    menu_state: TrayMenuState,
    last_tray: Tray,
    last_icon_colors: (Rgb, Rgb),
}

impl NativeTray {
    /// Attempts to register a native system tray icon and menu.
    ///
    /// Returns `None` without panicking if the platform tray service is unavailable
    /// (for example, in headless CI or restricted desktop sessions).
    #[must_use]
    pub(crate) fn try_new(
        initial: &Tray,
        theme: &Theme,
        on_menu_id: Arc<dyn Fn(String) + Send + Sync>,
    ) -> Option<Self> {
        let menu_state = TrayMenuState::new(initial);
        let menu = build_native_menu(initial, &menu_state);

        MenuEvent::set_event_handler(Some(Arc::new(move |ev: MenuEvent| {
            on_menu_id(ev.id.0);
        })));

        let mut builder = TrayIconBuilder::new()
            .with_id("surco-desktop-tray")
            .with_tooltip(&initial.tooltip)
            .with_menu(Box::new(menu));
        if let Some(icon) = build_native_icon(initial.mark, theme) {
            builder = builder.with_icon(icon);
        }

        match builder.build() {
            Ok(icon) => Some(Self {
                icon,
                menu_state,
                last_tray: initial.clone(),
                last_icon_colors: (tone_rgb(theme, initial.mark.tone()), theme.page.ground),
            }),
            Err(_) => {
                MenuEvent::set_event_handler(None);
                None
            }
        }
    }

    /// Refreshes the native tray icon, tooltip, and menu whenever `tray` or `theme` changed.
    pub(crate) fn apply(&mut self, tray: &Tray, theme: &Theme) {
        let next_colors = (tone_rgb(theme, tray.mark.tone()), theme.page.ground);
        let mark_or_theme_changed =
            self.last_tray.mark != tray.mark || self.last_icon_colors != next_colors;
        let tooltip_changed = self.last_tray.tooltip != tray.tooltip;
        let items_changed = self.last_tray.items != tray.items;

        if mark_or_theme_changed && let Some(icon) = build_native_icon(tray.mark, theme) {
            let _ = self.icon.set_icon(Some(icon));
        }
        if tooltip_changed {
            let _ = self.icon.set_tooltip(Some(tray.tooltip.as_str()));
        }
        if items_changed {
            self.menu_state.advance(tray);
            let menu = build_native_menu(tray, &self.menu_state);
            self.icon.set_menu(Some(Box::new(menu)));
        }

        self.last_tray = tray.clone();
        self.last_icon_colors = next_colors;
    }

    /// Resolves a native menu click identifier against the currently installed menu generation.
    #[must_use]
    pub(crate) fn resolve_action(&self, raw_id: &str) -> Option<TrayAction> {
        self.menu_state.resolve(raw_id)
    }
}

impl Drop for NativeTray {
    fn drop(&mut self) {
        MenuEvent::set_event_handler(None);
    }
}

#[cfg(test)]
mod tests {
    use surco_core::{Mark, Route, Stroke};
    use surco_tokens::Theme;

    use super::{TrayMenuState, format_menu_id, parse_menu_id, render_tray_rgba};
    use crate::window::{Tray, TrayAction, TrayItem};

    #[test]
    fn tray_rgba_renders_non_empty_and_hue_independent_distinct_silhouettes() {
        let marks = [
            Mark::Done,
            Mark::Failed,
            Mark::Running,
            Mark::NeedsYou,
            Mark::Caution,
            Mark::Reroute,
            Mark::Stopped,
            Mark::Skipped,
            Mark::Absent,
        ];
        for theme in [Theme::dark(), Theme::light()] {
            let mut silhouettes: Vec<(Mark, Vec<u8>)> = Vec::with_capacity(marks.len());
            for mark in marks {
                let (rgba, w, h) = render_tray_rgba(mark, &theme);
                assert_eq!(rgba.len(), (w * h * 4) as usize);
                let chunks = rgba.as_chunks::<4>().0;
                let opaque = chunks.iter().filter(|px| px[3] > 0).count();
                assert!(opaque > 40, "expected visible badge pixels for {mark:?}");
                // Classify each pixel as background (0), badge foreground (1), or glyph cutout (2)
                // independent of the mark's hue so WCAG 1.4.1 shape distinction is verified.
                let ground = [
                    theme.page.ground.0,
                    theme.page.ground.1,
                    theme.page.ground.2,
                ];
                let mask: Vec<u8> = chunks
                    .iter()
                    .map(|px| {
                        if px[3] == 0 {
                            0
                        } else if [px[0], px[1], px[2]] == ground {
                            2
                        } else {
                            1
                        }
                    })
                    .collect();
                silhouettes.push((mark, mask));
            }
            for i in 0..silhouettes.len() {
                for j in (i + 1)..silhouettes.len() {
                    assert_ne!(
                        silhouettes[i].1, silhouettes[j].1,
                        "marks {:?} and {:?} must have distinct hue-independent tray silhouettes",
                        silhouettes[i].0, silhouettes[j].0
                    );
                }
            }
        }
    }

    #[test]
    fn menu_state_rejects_stale_generation_ids_after_update() {
        let initial = Tray::new(Mark::Running, "Building").with_item(TrayItem::new(
            "Open",
            TrayAction::Navigate(Route::push("/home")),
        ));
        let mut state = TrayMenuState::new(&initial);
        let gen1_id = state.item_id(0);
        assert_eq!(parse_menu_id(&gen1_id), Some((1, 0)));
        assert_eq!(
            state.resolve(&gen1_id),
            Some(TrayAction::Navigate(Route::push("/home")))
        );

        let updated = Tray::new(Mark::Done, "Ready")
            .with_item(TrayItem::new("Help", TrayAction::Stroke(Stroke::Char('?'))));
        state.advance(&updated);
        assert_eq!(state.generation(), 2);
        // Stale click from generation 1 must be ignored after update.
        assert_eq!(state.resolve(&gen1_id), None);
        let gen2_id = format_menu_id(2, 0);
        assert_eq!(
            state.resolve(&gen2_id),
            Some(TrayAction::Stroke(Stroke::Char('?')))
        );
    }
}
