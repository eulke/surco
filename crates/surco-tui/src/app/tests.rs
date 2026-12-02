use std::num::NonZeroU16;

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use surco_cli::paint::{BELL, SYNC_BEGIN, SYNC_END, title_saved};
use surco_core::components::{Prose, Region, Screen};
use surco_core::{Doc, Glyphs, Look, Paint, Stroke, Width};

use super::{
    Action, App, Exit, HeadlessApp, Outcome, Room, RunConfig, Synchronized, TerminalFailure,
    TuiEvent, draw_screen_ansi,
};

struct CounterApp {
    count: usize,
    typing: bool,
    events: Vec<String>,
    title: Option<String>,
    ticks: usize,
    last_resize: Option<(u16, u16)>,
}

impl CounterApp {
    fn new() -> Self {
        Self {
            count: 0,
            typing: false,
            events: Vec::new(),
            title: Some("surco — test".to_string()),
            ticks: 0,
            last_resize: None,
        }
    }
}

impl App for CounterApp {
    type Event = &'static str;

    fn update(&mut self, event: TuiEvent<Self::Event>) -> Action {
        match event {
            TuiEvent::Stroke(Stroke::Insert('q')) => Action::leave(),
            TuiEvent::Stroke(Stroke::Insert('+')) => {
                self.count += 1;
                Action::keep().with_bell()
            }
            TuiEvent::Stroke(Stroke::Interrupt) => Action::interrupt(),
            TuiEvent::Room(room) => {
                self.events.push(format!("room:{room:?}"));
                Action::keep()
            }
            TuiEvent::Laid(_) => {
                self.events.push("laid".to_string());
                Action::keep()
            }
            TuiEvent::Tick => {
                self.ticks += 1;
                Action::keep()
            }
            TuiEvent::Resize { columns, rows } => {
                self.last_resize = Some((columns, rows));
                Action::keep()
            }
            TuiEvent::App(msg) => {
                self.events.push(format!("app:{msg}"));
                if msg == "quit" {
                    Action::leave()
                } else {
                    Action::keep()
                }
            }
            TuiEvent::Stroke(_) => Action::keep(),
        }
    }

    fn view(&self, _look: &Look) -> Screen {
        let mut screen = Screen::new(
            Region::new(Doc::new().with(Prose::new(format!("count={}", self.count))))
                .titled(["counter"]),
        )
        .trail(["surco", "app"]);
        if let Some(title) = &self.title {
            screen = screen.title(title.clone());
        }
        screen
    }

    fn typing(&self) -> bool {
        self.typing
    }
}

#[test]
fn unchanged_frame_emits_zero_bytes_and_changed_frame_uses_sync_markers() {
    let config = RunConfig::new(Look::plain()).with_bell(true);
    let mut driver = HeadlessApp::new(CounterApp::new(), 80, 24, config).expect("headless");
    assert_eq!(driver.render().expect("first draw"), None);
    let first = String::from_utf8(driver.take_output()).expect("utf-8");
    assert!(first.contains(SYNC_BEGIN));
    assert!(first.contains(SYNC_END));
    assert!(first.contains("count=0"));
    assert!(first.contains(&title_saved("surco -- test")));
    assert_eq!(driver.window_title().as_deref(), Some("surco -- test"));

    // Second render with identical state writes zero bytes.
    assert_eq!(driver.render().expect("second draw"), None);
    assert!(driver.take_output().is_empty());

    // Increment with bell emits new synchronized frame + BELL.
    assert_eq!(
        driver
            .send_event(Event::Key(KeyEvent::new(
                KeyCode::Char('+'),
                KeyModifiers::NONE
            )))
            .expect("key"),
        None
    );
    assert_eq!(driver.render().expect("third draw"), None);
    let third = String::from_utf8(driver.take_output()).expect("utf-8");
    assert!(third.contains(SYNC_BEGIN));
    assert!(third.ends_with(BELL));
    let mut parser = vt100::Parser::new(
        NonZeroU16::new(24).expect("non-zero"),
        NonZeroU16::new(80).expect("non-zero"),
        0,
    );
    parser.process(first.as_bytes());
    parser.process(third.as_bytes());
    assert!(parser.screen().contents().contains("count=1"));
}

#[test]
fn headless_handles_room_resize_tick_paste_and_exits() {
    let mut driver =
        HeadlessApp::new(CounterApp::new(), 80, 24, RunConfig::default()).expect("new");
    driver.render().expect("render");
    assert_eq!(driver.room(), Room::Enough);
    assert!(driver.laid().is_some());

    // Shrink below 60x14 -> Room::Short
    assert_eq!(driver.resize(59, 14).expect("resize"), None);
    assert_eq!(driver.app().last_resize, Some((59, 14)));
    driver.render().expect("render short");
    assert_eq!(driver.room(), Room::Short);
    let mut parser = vt100::Parser::new(
        NonZeroU16::new(14).expect("non-zero"),
        NonZeroU16::new(59).expect("non-zero"),
        0,
    );
    parser.process(&driver.take_output());
    assert!(parser.screen().contents().contains("59 by 14"));

    // Grow back -> Room::Enough
    driver
        .send_event(Event::Resize(100, 30))
        .expect("resize event");
    driver.render().expect("render wide");
    assert_eq!(driver.room(), Room::Enough);

    // Tick and custom app event
    assert_eq!(driver.tick(), None);
    assert_eq!(driver.app().ticks, 1);
    assert_eq!(driver.send_app_event("hello"), None);
    assert!(driver.app().events.contains(&"app:hello".to_string()));
    assert_eq!(driver.send_app_event("quit"), Some(Exit::Left));

    // Ctrl-C -> Interrupted
    assert_eq!(
        driver.send_stroke(Stroke::Interrupt),
        Some(Exit::Interrupted)
    );
    assert_eq!(driver.send_stroke(Stroke::Insert('q')), Some(Exit::Left));

    // Outcome::Continue vs Leave
    assert_eq!(Action::keep().outcome, Outcome::Continue);
}

#[test]
fn synchronized_empty_write_emits_zero_bytes_and_terminal_failure_formats() {
    let sync = Synchronized::default();
    let mut out = Vec::new();
    sync.written(&mut out).expect("empty");
    assert!(out.is_empty());

    let unheld = TerminalFailure::Unheld(std::io::Error::other("no tty"));
    assert!(unheld.to_string().contains("would not be held"));
    assert!(std::error::Error::source(&unheld).is_some());

    let lost = TerminalFailure::Lost(std::io::Error::other("broken"));
    assert!(lost.to_string().contains("failed while"));
    assert!(std::error::Error::source(&lost).is_some());
}

#[test]
fn draw_screen_ansi_renders_unicode_truecolor_into_vt100() {
    let screen =
        Screen::new(Region::new(Doc::new().with(Prose::new("diseño — verified"))).titled(["main"]))
            .trail(["surco", "demo"]);
    let look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Color {
            layer: surco_core::Layer::Truecolor(surco_core::Ground::Dark),
            links: false,
        },
        width: Width::exact(98),
        motion: surco_core::Motion::Still,
    };
    let (bytes, laid, buf) = draw_screen_ansi(&screen, 100, 30, &look, None).expect("draw");
    assert_eq!(buf.area.width, 100);
    assert_eq!(buf.area.height, 30);
    assert_eq!(laid.main.top, 0);
    let mut parser = vt100::Parser::new(
        NonZeroU16::new(30).expect("non-zero"),
        NonZeroU16::new(100).expect("non-zero"),
        0,
    );
    parser.process(&bytes);
    let contents = parser.screen().contents();
    assert!(contents.contains("diseño — verified"), "{contents}");
}

#[cfg(feature = "async")]
#[test]
fn run_async_returns_unheld_when_not_a_tty_and_handles_stream() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio rt");
    rt.block_on(async {
        let mut app = CounterApp::new();
        let (_tx, rx) = tokio::sync::mpsc::unbounded_channel();
        if !std::io::IsTerminal::is_terminal(&std::io::stdin())
            || !std::io::IsTerminal::is_terminal(&std::io::stdout())
        {
            let res = super::run_async(&mut app, RunConfig::default(), rx, async {}).await;
            assert!(matches!(res, Err(TerminalFailure::Unheld(_))));
        }
    });
}

#[test]
fn cursor_only_movement_and_visibility_changes_emit_sync_sequences_when_buffer_unchanged() {
    use surco_core::components::{TypedAnswer, TypedRow};
    use surco_core::doc::Block;
    use surco_core::{Line, TypedLine};

    struct CursorApp {
        line: TypedLine,
        show_cursor: bool,
    }

    impl CursorApp {
        fn typed_region(&self) -> Region {
            Region::new(Doc::new().with(Prose::new("header")).with(TypedAnswer::new(
                Line::new().plain("enter name"),
                TypedRow::from_line("> ", &self.line),
            )))
        }
    }

    impl App for CursorApp {
        type Event = ();

        fn update(&mut self, event: TuiEvent<Self::Event>) -> Action {
            if let TuiEvent::Stroke(stroke) = event {
                let _ = self.line.apply(stroke);
            }
            Action::keep()
        }

        fn view(&self, look: &Look) -> Screen {
            let typed = self.typed_region();
            let region = if self.show_cursor {
                typed
            } else {
                let lines = surco_cli::Terminal::on(*look).pane(&typed, 20).lines;
                Region::new(Doc::new().with(Block::Lines(lines)))
            };
            Screen::new(region)
        }
    }

    let config = RunConfig::new(Look::plain());
    let mut driver = HeadlessApp::new(
        CursorApp {
            line: TypedLine::holding("abc"),
            show_cursor: true,
        },
        80,
        24,
        config,
    )
    .expect("headless");

    let mut parser = vt100::Parser::new(
        NonZeroU16::new(24).expect("non-zero"),
        NonZeroU16::new(80).expect("non-zero"),
        0,
    );

    // Frame 1: initial render with cursor at end of "abc".
    assert_eq!(driver.render().expect("frame 1"), None);
    let buf1 = driver.buffer().clone();
    let pos1 = driver.cursor().expect("cursor 1");
    let frame1 = driver.take_output();
    assert!(!frame1.is_empty());
    parser.process(&frame1);
    assert_eq!(parser.screen().cursor_position(), (pos1.y, pos1.x));
    assert!(!parser.screen().hide_cursor());

    // Frame 2: Stroke::Left moves cursor left while buffer text stays identical.
    assert_eq!(driver.send_stroke(Stroke::Left), None);
    assert_eq!(driver.render().expect("frame 2"), None);
    let buf2 = driver.buffer().clone();
    let pos2 = driver.cursor().expect("cursor 2");
    assert_eq!(buf1, buf2, "buffer cells should be unchanged");
    assert_eq!(pos2.y, pos1.y);
    assert_eq!(pos2.x, pos1.x - 1);
    let frame2 = driver.take_output();
    assert!(!frame2.is_empty(), "cursor-only move must not be discarded");
    let frame2_str = String::from_utf8(frame2.clone()).expect("utf-8");
    assert!(frame2_str.contains(SYNC_BEGIN));
    assert!(frame2_str.contains(SYNC_END));
    parser.process(&frame2);
    assert_eq!(parser.screen().cursor_position(), (pos2.y, pos2.x));

    // Re-render identical (buffer, cursor) -> 0 bytes.
    assert_eq!(driver.render().expect("frame 2 repeat"), None);
    assert!(driver.take_output().is_empty());

    // Frame 3: Some(pos) -> None with identical buffer cells must emit hide-cursor sequence.
    driver.app_mut().show_cursor = false;
    assert_eq!(driver.render().expect("frame 3"), None);
    assert_eq!(buf2, *driver.buffer());
    assert_eq!(driver.cursor(), None);
    let frame3 = driver.take_output();
    assert!(
        !frame3.is_empty(),
        "cursor hide transition must not be discarded"
    );
    parser.process(&frame3);
    assert!(parser.screen().hide_cursor());

    // Re-render identical (buffer, None) -> 0 bytes.
    assert_eq!(driver.render().expect("frame 3 repeat"), None);
    assert!(driver.take_output().is_empty());

    // Frame 4: None -> Some(pos) with identical buffer cells must emit show+move sequence.
    driver.app_mut().show_cursor = true;
    assert_eq!(driver.render().expect("frame 4"), None);
    assert_eq!(buf2, *driver.buffer());
    assert_eq!(driver.cursor(), Some(pos2));
    let frame4 = driver.take_output();
    assert!(
        !frame4.is_empty(),
        "cursor show transition must not be discarded"
    );
    parser.process(&frame4);
    assert!(!parser.screen().hide_cursor());
    assert_eq!(parser.screen().cursor_position(), (pos2.y, pos2.x));
}
