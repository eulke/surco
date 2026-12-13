//! Cross-surface golden snapshot harness, reusable quality guards, and
//! pseudo-terminal driver for Surco and downstream CLI/TUI products.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod driver;
pub mod golden;
pub mod guards;
pub mod site;

pub use driver::PtyDriver;
pub use golden::{
    ALL_ENVIRONMENTS, DEFAULT_BLESS_ENV, Environment, GoldenSuite, assert_golden_with_env,
    escape_visible, render_terminal_env, render_terminal_env_with_theme,
};
pub use guards::{
    check_ascii, check_contrast, check_facts, check_html_safety, check_plain,
    check_specimen_guards, check_width,
};
pub use site::{SiteReport, verify_static_site};
pub use tempfile::TempDir;
