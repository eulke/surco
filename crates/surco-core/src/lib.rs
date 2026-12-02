//! Pure semantic document, element, block, diagram, and code primitives for Surco.
//!
//! `surco-core` is the pure presentation core of the `surco` design system:
//! it carries zero IO, platform, ANSI escape, HTML, or TUI dependencies,
//! building strictly on [`surco_tokens`].

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub use surco_tokens;

#[cfg(test)]
mod tests {
    use super::surco_tokens::{Theme, assert_wcag_floors};

    #[test]
    fn reexported_tokens_satisfy_wcag_floors() {
        assert!(assert_wcag_floors(&Theme::dark()).is_ok());
        assert!(assert_wcag_floors(&Theme::light()).is_ok());
    }
}
