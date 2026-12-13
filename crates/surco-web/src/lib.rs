//! Static HTML5, CSS custom-property token sheet, SVG diagrams, and WebAssembly
//! browser application host for Surco.
//!
//! Maps [`surco_core::Element`] trees to semantic HTML5 + SVG, generates a
//! `rem`-scaled stylesheet with focus rings, `forced-colors`, and reduced-motion
//! rules, wraps static documents in a zero-network standalone [`Page`] with a
//! SHA-256 CSP script hash, and mounts live [`surco_core::App`] instances in
//! browsers on `wasm32-unknown-unknown`.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

#[cfg(feature = "build")]
pub mod build;
pub mod csp;
#[cfg(target_arch = "wasm32")]
pub mod mount;
pub mod page;
pub mod render;
pub mod style;
pub mod v1;
pub mod vdom;
pub mod wasm_entry;

#[cfg(feature = "build")]
pub use build::{
    WebBuild, WebBuildReport, build_bundle, gzip_size, parse_wasm_imports, verify_wasm_imports,
};
#[cfg(target_arch = "wasm32")]
pub use mount::{Mounted, Root, mount, mount_selector};
pub use page::Page;
pub use render::{Rendered, TocEntry, esc, render_element, render_screen};
pub use style::{adaptive_stylesheet, stylesheet};
pub use vdom::{
    HostUiState, PatchMetrics, VElement, VNode, build_element_vdom, build_screen_vdom, patch_vnode,
};

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::boxes::{Boxes, ChartKind};
    use surco_core::components::{
        Chart, ChartEntry, Cohort, Headline, Prose, Select, SummaryStrip, Toggle,
    };
    use surco_core::diagram::{Diagram, Direction, Edge, Flowchart, Node};
    use surco_core::{Doc, Mark, Tone};
    use surco_tokens::Theme;

    #[test]
    fn static_page_has_hashed_csp_rem_stylesheet_and_accessible_elements() {
        let chart = Flowchart::new(Direction::Right)
            .with_node(Node::new("a", "Build").with_mark(Mark::Done))
            .with_node(Node::new("b", "Ship"))
            .with_edge(Edge::new(0, 1).with_label("ok"));
        let strip = SummaryStrip::new(
            10,
            "runs",
            [
                Cohort::new("done", 8, Tone::Done),
                Cohort::new("failed", 2, Tone::Failed),
            ],
        );
        let editorial = Chart::new(
            ChartKind::HorizontalBars,
            "Latency",
            "ms",
            [ChartEntry::new("p50", 4.0, "4 ms", Tone::Running)],
        );
        let doc = Doc::new()
            .with(Headline::new(
                Mark::Done,
                "release",
                "<script>alert(1)</script>",
            ))
            .with(Prose::new("Body text"))
            .with(Select::new("env", [("dev", "Dev"), ("prod", "Prod")]).selected("prod"))
            .with(Toggle::new("dry run", true))
            .with(strip)
            .with(editorial)
            .with(Diagram::from(chart));

        let html = Page::new("Release").draw(&doc);
        assert!(html.contains("script-src 'sha256-"));
        assert!(!html.contains("script-src 'unsafe-inline'"));
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains(":focus-visible"));
        assert!(html.contains("@media (forced-colors:active)"));
        assert!(html.contains("@media (prefers-reduced-motion:reduce)"));
        assert!(html.contains("rem;"));
        assert!(html.contains("<select"));
        assert!(html.contains(r#"role="switch""#));
        assert!(html.contains(r#"class="s-table sr-only""#));
        assert!(html.contains("<svg"));
    }

    #[test]
    fn stylesheet_includes_focus_token_for_explicit_theme() {
        let css = stylesheet(&Theme::dark());
        assert!(css.contains("--s-focus:#"));
        assert!(css.contains("color-scheme:dark"));
        assert!(css.contains(".s-split.s-split-resizable"));
        assert!(css.contains("overflow-anchor:none"));
        let el = Doc::new().with(Prose::new("hi")).boxes(&Boxes::default());
        assert!(render_element(&el).html.contains("hi"));
    }

    #[test]
    fn render_screen_workspace_classes_and_legend_no_duplicate_keycap() {
        use surco_core::Screen;
        use surco_core::components::{Legend, Region, Side};
        use surco_core::prompt::Stroke;

        let main = Region::new(Doc::new().with(Prose::new("main body")));
        let no_side = Screen::new(main.clone())
            .legend(Legend::new().key(Stroke::Char('s'), "source"))
            .boxes(&Boxes::default());
        let html_no_side = render_screen(&no_side).html;
        assert!(html_no_side.contains(r#"<div class="s-workspace s-no-side">"#));
        assert!(html_no_side.contains("<kbd>s</kbd><span>source</span>"));
        assert!(!html_no_side.contains("<kbd>s</kbd><span>s source</span>"));

        let with_side = Screen::new(main)
            .side(Side::right(Region::new(
                Doc::new().with(Prose::new("side")),
            )))
            .boxes(&Boxes::default());
        let html_side = render_screen(&with_side).html;
        assert!(html_side.contains(r#"<div class="s-workspace s-side-right">"#));
    }
}
