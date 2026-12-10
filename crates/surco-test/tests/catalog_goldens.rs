//! Verifies (or blesses with `SURCO_BLESS=1`) golden snapshots for every story
//! in `surco-catalog`.

use std::path::PathBuf;

use surco_catalog::catalog;
use surco_test::GoldenSuite;

#[test]
fn catalog_goldens_match_all_stories() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("goldens/catalog");
    let suite = GoldenSuite::new(root);
    let mut failures = Vec::new();
    for story in &catalog() {
        if let Err(err) = suite.check_story(story) {
            failures.push(format!("{}: {err}", story.id));
        }
    }
    assert!(
        failures.is_empty(),
        "catalog golden mismatches ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}
