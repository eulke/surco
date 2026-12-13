//! Runs all cross-surface Surco quality guards over every specimen in
//! `surco-catalog` and verifies planted violations are caught cleanly.

use std::path::PathBuf;

use surco_catalog::catalog;
use surco_core::doc::{Block, Document};
use surco_core::link::Link;
use surco_core::text::{RichText, TextRun};
use surco_test::{check_contrast, check_html_safety, check_specimen_guards};
use surco_tokens::Theme;

#[test]
fn every_catalog_specimen_passes_all_guards() {
    let specimens = catalog();
    assert!(!specimens.is_empty());
    let mut failures = Vec::new();
    for specimen in &specimens {
        if let Err(err) = check_specimen_guards(specimen) {
            failures.push(err);
        }
    }
    assert!(
        failures.is_empty(),
        "catalog guard failures:\n{}",
        failures.join("\n")
    );
}

#[test]
fn builtin_themes_pass_all_nine_wcag_invariants() {
    for (name, theme) in [
        ("dark", Theme::dark()),
        ("light", Theme::light()),
        ("high-contrast-dark", Theme::high_contrast_dark()),
        ("high-contrast-light", Theme::high_contrast_light()),
    ] {
        check_contrast(&theme).unwrap_or_else(|e| panic!("{name} contrast failed: {e}"));
    }

    let mut broken = Theme::dark();
    broken.dataviz.series[0] = broken.surfaces.base;
    assert!(
        check_contrast(&broken).is_err(),
        "contrast guard must reject low-contrast dataviz series"
    );
}

#[test]
fn file_links_degrade_safely_in_html_and_markdown() {
    let mut rt = RichText::new();
    rt.runs.push(
        TextRun::plain("local.rs")
            .link(Link::file(PathBuf::from("/etc/hosts")))
            .code(),
    );
    let doc = Document::new()
        .title("File link test")
        .with(Block::paragraph(rt));
    check_html_safety(&doc, "File link test").expect("HTML degrades file links safely");

    let md = surco_markdown::page(&doc);
    assert!(
        !md.contains("file://"),
        "Markdown must never leak file:// URLs: {md}"
    );
}
