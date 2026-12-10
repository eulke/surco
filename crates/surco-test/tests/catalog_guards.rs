//! Runs all eight Surco quality guards over every story in `surco-catalog`
//! and verifies each guard catches its target violation.

use surco_catalog::catalog;
use surco_core::boxes::{Element, PartId};
use surco_core::components::overlay::{Overlay, OverlayKind};
use surco_core::components::{Feed, FeedRow, Horizon, Prose, Region};
use surco_core::{Doc, Line, Posture, Screen};
use surco_test::{
    check_boxes, check_contrast, check_region, check_screen_boxes, check_story_guards,
};
use surco_tokens::Theme;

#[test]
fn every_catalog_story_passes_all_applicable_guards() {
    let stories = catalog();
    assert!(!stories.is_empty());
    let mut failures = Vec::new();
    for story in &stories {
        if let Err(err) = check_story_guards(story) {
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
fn builtin_themes_pass_contrast_guard() {
    check_contrast(&Theme::dark()).expect("dark theme contrast");
    check_contrast(&Theme::light()).expect("light theme contrast");
}

#[test]
fn boxes_and_region_guards_catch_planted_faults() {
    // 1. Two LaysRegion pieces in one region document must fail Region guard.
    let double_region = Doc::new()
        .with(Feed::new().row(FeedRow::of(Line::new().plain("a"))))
        .with(Horizon::faint());
    let err = check_region(&double_region, &[6]).unwrap_err();
    assert!(err.contains("LaysRegion"), "{err}");

    // 2. List containing non-Pick child must fail Boxes guard.
    let bad_list = Element::List {
        part: PartId::new("list"),
        label: "bad".into(),
        sight: surco_core::boxes::BoxSight::Start,
        items: vec![Element::Rule {
            axis: surco_core::boxes::Axis::Horizontal,
            label: None,
        }],
    };
    let err = check_boxes(&bad_list).unwrap_err();
    assert!(err.contains("Element::Pick"), "{err}");

    // 3. Screen.chrome on Posture::Terminal must fail Boxes guard.
    let bad_screen = Screen::new(Region::new(Doc::new().with(Prose::new("body"))))
        .chrome(Doc::new().with(Prose::new("toolbar")));
    let err = check_screen_boxes(&bad_screen, Posture::Terminal).unwrap_err();
    assert!(err.contains("Screen.chrome"), "{err}");

    // 4. Popover pointing to missing anchor must fail Boxes guard.
    let bad_popover = Screen::new(Region::new(Doc::new().with(Prose::new("body")))).overlay(
        Overlay::new("Menu", Doc::new().with(Prose::new("item"))).kind(OverlayKind::Popover {
            anchor: PartId::new("missing"),
        }),
    );
    let err = check_screen_boxes(&bad_popover, Posture::Web).unwrap_err();
    assert!(err.contains("Popover anchor"), "{err}");
}
