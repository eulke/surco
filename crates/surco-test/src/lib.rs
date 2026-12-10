//! Cross-surface golden harness, reusable story guards, and headless host
//! drivers for Surco and downstream products.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

#[cfg(feature = "browser")]
pub mod browser;
pub mod driver;
pub mod golden;
pub mod guards;

#[cfg(feature = "browser")]
pub use browser::{Browser, BrowserDriver, LocalServer};
pub use driver::TerminalDriver;
pub use golden::{
    ALL_ENVIRONMENTS, DEFAULT_BLESS_ENV, ENVIRONMENTS, Environment, GoldenSuite, RICH,
    assert_golden_with_env, escape_visible, render_cells_env, render_cells_env_with_theme,
};
pub use guards::{
    check_ascii, check_boxes, check_contrast, check_facts, check_legend, check_plain, check_region,
    check_screen_boxes, check_story_guards, check_width,
};
