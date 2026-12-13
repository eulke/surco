//! Single module permitted `unsafe_code` for WebAssembly browser exports.
//!
//! `xtask one-device` rejects `allow(unsafe_code)` in every other module across
//! the workspace. Consumer WASM crates invoke [`crate::export_web_app!`] while keeping
//! `#![deny(unsafe_code)]` and zero direct `wasm-bindgen` dependencies.

#![allow(unsafe_code)]

#[cfg(target_arch = "wasm32")]
pub use wasm_bindgen;

/// Exports a `start()` browser entry point that mounts `$app` with `$performer`
/// onto `#surco-root` (falling back to `document.body`).
#[macro_export]
macro_rules! export_web_app {
    ($app:expr, $performer:expr $(,)?) => {
        #[cfg(target_arch = "wasm32")]
        #[$crate::wasm_entry::wasm_bindgen::prelude::wasm_bindgen(start, wasm_bindgen = $crate::wasm_entry::wasm_bindgen)]
        pub fn start() -> Result<(), $crate::wasm_entry::wasm_bindgen::JsValue> {
            let mounted = $crate::mount_selector("#surco-root", $app, $performer)
                .map_err(|err| $crate::wasm_entry::wasm_bindgen::JsValue::from_str(&err))?;
            ::std::mem::forget(mounted);
            Ok(())
        }
    };
}

/// Exports a `start()` browser entry point that mounts a [`surco_core::v1::App`]
/// with `$handler` onto `#surco-root` (falling back to `document.body`).
#[macro_export]
macro_rules! export_web_app_v1 {
    ($app:expr, $handler:expr $(,)?) => {
        #[cfg(target_arch = "wasm32")]
        #[$crate::wasm_entry::wasm_bindgen::prelude::wasm_bindgen(start, wasm_bindgen = $crate::wasm_entry::wasm_bindgen)]
        pub fn start() -> Result<(), $crate::wasm_entry::wasm_bindgen::JsValue> {
            let mounted = $crate::v1::mount_selector("#surco-root", $app, $handler)
                .map_err(|err| $crate::wasm_entry::wasm_bindgen::JsValue::from_str(&err))?;
            ::std::mem::forget(mounted);
            Ok(())
        }
    };
}
