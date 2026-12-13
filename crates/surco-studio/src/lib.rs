//! Surco Studio library: interactive catalog [`StudioApp`], static site
//! exporter [`export_static`], and design token export/WCAG audit helpers.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod app;
pub mod export;
pub mod tokens;

pub use app::StudioApp;
pub use export::{ExportSummary, export_static, export_static_with_bundle, export_summary_doc};
pub use tokens::{
    DriftKind, PresetAuditRow, TokenDrift, TokenExportOutcome, TokenFormat, audit_builtin_themes,
    audit_themes, check_token_files, generate_token_files, write_token_files,
};
