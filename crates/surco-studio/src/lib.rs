//! Surco Studio library: static HTML5+SVG catalog exporter ([`export_static`])
//! and design token export / WCAG audit helpers.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod export;
pub mod tokens;

pub use export::{ExportSummary, export_static, export_summary_doc, specimen_page_name};
pub use tokens::{
    DriftKind, PresetAuditRow, TokenDrift, TokenExportOutcome, TokenFormat, audit_builtin_themes,
    audit_themes, check_token_files, generate_token_files, write_token_files,
};
