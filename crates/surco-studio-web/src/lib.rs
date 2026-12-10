//! WebAssembly entry crate mounting [`surco_catalog::StudioApp`] in a browser.
//!
//! Denies `unsafe_code` and holds zero direct `wasm-bindgen` dependencies.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]

#[cfg(target_arch = "wasm32")]
use surco_catalog::StudioApp;
#[cfg(target_arch = "wasm32")]
use surco_core::NoopPerformer;

surco_web::export_web_app!(StudioApp::new(), NoopPerformer);
