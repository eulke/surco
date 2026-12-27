//! Pure, zero-WASM, `wasm32`-clean static HTML5 + scoped inline SVG renderer
//! for portable [`surco_core::doc::Document`]s.
//!
//! Emits semantic HTML5 markup, per-SVG scoped `<defs>` vector charts and
//! Sugiyama DAGs (zero `data:` URIs), token-driven CSS custom properties, and
//! hardened CSP3 `<meta>` policies with internally computed SHA-256 script hashes.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod csp;
mod escape;
mod icon;
mod meter;
pub mod page;
pub mod svg;

pub use csp::{script_hash, static_page_csp_meta};
pub use escape::escape_html;
pub use page::{Page, document_css, render_document_fragment};
pub use svg::{render_chart_svg, render_graph_svg};

#[cfg(test)]
mod tests;
