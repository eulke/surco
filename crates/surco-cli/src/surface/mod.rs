//! Terminal rendering surface over [`surco_core`].
//!
//! Renders [`Doc`](surco_core::Doc), [`Block`](surco_core::Block), [`Element`](surco_core::Element), and
//! [`Screen`](surco_core::Screen) values into styled [`Line`](surco_core::Line)
//! lists or painted ANSI strings via [`Terminal`].

pub mod diff;
pub mod terminal;

pub use terminal::{BoxSize, Paned, Placed, Terminal, said_whole};

use surco_core::{Code, Glyphs};

/// Where `code` is, as the parts its title says it in: its file, then each
/// enclosing symbol after the `within` glyph.
pub(crate) fn code_title(code: &Code, glyphs: Glyphs) -> Vec<String> {
    std::iter::once(code.at.clone())
        .chain(
            code.within
                .iter()
                .map(|inner| format!("{} {inner}", glyphs.within())),
        )
        .collect()
}
