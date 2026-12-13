//! Static HTML5 + inline SVG document builder backed by the unified [`crate::v1::vdom`]
//! pipeline, strict CSP3 metadata, optional external stylesheet linking, and
//! automatic heading TOC extraction.

use surco_core::v1::{Node, Shell, Strings};
use surco_tokens::v2::Theme;

use crate::csp::{script_hash, static_page_csp_meta};

#[cfg(any(not(target_arch = "wasm32"), feature = "embedded-css"))]
use super::style::{adaptive_stylesheet, stylesheet};
use super::vdom::{
    TocEntry, WebUiState, build_shell_vnode, build_vnode, collect_toc, esc, esc_attr,
    serialize_vnode, vnode_has_copy,
};

/// Minimal static-page copy helper targeting `[data-copy]` uniformly across
/// `Copyable` and `CodeBlock` controls.
pub const COPY_SCRIPT: &str = include_str!("copy_v1.js");

/// Builder for a zero-network standalone or externally styled HTML5 document
/// rendered directly from [`surco_core::v1::Node`] or [`surco_core::v1::Shell`].
#[derive(Debug, Clone)]
pub struct Page {
    title: String,
    theme: Option<Theme>,
    external_stylesheet: Option<String>,
    strings: Strings,
}

impl Page {
    /// Creates a new [`Page`] with the given `<title>`.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            theme: None,
            external_stylesheet: None,
            strings: Strings::english(),
        }
    }

    /// Pins a single explicit [`Theme`] instead of emitting the adaptive
    /// `prefers-color-scheme` / `prefers-contrast` stylesheet.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = Some(theme);
        self
    }

    /// Links a shared external stylesheet (`<link rel="stylesheet" href="...">`)
    /// instead of embedding the full CSS stylesheet inline in `<style>`.
    #[must_use]
    pub fn with_external_stylesheet(mut self, href: impl Into<String>) -> Self {
        let trimmed = href.into().trim().to_string();
        if !trimmed.is_empty() {
            self.external_stylesheet = Some(trimmed);
        }
        self
    }

    /// Overrides the default English chrome copy strings.
    #[must_use]
    pub fn with_strings(mut self, strings: Strings) -> Self {
        self.strings = strings;
        self
    }

    /// Renders a [`Node`] into a complete HTML5 document using the unified
    /// `Node -> VNode` builder (collecting headings for the TOC in one pass
    /// without removing callouts or notes from document flow).
    #[must_use]
    pub fn render(&self, node: &Node) -> String {
        let ui = WebUiState {
            strings: self.strings.clone(),
            ..WebUiState::for_static()
        };
        let vnode = build_vnode(node, &ui);
        let toc = collect_toc(&vnode);
        let has_copy = vnode_has_copy(&vnode);
        let main_html = serialize_vnode(&vnode);
        let toc_html = build_toc(&toc);

        let page_cls = if toc_html.is_some() {
            "s-doc-page"
        } else {
            "s-doc-page s-doc-no-toc"
        };
        let mut body = format!(r#"<div class="{page_cls}">"#);
        if let Some(toc_nav) = toc_html {
            body.push_str(&toc_nav);
        }
        body.push_str(r#"<main class="s-doc-main">"#);
        body.push_str(&main_html);
        body.push_str("</main></div>");

        self.wrap_html(&body, has_copy)
    }

    /// Renders a full [`Shell`] snapshot into a complete full-bleed HTML5
    /// document using the unified `Shell -> VNode` builder.
    #[must_use]
    pub fn render_shell(&self, shell: &Shell) -> String {
        let ui = WebUiState {
            strings: self.strings.clone(),
            ..WebUiState::for_static()
        };
        let vnode = build_shell_vnode(shell, &ui);
        let has_copy = vnode_has_copy(&vnode);
        let body = serialize_vnode(&vnode);
        self.wrap_html(&body, has_copy)
    }

    fn wrap_html(&self, body: &str, has_copy: bool) -> String {
        let (csp, script_tag) = if has_copy {
            let hash = script_hash(COPY_SCRIPT);
            (
                static_page_csp_meta(Some(&hash)),
                format!("\n<script>{COPY_SCRIPT}</script>"),
            )
        } else {
            (static_page_csp_meta(None), String::new())
        };

        let style_head = if let Some(href) = &self.external_stylesheet {
            format!(r#"<link rel="stylesheet" href="{}">"#, esc_attr(href))
        } else {
            self.inline_style_tag()
        };

        let title = esc(if self.title.trim().is_empty() {
            "Surco"
        } else {
            &self.title
        });

        let html_attrs = match &self.theme {
            Some(t) => {
                let scheme = super::style::theme_color_scheme(t);
                let contrast = if t.high_contrast { "high" } else { "standard" };
                format!(r#" lang="en" data-theme="{scheme}" data-contrast="{contrast}""#)
            }
            None => String::from(r#" lang="en""#),
        };

        format!(
            "<!doctype html>\n<html{html_attrs}>\n<head>\n\
             <meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n\
             <meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\">\n\
             <title>{title}</title>\n\
             {style_head}\n\
             </head>\n\
             <body>\n\
             {body}{script_tag}\n\
             </body>\n\
             </html>\n"
        )
    }

    #[cfg(any(not(target_arch = "wasm32"), feature = "embedded-css"))]
    fn inline_style_tag(&self) -> String {
        let css = match &self.theme {
            Some(t) => stylesheet(t),
            None => adaptive_stylesheet(),
        };
        format!("<style>\n{css}\n</style>")
    }

    #[cfg(all(target_arch = "wasm32", not(feature = "embedded-css")))]
    fn inline_style_tag(&self) -> String {
        r#"<link rel="stylesheet" href="./surco.css">"#.to_string()
    }
}

fn build_toc(entries: &[TocEntry]) -> Option<String> {
    let items: Vec<String> = entries
        .iter()
        .filter(|e| e.level <= 3)
        .map(|e| {
            let cls = if e.level >= 3 {
                "s-toc-link s-toc-sub"
            } else {
                "s-toc-link"
            };
            format!(
                r##"<a class="{cls}" href="#{}">{}</a>"##,
                esc_attr(&e.id),
                esc(&e.title),
            )
        })
        .collect();
    (items.len() >= 2).then(|| {
        format!(
            r#"<nav class="s-toc" aria-label="On this page"><div class="s-toc-title">On this page</div>{}</nav>"#,
            items.concat()
        )
    })
}
