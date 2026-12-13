//! Terminal stream renderer and in-place live region host for Surco.
//!
//! `surco-cli` renders [`surco_core::Document`] values to streams through
//! [`Terminal`], streams deduplicated live updates via [`LiveRegion`], and
//! styles `clap` CLI help when the `clap` feature is enabled. All terminal
//! device control and ANSI escape sequences live exclusively in [`surco_tty`].

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable, clippy::unwrap_used))]

pub mod env;
#[cfg(feature = "clap")]
pub mod help;
pub mod live;
pub mod policy;
pub mod terminal;

pub use env::{EnvNames, TerminalEnv};
#[cfg(feature = "clap")]
pub use help::clap_styles;
pub use live::LiveRegion;
pub use policy::ColorWhen;
pub use surco_term::{ColorDepth, GlyphSet};
pub use surco_tty::{TerminalCaps, TtyEvent, strip_sgr};
pub use terminal::Terminal;

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::{Block, Document, ProgressKind, RichText};
    use surco_term::display_width;
    use surco_tokens::{Theme, Tone};

    #[test]
    fn env_detection_honors_custom_names_unclamped_width_and_no_color() {
        let names = EnvNames::new("APP_LOOK", "APP_LINKS", "APP_GLYPHS", "APP_MOTION");
        let env = TerminalEnv::from_lookup(
            |key| match key {
                "NO_COLOR" => Some("1".into()),
                "APP_GLYPHS" => Some("ascii".into()),
                "APP_MOTION" => Some("still".into()),
                "COLUMNS" => Some("160".into()),
                _ => None,
            },
            &names,
            true,
            true,
        );
        assert_eq!(env.glyphs(), GlyphSet::Ascii);
        assert!(env.reduced_motion());
        assert_eq!(env.cols(), 160);
        assert_eq!(env.color_depth(true, ColorWhen::Auto), ColorDepth::Plain);
        assert_ne!(env.color_depth(true, ColorWhen::Always), ColorDepth::Plain);

        // Piped stdout + TTY stderr preserves stderr truecolor unless NO_COLOR/CLICOLOR=0.
        let piped = TerminalEnv::from_lookup(
            |key| match key {
                "COLORTERM" => Some("truecolor".into()),
                _ => None,
            },
            &EnvNames::SURCO,
            false,
            true,
        );
        assert_eq!(piped.color_depth(false, ColorWhen::Auto), ColorDepth::Plain);
        assert_eq!(
            piped.color_depth(true, ColorWhen::Auto),
            ColorDepth::Truecolor
        );
    }

    #[test]
    fn terminal_draws_document_at_exact_45_and_160_widths_and_strips_cleanly() {
        let long_line = "x".repeat(140);
        let doc = Document::new()
            .title("Release 1.0")
            .with(Block::paragraph(RichText::plain(long_line.clone())));

        let wide = Terminal::new(
            160,
            Theme::dark(),
            ColorDepth::Truecolor,
            GlyphSet::Unicode,
            true,
        );
        let wide_out = wide.draw(&doc);
        let stripped = strip_sgr(&wide_out);
        assert_ne!(
            wide_out, stripped,
            "truecolor output should carry ANSI styling"
        );
        assert!(
            stripped.contains(&long_line),
            "160-col terminal must not clamp down to 120: {stripped:?}"
        );

        let narrow = Terminal::new(
            45,
            Theme::dark(),
            ColorDepth::Plain,
            GlyphSet::Unicode,
            false,
        );
        let narrow_out = narrow.draw(&doc);
        assert_eq!(strip_sgr(&narrow_out), narrow_out);
        for line in narrow_out.lines() {
            let w = display_width(line);
            assert!(
                w <= 45,
                "45-col terminal must not clamp up to 60 (got {w}): {line:?}"
            );
        }
    }

    #[test]
    fn live_region_deduplicates_identical_grids_and_finishes_cleanly() {
        let mut live = LiveRegion::new(
            Vec::<u8>::new(),
            80,
            Theme::dark(),
            ColorDepth::Plain,
            GlyphSet::Ascii,
            false,
            false,
        );
        let frame = Document::new().with(Block::Progress {
            kind: ProgressKind::Bar {
                value: Some(0.5),
                label: "build".into(),
                tone: Tone::Info,
            },
        });
        live.update(&frame).unwrap();
        live.update(&frame).unwrap();
        let done = Document::new().with(Block::Progress {
            kind: ProgressKind::Bar {
                value: Some(1.0),
                label: "ready".into(),
                tone: Tone::Success,
            },
        });
        let buf = live.finish(&done).unwrap();
        let text = String::from_utf8(buf).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "expected 2 deduplicated lines: {text:?}");
        assert!(lines[0].contains("build"));
        assert!(lines[1].contains("ready"));
    }

    #[test]
    fn interactive_live_region_restores_cursor_on_clear_finish_and_drop() {
        use std::sync::{Arc, Mutex};

        #[derive(Clone, Default)]
        struct SharedBuf(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for SharedBuf {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let frame = Document::new().with(Block::paragraph(RichText::plain("working")));

        // 1. finish() restores cursor visibility.
        let mut live = LiveRegion::new(
            Vec::<u8>::new(),
            80,
            Theme::dark(),
            ColorDepth::Truecolor,
            GlyphSet::Unicode,
            false,
            true,
        );
        live.update(&frame).unwrap();
        let finished = live
            .finish(&Document::new().with(Block::paragraph(RichText::plain("done"))))
            .unwrap();
        let finished_str = String::from_utf8(finished).unwrap();
        assert!(finished_str.contains(surco_tty::HIDE_CURSOR));
        assert!(finished_str.contains(surco_tty::SHOW_CURSOR));

        // 2. drop() without finish() still restores cursor visibility.
        let shared = SharedBuf::default();
        {
            let mut dropped = LiveRegion::new(
                shared.clone(),
                80,
                Theme::dark(),
                ColorDepth::Truecolor,
                GlyphSet::Unicode,
                false,
                true,
            );
            dropped.update(&frame).unwrap();
        }
        let dropped_str = String::from_utf8(shared.0.lock().unwrap().clone()).unwrap();
        assert!(dropped_str.contains(surco_tty::HIDE_CURSOR));
        assert!(dropped_str.contains(surco_tty::SHOW_CURSOR));
    }

    #[cfg(feature = "clap")]
    #[test]
    fn clap_styles_handles_plain_and_truecolor() {
        let plain = clap_styles(&Theme::dark(), ColorDepth::Plain);
        assert_eq!(
            plain.get_error(),
            clap::builder::Styles::plain().get_error()
        );
        let styled = clap_styles(&Theme::dark(), ColorDepth::Truecolor);
        assert_ne!(
            styled.get_error(),
            clap::builder::Styles::plain().get_error()
        );
    }
}
