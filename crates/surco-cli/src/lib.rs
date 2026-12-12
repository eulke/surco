//! Terminal stream host, inline prompt holder, and live progress region for
//! Surco.
//!
//! `surco-cli` renders [`surco_core::Doc`] values to streams through
//! [`Terminal`], holds any [`surco_core::Asks`] prompt in place under the
//! cursor via [`hold()`], and streams live updates via [`LiveRegion`]. All
//! terminal device control and ANSI painting live in [`surco_tty`].

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod env;
#[cfg(feature = "clap")]
pub mod help;
pub mod hold;
pub mod live;
pub mod policy;
pub mod terminal;

pub use env::{EnvNames, TerminalEnv};
#[cfg(feature = "clap")]
pub use help::clap_styles;
pub use hold::{NoAnswer, hold, hold_scripted, hold_with_theme};
pub use live::LiveRegion;
pub use policy::{
    ColorPolicy, ColorWhen, HYPERLINKS_VAR, LOOK_VAR, Links, LookChoice, ground_of, look_of,
};
pub use surco_tty::{Event, Paint, strip_sgr};
pub use terminal::Terminal;

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::components::Headline;
    use surco_core::{Cells, Doc, Glyphs, Line, Mark, Motion, Stroke, TypedAnswerPrompt};
    use surco_tokens::{Ground, Layer, Theme};
    use surco_tty::{Event, strip_sgr};

    #[test]
    fn env_detection_honors_custom_names_and_no_color() {
        let names = EnvNames::new("APP_LOOK", "APP_LINKS", "APP_GLYPHS", "APP_MOTION");
        let env = TerminalEnv::from_lookup(
            |key| match key {
                "NO_COLOR" => Some("1".into()),
                "APP_GLYPHS" => Some("ascii".into()),
                "APP_MOTION" => Some("off".into()),
                "COLUMNS" => Some("100".into()),
                _ => None,
            },
            &names,
            true,
            true,
        );
        assert_eq!(env.glyphs(), Glyphs::Ascii);
        assert_eq!(env.motion(), Motion::Still);
        assert_eq!(env.columns(), Some(100));
        assert_eq!(env.paint(true, ColorWhen::Auto), Paint::Plain);
        assert_ne!(env.paint(true, ColorWhen::Always), Paint::Plain);
    }

    #[test]
    fn terminal_draws_doc_and_strips_cleanly() {
        let doc = Doc::new().with(Headline::new(Mark::Done, "release", "done"));
        let term = Terminal::new(
            Cells::unicode(80),
            Paint::Color {
                layer: Layer::Truecolor(Ground::Dark),
                links: true,
            },
        );
        let out = term.draw(&doc);
        assert!(out.contains("\x1b["));
        assert_eq!(strip_sgr(&out).trim(), "✓ release · done");
    }

    #[test]
    fn hold_scripted_drives_prompt_and_returns_answer() {
        let mut prompt = TypedAnswerPrompt::new(Line::new().plain("branch"));
        let events = [
            Event::Stroke(Stroke::Char('m')),
            Event::Paste("ain\nignored".into()),
            Event::Stroke(Stroke::Enter),
        ];
        let (result, frames) = hold_scripted(
            &mut prompt,
            events,
            Glyphs::Ascii,
            80,
            Paint::Plain,
            &Theme::dark(),
        );
        let typed = result.expect("answered");
        assert_eq!(typed.value, "main ignored");
        assert!(frames.len() >= 3);
    }

    #[test]
    fn live_region_deduplicates_non_tty_and_finishes_cleanly() {
        let cells = Cells::plain();
        let mut live = LiveRegion::new(Vec::<u8>::new(), cells, Paint::Plain, false);
        let frame = Doc::new().with(Headline::new(Mark::Running, "build", "compiling"));
        live.update(&frame).unwrap();
        live.update(&frame).unwrap();
        let buf = live
            .finish(&Doc::new().with(Headline::new(Mark::Done, "build", "ready")))
            .unwrap();
        let text = String::from_utf8(buf).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines.len(),
            2,
            "expected deduplicated output, got: {text:?}"
        );
        assert!(lines[0].contains("build ; compiling"), "{lines:?}");
        assert!(lines[1].contains("+ build ; ready"), "{lines:?}");
    }

    #[test]
    fn hold_scripted_honors_exact_45_and_160_widths_and_resumes_after_suspend() {
        let long_label = "x".repeat(140);
        let mut prompt_wide = TypedAnswerPrompt::new(Line::new().plain(long_label.clone()));
        let (res_wide, frames_wide) = hold_scripted(
            &mut prompt_wide,
            [
                Event::Stroke(Stroke::Char('o')),
                Event::Suspend,
                Event::Stroke(Stroke::Char('k')),
                Event::Stroke(Stroke::Enter),
            ],
            Glyphs::Unicode,
            160,
            Paint::Plain,
            &Theme::dark(),
        );
        assert_eq!(res_wide.expect("answered after suspend").value, "ok");
        assert!(
            frames_wide[0].iter().any(|l| l.contains(&long_label)),
            "160-col hold must not clamp width down to 120: {:?}",
            frames_wide[0]
        );
        assert!(
            frames_wide.len() >= 4,
            "suspend must redraw prompt and continue rather than aborting"
        );

        let mut prompt_narrow = TypedAnswerPrompt::new(Line::new().plain(long_label));
        let (_res_narrow, frames_narrow) = hold_scripted(
            &mut prompt_narrow,
            [Event::Stroke(Stroke::Enter)],
            Glyphs::Unicode,
            45,
            Paint::Plain,
            &Theme::dark(),
        );
        for line in &frames_narrow[0] {
            let w = surco_core::width::cell_width(&strip_sgr(line));
            assert!(
                w <= 45,
                "45-col hold must not clamp width up to 60 (got {w} cells): {line:?}"
            );
        }
    }
}
