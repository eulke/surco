//! Pure HTML, CSS custom-property token sheet, and SVG diagram rendering surface for Surco.
//!
//! `surco-web` renders [`Doc`] documents, all 46 [`Block`](surco_core::Block) variants,
//! [`Element`](surco_core::Element) trees, and [`Screen`] layouts into self-contained HTML
//! with zero network requests (enforced via Content Security Policy `default-src 'none'`),
//! dynamic `--s-*` CSS custom properties derived from [`Theme`], and layered SVG flowcharts.
//!
//! Untrusted URLs in [`Span::link`](surco_core::Span::link) and file outputs are strictly
//! sanitized via [`sanitize_url`]; only `https:`, `http:`, `mailto:`, `#`, `/`, `./`, and
//! `../` targets are emitted as `<a href>`, while unsafe schemes (including `javascript:`,
//! `vbscript:`, `data:`, and `file://`) degrade cleanly to unlinked text or `<code>`.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

mod asked;
mod card;
mod code;
mod decision;
mod desk;
mod diagram;
mod element;
mod markdown;
mod notices;
mod page;
mod screen;
mod style;
mod tables;
mod text;

#[cfg(test)]
use std::collections::HashSet;

pub use style::{adaptive_token_stylesheet, token_stylesheet};
pub use surco_core::components::Screen;
pub use surco_core::{Depth, Doc, Glyphs, Look, Motion, Paint, Surface, Width};
pub use surco_tokens::{Ground, Theme};
pub use text::sanitize_url;

mod blocks;

/// Default fallback `<title>` when neither [`Html::with_title`] nor a document
/// headline/title supplies one.
const DEFAULT_TITLE: &str = "surco";

/// The glyph set a browser page is drawn with: browsers render Unicode directly.
const GLYPHS: Glyphs = Glyphs::Unicode;

/// The width reported via [`Html::look`] so builders know a page wraps prose
/// cleanly at wide layouts without narrow terminal truncation.
const CELLS: usize = 120;

const SO: &str = "so";
const FIX: &str = "fix";
const NEXT: &str = "next";
const HELP: &str = "help:";
const REFUSED: &str = "error:";
const NOTHING_NEEDS_YOU: &str = "nothing needs you";

/// Pure HTML + CSS custom-property rendering surface for [`Doc`] and [`Screen`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Html {
    title: Option<String>,
    theme: Option<Theme>,
}

impl Html {
    /// Creates an [`Html`] surface with default adaptive light/dark theming
    /// and document-derived `<title>` (falling back to `"surco"`).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            title: None,
            theme: None,
        }
    }

    /// Sets an explicit HTML `<title>` overriding any title derived from the document.
    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Sets an explicit [`Theme`] for `--s-*` CSS custom properties in [`Surface::draw`],
    /// replacing the default adaptive light/dark media query stylesheet.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = Some(theme);
        self
    }

    /// Renders the structural body markup for `doc` without `<head>`, tokens,
    /// stylesheet, or script wrappers.
    #[must_use]
    pub fn body(&self, doc: &Doc) -> String {
        page::body(doc)
    }

    /// Renders a full-screen [`Screen`] layout into HTML grid markup without
    /// `<head>`, tokens, stylesheet, or script wrappers.
    #[must_use]
    pub fn screen(&self, screen: &Screen) -> String {
        screen::screen(screen)
    }

    /// The [`Look`] a document is built with for a browser page: Unicode glyphs,
    /// plain paint, 120-cell nominal width, and still motion.
    #[must_use]
    pub fn look(&self) -> Look {
        Look {
            glyphs: GLYPHS,
            paint: Paint::Plain,
            width: Width::of(Some(CELLS), None),
            motion: Motion::Still,
        }
    }
}

impl Surface for Html {
    /// Complete standalone HTML5 document with CSP, `--s-*` tokens, styles, and
    /// copy-button script.
    type Output = String;

    fn draw(&self, doc: &Doc) -> String {
        page::whole(doc, self.title.as_deref(), self.theme.as_ref())
    }
}

/// Checks whether a standalone HTML document rendered by `surco-web` has balanced
/// structural TOC targets (every `#s-N` nav anchor resolves to an `id="s-N"`).
#[cfg(test)]
pub(crate) fn toc_links_match_ids(html: &str) -> bool {
    let mut ids = HashSet::new();
    for part in html.split("id=\"") {
        if let Some(end) = part.find('"') {
            let id = &part[..end];
            if id.starts_with("s-") {
                ids.insert(id);
            }
        }
    }
    for part in html.split("href=\"#") {
        if let Some(end) = part.find('"') {
            let target = &part[..end];
            if target.starts_with("s-") && !ids.contains(target) {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests;
