//! Desktop screen layout contract bridging [`surco_core::Screen`] with
//! logical-pixel [`Viewport`] geometry and responsive side-pane placement.

use surco_core::Rgb;
use surco_core::components::{
    Attention, Legend, Measure, Meter, Noted, Overlay, Region, SideAt, Sight, Tally,
};

use crate::element::Element;
use crate::theme::Theme;
use crate::viewport::Viewport;

const PX_PER_CELL_HINT: u32 = 8;

/// Responsive placement of a [`Screen`]'s companion side region.
#[derive(Debug, Clone, PartialEq)]
pub enum SidePlacement {
    /// Side region docked beside the main region when [`Viewport::shows_side`] is `true`.
    Docked {
        /// Side edge (`Left` or `Right`).
        at: SideAt,
        /// Rendered region content.
        region: DesktopRegion,
        /// Whether keyboard focus is held by this side region.
        focused: bool,
    },
    /// Side region collapsed below [`Viewport::side_breakpoint_px`], carrying its
    /// fallback elements from `Side::instead`.
    Collapsed {
        /// Fallback elements appended or offered in place of the docked side pane.
        fallback: Vec<Element>,
    },
}

/// Primary or companion desktop screen region with resolved content and geometry hints.
#[derive(Debug, Clone, PartialEq)]
pub struct DesktopRegion {
    /// Title segments for the region header.
    pub title: Vec<String>,
    /// Optional trailing edge label.
    pub edge: Option<String>,
    /// Region content lowered to desktop [`Element`]s.
    pub body: Element,
    /// Scroll state requested by the application.
    pub sight: Sight,
    /// Original column measure, if specified.
    pub measure: Option<Measure>,
    /// Maximum reading column width in logical pixels derived from `measure`.
    pub max_width_px: Option<u32>,
    /// Whether the region centers its measured column.
    pub centered: bool,
    /// Whether this region renders a navigable item list.
    pub lists_items: bool,
}

impl DesktopRegion {
    /// Converts a [`surco_core::Region`] into a [`DesktopRegion`] resolved against `theme`.
    #[must_use]
    pub fn from_core(region: &Region, theme: &Theme) -> Self {
        Self {
            title: region.title.clone(),
            edge: region.edge.clone(),
            body: Element::from_doc(&region.doc, theme),
            sight: region.sight,
            measure: region.measure,
            max_width_px: region.measure.map(|m| {
                u32::try_from(m.cells)
                    .unwrap_or(u32::MAX)
                    .saturating_mul(PX_PER_CELL_HINT)
            }),
            centered: region.measure.is_some_and(|m| m.centred),
            lists_items: region.lists_items,
        }
    }
}

/// Modal overlay opened above a desktop [`Screen`].
#[derive(Debug, Clone, PartialEq)]
pub struct DesktopOverlay {
    /// Overlay dialog title.
    pub title: String,
    /// Overlay body lowered to desktop [`Element`]s.
    pub body: Element,
    /// Key bindings active while this overlay is open.
    pub legend: Legend,
    /// Requested scroll state.
    pub sight: Sight,
    /// Whether this overlay prompts for confirmation.
    pub confirms: bool,
}

impl DesktopOverlay {
    /// Converts a [`surco_core::Overlay`] into a [`DesktopOverlay`] resolved against `theme`.
    #[must_use]
    pub fn from_core(overlay: &Overlay, theme: &Theme) -> Self {
        Self {
            title: overlay.title.clone(),
            body: Element::from_doc(&overlay.doc, theme),
            legend: overlay.legend.clone(),
            sight: overlay.sight,
            confirms: overlay.confirms,
        }
    }
}

/// Complete desktop screen model with resolved regions, responsive side-pane
/// placement, 24-bit ground color, and host viewport metrics.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    /// Optional host window title.
    pub title: Option<String>,
    /// Breadcrumb trail from outermost to innermost context.
    pub trail: Vec<String>,
    /// Summary status counts.
    pub tally: Tally,
    /// Optional header banner across the top of the screen.
    pub about: Option<Element>,
    /// Primary content region.
    pub main: DesktopRegion,
    /// Optional companion side region (docked or collapsed based on `viewport`).
    pub side: Option<SidePlacement>,
    /// Optional resource usage meter.
    pub meter: Option<Meter>,
    /// Optional attention banner requesting human action.
    pub attention: Option<Attention>,
    /// Optional transient outcome notice.
    pub noted: Option<Noted>,
    /// Screen-local key bindings.
    pub legend: Legend,
    /// Global key bindings active when text input is inactive.
    pub anywhere: Legend,
    /// Whether direct text input is active on screen.
    pub typed: bool,
    /// Optional modal overlay open above the screen.
    pub overlay: Option<DesktopOverlay>,
    /// Target viewport geometry and responsive thresholds.
    pub viewport: Viewport,
    /// Resolved 24-bit window ground color.
    pub ground_color: Rgb,
}

impl Screen {
    /// Converts a [`surco_core::Screen`] into a desktop [`Screen`] resolved
    /// against `theme` and `viewport`.
    #[must_use]
    pub fn from_core(screen: &surco_core::Screen, theme: &Theme, viewport: Viewport) -> Self {
        let side = screen.side.as_ref().map(|side| {
            if viewport.shows_side() {
                SidePlacement::Docked {
                    at: side.at,
                    region: DesktopRegion::from_core(&side.region, theme),
                    focused: side.focused,
                }
            } else {
                SidePlacement::Collapsed {
                    fallback: side
                        .instead
                        .iter()
                        .map(|block| Element::from_block(block, theme))
                        .collect(),
                }
            }
        });
        Self {
            title: screen.title.clone(),
            trail: screen.trail.clone(),
            tally: screen.tally.clone(),
            about: screen
                .about
                .as_ref()
                .map(|doc| Element::from_doc(doc, theme)),
            main: DesktopRegion::from_core(&screen.main, theme),
            side,
            meter: screen.meter.clone(),
            attention: screen.attention.clone(),
            noted: screen.noted.clone(),
            legend: screen.legend.clone(),
            anywhere: screen.anywhere.clone(),
            typed: screen.typed,
            overlay: screen
                .overlay
                .as_ref()
                .map(|overlay| DesktopOverlay::from_core(overlay, theme)),
            viewport,
            ground_color: theme.page().ground,
        }
    }

    /// Returns `true` when keyboard focus belongs to [`Self::main`] rather than
    /// a docked, focused side region.
    #[must_use]
    pub fn main_focused(&self) -> bool {
        !matches!(
            &self.side,
            Some(SidePlacement::Docked { focused: true, .. })
        )
    }

    /// Returns the active key [`Legend`] (overlay legend when an overlay is open,
    /// otherwise screen-local [`Self::legend`]).
    #[must_use]
    pub fn active_legend(&self) -> &Legend {
        match &self.overlay {
            Some(overlay) => &overlay.legend,
            None => &self.legend,
        }
    }

    /// Returns `true` when a modal overlay is currently open.
    #[must_use]
    pub const fn has_overlay(&self) -> bool {
        self.overlay.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::Doc;
    use surco_core::components::{Prose, Side};

    #[test]
    fn screen_side_placement_responds_to_viewport_breakpoint() {
        let theme = Theme::dark();
        let core_screen = surco_core::Screen::new(Region::new(Doc::new().with(Prose::new("main"))))
            .side(
                Side::left(Region::new(Doc::new().with(Prose::new("side"))))
                    .focused(true)
                    .instead([Prose::new("compact fallback").into()]),
            )
            .legend(Legend::new().key("q", "quit"));

        let wide = Screen::from_core(&core_screen, &theme, Viewport::new(1280, 800));
        assert!(matches!(
            wide.side,
            Some(SidePlacement::Docked {
                at: SideAt::Left,
                focused: true,
                ..
            })
        ));
        assert!(!wide.main_focused());
        assert!(!wide.has_overlay());
        assert_eq!(wide.active_legend(), &core_screen.legend);

        let narrow = Screen::from_core(&core_screen, &theme, Viewport::new(800, 600));
        let Some(SidePlacement::Collapsed { ref fallback }) = narrow.side else {
            assert!(matches!(narrow.side, Some(SidePlacement::Collapsed { .. })));
            return;
        };
        assert_eq!(fallback.len(), 1);
        assert!(narrow.main_focused());
    }

    #[test]
    fn active_legend_prefers_open_overlay_legend() {
        let theme = Theme::light();
        let overlay_legend = Legend::new().key("esc", "close");
        let core_screen = surco_core::Screen::new(Region::new(Doc::new()))
            .legend(Legend::new().key("enter", "open"))
            .overlay(Overlay::new("Help", Doc::new()).legend(overlay_legend.clone()));

        let screen = Screen::from_core(&core_screen, &theme, Viewport::default());
        assert!(screen.has_overlay());
        assert_eq!(screen.active_legend(), &overlay_legend);
        assert_eq!(screen.ground_color, theme.page().ground);
    }
}
