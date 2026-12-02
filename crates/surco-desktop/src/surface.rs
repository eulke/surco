//! Pure GPUI-compatible desktop surface contract trait, [`surco_core::Surface`]
//! coherence bridge, and pure-data [`ContractSurface`] reference implementation.

use surco_core::{
    Component, Depth, Doc, Glyphs, Look, Motion, Paint, RenderContext, Surface, Width,
};

use crate::element::Element;
use crate::screen::Screen;
use crate::theme::Theme;
use crate::viewport::Viewport;

/// Object-safe surface contract implemented by native/GPUI desktop renderers.
///
/// Every method takes non-generic references so callers can pass `&dyn DesktopSurface`
/// or `Box<dyn DesktopSurface>` across crate boundaries.
pub trait DesktopSurface {
    /// Output produced when rendering a [`Doc`] or [`Element`] tree.
    type Output;
    /// Output produced when rendering a full-screen [`Screen`].
    type ScreenOutput;

    /// Active 24-bit desktop [`Theme`].
    fn theme(&self) -> &Theme;

    /// Active logical-pixel [`Viewport`].
    fn viewport(&self) -> Viewport;

    /// Renders a semantic [`Doc`] for this desktop surface.
    fn render_doc(&self, doc: &Doc) -> Self::Output;

    /// Renders a pre-lowered desktop [`Element`] tree.
    fn render_element(&self, element: &Element) -> Self::Output;

    /// Renders a resolved desktop [`Screen`].
    fn render_screen(&self, screen: &Screen) -> Self::ScreenOutput;

    /// Bridges a [`surco_core::Screen`] using [`Self::theme`] and [`Self::viewport`]
    /// and delegates to [`Self::render_screen`].
    fn render_core_screen(&self, screen: &surco_core::Screen) -> Self::ScreenOutput {
        let desktop_screen = Screen::from_core(screen, self.theme(), self.viewport());
        self.render_screen(&desktop_screen)
    }

    /// Renders a [`Component`] at `depth`, honoring [`Viewport::reduced_motion`],
    /// and delegates to [`Self::render_element`].
    fn render_component(&self, component: &dyn Component, depth: Depth) -> Self::Output {
        let viewport = self.viewport();
        let motion = if viewport.reduced_motion {
            Motion::Still
        } else {
            Motion::Moves
        };
        let cx = RenderContext::with_depth(
            Look {
                glyphs: Glyphs::Unicode,
                paint: Paint::Plain,
                width: Width::of(None, None),
                motion,
            },
            depth,
        );
        let core_element = component.render(&cx);
        let desktop_element = Element::from_core(&core_element, self.theme());
        self.render_element(&desktop_element)
    }
}

impl<T: DesktopSurface + ?Sized> DesktopSurface for &T {
    type Output = T::Output;
    type ScreenOutput = T::ScreenOutput;

    fn theme(&self) -> &Theme {
        (**self).theme()
    }

    fn viewport(&self) -> Viewport {
        (**self).viewport()
    }

    fn render_doc(&self, doc: &Doc) -> Self::Output {
        (**self).render_doc(doc)
    }

    fn render_element(&self, element: &Element) -> Self::Output {
        (**self).render_element(element)
    }

    fn render_screen(&self, screen: &Screen) -> Self::ScreenOutput {
        (**self).render_screen(screen)
    }
}

impl<T: DesktopSurface + ?Sized> DesktopSurface for Box<T> {
    type Output = T::Output;
    type ScreenOutput = T::ScreenOutput;

    fn theme(&self) -> &Theme {
        (**self).theme()
    }

    fn viewport(&self) -> Viewport {
        (**self).viewport()
    }

    fn render_doc(&self, doc: &Doc) -> Self::Output {
        (**self).render_doc(doc)
    }

    fn render_element(&self, element: &Element) -> Self::Output {
        (**self).render_element(element)
    }

    fn render_screen(&self, screen: &Screen) -> Self::ScreenOutput {
        (**self).render_screen(screen)
    }
}

/// Coherence-safe adapter exposing any [`DesktopSurface`] as a [`surco_core::Surface`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceBridge<S>(pub S);

impl<S: DesktopSurface> Surface for SurfaceBridge<S> {
    type Output = S::Output;

    fn draw(&self, doc: &Doc) -> Self::Output {
        self.0.render_doc(doc)
    }
}

/// Pure-data reference implementation of [`DesktopSurface`] and [`surco_core::Surface`]
/// producing resolved [`Element`] trees and [`Screen`] models without a windowing runtime.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContractSurface {
    theme: Theme,
    viewport: Viewport,
}

impl ContractSurface {
    /// Creates a [`ContractSurface`] configured with `theme` and `viewport`.
    #[must_use]
    pub const fn new(theme: Theme, viewport: Viewport) -> Self {
        Self { theme, viewport }
    }

    /// Creates a dark-themed [`ContractSurface`] at the default desktop viewport.
    #[must_use]
    pub const fn dark() -> Self {
        Self::new(Theme::dark(), Viewport::new(1280, 800))
    }

    /// Creates a light-themed [`ContractSurface`] at the default desktop viewport.
    #[must_use]
    pub const fn light() -> Self {
        Self::new(Theme::light(), Viewport::new(1280, 800))
    }

    /// Returns a copy of this surface targeting `viewport`.
    #[must_use]
    pub const fn with_viewport(mut self, viewport: Viewport) -> Self {
        self.viewport = viewport;
        self
    }
}

impl DesktopSurface for ContractSurface {
    type Output = Element;
    type ScreenOutput = Screen;

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn viewport(&self) -> Viewport {
        self.viewport
    }

    fn render_doc(&self, doc: &Doc) -> Self::Output {
        Element::from_doc(doc, &self.theme)
    }

    fn render_element(&self, element: &Element) -> Self::Output {
        element.clone()
    }

    fn render_screen(&self, screen: &Screen) -> Self::ScreenOutput {
        screen.clone()
    }
}

impl Surface for ContractSurface {
    type Output = Element;

    fn draw(&self, doc: &Doc) -> Self::Output {
        self.render_doc(doc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::components::{Prose, Region};
    use surco_core::{Mark, Tone, badge};

    struct MotionProbe;
    impl Component for MotionProbe {
        fn render(&self, cx: &RenderContext) -> surco_core::Element {
            let label = match cx.look.motion {
                Motion::Still => "still",
                Motion::Moves => "active",
            };
            badge(Tone::Done, label).mark(Mark::Done)
        }
    }

    #[test]
    fn contract_surface_bridges_docs_screens_and_reduced_motion() {
        let surface = ContractSurface::dark();
        let doc = Doc::new().with(Prose::new("contract check"));
        assert_eq!(surface.draw(&doc), surface.render_doc(&doc));

        let core_screen = surco_core::Screen::new(Region::new(doc)).title("Desktop Contract");
        let rendered_screen = surface.render_core_screen(&core_screen);
        assert_eq!(rendered_screen.title.as_deref(), Some("Desktop Contract"));

        let active_el = surface.render_component(&MotionProbe, Depth::Glance);
        assert!(matches!(
            active_el,
            Element::Badge { ref label, .. } if label == "active"
        ));

        let still_surface = ContractSurface::light()
            .with_viewport(Viewport::new(1024, 768).with_reduced_motion(true));
        let still_el = still_surface.render_component(&MotionProbe, Depth::Full);
        assert!(matches!(
            still_el,
            Element::Badge { ref label, .. } if label == "still"
        ));
    }
}
