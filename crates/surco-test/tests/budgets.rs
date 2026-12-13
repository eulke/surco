//! Absolute performance budgets checked in CI and `cargo xtask bench --check`.

use std::time::{Duration, Instant};

use surco_catalog::{catalog, large_benchmark_graph};
use surco_cli::Terminal;
use surco_core::graph::{DefaultProportionalMetrics, layout_graph};
use surco_term::{ColorDepth, GlyphSet, TermOptions, render_document};
use surco_test::ALL_ENVIRONMENTS;
use surco_tokens::Theme;
use surco_tty::{Parser, render_synchronized_frame};

#[test]
fn graph_100_node_sugiyama_layout_stays_under_50ms() {
    let graph = large_benchmark_graph();
    let metrics = DefaultProportionalMetrics::default();
    let t0 = Instant::now();
    let layout = layout_graph(&graph, &metrics);
    let elapsed = t0.elapsed();
    assert_eq!(layout.nodes.len(), 100);
    let ceiling = if cfg!(debug_assertions) {
        Duration::from_millis(250)
    } else {
        Duration::from_millis(50)
    };
    assert!(
        elapsed <= ceiling,
        "100-node Sugiyama graph layout took {elapsed:?} (budget {ceiling:?})"
    );
}

#[test]
fn catalog_render_across_terminal_markdown_and_html_stays_fast() {
    let specimens = catalog();
    let t0 = Instant::now();
    let mut bytes = 0usize;
    for specimen in &specimens {
        let doc = (specimen.build)();
        for env in ALL_ENVIRONMENTS {
            let term = Terminal::new(
                env.width,
                Theme::for_ground(env.ground),
                env.color_depth,
                env.glyphs,
                env.hyperlinks,
            );
            bytes += term.draw(&doc).len();
        }
        bytes += surco_markdown::page(&doc).len();
        bytes += surco_markdown::chat(&doc, surco_markdown::Limits::SLACK)
            .iter()
            .map(|m| m.markdown.len() + m.plain.len())
            .sum::<usize>();
        bytes += surco_html::Page::new(&doc)
            .title(specimen.title)
            .render()
            .len();
    }
    let elapsed = t0.elapsed();
    assert!(bytes > 0);
    let ceiling = if cfg!(debug_assertions) {
        Duration::from_millis(500)
    } else {
        Duration::from_millis(75)
    };
    assert!(
        elapsed <= ceiling,
        "full catalog cross-surface render took {elapsed:?} (budget {ceiling:?})"
    );
}

#[test]
fn tty_synchronized_frame_diff_and_paste_parse_stay_fast() {
    let theme = Theme::dark();
    let specimen = catalog().into_iter().next().expect("at least one specimen");
    let doc = (specimen.build)();
    let grid = render_document(
        &doc,
        &TermOptions::new(100, &theme)
            .color_depth(ColorDepth::Truecolor)
            .glyphs(GlyphSet::Unicode),
    );

    let t0 = Instant::now();
    let mut bytes = 0usize;
    for i in 0..120usize {
        let prev = if i == 0 { None } else { Some(&grid) };
        let frame = render_synchronized_frame(&grid, prev, &theme, ColorDepth::Truecolor, true);
        bytes += frame.len();
    }
    // Also exercise 512 KiB bracketed paste parsing.
    let mut parser = Parser::new();
    let mut payload = Vec::with_capacity(512 * 1024 + 16);
    payload.extend_from_slice(b"\x1b[200~");
    payload.resize(512 * 1024 + 6, b'x');
    payload.extend_from_slice(b"\x1b[201~");
    parser.push_bytes(&payload);
    parser.parse(false, false);
    assert!(parser.pop().is_some());

    let elapsed = t0.elapsed();
    assert!(bytes > 0);
    let ceiling = if cfg!(debug_assertions) {
        Duration::from_millis(250)
    } else {
        Duration::from_millis(30)
    };
    assert!(
        elapsed <= ceiling,
        "tty diff + 512 KiB paste took {elapsed:?} (budget {ceiling:?})"
    );
}
