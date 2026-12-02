use std::path::Path;

use surco_core::{Depth, Glyphs, Ground, Layer, Look, Motion, Paint, Stroke, Theme, Width};
use surco_studio::goldens::GoldenIndex;
use surco_studio::model::{
    BlockToggle, ComposerConfig, MAX_WIDTH, MIN_WIDTH, PresetKind, SurfaceKind,
};
use surco_studio::tui::{MainView, StudioApp};
use surco_test::TestDriver;
use surco_tui::{Exit, Room, RunConfig};

fn goldens_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../surco-test/goldens")
}

fn default_app() -> StudioApp {
    let config = ComposerConfig::default();
    let goldens = GoldenIndex::discover(Some(&goldens_path()));
    StudioApp::new(config, goldens)
}

#[test]
fn tui_workbench_layout_invariants_across_sizes_and_room_needed_recovery() {
    let look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: false,
        },
        width: Width::exact(118),
        motion: Motion::Still,
    };
    let config = RunConfig::new(look).with_theme(Theme::dark());
    let mut driver = TestDriver::tui_with(default_app(), 120, 40, config).unwrap();

    for (cols, rows) in [(60, 14), (80, 24), (101, 24), (102, 30), (120, 40)] {
        driver.resize(cols, rows).unwrap();
        assert_eq!(driver.room(), Room::Enough, "{cols}x{rows}");
        driver.assert_layout_invariants(&look);

        let laid = driver.laid().expect("laid metrics");
        if cols >= 102 {
            assert!(laid.side.is_some(), "expected side at {cols}x{rows}");
            driver.assert_contains("controls");
        } else {
            assert!(
                laid.side.is_none(),
                "expected collapsed side at {cols}x{rows}"
            );
            driver.assert_contains("72c");
        }
    }

    // Below 60x14 triggers Room::Short fallback and recovers cleanly.
    driver.resize(59, 14).unwrap();
    assert_eq!(driver.room(), Room::Short);
    driver.assert_contains("surco studio needs at least 60x14");

    driver.resize(60, 13).unwrap();
    assert_eq!(driver.room(), Room::Short);

    driver.resize(102, 30).unwrap();
    assert_eq!(driver.room(), Room::Enough);
    driver.assert_contains("acme/web");
}

#[test]
fn tui_workbench_resizes_preview_width_within_40_to_140_and_reports_ruler_and_overflow() {
    let look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Plain,
        width: Width::exact(118),
        motion: Motion::Still,
    };
    let mut driver = TestDriver::tui_with(default_app(), 120, 36, RunConfig::new(look)).unwrap();
    driver.assert_contains("72c");

    // Shrink down to MIN_WIDTH (40) via 'H' (-10 steps).
    for _ in 0..5 {
        driver.press(Stroke::Insert('H')).unwrap();
    }
    assert_eq!(driver.app().config.width, MIN_WIDTH);
    driver.assert_contains("40c");

    // Grow up to MAX_WIDTH (140) via 'L' (+10 steps).
    for _ in 0..12 {
        driver.press(Stroke::Insert('L')).unwrap();
    }
    assert_eq!(driver.app().config.width, MAX_WIDTH);
    driver.assert_contains("140c");

    // Fine step '-' decrements by 2.
    driver.press(Stroke::Insert('-')).unwrap();
    assert_eq!(driver.app().config.width, 138);
    driver.assert_contains("138c");
}

#[test]
fn tui_workbench_switches_surfaces_ascii_depths_presets_blocks_and_views() {
    let unicode_look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Plain,
        width: Width::exact(118),
        motion: Motion::Still,
    };
    let mut driver =
        TestDriver::tui_with(default_app(), 120, 36, RunConfig::new(unicode_look)).unwrap();

    // Cycle through all 7 surfaces.
    let expected = [
        SurfaceKind::Light24b,
        SurfaceKind::Ansi16,
        SurfaceKind::NoColor,
        SurfaceKind::Ascii,
        SurfaceKind::Markdown,
        SurfaceKind::Html,
        SurfaceKind::Dark24b,
    ];
    for surf in expected {
        driver.press(Stroke::Insert('s')).unwrap();
        assert_eq!(driver.app().config.surface, surf);
        if surf == SurfaceKind::Ascii {
            driver.assert_contains("ascii");
            driver.assert_not_contains("▸");
            driver.assert_not_contains("●");
            driver.assert_not_contains("──────");
        }
    }

    // Also verify pure ASCII driver look keeps everything ASCII.
    let ascii_look = Look {
        glyphs: Glyphs::Ascii,
        paint: Paint::Plain,
        width: Width::exact(78),
        motion: Motion::Still,
    };
    let ascii_cfg = ComposerConfig {
        surface: SurfaceKind::Ascii,
        ..Default::default()
    };
    let ascii_driver = TestDriver::tui_with(
        StudioApp::new(ascii_cfg, GoldenIndex::discover(Some(&goldens_path()))),
        80,
        24,
        RunConfig::new(ascii_look),
    )
    .unwrap();
    ascii_driver.assert_ascii();
    ascii_driver.assert_layout_invariants(&ascii_look);

    // Cycle depths: Glance -> Full -> Dig -> Glance.
    driver.press(Stroke::Insert('d')).unwrap();
    assert_eq!(driver.app().config.depth, Depth::Full);
    driver.assert_contains("target width");

    driver.press(Stroke::Insert('d')).unwrap();
    assert_eq!(driver.app().config.depth, Depth::Dig);
    driver.press(Stroke::Tab).unwrap();
    driver.press(Stroke::PageDown).unwrap();
    driver.assert_contains("184 files");
    driver.press(Stroke::Tab).unwrap();

    driver.press(Stroke::Insert('d')).unwrap();
    assert_eq!(driver.app().config.depth, Depth::Glance);

    // Switch all 4 presets via keys 1..=4.
    driver.press(Stroke::Insert('2')).unwrap();
    assert_eq!(driver.app().config.preset, PresetKind::Cycle);
    driver.assert_contains("acme/billing");

    driver.press(Stroke::Insert('3')).unwrap();
    assert_eq!(driver.app().config.preset, PresetKind::GenericRun);
    driver.assert_contains("release/pipeline");

    driver.press(Stroke::Insert('4')).unwrap();
    assert_eq!(driver.app().config.preset, PresetKind::ElementsGallery);
    driver.assert_contains("surco/elements");

    driver.press(Stroke::Insert('1')).unwrap();
    assert_eq!(driver.app().config.preset, PresetKind::KndoFix);
    driver.assert_contains("acme/web");

    // Toggle block on/off via Space.
    assert!(driver.app().config.blocks.contains(&BlockToggle::Headline));
    driver.press(Stroke::Insert(' ')).unwrap();
    assert!(!driver.app().config.blocks.contains(&BlockToggle::Headline));
    driver.press(Stroke::Insert(' ')).unwrap();
    assert!(driver.app().config.blocks.contains(&BlockToggle::Headline));

    // Switch views: Preview -> RustSnippet -> GoldenDiff -> Preview.
    driver.press(Stroke::Insert('v')).unwrap();
    assert_eq!(driver.app().view_mode, MainView::RustSnippet);
    driver.assert_contains("Doc::new()");
    driver.assert_contains("Problem::tagged");

    driver.press(Stroke::Insert('v')).unwrap();
    assert_eq!(driver.app().view_mode, MainView::GoldenDiff);
    driver.assert_contains("fixtures");

    // Help overlay opens with '?' and closes with Esc without exiting.
    driver.press(Stroke::Insert('?')).unwrap();
    assert!(driver.app().show_help);
    driver.assert_contains("surco studio keybindings");

    let exit_after_esc = driver.press(Stroke::Decline).unwrap();
    assert_eq!(exit_after_esc, None);
    assert!(!driver.app().show_help);

    // Quit cleanly with 'q'.
    let exit_q = driver.press(Stroke::Insert('q')).unwrap();
    assert_eq!(exit_q, Some(Exit::Left));
}

#[test]
fn tui_workbench_golden_diff_renders_past_60_lines_and_scrolls() {
    let look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Plain,
        width: Width::exact(118),
        motion: Motion::Still,
    };
    let mut app = default_app();
    // Pick a golden fixture known to exceed 60 lines so truncation would hide its tail.
    let long_idx = app
        .golden_ids
        .iter()
        .position(|id| {
            app.goldens
                .detail(id)
                .is_some_and(|d| d.expected_raw.lines().count() > 80)
        })
        .expect("expected at least one >80-line golden fixture");
    app.golden_cursor = long_idx;
    let tail_line = app
        .goldens
        .detail(&app.golden_ids[long_idx])
        .and_then(|d| {
            d.expected_raw
                .lines()
                .nth(75)
                .map(str::trim)
                .map(str::to_string)
        })
        .filter(|s| !s.is_empty())
        .expect("non-empty line past line 60");

    let mut driver = TestDriver::tui_with(app, 120, 36, RunConfig::new(look)).unwrap();
    driver.press(Stroke::Insert('g')).unwrap();
    assert_eq!(driver.app().view_mode, MainView::GoldenDiff);

    // Focus Main and scroll down past line 60 to verify full fixture is rendered.
    driver.press(Stroke::Tab).unwrap();
    for _ in 0..8 {
        driver.press(Stroke::PageDown).unwrap();
    }
    assert!(driver.app().max_scroll > 50);
    assert!(driver.app().main_sight.top > 0);
    driver.assert_contains(&tail_line);
}
