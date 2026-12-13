//! Verifies (or blesses with `SURCO_BLESS=1`) golden snapshots for every
//! specimen in `surco-catalog`.

use std::path::PathBuf;

use surco_catalog::catalog;
use surco_test::GoldenSuite;

#[test]
fn catalog_goldens_match_all_specimens() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("goldens/catalog");
    let suite = GoldenSuite::new(root);
    let mut failures = Vec::new();
    for specimen in &catalog() {
        if let Err(err) = suite.check_specimen(specimen) {
            failures.push(format!("{}: {err}", specimen.id));
        }
    }
    assert!(
        failures.is_empty(),
        "catalog golden mismatches ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}
