//! End-to-end CLI and library tests for `surco tokens export` and `surco tokens check`.

use std::fs;
use std::process::Command;

use surco_studio::{DriftKind, TokenFormat, audit_themes, check_token_files};
use surco_tokens::v2::Theme;

fn surco_bin() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_surco"));
    cmd.arg("--color=never");
    cmd
}

#[test]
fn tokens_export_formats_select_exact_files_and_tailwind_flag() {
    // 1. CSS only (default: no Tailwind @theme inline).
    let css_dir = tempfile::tempdir().expect("tempdir");
    let out = surco_bin()
        .args(["tokens", "export", "--format", "css", "--out"])
        .arg(css_dir.path())
        .output()
        .expect("run surco tokens export css");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let css_path = css_dir.path().join("surco.css");
    assert!(css_path.is_file());
    assert!(!css_dir.path().join("surco.tokens.json").exists());
    assert!(!css_dir.path().join("surco.ts").exists());
    let css = fs::read_to_string(&css_path).expect("read surco.css");
    assert!(css.contains("--s-surface-base:"));
    assert!(!css.contains("@theme inline"));

    // 2. CSS with --tailwind includes @theme inline, and --check catches flag mismatch.
    let tw_out = surco_bin()
        .args(["tokens", "export", "--format", "css", "--tailwind", "--out"])
        .arg(css_dir.path())
        .output()
        .expect("run surco tokens export css --tailwind");
    assert!(tw_out.status.success());
    let tw_css = fs::read_to_string(&css_path).expect("read tailwind surco.css");
    assert!(tw_css.contains("@theme inline {"));

    let check_ok = surco_bin()
        .args([
            "tokens",
            "export",
            "--format",
            "css",
            "--tailwind",
            "--check",
            "--out",
        ])
        .arg(css_dir.path())
        .output()
        .expect("run --check --tailwind");
    assert!(check_ok.status.success());

    let check_mismatch = surco_bin()
        .args(["tokens", "export", "--format", "css", "--check", "--out"])
        .arg(css_dir.path())
        .output()
        .expect("run --check without --tailwind");
    assert!(!check_mismatch.status.success());
    let mismatch_err = String::from_utf8_lossy(&check_mismatch.stderr);
    assert!(
        mismatch_err.contains("surco.css"),
        "expected surco.css path in stderr, got: {mismatch_err}"
    );

    // 3. JSON only.
    let json_dir = tempfile::tempdir().expect("tempdir");
    let out = surco_bin()
        .args(["tokens", "export", "--format", "json", "--out"])
        .arg(json_dir.path())
        .output()
        .expect("run surco tokens export json");
    assert!(out.status.success());
    assert!(json_dir.path().join("surco.tokens.json").is_file());
    assert!(!json_dir.path().join("surco.css").exists());
    assert!(!json_dir.path().join("surco.ts").exists());

    // 4. TS only.
    let ts_dir = tempfile::tempdir().expect("tempdir");
    let out = surco_bin()
        .args(["tokens", "export", "--format", "ts", "--out"])
        .arg(ts_dir.path())
        .output()
        .expect("run surco tokens export ts");
    assert!(out.status.success());
    assert!(ts_dir.path().join("surco.ts").is_file());
    assert!(!ts_dir.path().join("surco.css").exists());
    assert!(!ts_dir.path().join("surco.tokens.json").exists());
}

#[test]
fn tokens_export_all_and_check_detect_missing_dirs_missing_files_and_byte_drift() {
    let parent = tempfile::tempdir().expect("tempdir");
    let missing_dir = parent.path().join("does-not-exist");

    // --check on missing directory must fail, print exact expected paths, and NOT create dir.
    let missing_check = surco_bin()
        .args(["tokens", "export", "--format", "all", "--check", "--out"])
        .arg(&missing_dir)
        .output()
        .expect("run --check on missing dir");
    assert!(!missing_check.status.success());
    assert!(
        !missing_dir.exists(),
        "--check must never mutate disk or create missing output dir"
    );
    let stderr = String::from_utf8_lossy(&missing_check.stderr);
    for file in ["surco.css", "surco.tokens.json", "surco.ts"] {
        assert!(
            stderr.contains(file),
            "expected `{file}` in stderr: {stderr}"
        );
    }

    // Export all three artifacts into the previously missing directory.
    let export_all = surco_bin()
        .args(["tokens", "export", "--format", "all", "--out"])
        .arg(&missing_dir)
        .output()
        .expect("run export all");
    assert!(export_all.status.success());
    assert!(check_token_files(&missing_dir, TokenFormat::All, false).is_empty());

    // Clean --check exits zero.
    let ok_check = surco_bin()
        .args(["tokens", "export", "--format", "all", "--check", "--out"])
        .arg(&missing_dir)
        .output()
        .expect("run clean --check");
    assert!(ok_check.status.success());

    // Mutate one byte in `surco.ts` and delete `surco.tokens.json`.
    let ts_path = missing_dir.join("surco.ts");
    let mut ts_bytes = fs::read(&ts_path).expect("read surco.ts");
    ts_bytes.push(b'\n');
    fs::write(&ts_path, ts_bytes).expect("write drifted surco.ts");
    fs::remove_file(missing_dir.join("surco.tokens.json")).expect("remove json");

    let drifts = check_token_files(&missing_dir, TokenFormat::All, false);
    assert_eq!(drifts.len(), 2);
    assert!(
        drifts
            .iter()
            .any(|d| d.path.ends_with("surco.tokens.json") && d.kind == DriftKind::Missing)
    );
    assert!(
        drifts
            .iter()
            .any(|d| d.path.ends_with("surco.ts") && d.kind == DriftKind::Mismatch)
    );

    let drifted_check = surco_bin()
        .args(["tokens", "export", "--format", "all", "--check", "--out"])
        .arg(&missing_dir)
        .output()
        .expect("run drifted --check");
    assert!(!drifted_check.status.success());
    let drift_stderr = String::from_utf8_lossy(&drifted_check.stderr);
    assert!(drift_stderr.contains("surco.tokens.json"));
    assert!(drift_stderr.contains("surco.ts"));
    assert!(!drift_stderr.contains("surco.css"));

    // Passing a directory at the expected artifact path (`surco.css/`) triggers
    // `DriftKind::ReadError` deterministically on both Unix and Windows.
    let dir_as_file = parent.path().join("dir-as-file");
    fs::create_dir_all(dir_as_file.join("surco.css")).expect("create surco.css directory");
    let read_err_drifts = check_token_files(&dir_as_file, TokenFormat::Css, false);
    assert_eq!(read_err_drifts.len(), 1);
    assert!(
        matches!(read_err_drifts[0].kind, DriftKind::ReadError(_)),
        "expected ReadError for directory at artifact path, got: {:?}",
        read_err_drifts[0].kind
    );
    let file_check = surco_bin()
        .args(["tokens", "export", "--format", "css", "--check", "--out"])
        .arg(&dir_as_file)
        .output()
        .expect("run --check against directory at artifact path");
    assert!(!file_check.status.success());
    let file_err = String::from_utf8_lossy(&file_check.stderr);
    assert!(
        file_err.contains("error reading") && file_err.contains("surco.css"),
        "expected ReadError diagnostic on stderr, got: {file_err}"
    );
}

#[test]
fn tokens_check_cli_prints_contrast_table_and_catches_planted_violations() {
    let out = surco_bin()
        .args(["tokens", "check"])
        .output()
        .expect("run surco tokens check");
    assert!(
        out.status.success(),
        "surco tokens check failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    for expected in [
        "dark",
        "light",
        "high-contrast-dark",
        "high-contrast-light",
        "pass",
    ] {
        assert!(
            stdout.contains(expected),
            "expected `{expected}` in tokens check output:\n{stdout}"
        );
    }

    // Verify audit_themes catches planted violations (including Invariant 9 dataviz).
    let mut broken = Theme::dark();
    broken.dataviz.series[7] = broken.surfaces.base;
    let rows = audit_themes(&[("broken", broken)]);
    assert_eq!(rows.len(), 1);
    assert!(
        rows[0]
            .violations
            .iter()
            .any(|v| v.role == "dataviz.series[7]"),
        "audit_themes must surface Invariant 9 violation: {:?}",
        rows[0].violations
    );
}
