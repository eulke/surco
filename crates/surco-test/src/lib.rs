//! Cross-surface golden test matrix, contrast/ASCII/width guards, and
//! domain-neutral fixtures for Surco.
//!
//! `surco-test` is a dev-only crate (never depended upon by runtime library
//! targets) providing:
//! - [`golden`]: 5-environment terminal matrix ([`ENVIRONMENTS`] and [`RICH`]),
//!   Markdown/HTML golden helpers, `SURCO_BLESS=1` default blessing, and
//!   configurable [`GoldenSuite`] / [`assert_golden_with_env`] for downstream
//!   consumers.
//! - [`guards`]: Pure `Result`-returning `check_*` validators and
//!   `#[track_caller]` `assert_*` helpers for WCAG contrast floors, `ascii-80`
//!   zero-fact-loss across surfaces, `InAscii` idempotence, exact-width bounds,
//!   SGR stripping invariance, and pane row/cursor bounds.
//! - [`fixtures`]: Domain-neutral builders and an exhaustive document catalog
//!   covering all 46 [`surco_core::Block`] variants and all 14
//!   [`surco_core::Element`] variants.
//! - [`driver`]: Headless keystroke [`TestDriver`] (`vt100`) for
//!   [`surco_tui`] full-screen apps and (when `interact` is enabled)
//!   `surco_cli::interact` inline prompts.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod driver;
pub mod fixtures;
pub mod golden;
pub mod guards;

pub use driver::{
    DriverError, TestDriver, TuiDriver, VtScreen, VtTerminal, replay_frames, split_sync_frames,
};
#[cfg(feature = "interact")]
pub use driver::{InteractDriver, InteractRun};

pub use golden::{
    ALL_ENVIRONMENTS, DEFAULT_BLESS_ENV, ENVIRONMENTS, Environment, GoldenError, GoldenSuite, RICH,
    assert_golden, assert_golden_with_env, check_golden, check_golden_with_env, visible,
};
pub use guards::{
    assert_ascii_screen_zero_fact_loss, assert_ascii_zero_fact_loss,
    assert_blocks_draw_within_exact_width, assert_in_ascii_roundtrip, assert_pane_within_bounds,
    assert_screen_in_ascii_roundtrip, assert_strip_sgr_invariant, assert_wcag_floors,
    check_ascii_screen_zero_fact_loss, check_ascii_zero_fact_loss,
    check_blocks_draw_within_exact_width, check_in_ascii_roundtrip, check_pane_within_bounds,
    check_screen_in_ascii_roundtrip, check_strip_sgr_invariant, check_wcag_floors,
    normalized_html_words, normalized_markdown_words, normalized_words,
};
