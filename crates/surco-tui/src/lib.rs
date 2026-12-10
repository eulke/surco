//! Full-screen terminal application host for Surco over [`surco_core::Turns`],
//! [`surco_tty`], and [`ratatui`] (`default-features = false`).

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod backend;
pub mod host;

pub use backend::{FrameDiffer, LinkSpan, TtyBackend, default_theme_for_paint};
pub use host::{BESIDE_MIN_COLUMNS, Config, Failure, Shutdown, run};

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::{Line, Link, Tone};
    use surco_tokens::{Ground, Layer, Theme};
    use surco_tty::Paint;

    #[test]
    fn identical_frame_writes_zero_bytes() {
        let paint = Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: true,
        };
        let mut differ = FrameDiffer::new(paint, Theme::dark());
        let lines = vec![Line::new().push(Tone::Strong, "hello world")];

        let first = differ.diff(&lines, 40, 4, None);
        assert!(!first.is_empty());

        let second = differ.diff(&lines, 40, 4, None);
        assert!(second.is_empty(), "unchanged frame must emit zero bytes");
    }

    #[test]
    fn link_target_change_under_same_text_reemits_osc8() {
        let paint = Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: true,
        };
        let mut differ = FrameDiffer::new(paint, Theme::dark());

        let frame1 = vec![Line::new().push_linked(
            Tone::Plain,
            "open docs",
            Link::parse("https://example.com/v1").unwrap(),
        )];
        let bytes1 = differ.diff(&frame1, 40, 2, None);
        let text1 = String::from_utf8(bytes1).unwrap();
        assert!(text1.contains("\x1b]8;;https://example.com/v1\x1b\\"));

        // Same visible text and style, different hyperlink target.
        let frame2 = vec![Line::new().push_linked(
            Tone::Plain,
            "open docs",
            Link::parse("https://example.com/v2").unwrap(),
        )];
        let bytes2 = differ.diff(&frame2, 40, 2, None);
        let text2 = String::from_utf8(bytes2).unwrap();
        assert!(
            text2.contains("\x1b]8;;https://example.com/v2\x1b\\"),
            "changed target under identical text must re-emit OSC 8: {text2:?}"
        );

        // Removing the link under identical text must close/re-emit without OSC 8 open.
        let frame3 = vec![Line::new().plain("open docs")];
        let bytes3 = differ.diff(&frame3, 40, 2, None);
        let text3 = String::from_utf8(bytes3).unwrap();
        assert!(!text3.is_empty());
        assert!(!text3.contains("https://example.com/v2"));
    }

    #[test]
    fn vt100_parser_renders_frame_differ_output_accurately() {
        use std::num::NonZeroU16;
        let paint = Paint::Color {
            layer: Layer::Ansi16,
            links: false,
        };
        let mut differ = FrameDiffer::new(paint, Theme::dark());
        let mut parser =
            vt100::Parser::new(NonZeroU16::new(4).unwrap(), NonZeroU16::new(30).unwrap(), 0);

        let lines1 = vec![
            Line::new().push(Tone::Done, "✓ ready"),
            Line::new().plain("line two"),
        ];
        parser.process(&differ.diff(&lines1, 30, 4, None));
        assert!(!parser.screen().contents_formatted().is_empty());
        assert!(parser.screen().contents().contains("✓ ready"));
        assert!(parser.screen().contents().contains("line two"));

        let lines2 = vec![
            Line::new().push(Tone::Done, "✓ ready"),
            Line::new().plain("line updated"),
        ];
        parser.process(&differ.diff(&lines2, 30, 4, None));
        assert!(parser.screen().contents().contains("line updated"));
    }
}
