//! WebAssembly browser build, import-list audit, and compressed size budget check.

use std::path::Path;
use std::process::Command;

use surco_web::{WebBuild, build_bundle, verify_wasm_imports};

/// Maximum permitted gzip-compressed byte size of the Studio browser WASM module (400 KiB).
pub const STUDIO_WASM_GZIP_BUDGET: usize = 400 * 1024;

/// Allowed WASM import module prefixes for the Studio browser module.
const STUDIO_ALLOWED_IMPORTS: &[&str] = &["./surco_studio_web_bg.js"];

/// Builds `surco-studio-web` for `wasm32-unknown-unknown`, generates JS bindings via
/// `surco-web`'s `build` feature, verifies imports and size budget, and writes the
/// bundle to `out_dir`.
pub fn run_web(root: &Path, out_dir: &Path, check_budget: bool) -> Result<(), String> {
    let status = Command::new("cargo")
        .args([
            "build",
            "-p",
            "surco-studio-web",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "small",
        ])
        .current_dir(root)
        .status()
        .map_err(|e| format!("run cargo build wasm32: {e}"))?;
    if !status.success() {
        return Err(format!("cargo build wasm32 exited with {status}"));
    }

    let wasm_path = root.join("target/wasm32-unknown-unknown/small/surco_studio_web.wasm");
    let report = build_bundle(&WebBuild {
        wasm_path,
        out_dir: out_dir.to_path_buf(),
        title: "Surco Studio".to_string(),
        module_stem: "surco_studio_web".to_string(),
    })?;

    let bg_wasm = out_dir.join("pkg/surco_studio_web_bg.wasm");
    let imports = verify_wasm_imports(&bg_wasm, STUDIO_ALLOWED_IMPORTS)?;

    println!(
        "Built web bundle at {}: raw={} bytes, gzip={} bytes ({:.1} KiB), imports={}",
        report.out_dir.display(),
        report.wasm_bytes,
        report.gzip_bytes,
        report.gzip_bytes as f64 / 1024.0,
        imports.len(),
    );

    if check_budget && report.gzip_bytes > STUDIO_WASM_GZIP_BUDGET {
        return Err(format!(
            "studio wasm gzip size {} bytes ({:.1} KiB) exceeds budget {} bytes (400.0 KiB)",
            report.gzip_bytes,
            report.gzip_bytes as f64 / 1024.0,
            STUDIO_WASM_GZIP_BUDGET
        ));
    }

    Ok(())
}
