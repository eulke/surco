use std::num::NonZeroU16;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use surco_core::components::{
    Attention, Card, Legend, Meter, Noted, Overlay, Prose, Region, Screen, Side, TypedAnswer,
    TypedRow,
};
use surco_core::diagram::Shape;
use surco_core::{Doc, Glyphs, Ground, Layer, Line, Look, Mark, Motion, Paint, Width};
use surco_tui::{
    App, HeadlessApp, RunConfig, TuiEvent, draw_screen_ansi, drawn, drawn_with_room_needed,
};

fn render_buf(
    screen: &Screen,
    cols: u16,
    rows: u16,
    look: &Look,
) -> Result<(Buffer, Option<Position>), Box<dyn std::error::Error>> {
    let mut terminal = Terminal::new(TestBackend::new(cols, rows))?;
    let mut cursor = None;
    let completed = terminal.draw(|frame| {
        let _ = drawn(frame, screen, look);
        let _ = &mut cursor;
    })?;
    Ok((completed.buffer.clone(), cursor))
}

fn buf_text(buf: &Buffer) -> String {
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn vt_screen(bytes: &[u8], rows: u16, cols: u16) -> String {
    let mut parser = vt100::Parser::new(
        NonZeroU16::new(rows).unwrap_or(NonZeroU16::MIN),
        NonZeroU16::new(cols).unwrap_or(NonZeroU16::MIN),
        0,
    );
    parser.process(bytes);
    parser.screen().contents()
}

#[test]
fn side_collapses_below_102_and_shows_instead_blocks() -> Result<(), Box<dyn std::error::Error>> {
    let side =
        Side::left(Region::new(Doc::new().with(Prose::new("sidebar content"))).titled(["files"]))
            .instead([Prose::new("fallback block in main").into()]);

    let screen =
        Screen::new(Region::new(Doc::new().with(Prose::new("primary body"))).titled(["overview"]))
            .trail(["surco", "explore"])
            .side(side);

    let wide = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Plain,
        width: Width::exact(118),
        motion: Motion::Still,
    };
    let (wide_bytes, wide_laid, _) = draw_screen_ansi(&screen, 120, 40, &wide, None)?;
    assert!(wide_laid.side.is_some());
    let wide_text = vt_screen(&wide_bytes, 40, 120);
    assert!(wide_text.contains("sidebar content"), "{wide_text}");
    assert!(!wide_text.contains("fallback block in main"), "{wide_text}");

    let narrow = Look {
        width: Width::exact(98),
        ..wide
    };
    let (narrow_bytes, narrow_laid, _) = draw_screen_ansi(&screen, 100, 30, &narrow, None)?;
    assert!(narrow_laid.side.is_none());
    let narrow_text = vt_screen(&narrow_bytes, 30, 100);
    assert!(
        narrow_text.contains("fallback block in main"),
        "{narrow_text}"
    );
    assert!(!narrow_text.contains("sidebar content"), "{narrow_text}");
    Ok(())
}

#[test]
fn overlay_occludes_underlying_cells_and_ground_completely()
-> Result<(), Box<dyn std::error::Error>> {
    let paint = Paint::Color {
        layer: Layer::Truecolor(Ground::Dark),
        links: false,
    };
    let look = Look {
        glyphs: Glyphs::Unicode,
        paint,
        width: Width::exact(78),
        motion: Motion::Still,
    };
    let overlay = Overlay::new(
        "help",
        Doc::new().with(Prose::new("press esc to close this dialog")),
    )
    .legend(Legend::new().key("esc", "close"));

    let mut under = Screen::new(
        Region::new(Doc::new().with(surco_core::Code::whole(
            "src/main.rs",
            None,
            "fn main() { let x = 42; println!(\"{x}\"); }",
        )))
        .titled(["code"]),
    )
    .trail(["surco", "code"])
    .meter(Meter::new("100 tokens"))
    .attention(Attention::key("confirm?", "enter", "ok"))
    .legend(Legend::new().key("q", "quit"));
    under.overlay = Some(overlay.clone());

    let mut alone = Screen::new(Region::new(Doc::new()));
    alone.overlay = Some(overlay);

    let (over_buf, _) = render_buf(&under, 80, 24, &look)?;
    let (alone_buf, _) = render_buf(&alone, 80, 24, &look)?;

    let [tl, tr, bl, _] = look.glyphs.corners(Shape::Round);
    let top = (2..alone_buf.area.height)
        .flat_map(|y| (0..alone_buf.area.width).map(move |x| (x, y)))
        .find(|&(x, y)| alone_buf[(x, y)].symbol() == tl.to_string())
        .ok_or("top left corner")?;
    let right = (top.0 + 1..alone_buf.area.width)
        .rev()
        .find(|&x| alone_buf[(x, top.1)].symbol() == tr.to_string())
        .ok_or("top right corner")?;
    let bottom = (top.1 + 1..alone_buf.area.height)
        .find(|&y| alone_buf[(top.0, y)].symbol() == bl.to_string())
        .ok_or("bottom left corner")?;

    let box_rect = Rect::new(top.0, top.1, right - top.0 + 1, bottom - top.1 + 1);
    for pos in box_rect.positions() {
        assert_eq!(
            over_buf[pos], alone_buf[pos],
            "cell {pos:?} kept underlying content"
        );
    }
    Ok(())
}

#[test]
fn noted_takes_precedence_over_attention_and_ascii_folds_all_text()
-> Result<(), Box<dyn std::error::Error>> {
    let screen = Screen::new(
        Region::new(Doc::new().with(Prose::new("diseño — body"))).titled(["título — 1"]),
    )
    .trail(["surco", "ñ"])
    .attention(Attention::key("atención", "enter", "abrir"))
    .noted(Noted::new(Mark::Done, "guardado — ok"))
    .legend(Legend::new().arrows("mover"));

    let ascii_look = Look {
        glyphs: Glyphs::Ascii,
        paint: Paint::Plain,
        width: Width::exact(78),
        motion: Motion::Still,
    };
    let (bytes, _, buf) = draw_screen_ansi(&screen, 80, 24, &ascii_look, None)?;
    let rendered = buf_text(&buf);
    assert!(rendered.is_ascii(), "non-ASCII leaked: {rendered}");
    assert!(rendered.contains("guardado -- ok"), "{rendered}");
    assert!(!rendered.contains("atencion"), "{rendered}");

    assert!(vt_screen(&bytes, 24, 80).contains("diseno -- body"));
    Ok(())
}

#[test]
fn undersized_screen_uses_custom_room_needed_and_ascii_folds_it()
-> Result<(), Box<dyn std::error::Error>> {
    let screen = Screen::new(Region::new(Doc::new()));
    let look = Look {
        glyphs: Glyphs::Ascii,
        paint: Paint::Plain,
        width: Width::exact(57),
        motion: Motion::Still,
    };
    let mut terminal = Terminal::new(TestBackend::new(59, 13))?;
    let completed = terminal.draw(|frame| {
        let laid = drawn_with_room_needed(frame, &screen, &look, &|least, has| {
            Doc::new().with(Prose::new(format!(
                "custom — need {}x{}, got {}x{}",
                least.0, least.1, has.0, has.1
            )))
        });
        assert_eq!(laid, Default::default());
    })?;
    let text = buf_text(completed.buffer);
    assert!(text.is_ascii(), "{text}");
    assert!(text.contains("custom -- need 60x14, got 59x13"), "{text}");
    Ok(())
}

#[test]
fn placed_cursor_prioritizes_overlay_over_side_over_main() -> Result<(), Box<dyn std::error::Error>>
{
    struct PromptApp {
        with_side_prompt: bool,
        with_overlay_prompt: bool,
    }

    impl App for PromptApp {
        type Event = ();

        fn update(&mut self, _event: TuiEvent<Self::Event>) -> surco_tui::Action {
            surco_tui::Action::keep()
        }

        fn view(&self, _look: &Look) -> Screen {
            let mut screen = Screen::new(
                Region::new(Doc::new().with(TypedAnswer::new(
                    Line::new().plain("main prompt"),
                    TypedRow::new("> ").before("abc"),
                )))
                .titled(["main"]),
            );
            if self.with_side_prompt {
                screen = screen.side(
                    Side::right(Region::new(Doc::new().with(TypedAnswer::new(
                        Line::new().plain("side prompt"),
                        TypedRow::new("> ").before("xy"),
                    ))))
                    .focused(true),
                );
            }
            if self.with_overlay_prompt {
                screen = screen.overlay(Overlay::new(
                    "modal",
                    Doc::new().with(TypedAnswer::new(
                        Line::new().plain("modal prompt"),
                        TypedRow::new("> ").before("z"),
                    )),
                ));
            }
            screen
        }
    }

    let mut driver = HeadlessApp::new(
        PromptApp {
            with_side_prompt: false,
            with_overlay_prompt: false,
        },
        120,
        30,
        RunConfig::default(),
    )?;
    driver.render()?;
    let main_cursor = driver.cursor().ok_or("main cursor")?;

    driver.app_mut().with_side_prompt = true;
    driver.render()?;
    let side_cursor = driver.cursor().ok_or("side cursor")?;
    assert_ne!(side_cursor, main_cursor);
    assert!(
        side_cursor.x >= 80,
        "expected cursor in right side: {side_cursor:?}"
    );

    driver.app_mut().with_overlay_prompt = true;
    driver.render()?;
    let overlay_cursor = driver.cursor().ok_or("overlay cursor")?;
    assert_ne!(overlay_cursor, side_cursor);
    assert!(
        overlay_cursor.x < 80,
        "expected cursor in centered overlay: {overlay_cursor:?}"
    );
    Ok(())
}

#[test]
fn card_title_yields_row_when_constrained_at_60x14() -> Result<(), Box<dyn std::error::Error>> {
    let card = Card::decide("Apply fix?")
        .choice("y", "yes")
        .choice("n", "no");
    let screen = Screen::new(
        Region::new(
            Doc::new()
                .with(Prose::new("line 1"))
                .with(Prose::new("line 2"))
                .with(Prose::new("line 3"))
                .with(Prose::new("line 4"))
                .with(card),
        )
        .titled(["region title"]),
    )
    .trail(["surco", "review"]);

    let look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Plain,
        width: Width::exact(58),
        motion: Motion::Still,
    };
    let (bytes, _, _) = draw_screen_ansi(&screen, 60, 14, &look, None)?;
    let contents = vt_screen(&bytes, 14, 60);
    assert!(contents.contains("Apply fix?"), "{contents}");
    Ok(())
}

#[test]
fn headless_renders_across_all_standard_sizes_and_dark_light_themes()
-> Result<(), Box<dyn std::error::Error>> {
    use surco_core::Theme;

    struct MatrixApp;
    impl App for MatrixApp {
        type Event = ();

        fn update(&mut self, _event: TuiEvent<Self::Event>) -> surco_tui::Action {
            surco_tui::Action::keep()
        }

        fn view(&self, _look: &Look) -> Screen {
            Screen::new(
                Region::new(Doc::new().with(Prose::new("matrix body content")))
                    .titled(["main"])
                    .edge("42 items"),
            )
            .trail(["surco", "matrix"])
            .side(
                Side::right(
                    Region::new(Doc::new().with(Prose::new("side details"))).titled(["details"]),
                )
                .instead([Prose::new("collapsed details").into()]),
            )
            .meter(Meter::new("12 tokens"))
            .legend(Legend::new().key("q", "quit"))
        }
    }

    for (ground, theme) in [
        (Ground::Dark, Theme::dark()),
        (Ground::Light, Theme::light()),
    ] {
        let look = Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::Color {
                layer: Layer::Truecolor(ground),
                links: false,
            },
            width: Width::exact(78),
            motion: Motion::Still,
        };
        let config = RunConfig::new(look).with_theme(theme);
        for (cols, rows) in [(60, 14), (80, 24), (100, 30), (120, 40)] {
            let mut driver = HeadlessApp::new(MatrixApp, cols, rows, config)?;
            driver.render()?;
            assert_eq!(driver.room(), surco_tui::Room::Enough);
            let out = driver.take_output();
            let text = vt_screen(&out, rows, cols);
            assert!(
                text.contains("matrix body content"),
                "{cols}x{rows}: {text}"
            );
            if cols >= 102 {
                assert!(text.contains("side details"), "{cols}x{rows}: {text}");
            } else {
                assert!(text.contains("collapsed details"), "{cols}x{rows}: {text}");
            }
        }
    }
    Ok(())
}

#[test]
fn collapsed_focused_side_keeps_main_title_strong_below_102()
-> Result<(), Box<dyn std::error::Error>> {
    use ratatui::style::Color;
    use surco_core::Theme;
    use surco_tokens::style as token_style;

    let screen = Screen::new(Region::new(Doc::new().with(Prose::new("body"))).titled(["MAIN"]))
        .side(
            Side::left(Region::new(Doc::new().with(Prose::new("side"))).titled(["SIDE"]))
                .focused(true),
        );

    let look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: false,
        },
        width: Width::exact(78),
        motion: Motion::Still,
    };
    let theme = Theme::dark();

    let strong_fg = match token_style(
        Layer::Truecolor(Ground::Dark),
        surco_core::Tone::Strong,
        None,
        None,
    )
    .fg
    {
        Some(surco_tokens::Color::Rgb(r, g, b)) => Color::Rgb(r, g, b),
        other => return Err(format!("unexpected strong fg: {other:?}").into()),
    };
    let muted_fg = match token_style(
        Layer::Truecolor(Ground::Dark),
        surco_core::Tone::Muted,
        None,
        None,
    )
    .fg
    {
        Some(surco_tokens::Color::Rgb(r, g, b)) => Color::Rgb(r, g, b),
        other => return Err(format!("unexpected muted fg: {other:?}").into()),
    };

    // At 80x24 (< 102), side collapses so MAIN title stays Tone::Strong.
    let (_, laid_narrow, buf_narrow) = draw_screen_ansi(&screen, 80, 24, &look, Some(&theme))?;
    assert!(laid_narrow.side.is_none());
    let main_pos = (0..buf_narrow.area.height)
        .flat_map(|y| (0..buf_narrow.area.width).map(move |x| (x, y)))
        .find(|&(x, y)| buf_narrow[(x, y)].symbol() == "M")
        .ok_or("MAIN title cell")?;
    assert_eq!(buf_narrow[main_pos].fg, strong_fg);

    // At 120x30 (>= 102), side is visible and focused so MAIN title is Tone::Muted.
    let (_, laid_wide, buf_wide) = draw_screen_ansi(
        &screen,
        120,
        30,
        &Look {
            width: Width::exact(118),
            ..look
        },
        Some(&theme),
    )?;
    assert!(laid_wide.side.is_some());
    let main_pos_wide = (0..buf_wide.area.height)
        .flat_map(|y| (0..buf_wide.area.width).map(move |x| (x, y)))
        .find(|&(x, y)| {
            buf_wide[(x, y)].symbol() == "M"
                && x + 3 < buf_wide.area.width
                && buf_wide[(x + 1, y)].symbol() == "A"
                && buf_wide[(x + 2, y)].symbol() == "I"
                && buf_wide[(x + 3, y)].symbol() == "N"
        })
        .ok_or("MAIN title cell wide")?;
    assert_eq!(buf_wide[main_pos_wide].fg, muted_fg);
    Ok(())
}

#[test]
fn title_given_way_at_60x14_preserves_collapsed_side_instead()
-> Result<(), Box<dyn std::error::Error>> {
    let mut card = Card::decide("Choose action");
    for i in 1..=9 {
        card = card.choice(i.to_string(), format!("option {i}"));
    }
    let screen = Screen::new(Region::new(Doc::new().with(card)).titled(["TITLE"]))
        .trail(["surco", "card"])
        .side(
            Side::left(Region::new(Doc::new().with(Prose::new("sidebar"))))
                .instead([Prose::new("SIDE_INSTEAD_BLOCK").into()]),
        );

    let look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Plain,
        width: Width::exact(58),
        motion: Motion::Still,
    };
    let (bytes, laid, _) = draw_screen_ansi(&screen, 60, 14, &look, None)?;
    assert!(laid.side.is_none());
    let contents = vt_screen(&bytes, 14, 60);
    assert!(!contents.contains("TITLE"), "{contents}");
    assert!(contents.contains("Choose action"), "{contents}");
    assert!(
        contents.contains("SIDE_INSTEAD_BLOCK"),
        "collapsed side.instead was dropped: {contents}"
    );
    Ok(())
}
