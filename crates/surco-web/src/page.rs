//! Self-contained static HTML5 page builder with hashed CSP and automatic TOC.

use surco_core::boxes::{Boxes, Element, GroupRole};
use surco_core::{Doc, Screen};
use surco_tokens::Theme;

use crate::csp::{script_hash, static_page_csp_meta};
use crate::render::{TocEntry, esc, render_element, render_screen};
use crate::style::{adaptive_stylesheet, stylesheet};

const COPY_SCRIPT: &str = include_str!("copy.js");

/// Builder for a standalone, zero-network HTML5 page with strict CSP.
#[derive(Debug, Clone)]
pub struct Page {
    title: String,
    theme: Option<Theme>,
}

impl Page {
    /// Creates a new static [`Page`] with the given document `<title>`.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            theme: None,
        }
    }

    /// Pins a single explicit [`Theme`] instead of adapting to
    /// `prefers-color-scheme`.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = Some(theme);
        self
    }

    /// Renders `doc` into a complete self-contained HTML5 document.
    #[must_use]
    pub fn draw(&self, doc: &Doc) -> String {
        let root = doc.boxes(&Boxes::default());
        let (main_el, aside_el) = split_top_note(root);
        let main_rendered = render_element(&main_el);
        let aside_html = aside_el.map(|a| render_element(&a).html);
        let toc_html = build_toc(&main_rendered.toc);

        let mut classes = vec!["s-page"];
        if toc_html.is_none() {
            classes.push("no-toc");
        }
        if aside_html.is_none() {
            classes.push("no-aside");
        }

        let mut body = format!(r#"<div class="{}">"#, classes.join(" "));
        if let Some(toc) = toc_html {
            body.push_str(&toc);
        }
        body.push_str(r#"<main class="s-doc">"#);
        body.push_str(&main_rendered.html);
        body.push_str("</main>");
        if let Some(aside) = aside_html {
            body.push_str(r#"<aside class="s-aside">"#);
            body.push_str(&aside);
            body.push_str("</aside>");
        }
        body.push_str("</div>");

        self.wrap_html(&body)
    }

    /// Renders a whole [`Screen`] snapshot into a complete self-contained
    /// HTML5 document.
    #[must_use]
    pub fn draw_screen(&self, screen: &Screen) -> String {
        let boxes = screen.boxes(&Boxes::default());
        let rendered = render_screen(&boxes);
        self.wrap_html(&rendered.html)
    }

    fn wrap_html(&self, body: &str) -> String {
        let css = match &self.theme {
            Some(t) => stylesheet(t),
            None => adaptive_stylesheet(),
        };
        let hash = script_hash(COPY_SCRIPT);
        let csp = static_page_csp_meta(Some(&hash));
        let title = esc(if self.title.trim().is_empty() {
            "Surco"
        } else {
            &self.title
        });
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\">\n<title>{title}</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{body}\n<script>{COPY_SCRIPT}</script>\n</body>\n</html>\n"
        )
    }
}

fn split_top_note(root: Element) -> (Element, Option<Element>) {
    match root {
        Element::Stack {
            axis,
            gap,
            align,
            wrap,
            children,
        } => {
            let mut main_children = Vec::with_capacity(children.len());
            let mut aside = None;
            for child in children {
                if aside.is_none()
                    && matches!(
                        &child,
                        Element::Group {
                            role: GroupRole::Note,
                            ..
                        }
                    )
                {
                    aside = Some(child);
                } else {
                    main_children.push(child);
                }
            }
            (
                Element::Stack {
                    axis,
                    gap,
                    align,
                    wrap,
                    children: main_children,
                },
                aside,
            )
        }
        other => (other, None),
    }
}

fn build_toc(entries: &[TocEntry]) -> Option<String> {
    let items: Vec<String> = entries
        .iter()
        .filter(|e| e.level <= 3)
        .map(|e| {
            let cls = if e.level >= 3 { r#" class="sub""# } else { "" };
            format!(r##"<a{cls} href="#{}">{}</a>"##, esc(&e.id), esc(&e.title))
        })
        .collect();
    (items.len() >= 2).then(|| {
        format!(
            r#"<nav class="s-toc" aria-label="on this page"><h2>on this page</h2>{}</nav>"#,
            items.concat()
        )
    })
}
