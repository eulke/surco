use surco_core::components::{Prose, Region, Side, SideAt};
use surco_core::{
    BarKind, Component, Depth, Doc, Line, Mark, PanelBorder, PanelStyle, RenderContext, SplitRatio,
    Surface, Tone, TreeNode, badge, bar, divider, element::text, grid, hstack, panel, pill,
    spacer_flex, sparkline, split, tree, vstack,
};
use surco_desktop::{
    ContractSurface, Corner, DesktopOverlay, DesktopSurface, Element, Insets, Screen,
    SidePlacement, Space, Style, StyledLine, SurfaceBridge, Theme, Viewport, WcagError,
};

struct GpuiLikeBackend {
    theme: Theme,
    viewport: Viewport,
}

impl DesktopSurface for GpuiLikeBackend {
    type Output = String;
    type ScreenOutput = String;

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn viewport(&self) -> Viewport {
        self.viewport
    }

    fn render_doc(&self, doc: &Doc) -> String {
        let el = Element::from_doc(doc, &self.theme);
        self.render_element(&el)
    }

    fn render_element(&self, element: &Element) -> String {
        match element {
            Element::Empty => String::new(),
            Element::Text { line, .. } => line.plain_text(),
            Element::Badge { label, style, .. } => format!("badge({label}:{})", style.fg),
            Element::VStack {
                children, gap_px, ..
            } => {
                let parts: Vec<String> = children.iter().map(|c| self.render_element(c)).collect();
                format!("vstack[{gap_px}px]({})", parts.join(","))
            }
            Element::Block(block) => format!("block({:?})", block.prompt_kind()),
            _ => "other".to_string(),
        }
    }

    fn render_screen(&self, screen: &Screen) -> String {
        format!(
            "screen(bg={},side={},overlay={})",
            screen.ground_color,
            matches!(screen.side, Some(SidePlacement::Docked { .. })),
            screen.has_overlay()
        )
    }
}

fn draw_through_core_surface<O>(surface: &dyn Surface<Output = O>, doc: &Doc) -> O {
    surface.draw(doc)
}

fn render_through_dyn_desktop(
    surface: &dyn DesktopSurface<Output = String, ScreenOutput = String>,
    doc: &Doc,
) -> String {
    surface.render_doc(doc)
}

#[test]
fn desktop_surface_supports_trait_objects_and_surface_bridge() {
    let backend = GpuiLikeBackend {
        theme: Theme::dark(),
        viewport: Viewport::new(1280, 800),
    };
    let doc = Doc::new()
        .with_element(badge(Tone::Done, "verified").mark(Mark::Done))
        .with(Prose::new("body"));

    let dyn_out = render_through_dyn_desktop(&backend, &doc);
    assert!(dyn_out.starts_with("vstack[12px](badge(verified:#"));
    assert!(!dyn_out.contains('\x1b'));

    let boxed: Box<dyn DesktopSurface<Output = String, ScreenOutput = String>> =
        Box::new(GpuiLikeBackend {
            theme: Theme::light(),
            viewport: Viewport::new(800, 600),
        });
    let boxed_out = boxed.render_doc(&doc);
    assert!(boxed_out.starts_with("vstack[12px](badge(verified:#"));
    assert!(!boxed_out.contains('\x1b'));

    let bridged = SurfaceBridge(&backend);
    let core_out = draw_through_core_surface(&bridged, &doc);
    assert_eq!(core_out, dyn_out);
}

#[test]
fn contract_surface_losslessly_bridges_all_elements_blocks_and_screens() {
    let surface = ContractSurface::dark().with_viewport(Viewport::new(1440, 900));
    assert!(surface.theme().validate_wcag().is_ok());

    struct SampleComponent;
    impl Component for SampleComponent {
        fn render(&self, _cx: &RenderContext) -> surco_core::Element {
            vstack([
                surco_core::Element::Empty,
                text("text"),
                spacer_flex(),
                divider(),
                badge(Tone::Done, "badge").mark(Mark::Done),
                pill(Tone::Running, "pill"),
                bar(0.4, 1.0).toned(Tone::Done),
                surco_core::Element::Bar {
                    kind: BarKind::Segmented {
                        segments: vec![],
                        gapped: false,
                    },
                    label: None,
                    cells: None,
                },
                sparkline([1.0, 4.0]).toned(Tone::NeedsYou),
                tree([TreeNode::new("node")]),
                hstack([text("h")]),
                grid(2, [text("g")]),
                split(text("l"), text("r")).ratio(SplitRatio::percent(40)),
                panel(text("p"))
                    .style(PanelStyle::accent(Tone::Caution).with_border(PanelBorder::AccentEdge)),
            ])
        }
    }

    let rendered = surface.render_component(&SampleComponent, Depth::Dig);
    let Element::VStack { children, .. } = rendered else {
        panic!("expected VStack from SampleComponent");
    };
    assert_eq!(children.len(), 14);

    let core_screen = surco_core::Screen::new(Region::new(Doc::new().with(Prose::new("main"))))
        .side(Side::right(Region::new(
            Doc::new().with(Prose::new("side")),
        )))
        .title("Surco Desktop");
    let screen = surface.render_core_screen(&core_screen);
    assert!(matches!(
        screen.side,
        Some(SidePlacement::Docked {
            at: SideAt::Right,
            ..
        })
    ));
    assert!(screen.main_focused());

    // Confirm WCAG error & style/theme contract types are ergonomic at crate root
    let mut bad = *Theme::light().tokens();
    bad.tones.faint = bad.page.ground;
    let err: WcagError = Theme::new(bad)
        .validate_wcag()
        .expect_err("zero contrast should fail WCAG");
    assert!(!err.violations.is_empty());

    let style = Style::plain(surface.theme());
    assert_eq!(style.fg, surface.theme().page().ink);
    let line = StyledLine::from_core(&Line::new().plain("clean"), surface.theme());
    assert_eq!(line.plain_text(), "clean");
    assert_eq!(surface.theme().spacing_px(Space::Lg), 16);
    assert_eq!(surface.theme().radius_px(Corner::Full), 9999);
    assert_ne!(Insets::all(4), Insets::ZERO);
    let _overlay = DesktopOverlay::from_core(
        &surco_core::Overlay::new("Confirm", Doc::new()),
        surface.theme(),
    );
}
