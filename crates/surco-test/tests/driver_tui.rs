use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use surco_core::components::{
    Attention, Card, Legend, Meter, Noted, Overlay, Prose, Region, Screen, Side, TypedAnswer,
    TypedRow,
};
use surco_core::{
    Doc, Glyphs, Ground, Layer, Line, Look, Mark, Motion, Paint, Stroke, Theme, Tone, TypedLine,
    Width,
};
use surco_test::fixtures;
use surco_test::{DriverError, TestDriver};
use surco_tokens::style as token_style;
use surco_tui::{Action, App, Exit, Room, RunConfig, TuiEvent};

fn plain_look(glyphs: Glyphs) -> Look {
    Look {
        glyphs,
        paint: Paint::Plain,
        width: Width::exact(78),
        motion: Motion::Still,
    }
}

fn truecolor_look(ground: Ground, glyphs: Glyphs) -> Look {
    Look {
        glyphs,
        paint: Paint::Color {
            layer: Layer::Truecolor(ground),
            links: false,
        },
        width: Width::exact(78),
        motion: Motion::Still,
    }
}

fn token_rgb(ground: Ground, tone: Tone) -> Option<vt100::Color> {
    let style = token_style(Layer::Truecolor(ground), tone, None, None);
    match style.fg {
        Some(surco_tokens::Color::Rgb(r, g, b)) => Some(vt100::Color::Rgb(r, g, b)),
        _ => None,
    }
}

#[derive(Default)]
struct MatrixApp {
    side_right: bool,
    side_focused: bool,
    with_meter: bool,
    with_card: bool,
    room_events: Vec<Room>,
    short_seen: usize,
}

impl App for MatrixApp {
    type Event = ();

    fn update(&mut self, event: TuiEvent<Self::Event>) -> Action {
        match event {
            TuiEvent::Room(room) => {
                self.room_events.push(room);
                if room == Room::Short {
                    self.short_seen += 1;
                }
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('q')) => Action::leave(),
            _ => Action::keep(),
        }
    }

    fn view(&self, _look: &Look) -> Screen {
        let mut main_doc = Doc::new().with(Prose::new("primary pane body content"));
        if self.with_card {
            main_doc = main_doc.with(
                Card::decide("Apply action?")
                    .choice("y", "yes")
                    .choice("n", "no")
                    .choice("s", "skip")
                    .choice("d", "defer")
                    .choice("q", "quit"),
            );
        }
        let side_region = Region::new(Doc::new().with(Prose::new("sidebar details panel")))
            .titled(["SIDE_TITLE"]);
        let side = if self.side_right {
            Side::right(side_region)
        } else {
            Side::left(side_region)
        }
        .focused(self.side_focused)
        .instead([Prose::new("COLLAPSED_SIDE_INSTEAD").into()]);

        let mut screen = Screen::new(
            Region::new(main_doc)
                .titled(["MAIN_TITLE"])
                .edge("42 items"),
        )
        .trail(["surco", "matrix"])
        .side(side)
        .legend(Legend::new().key("q", "quit"));

        if self.with_meter {
            screen = screen.meter(fixtures::meter_waited_on_you());
        }
        screen
    }

    fn room_needed(&self, least: (usize, usize), has: (usize, usize)) -> Doc {
        Doc::new().with(Prose::new(format!(
            "CUSTOM_SHORT need {}x{} got {}x{}",
            least.0, least.1, has.0, has.1
        )))
    }
}

#[test]
fn tui_standard_size_matrix_60x14_80x24_100x30_120x40_and_side_collapse() {
    for side_right in [false, true] {
        let look = truecolor_look(Ground::Dark, Glyphs::Unicode);
        let config = RunConfig::new(look).with_theme(Theme::dark());
        let mut driver = TestDriver::tui_with(
            MatrixApp {
                side_right,
                side_focused: true,
                with_meter: true,
                with_card: false,
                ..Default::default()
            },
            120,
            40,
            config,
        )
        .unwrap();

        for (cols, rows) in [
            (60, 14),
            (80, 24),
            (100, 30),
            (101, 24),
            (102, 24),
            (120, 40),
        ] {
            driver.resize(cols, rows).unwrap();
            assert_eq!(driver.room(), Room::Enough, "{cols}x{rows}");
            driver.assert_layout_invariants(&look);

            let screen = driver.screen();
            assert!(
                screen.holds("primary pane body content"),
                "{cols}x{rows}: {}",
                screen.contents
            );
            assert!(
                screen.holds("967k tokens"),
                "{cols}x{rows} meter missing: {}",
                screen.contents
            );

            let laid = driver.laid().expect("laid metrics");
            if cols >= 102 {
                assert!(laid.side.is_some(), "expected side at {cols}x{rows}");
                assert!(screen.holds("sidebar details panel"), "{cols}x{rows}");
                assert!(!screen.holds("COLLAPSED_SIDE_INSTEAD"), "{cols}x{rows}");
                // Focused side -> MAIN_TITLE is Tone::Muted.
                let title_row = screen.row(2).expect("title row");
                let main_col = title_row.find("MAIN_TITLE").expect("MAIN_TITLE visible") as u16;
                let cell = driver.vt().cell(2, main_col).expect("main title cell");
                assert_eq!(Some(cell.fgcolor()), token_rgb(Ground::Dark, Tone::Muted));
            } else {
                assert!(
                    laid.side.is_none(),
                    "expected collapsed side at {cols}x{rows}"
                );
                assert!(screen.holds("COLLAPSED_SIDE_INSTEAD"), "{cols}x{rows}");
                assert!(!screen.holds("sidebar details panel"), "{cols}x{rows}");
                // Collapsed focused side -> MAIN_TITLE remains Tone::Strong.
                let title_row = screen.row(2).expect("title row");
                let main_col = title_row.find("MAIN_TITLE").expect("MAIN_TITLE visible") as u16;
                let cell = driver.vt().cell(2, main_col).expect("main title cell");
                assert_eq!(Some(cell.fgcolor()), token_rgb(Ground::Dark, Tone::Strong));
            }

            if rows == 14 {
                // `short_of_rows` renders meter figures without bar blocks.
                assert!(screen.holds("waiting on you"), "{cols}x{rows}");
            }
        }
    }

    // When constrained at 60x14 so MAIN_TITLE yields its row, collapsed side.instead stays visible.
    let look = plain_look(Glyphs::Unicode);
    let card_driver = TestDriver::tui_with(
        MatrixApp {
            with_card: true,
            ..Default::default()
        },
        60,
        14,
        RunConfig::new(look),
    )
    .unwrap();
    card_driver.assert_layout_invariants(&look);
    let screen = card_driver.screen();
    assert!(screen.holds("Apply action?"), "{}", screen.contents);
    assert!(
        screen.holds("COLLAPSED_SIDE_INSTEAD"),
        "{}",
        screen.contents
    );
}

#[test]
fn tui_narrow_below_60x14_triggers_room_needed_and_recovers_on_resize() {
    assert!(matches!(
        TestDriver::tui(MatrixApp::default(), 0, 24),
        Err(DriverError::InvalidSize { cols: 0, rows: 24 })
    ));

    let look = plain_look(Glyphs::Ascii);
    let mut driver =
        TestDriver::tui_with(MatrixApp::default(), 80, 24, RunConfig::new(look)).unwrap();
    assert_eq!(driver.room(), Room::Enough);

    assert!(matches!(
        driver.resize(60, 0),
        Err(DriverError::InvalidSize { cols: 60, rows: 0 })
    ));

    for (cols, rows) in [(59, 14), (60, 13), (40, 10)] {
        driver.resize(cols, rows).unwrap();
        assert_eq!(driver.room(), Room::Short, "{cols}x{rows}");
        driver.assert_layout_invariants(&look);
        driver.assert_contains(&format!("CUSTOM_SHORT need 60x14 got {cols}x{rows}"));
    }

    assert!(driver.app().short_seen >= 1);
    assert!(driver.app().room_events.contains(&Room::Short));

    // Recover back to 60x14 and 120x40.
    driver.resize(60, 14).unwrap();
    assert_eq!(driver.room(), Room::Enough);
    driver.assert_contains("primary pane body content");
    driver.assert_contains("COLLAPSED_SIDE_INSTEAD");

    driver.resize(120, 40).unwrap();
    assert_eq!(driver.room(), Room::Enough);
    driver.assert_contains("sidebar details panel");
    assert_eq!(driver.app().room_events.last().copied(), Some(Room::Enough));
}

#[test]
fn tui_unicode_ascii_and_dark_light_themes_preserve_invariants() {
    struct RichApp;
    impl App for RichApp {
        type Event = ();

        fn update(&mut self, _event: TuiEvent<Self::Event>) -> Action {
            Action::keep()
        }

        fn view(&self, _look: &Look) -> Screen {
            Screen::new(
                Region::new(
                    Doc::new()
                        .with(Prose::new("diseño — café — summary"))
                        .with(surco_core::Code::whole(
                            "src/lib.rs",
                            None,
                            "pub fn ok() {}\n",
                        ))
                        .with(Meter::new("10 tokens")),
                )
                .titled(["título — 1"]),
            )
            .trail(["surco", "ñ"])
            .attention(Attention::key("atención", "enter", "abrir"))
            .noted(Noted::new(Mark::Done, "guardado — ok"))
            .legend(Legend::new().arrows("mover").key("q", "salir"))
        }
    }

    for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
        for (ground, theme) in [
            (Ground::Dark, Theme::dark()),
            (Ground::Light, Theme::light()),
        ] {
            let look = truecolor_look(ground, glyphs);
            let config = RunConfig::new(look).with_theme(theme);
            let driver = TestDriver::tui_with(RichApp, 80, 24, config).unwrap();
            driver.assert_layout_invariants(&look);
            if glyphs == Glyphs::Ascii {
                driver.assert_ascii();
                driver.assert_contains("diseno -- cafe -- summary");
                driver.assert_contains("guardado -- ok");
                driver.assert_not_contains("atencion");
            } else {
                driver.assert_contains("diseño — café — summary");
                driver.assert_contains("guardado — ok");
            }
            // Verify 24-bit foreground RGB on title and background RGB on Code fill.
            let title_col = driver
                .screen()
                .row(2)
                .expect("title row")
                .find("t")
                .expect("title char") as u16;
            let title_cell = driver.vt().cell(2, title_col).expect("title cell");
            assert_eq!(
                Some(title_cell.fgcolor()),
                token_rgb(ground, Tone::Strong),
                "{ground:?}/{glyphs:?}"
            );
            let code_row = driver
                .screen()
                .rows
                .iter()
                .position(|r| r.contains("pub fn ok"))
                .expect("code row") as u16;
            let code_col = driver
                .screen()
                .row(code_row)
                .expect("code row str")
                .find("pub")
                .expect("code col") as u16;
            let code_cell = driver.vt().cell(code_row, code_col).expect("code cell");
            let expected_wash = token_style(
                Layer::Truecolor(ground),
                Tone::Plain,
                None,
                Some(surco_tokens::Fill::Code),
            )
            .bg
            .map(|c| match c {
                surco_tokens::Color::Rgb(r, g, b) => vt100::Color::Rgb(r, g, b),
                _ => panic!("expected RGB bg"),
            })
            .expect("expected bg");
            assert_eq!(code_cell.bgcolor(), expected_wash, "{ground:?}/{glyphs:?}");
        }
    }
}

#[test]
fn tui_input_paste_cursor_overlay_tick_app_event_and_exits() {
    #[derive(Debug, Clone)]
    enum CustomEvent {
        Note(String),
        Done,
    }

    struct InteractiveApp {
        main_field: TypedLine,
        side_field: TypedLine,
        overlay_field: TypedLine,
        focus: u8,
        show_overlay: bool,
        typing_enabled: bool,
        ticks: usize,
        notes: Vec<String>,
        laid_updates: usize,
    }

    impl App for InteractiveApp {
        type Event = CustomEvent;

        fn update(&mut self, event: TuiEvent<Self::Event>) -> Action {
            match event {
                TuiEvent::Tick => {
                    self.ticks += 1;
                    Action::keep()
                }
                TuiEvent::Laid(_) => {
                    self.laid_updates += 1;
                    Action::keep()
                }
                TuiEvent::App(CustomEvent::Note(n)) => {
                    self.notes.push(n);
                    Action::keep()
                }
                TuiEvent::App(CustomEvent::Done) => Action::leave(),
                TuiEvent::Stroke(Stroke::Interrupt) => Action::interrupt(),
                TuiEvent::Stroke(Stroke::Insert('q')) if !self.typing_enabled => Action::leave(),
                TuiEvent::Stroke(Stroke::Tab) => {
                    self.focus = (self.focus + 1) % 3;
                    Action::keep()
                }
                TuiEvent::Stroke(Stroke::BackTab) => {
                    self.focus = if self.focus == 0 { 2 } else { self.focus - 1 };
                    Action::keep()
                }
                TuiEvent::Stroke(stroke) if self.typing_enabled => {
                    let target = if self.show_overlay {
                        &mut self.overlay_field
                    } else if self.focus == 1 {
                        &mut self.side_field
                    } else {
                        &mut self.main_field
                    };
                    let _ = target.apply(stroke);
                    Action::keep()
                }
                _ => Action::keep(),
            }
        }

        fn view(&self, _look: &Look) -> Screen {
            let main_doc = Doc::new()
                .with(Prose::new(format!("ticks={}", self.ticks)))
                .with(TypedAnswer::new(
                    Line::new().plain("main input"),
                    TypedRow::from_line("> ", &self.main_field),
                ));
            let side_doc = if self.focus == 1 {
                Doc::new().with(TypedAnswer::new(
                    Line::new().plain("side input"),
                    TypedRow::from_line("> ", &self.side_field),
                ))
            } else {
                Doc::new().with(Prose::new("side idle"))
            };
            let mut screen = Screen::new(Region::new(main_doc).titled(["main"]))
                .trail(["surco", "interactive"])
                .side(Side::right(Region::new(side_doc).titled(["side"])).focused(self.focus == 1))
                .typed(self.typing_enabled)
                .title(format!("surco ticks={}", self.ticks));
            if let Some(last) = self.notes.last() {
                screen = screen.noted(Noted::new(Mark::Done, last));
            }
            if self.show_overlay {
                screen = screen.overlay(Overlay::new(
                    "modal",
                    Doc::new().with(TypedAnswer::new(
                        Line::new().plain("overlay input"),
                        TypedRow::from_line("> ", &self.overlay_field),
                    )),
                ));
            }
            screen
        }

        fn typing(&self) -> bool {
            self.typing_enabled
        }
    }

    let app = InteractiveApp {
        main_field: TypedLine::default(),
        side_field: TypedLine::default(),
        overlay_field: TypedLine::default(),
        focus: 0,
        show_overlay: false,
        typing_enabled: true,
        ticks: 0,
        notes: Vec::new(),
        laid_updates: 0,
    };
    let mut driver = TestDriver::tui(app, 120, 30).unwrap();
    assert_eq!(driver.window_title().as_deref(), Some("surco ticks=0"));
    driver.settle(4).unwrap();
    assert!(driver.app().laid_updates >= 1);

    // Unchanged render emits zero bytes.
    driver.render().unwrap();
    assert!(driver.last_delta().is_empty());

    // Main cursor movement & editing.
    driver.type_text("abc").unwrap();
    let c_end = driver.cursor().expect("main cursor at end");
    driver.press(Stroke::Left).unwrap();
    let c_left = driver.cursor().expect("main cursor after Left");
    assert_eq!(c_left.0, c_end.0);
    assert_eq!(c_left.1 + 1, c_end.1);
    driver.press(Stroke::Backspace).unwrap();
    driver.assert_contains("| ac");
    assert!(!driver.screen().cursor_hidden);

    // Multi-line paste folds into single line when typing() == true.
    driver.paste("one\r\ntwo\nthree").unwrap();
    driver.assert_contains("one two three");

    // KeyEventKind::Release and Ctrl-Z are filtered; AltGr (CONTROL | ALT) types '@'; Shift-Tab -> BackTab.
    driver
        .send_event(Event::Key(KeyEvent {
            code: KeyCode::Char('X'),
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: crossterm::event::KeyEventState::NONE,
        }))
        .unwrap();
    driver.assert_not_contains("X");

    driver
        .send_event(Event::Key(KeyEvent::new(
            KeyCode::Char('z'),
            KeyModifiers::CONTROL,
        )))
        .unwrap();
    driver
        .send_event(Event::Key(KeyEvent::new(
            KeyCode::Char('@'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        )))
        .unwrap();
    driver.assert_contains("@");

    // Tab moves focus to side (x >= 80).
    driver.press(Stroke::Tab).unwrap();
    driver.type_text("side").unwrap();
    let side_cursor = driver.cursor().expect("side cursor");
    assert!(
        side_cursor.1 >= 80,
        "expected side cursor >= 80: {side_cursor:?}"
    );

    // Shift-Tab moves back to main.
    driver
        .send_event(Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT)))
        .unwrap();
    assert_eq!(driver.app().focus, 0);

    // Overlay takes cursor priority over side and main.
    driver.app_mut().show_overlay = true;
    driver.render().unwrap();
    driver.type_text("ov").unwrap();
    let ov_cursor = driver.cursor().expect("overlay cursor");
    assert!(
        ov_cursor.1 < 80,
        "expected centered overlay cursor: {ov_cursor:?}"
    );

    // When typing() == false, paste is ignored.
    driver.app_mut().typing_enabled = false;
    driver.paste("SHOULD_NOT_APPEAR").unwrap();
    driver.assert_not_contains("SHOULD_NOT_APPEAR");

    // Tick and custom App::Event update view & window title.
    driver.tick().unwrap();
    driver.assert_contains("ticks=1");
    assert_eq!(driver.window_title().as_deref(), Some("surco ticks=1"));

    driver
        .send_app_event(CustomEvent::Note("event_delivered".to_string()))
        .unwrap();
    driver.assert_contains("event_delivered");

    // Ctrl-C produces Exit::Interrupted.
    let exit = driver.press(Stroke::Interrupt).unwrap();
    assert_eq!(exit, Some(Exit::Interrupted));
    assert_eq!(driver.last_exit(), Some(Exit::Interrupted));

    // App::Event exit produces Exit::Left.
    let mut leave_driver = TestDriver::tui(
        InteractiveApp {
            main_field: TypedLine::default(),
            side_field: TypedLine::default(),
            overlay_field: TypedLine::default(),
            focus: 0,
            show_overlay: false,
            typing_enabled: false,
            ticks: 0,
            notes: Vec::new(),
            laid_updates: 0,
        },
        80,
        24,
    )
    .unwrap();
    assert_eq!(
        leave_driver.send_app_event(CustomEvent::Done).unwrap(),
        Some(Exit::Left)
    );
}

#[test]
fn tui_draw_screen_covers_fixtures_across_sizes_and_modes() {
    for (name, screen) in fixtures::screen_cases() {
        for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
            for (cols, rows) in [(60_u16, 14_u16), (80, 24), (100, 30), (120, 40)] {
                let look = Look {
                    glyphs,
                    paint: Paint::Plain,
                    width: Width::exact(usize::from(cols.saturating_sub(2))),
                    motion: Motion::Still,
                };
                let (vt_screen, laid, bytes) =
                    TestDriver::draw_screen(&screen, cols, rows, &look, None).unwrap();
                assert!(!bytes.is_empty(), "{name} {cols}x{rows}");
                if glyphs == Glyphs::Ascii {
                    assert!(
                        vt_screen.is_ascii(),
                        "non-ASCII in {name} at {cols}x{rows}:\n{}",
                        vt_screen.contents
                    );
                }
                if cols >= 102 {
                    assert!(laid.side.is_some(), "{name} missing side at {cols}x{rows}");
                } else {
                    assert!(laid.side.is_none(), "{name} kept side at {cols}x{rows}");
                }
                assert!(vt_screen.holds("acme"), "{name} {cols}x{rows}");
            }
        }
    }
}
