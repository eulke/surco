//! Studio CLI and zero-WASM static HTML5 + SVG export integration tests.

use std::fs;
use std::process::Command;

use surco_catalog::catalog;
use surco_studio::{export_static, specimen_page_name};

fn surco_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_surco"))
}

#[test]
fn surco_without_args_prints_help_instead_of_launching_interactive_loop() {
    let out = surco_bin().output().expect("run surco with no args");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("Usage: surco"),
        "expected clap usage help when invoked without args: {stderr}"
    );
    assert!(stderr.contains("tokens"));
    assert!(stderr.contains("export"));
    assert!(stderr.contains("list"));
    assert!(stderr.contains("show"));
    assert!(!stderr.contains("desktop"));
}

#[test]
fn surco_list_and_show_render_across_all_formats() {
    let list = surco_bin()
        .args(["--color=never", "list"])
        .output()
        .expect("run surco list");
    assert!(list.status.success());
    let list_out = String::from_utf8_lossy(&list.stdout);
    for specimen in catalog() {
        assert!(
            list_out.contains(specimen.id),
            "expected `{}` in `surco list` output:\n{list_out}",
            specimen.id
        );
    }

    for (fmt, needle) in [
        ("ansi", "Release Verification Receipt"),
        ("ascii", "Release Verification Receipt"),
        ("markdown", "# Release Verification Receipt"),
        ("html", "<!DOCTYPE html>"),
    ] {
        let show = surco_bin()
            .args([
                "--color=never",
                "show",
                "documents/receipt",
                "--format",
                fmt,
                "--width",
                "90",
            ])
            .output()
            .expect("run surco show");
        assert!(
            show.status.success(),
            "show --format {fmt} failed: {}",
            String::from_utf8_lossy(&show.stderr)
        );
        let out = String::from_utf8_lossy(&show.stdout);
        assert!(
            out.contains(needle),
            "expected `{needle}` in show --format {fmt}:\n{out}"
        );
    }

    let missing = surco_bin()
        .args(["--color=never", "show", "nonexistent/id"])
        .output()
        .expect("run surco show missing");
    assert!(!missing.status.success());
}

#[test]
fn static_export_writes_showcase_and_passes_loopback_root_and_subpath_csp_verification() {
    let dir = tempfile::tempdir().expect("tempdir");
    let summary = export_static(dir.path()).expect("export");
    let specimens = catalog();
    // All specimen pages + tokens.html + documents.html + charts.html + graphs.html + index.html
    assert_eq!(summary.pages_written, specimens.len() + 5);

    let index = fs::read_to_string(dir.path().join("index.html")).expect("index");
    assert!(index.contains("Surco Design System"));
    assert!(index.contains("./surco.css"));
    assert!(index.contains("./surco.tokens.json"));
    assert!(index.contains("./surco.ts"));
    assert!(index.contains("./tokens.html"));
    assert!(index.contains("./documents.html"));
    assert!(index.contains("./charts.html"));
    assert!(index.contains("./graphs.html"));
    assert!(!index.contains("frame-ancestors"));
    assert!(!index.contains("data:"));

    for section_file in [
        "tokens.html",
        "documents.html",
        "charts.html",
        "graphs.html",
    ] {
        let path = dir.path().join(section_file);
        assert!(path.is_file(), "missing showcase section {section_file}");
        let html = fs::read_to_string(&path).expect("read section page");
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("Content-Security-Policy"));
        assert!(!html.contains("frame-ancestors"));
        assert!(html.contains("href=\"./surco.css\""));
        assert!(html.contains("data-preset=\"hc-dark\""));
    }

    let css = fs::read_to_string(dir.path().join("surco.css")).expect("read surco.css");
    assert!(css.contains("--s-surface-base:"));
    assert!(css.contains("--s-ctrl-primary-bg:"));
    assert!(css.contains(".s-swatch-grid"));
    assert!(dir.path().join("surco.tokens.json").is_file());
    assert!(dir.path().join("surco.ts").is_file());

    for specimen in &specimens {
        let page_path = dir.path().join(specimen_page_name(specimen.id));
        assert!(
            page_path.is_file(),
            "missing exported page for {}",
            specimen.id
        );
        let html = fs::read_to_string(&page_path).expect("read page");
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("Content-Security-Policy"));
        assert!(!html.contains("frame-ancestors"));
        assert!(html.contains("style-src 'self' 'unsafe-inline'"));
        assert!(!html.contains("data:"));
        assert!(!html.contains("href=\"file://"));
        assert!(html.contains("href=\"./surco.css\""));
        assert!(html.contains("Terminal Preview (Unicode + Semantic Tones)"));
        assert!(html.contains("Plain ASCII (80 cols)"));
        assert!(html.contains("GitHub-Flavored Markdown"));
        assert_eq!(
            html.matches("<h1").count(),
            1,
            "specimen page {} should have exactly one <h1>",
            specimen.id
        );
    }

    // Real loopback HTTP verification mounted at BOTH `/` and `/surco/`.
    let report = surco_test::verify_static_site(dir.path())
        .expect("static site must pass root + /surco/ loopback HTTP and CSP3 checks");
    let expected_pages = specimens.len() + 5;
    assert_eq!(
        report.html_pages, expected_pages,
        "expected every showcase page crawled identically at / and /surco/, got {report:?}"
    );
    assert_eq!(
        report.assets_checked,
        expected_pages + 3,
        "expected every HTML page plus surco.css, surco.tokens.json, and surco.ts verified, got {report:?}"
    );
    assert_eq!(
        report.scripts_verified, expected_pages,
        "expected every page's inline theme switcher script SHA-256 verified, got {report:?}"
    );
}

#[test]
fn surco_export_cli_subcommand_writes_verified_site() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = surco_bin()
        .args([
            "--color=never",
            "export",
            dir.path().to_str().expect("utf8 tempdir"),
        ])
        .output()
        .expect("run surco export");
    assert!(
        out.status.success(),
        "surco export failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Static Export Complete"));
    let report = surco_test::verify_static_site(dir.path())
        .expect("CLI-exported site must pass loopback / and /surco/ verification");
    assert_eq!(report.html_pages, catalog().len() + 5);
}
