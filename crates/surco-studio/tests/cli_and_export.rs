use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use surco_core::Depth;
use surco_studio::model::{BlockToggle, ComposerConfig, PresetKind, SurfaceKind};
use surco_studio::presets::build_rust_snippet;
use surco_studio::render::render_composer;
use surco_studio::web_assets::studio_css;
use surco_tokens::{Theme, assert_wcag_floors};

fn surco_bin() -> &'static str {
    env!("CARGO_BIN_EXE_surco")
}

fn goldens_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../surco-test/goldens")
}

#[test]
fn cli_help_and_width_validation_behave_cleanly() {
    let help = Command::new(surco_bin())
        .args(["studio", "--help"])
        .output()
        .expect("run surco studio --help");
    assert!(help.status.success());
    let stdout = String::from_utf8_lossy(&help.stdout);
    for flag in [
        "--width",
        "--surface",
        "--depth",
        "--preset",
        "--web",
        "--port",
        "--no-open",
        "--export",
        "--goldens-dir",
    ] {
        assert!(stdout.contains(flag), "missing {flag} in help:\n{stdout}");
    }

    let tmp = tempfile::tempdir().expect("tempdir");
    let unused_dir = tmp.path().join("unused");
    for invalid_width in ["39", "141"] {
        let bad = Command::new(surco_bin())
            .args([
                "studio",
                "--width",
                invalid_width,
                "--export",
                unused_dir.to_str().expect("utf8 path"),
            ])
            .output()
            .expect("run invalid width");
        assert!(
            !bad.status.success(),
            "expected failure for --width {invalid_width}"
        );
    }
}

#[test]
fn cli_export_writes_self_contained_offline_bundle_without_cdn_or_yunta() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let out_dir = tmp.path().join("bundle");

    let output = Command::new(surco_bin())
        .args([
            "studio",
            "--export",
            out_dir.to_str().expect("utf8 path"),
            "--goldens-dir",
            goldens_path().to_str().expect("utf8 goldens"),
            "--preset",
            "elements-gallery",
            "--depth",
            "full",
            "--width",
            "88",
        ])
        .output()
        .expect("run surco studio --export");

    assert!(
        output.status.success(),
        "export failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let index_path = out_dir.join("index.html");
    let data_path = out_dir.join("data.json");
    assert!(index_path.is_file());
    assert!(data_path.is_file());

    let html = fs::read_to_string(&index_path).expect("read index.html");
    assert!(html.contains("lang=\"en\""));
    assert!(html.contains("http-equiv=\"Content-Security-Policy\""));
    assert!(
        html.contains("default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'")
    );
    assert!(html.contains("--s-ground:#15131a"));
    assert!(html.contains("--s-ground:#fbfaf6"));
    assert!(html.contains(".term{color-scheme:dark;--s-ground:#15131a"));
    assert!(html.contains(".term.light{color-scheme:light;--s-ground:#fbfaf6"));
    assert!(html.contains("window.__SURCO_EXPORT__"));
    assert!(html.contains("live block toggling requires --web"));
    assert!(html.contains("Live Composer"));
    assert!(html.contains("Storybook"));
    assert!(html.contains("Golden Diff"));
    assert!(html.contains("generic run"));
    assert!(html.contains("elements gallery"));

    // No external CDN references, no unescaped script-breakout markers, no Yunta vocab.
    assert!(!html.contains("<script src=\"http"));
    assert!(!html.contains("<link rel=\"stylesheet\" href=\"http"));
    let lower = html.to_ascii_lowercase();
    for forbidden in ["yunta", "furrow", "standing", "nodetable", "ataglance"] {
        assert!(!lower.contains(forbidden), "found `{forbidden}` in export");
    }

    let data_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&data_path).expect("read data.json"))
            .expect("valid data.json");
    assert!(
        !data_json["state"]["storybook"]
            .as_array()
            .expect("storybook")
            .is_empty()
    );
    assert!(
        !data_json["state"]["goldens"]
            .as_array()
            .expect("goldens")
            .is_empty()
    );
}

#[test]
fn cli_export_handles_missing_goldens_dir_gracefully() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let missing_goldens = tmp.path().join("does-not-exist");
    let out_dir = tmp.path().join("out");

    let output = Command::new(surco_bin())
        .args([
            "studio",
            "--export",
            out_dir.to_str().expect("utf8 path"),
            "--goldens-dir",
            missing_goldens.to_str().expect("utf8 path"),
        ])
        .output()
        .expect("run export with missing goldens");
    assert!(output.status.success());
    let html = fs::read_to_string(out_dir.join("index.html")).expect("read index.html");
    assert!(html.contains("No golden directory found"));
}

#[test]
fn cli_web_ephemeral_port_flag_binds_and_serves_http() {
    let mut child = Command::new(surco_bin())
        .args([
            "studio",
            "--web",
            "--port",
            "0",
            "--no-open",
            "--goldens-dir",
            goldens_path().to_str().expect("utf8"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn surco studio --web");

    let stdout = child.stdout.take().expect("stdout pipe");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    reader.read_line(&mut line).expect("read listening line");

    let port: u16 = line
        .trim()
        .strip_prefix("surco studio listening on http://127.0.0.1:")
        .and_then(|rest| rest.strip_suffix('/'))
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("unexpected listening banner: {line:?}"));
    assert_ne!(port, 0);

    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    stream
        .write_all(
            format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .expect("write");
    let mut resp = String::new();
    stream.read_to_string(&mut resp).expect("read");
    assert!(resp.starts_with("HTTP/1.1 200 OK"), "{resp}");

    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn wcag_floors_hold_and_rust_snippets_use_verified_surco_core_apis() {
    assert!(assert_wcag_floors(&Theme::dark()).is_ok());
    assert!(assert_wcag_floors(&Theme::light()).is_ok());

    let css = studio_css();
    assert!(
        css.contains(".term{color-scheme:dark;--s-ground:#15131a"),
        "expected .term dark token scoping in studio_css()"
    );
    assert!(
        css.contains(".term.light{color-scheme:light;--s-ground:#fbfaf6"),
        "expected .term.light token override in studio_css()"
    );
    assert!(
        css.contains("body.studio-light{color-scheme:light;--s-ground:#fbfaf6"),
        "expected body.studio-light chrome token override in studio_css()"
    );

    let assert_clean_snippet = |cfg: &ComposerConfig, label: &str| {
        let snippet = build_rust_snippet(cfg);
        assert!(snippet.contains("Doc::new()"), "{label}");
        assert!(!snippet.contains(".push("), "{label}");
        assert!(!snippet.contains("yunta"), "{label}");
        assert!(!snippet.contains("Found"), "unused Found import in {label}");

        // Element imports must be present iff BlockToggle::Elements is active.
        let has_elements = cfg.blocks.contains(&BlockToggle::Elements);
        assert_eq!(
            snippet.contains("use surco_core::element::{badge, panel};"),
            has_elements,
            "element import mismatch for {label}:\n{snippet}"
        );
        assert_eq!(
            snippet.contains(".with_element(panel(badge("),
            has_elements,
            "element usage mismatch for {label}:\n{snippet}"
        );

        // Component imports must match active blocks with no stale/missing symbols.
        assert_eq!(
            snippet.contains("Headline::"),
            cfg.blocks.contains(&BlockToggle::Headline),
            "Headline usage mismatch for {label}"
        );
        assert_eq!(
            snippet.contains("Headline"),
            cfg.blocks.contains(&BlockToggle::Headline),
            "Headline import mismatch for {label}"
        );
        assert_eq!(
            snippet.contains("SegmentBar"),
            cfg.blocks.contains(&BlockToggle::SegmentBar),
            "SegmentBar mismatch for {label}"
        );
        assert_eq!(
            snippet.contains("Problem"),
            cfg.blocks.contains(&BlockToggle::Problem),
            "Problem mismatch for {label}"
        );
        assert_eq!(
            snippet.contains("Card"),
            cfg.blocks.contains(&BlockToggle::Card),
            "Card mismatch for {label}"
        );
        assert_eq!(
            snippet.contains("Diagram"),
            cfg.blocks.contains(&BlockToggle::Diagram),
            "Diagram mismatch for {label}"
        );
        assert_eq!(
            snippet.contains("Table::new"),
            cfg.blocks.contains(&BlockToggle::Table),
            "Table mismatch for {label}"
        );
        assert_eq!(
            snippet.contains("Code::whole"),
            cfg.blocks.contains(&BlockToggle::Code),
            "Code mismatch for {label}"
        );
        assert_eq!(
            snippet.contains("Checklist::default"),
            cfg.blocks.contains(&BlockToggle::Checklist),
            "Checklist mismatch for {label}"
        );
        assert_eq!(
            snippet.contains("Next::one"),
            cfg.blocks.contains(&BlockToggle::Next),
            "Next mismatch for {label}"
        );
        assert_eq!(
            snippet.contains("Tone"),
            has_elements,
            "Tone import mismatch for {label}"
        );
        assert_eq!(
            snippet.contains("Mark"),
            has_elements || cfg.blocks.contains(&BlockToggle::Table),
            "Mark import mismatch for {label}"
        );
    };

    for preset in PresetKind::ALL {
        let cfg = ComposerConfig::from_parts(preset, SurfaceKind::Dark24b, Depth::Full, 72);
        assert_clean_snippet(&cfg, preset.id());
    }

    let all_cfg = ComposerConfig {
        blocks: BlockToggle::ALL.into_iter().collect(),
        ..Default::default()
    };
    assert_clean_snippet(&all_cfg, "all_blocks");

    let zero_cfg = ComposerConfig {
        blocks: BTreeSet::new(),
        ..Default::default()
    };
    assert_clean_snippet(&zero_cfg, "zero_blocks");
    assert!(!build_rust_snippet(&zero_cfg).contains("surco_core::components"));

    for blk in BlockToggle::ALL {
        let single_cfg = ComposerConfig {
            blocks: [blk].into_iter().collect(),
            ..Default::default()
        };
        assert_clean_snippet(&single_cfg, blk.id());
    }
}

#[test]
fn render_matrix_covers_all_7_surfaces_4_presets_and_3_depths() {
    for preset in PresetKind::ALL {
        for surface in SurfaceKind::ALL {
            for depth in [Depth::Glance, Depth::Full, Depth::Dig] {
                for width in [40u16, 72, 140] {
                    let cfg = ComposerConfig::from_parts(preset, surface, depth, width);
                    let out = render_composer(&cfg, None, None);
                    assert!(
                        !out.preview_html.is_empty(),
                        "{preset:?} {surface:?} {depth:?}"
                    );
                    assert!(out.ruler.ends_with(&format!(" {width}c")));
                    assert!(out.wcag_dark_ok);
                    assert!(out.wcag_light_ok);
                    if surface == SurfaceKind::Ascii {
                        assert!(
                            out.plain_text.is_ascii(),
                            "non-ASCII in {preset:?} {depth:?} {width}c"
                        );
                    }
                }
            }
        }
    }
}
