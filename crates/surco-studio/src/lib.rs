//! Surco Studio library: interactive catalog [`StudioApp`] and static site
//! exporter [`export_static`].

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

pub use app::StudioApp;
pub use export::{ExportSummary, export_static, export_static_with_bundle, export_summary_doc};
