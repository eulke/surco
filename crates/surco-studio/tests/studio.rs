//! Studio application and static export integration tests.

use std::fs;

use surco_catalog::catalog;
use surco_cli::Paint;
use surco_core::{Glyphs, Leaving, NoopPerformer, Stroke};
use surco_studio::{StudioApp, export_static};
use surco_test::TerminalDriver;

#[test]
fn studio_walks_families_acts_on_prompt_and_canvas_and_exits_cleanly() {
    let mut driver = TerminalDriver::start(
        StudioApp::new(),
        NoopPerformer,
        120,
        36,
        Glyphs::Unicode,
        Paint::Plain,
    );

    assert!(driver.screen_text().contains("Catalog"));

    // Walk families with Tab and toggle source view.
    driver.key(Stroke::Tab);
    driver.key(Stroke::Char('s'));
    assert!(driver.screen_text().contains("Source"));
    driver.key(Stroke::Char('s'));

    // Open and close help overlay.
    driver.key(Stroke::Char('?'));
    assert!(driver.screen_text().contains("Surco Studio Help"));
    driver.key(Stroke::Decline);

    // Jump to a prompt story, enter it, answer it, and verify notice.
    let stories = catalog();
    let prompt_idx = stories
        .iter()
        .position(|s| s.id == "prompts/word-choice")
        .expect("word-choice prompt story");
    while driver.app().current_story().map(|s| s.id) != Some("prompts/word-choice") {
        let cur = stories
            .iter()
            .position(|s| Some(s.id) == driver.app().current_story().map(|c| c.id))
            .unwrap_or(0);
        if cur < prompt_idx {
            driver.key(Stroke::Down);
        } else {
            driver.key(Stroke::Up);
        }
    }
    driver.key(Stroke::Enter);
    assert!(driver.app().is_acting());
    driver.key(Stroke::Right);
    driver.key(Stroke::Enter);
    assert!(!driver.app().is_acting());
    assert!(driver.screen_text().contains("answered:"));

    // Jump to the Canvas application story, enter it, move choice with Tab, and return.
    let canvas_idx = stories
        .iter()
        .position(|s| s.id == "applications/canvas-workbench")
        .expect("canvas app story");
    while driver.app().current_story().map(|s| s.id) != Some("applications/canvas-workbench") {
        let cur = stories
            .iter()
            .position(|s| Some(s.id) == driver.app().current_story().map(|c| c.id))
            .unwrap_or(0);
        if cur < canvas_idx {
            driver.key(Stroke::Down);
        } else {
            driver.key(Stroke::Up);
        }
    }
    driver.key(Stroke::Enter);
    assert!(driver.app().is_acting());
    driver.key(Stroke::Tab);
    // First Escape clears CanvasApp selection while staying inside the embedded app.
    driver.key(Stroke::Decline);
    assert!(driver.app().is_acting());
    // Second Escape (when CanvasApp ignores Decline) returns to the catalog.
    driver.key(Stroke::Decline);
    assert!(!driver.app().is_acting());

    // Quit cleanly.
    driver.key(Stroke::Char('q'));
    assert_eq!(driver.leaving(), Some(Leaving::Done));
}

#[test]
fn static_export_writes_index_stylesheet_and_every_story_page() {
    let dir = tempfile::tempdir().expect("tempdir");
    let summary = export_static(dir.path()).expect("export");
    let stories = catalog();
    assert_eq!(summary.pages_written, stories.len() + 1);

    let index = fs::read_to_string(dir.path().join("index.html")).expect("index");
    assert!(index.contains("Surco Catalog"));
    assert!(dir.path().join("style.css").is_file());

    for story in &stories {
        let page_path = dir.path().join(format!("stories/{}.html", story.id));
        assert!(
            page_path.is_file(),
            "missing exported page for {}",
            story.id
        );
        let html = fs::read_to_string(&page_path).expect("read page");
        assert!(html.contains("<!doctype html>"));
        assert!(html.contains("Content-Security-Policy"));
        assert!(!html.contains("frame-ancestors"));
        assert!(html.contains("style-src 'self' 'unsafe-inline'"));
    }
}

#[test]
fn static_export_stamps_hash_routing_and_relative_assets_on_web_bundle() {
    let bundle_dir = tempfile::tempdir().expect("bundle dir");
    fs::create_dir_all(bundle_dir.path().join("pkg")).expect("pkg dir");
    fs::write(
        bundle_dir.path().join("index.html"),
        format!(
            "<!doctype html><html><head><meta http-equiv=\"Content-Security-Policy\" content=\"{}\"><link rel=\"stylesheet\" href=\"./surco.css\"></head><body><div id=\"surco-root\" data-routing=\"history\">Loading…</div><script type=\"module\" src=\"./boot.js\"></script></body></html>",
            surco_web::csp::WEB_APP_CSP_META
        ),
    )
    .expect("write bundle index");
    fs::write(bundle_dir.path().join("surco.css"), "body{}").expect("css");
    fs::write(bundle_dir.path().join("boot.js"), "").expect("js");

    let out_dir = tempfile::tempdir().expect("out dir");
    let summary = surco_studio::export_static_with_bundle(out_dir.path(), Some(bundle_dir.path()))
        .expect("export with bundle");
    assert_eq!(summary.pages_written, catalog().len() + 1);

    let root_index = fs::read_to_string(out_dir.path().join("index.html")).expect("root index");
    assert!(root_index.contains(r#"href="app/index.html""#));
    assert!(root_index.contains("style-src 'self' 'unsafe-inline'"));
    assert!(!root_index.contains("frame-ancestors"));

    let app_index =
        fs::read_to_string(out_dir.path().join("app/index.html")).expect("exported app index");
    assert!(app_index.contains(r#"data-routing="hash""#));
    assert!(!app_index.contains(r#"data-routing="history""#));
    assert!(app_index.contains(r#"href="./surco.css""#));
    assert!(app_index.contains(r#"src="./boot.js""#));
    assert!(!app_index.contains(r#"href="/surco.css""#));
    assert!(!app_index.contains(r#"src="/boot.js""#));
}
