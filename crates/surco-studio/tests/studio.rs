//! Studio CLI and zero-WASM static HTML5 + SVG export integration tests.

use std::fs;
use std::process::Command;

use surco_catalog::catalog;
use surco_studio::export_static;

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
fn static_export_writes_index_stylesheet_tokens_and_every_specimen_page() {
    let dir = tempfile::tempdir().expect("tempdir");
    let summary = export_static(dir.path()).expect("export");
    let specimens = catalog();
    assert_eq!(summary.pages_written, specimens.len() + 1);

    let index = fs::read_to_string(dir.path().join("index.html")).expect("index");
    assert!(index.contains("Surco Design System"));
    assert!(index.contains("./surco.css"));
    assert!(index.contains("./surco.tokens.json"));
    assert!(index.contains("./surco.ts"));
    assert!(!index.contains("frame-ancestors"));
    assert!(!index.contains("data:"));

    assert!(dir.path().join("surco.css").is_file());
    assert!(dir.path().join("surco.tokens.json").is_file());
    assert!(dir.path().join("surco.ts").is_file());

    for specimen in &specimens {
        let page_path = dir
            .path()
            .join(format!("{}.html", specimen.id.replace('/', "-")));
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
    }
}
