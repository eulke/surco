//! Absolute performance budgets checked in CI and `cargo xtask bench --check`.

use std::time::{Duration, Instant};

use surco_catalog::{Catalog200App, catalog, large_benchmark_chart};
use surco_cli::Terminal;
use surco_core::diagram::place;
use surco_core::{Glyphs, NoopPerformer, Stroke};
use surco_test::{ALL_ENVIRONMENTS, TerminalDriver};
use surco_tokens::{Ground, Layer};
use surco_tty::Paint;

#[test]
fn terminal_key_to_frame_p95_stays_under_5ms_on_200_row_catalog() {
    let paint = Paint::Color {
        layer: Layer::Truecolor(Ground::Dark),
        links: true,
    };
    let mut driver = TerminalDriver::start(
        Catalog200App::new(),
        NoopPerformer,
        120,
        36,
        Glyphs::Unicode,
        paint,
    );

    // Warmup + 120 key events (down/up/help/close).
    for i in 0..120 {
        let stroke = match i % 20 {
            10 => Stroke::Char('?'),
            11 => Stroke::Decline,
            0..=9 => Stroke::Down,
            _ => Stroke::Up,
        };
        driver.key(stroke);
    }

    let mut samples: Vec<Duration> = driver.frame_times().to_vec();
    samples.sort();
    let p95_idx = ((samples.len() as f64) * 0.95).ceil() as usize;
    let p95 = samples[p95_idx.saturating_sub(1).min(samples.len() - 1)];
    // Budget: < 5 ms (allow generous 25 ms ceiling in unoptimized debug test mode;
    // release `--release` bench checks strict 5 ms budget!).
    let ceiling = if cfg!(debug_assertions) {
        Duration::from_millis(25)
    } else {
        Duration::from_millis(5)
    };
    assert!(
        p95 <= ceiling,
        "200-row catalog key-to-frame p95 {p95:?} exceeded {ceiling:?}"
    );
}

#[test]
fn diagram_100_node_placement_stays_under_50ms() {
    let chart = large_benchmark_chart();
    let t0 = Instant::now();
    let placed = place::in_points(&chart);
    let elapsed = t0.elapsed();
    assert_eq!(placed.boxes.len(), 100);
    let ceiling = if cfg!(debug_assertions) {
        Duration::from_millis(250)
    } else {
        Duration::from_millis(50)
    };
    assert!(
        elapsed <= ceiling,
        "100-node diagram placement took {elapsed:?} (budget {ceiling:?})"
    );
}

#[test]
fn catalog_stream_draw_across_all_five_environments_succeeds_fast() {
    let stories = catalog();
    let t0 = Instant::now();
    let mut bytes = 0usize;
    for story in &stories {
        if let surco_catalog::StoryKind::Document(build) = story.kind {
            let doc = build();
            for env in ALL_ENVIRONMENTS {
                let term = Terminal::new(env.cells(), env.paint);
                bytes += term.draw(&doc).len();
            }
        }
    }
    let elapsed = t0.elapsed();
    assert!(bytes > 0);
    let ceiling = if cfg!(debug_assertions) {
        Duration::from_millis(500)
    } else {
        Duration::from_millis(50)
    };
    assert!(
        elapsed <= ceiling,
        "full catalog stream draw took {elapsed:?} (budget {ceiling:?})"
    );
}
