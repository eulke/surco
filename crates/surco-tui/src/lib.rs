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

pub use backend::{FrameDiffer, LinkSpan, TtyBackend};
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

    #[test]
    fn grapheme_clusters_preserve_zwj_skin_tones_flags_and_nfd_accents_at_45_and_160_cols() {
        let paint = Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: true,
        };
        let mut differ = FrameDiffer::new(paint, Theme::dark());
        let zwj = "👩\u{200d}💻";
        let skin = "👋🏽";
        let flag = "🇺🇸";
        let nfd = "cafe\u{0301}";
        let sample = format!("{zwj} {skin} {flag} {nfd}\tOK");

        for &cols in &[45u16, 160u16] {
            differ.reset();
            let wide_tail = format!(
                "{sample} {}",
                "x".repeat(usize::from(cols).saturating_sub(25))
            );
            let lines = vec![Line::new().plain(wide_tail)];
            let bytes = differ.diff(&lines, cols, 3, None);
            let encoded = String::from_utf8(bytes).expect("utf8 frame");
            // Single BSU/ESU framing owned by FrameDiffer::diff().
            assert_eq!(encoded.matches("\x1b[?2026h").count(), 1);
            assert_eq!(encoded.matches("\x1b[?2026l").count(), 1);
            assert!(
                encoded.contains(zwj),
                "ZWJ emoji must stay intact at {cols} cols"
            );
            assert!(encoded.contains(skin), "skin-tone cluster must stay intact");
            assert!(
                encoded.contains(flag),
                "regional-indicator flag must stay intact"
            );
            assert!(
                encoded.contains(nfd),
                "NFD combining accent must stay intact"
            );
            assert!(!encoded.contains('\t'), "tabs must be sanitized to spaces");
        }

        // Overwriting a wide grapheme with two spaces (`"  ab"`) must repaint BOTH
        // column 0 and column 1 (`CellDiffOption::Skip` -> normal `" "` cell), even
        // though the trailing cell's symbol was already `" "`.
        use std::num::NonZeroU16;
        differ.reset();
        let f1 = vec![Line::new().plain(format!("{zwj}ab"))];
        let _ = differ.diff(&f1, 10, 2, None);
        let f2 = vec![Line::new().plain("  ab")];
        let b2 = differ.diff(&f2, 10, 2, None);
        let s2 = String::from_utf8(b2).expect("utf8");
        assert!(
            s2.contains("  "),
            "replacing ZWJ wide cell with two spaces must repaint both cols 0 and 1: {s2:?}"
        );

        // Validate full end-to-end wide-cell clearing through `vt100::Parser` with a
        // standard 2-column CJK character (`界`) so column 1 clears cleanly with zero ghosts.
        differ.reset();
        let mut vt =
            vt100::Parser::new(NonZeroU16::new(2).unwrap(), NonZeroU16::new(10).unwrap(), 0);
        let cjk1 = vec![Line::new().plain("界ab")];
        vt.process(&differ.diff(&cjk1, 10, 2, None));
        assert!(vt.screen().contents().contains("界ab"));
        let cjk2 = vec![Line::new().plain("  ab")];
        vt.process(&differ.diff(&cjk2, 10, 2, None));
        let row0 = vt.screen().contents();
        assert!(
            !row0.contains('界') && row0.contains("  ab"),
            "wide CJK trailing cell must clear cleanly in vt100: {row0:?}"
        );
    }

    #[test]
    fn row_indexed_links_diff_independently_across_rows() {
        let paint = Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: true,
        };
        let mut differ = FrameDiffer::new(paint, Theme::dark());
        let frame1 = vec![
            Line::new()
                .push_linked(
                    Tone::Plain,
                    "first",
                    Link::parse("https://a.example").unwrap(),
                )
                .plain(" ")
                .push_linked(
                    Tone::Plain,
                    "second",
                    Link::parse("https://b.example").unwrap(),
                ),
            Line::new().plain("plain row"),
            Line::new().push_linked(
                Tone::Plain,
                "third",
                Link::parse("https://c.example").unwrap(),
            ),
        ];
        let b1 = String::from_utf8(differ.diff(&frame1, 40, 4, None)).unwrap();
        assert!(b1.contains("https://a.example"));
        assert!(b1.contains("https://b.example"));
        assert!(b1.contains("https://c.example"));

        // Change only row 2's URL under identical text; row 0 links must not be re-emitted.
        let mut frame2 = frame1.clone();
        frame2[2] = Line::new().push_linked(
            Tone::Plain,
            "third",
            Link::parse("https://c2.example").unwrap(),
        );
        let b2 = String::from_utf8(differ.diff(&frame2, 40, 4, None)).unwrap();
        assert!(b2.contains("https://c2.example"));
        assert!(!b2.contains("https://a.example"));
        assert!(!b2.contains("https://b.example"));
    }
}
