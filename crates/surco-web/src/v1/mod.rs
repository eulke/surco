//! Unified semantic Web host (`surco_core::v1::Node` / `Shell` → `VNode`),
//! production CSS v2 token stylesheet, static HTML5 [`Page`] builder, and
//! live `wasm32` browser application host.

pub mod icons;
#[cfg(target_arch = "wasm32")]
pub mod mount;
pub mod page;
pub mod style;
pub mod vdom;
pub mod viz;

#[cfg(target_arch = "wasm32")]
pub use mount::{Mounted, Root, mount, mount_selector};
pub use page::{COPY_SCRIPT, Page};
#[cfg(any(not(target_arch = "wasm32"), feature = "embedded-css"))]
pub use style::{adaptive_stylesheet, stylesheet};
pub use style::{theme_color_scheme, theme_css_properties};
pub use vdom::{
    PatchMetrics, TocEntry, VElement, VNode, WebUiState, aria_keyshortcuts, build_shell_vnode,
    build_vnode, clamp_anchored_position, collect_toc, dom_id, esc, esc_attr, patch_vnode,
    row_rem_for_density, serialize_vnode, vnode_contains_id, vnode_has_copy,
};

#[cfg(feature = "build")]
use std::fs;

/// Builds a browser bundle using the v2 adaptive stylesheet (`./surco.css`),
/// relative `./boot.js`, strict `WEB_APP_CSP_META`, and configurable
/// `data-routing="history"` on `#surco-root`.
#[cfg(feature = "build")]
pub fn build_bundle(
    config: &crate::build::WebBuild,
) -> Result<crate::build::WebBuildReport, String> {
    let report = crate::build::build_bundle(config)?;
    fs::write(config.out_dir.join("surco.css"), adaptive_stylesheet())
        .map_err(|e| format!("write v1 surco.css: {e}"))?;
    Ok(report)
}

#[cfg(test)]
mod tests;
