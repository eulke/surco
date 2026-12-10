//! Headless terminal and prompt test drivers built over [`surco_core::Turns`],
//! [`surco_tui::FrameDiffer`], and `vt100`.

use std::num::NonZeroU16;
use std::time::{Duration, Instant};

use surco_core::components::screen::BESIDE_FROM;
use surco_core::{
    App, Ask, Cells, Closing, Glyphs, Input, Leaving, Letters, Mailbox, Motion, Performs, Posture,
    ScreenLaid, Stroke, Tick, Timestamp, Turns, View, Width,
};
use surco_tokens::Theme;
use surco_tty::Paint;
use surco_tui::FrameDiffer;

/// Headless full-screen terminal driver executing the exact same turn loop and
/// Ratatui buffer diff as [`surco_tui::run`], capturing virtual terminal output
/// via `vt100` and recording per-frame latencies.
pub struct TerminalDriver<A: App, P: Performs<A>> {
    turns: Turns<A, P>,
    differ: FrameDiffer,
    parser: vt100::Parser,
    cols: u16,
    rows: u16,
    glyphs: Glyphs,
    motion: Motion,
    last_laid: Option<ScreenLaid>,
    asks: Vec<Ask>,
    frame_times: Vec<Duration>,
    last_bytes: Vec<u8>,
}

impl<A: App, P: Performs<A>> TerminalDriver<A, P> {
    /// Starts a headless terminal session at `(cols, rows)`, delivering
    /// `Input::Posture(Posture::Terminal)` and the initial `Input::Pulse` and
    /// drawing the first frame before any user input.
    #[must_use]
    pub fn start(app: A, performer: P, cols: u16, rows: u16, glyphs: Glyphs, paint: Paint) -> Self {
        let theme = Theme::for_ground(paint.ground());
        let mut turns = Turns::new(app, performer, Mailbox::default());
        let asks = turns.start(
            Posture::Terminal,
            Tick {
                elapsed: Duration::ZERO,
                now: Timestamp::from_millis(0),
            },
        );
        let safe_cols = NonZeroU16::new(cols.max(1)).unwrap_or(NonZeroU16::MIN);
        let safe_rows = NonZeroU16::new(rows.max(1)).unwrap_or(NonZeroU16::MIN);
        let mut driver = Self {
            turns,
            differ: FrameDiffer::new(paint, theme),
            parser: vt100::Parser::new(safe_rows, safe_cols, 0),
            cols: cols.max(1),
            rows: rows.max(1),
            glyphs,
            motion: Motion::Still,
            last_laid: None,
            asks,
            frame_times: Vec::new(),
            last_bytes: Vec::new(),
        };
        driver.draw();
        driver
    }

    /// Sends one [`Stroke`] key event and draws a frame if handled.
    pub fn key(&mut self, stroke: Stroke) {
        self.send(Input::Key(stroke));
    }

    /// Sends any [`Input`] and draws if handled, recording key-to-frame latency.
    pub fn send(&mut self, input: Input<A::News>) {
        let t0 = Instant::now();
        let out = self.turns.turn(input);
        self.asks.extend(out.asks);
        let mail = self.turns.drain_news();
        self.asks.extend(mail);
        if out.handled && self.turns.leaving().is_none() {
            self.draw();
        }
        self.frame_times.push(t0.elapsed());
    }

    /// Resizes the virtual terminal and redraws cleanly.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.cols = cols.max(1);
        self.rows = rows.max(1);
        let safe_cols = NonZeroU16::new(self.cols).unwrap_or(NonZeroU16::MIN);
        let safe_rows = NonZeroU16::new(self.rows).unwrap_or(NonZeroU16::MIN);
        self.parser.screen_mut().set_size(safe_rows, safe_cols);
        self.differ.reset();
        self.draw();
    }

    /// Delivers an external [`Closing`] event.
    pub fn close(&mut self, reason: Closing) {
        let asks = self.turns.close(reason);
        self.asks.extend(asks);
    }

    /// Current visible screen text as rendered by the `vt100` terminal emulator.
    #[must_use]
    pub fn screen_text(&self) -> String {
        self.parser.screen().contents()
    }

    /// Raw ANSI bytes emitted by the most recent frame diff.
    #[must_use]
    pub fn last_bytes(&self) -> &[u8] {
        &self.last_bytes
    }

    /// All host [`Ask`]s accumulated during the session.
    #[must_use]
    pub fn asks(&self) -> &[Ask] {
        &self.asks
    }

    /// Recorded per-event key-to-frame durations.
    #[must_use]
    pub fn frame_times(&self) -> &[Duration] {
        &self.frame_times
    }

    /// Returns `Some(Leaving)` if the application asked to exit.
    #[must_use]
    pub const fn leaving(&self) -> Option<Leaving> {
        self.turns.leaving()
    }

    /// Returns a reference to the inner application state.
    #[must_use]
    pub fn app(&self) -> &A {
        self.turns.app()
    }

    fn draw(&mut self) {
        let view = View {
            glyphs: self.glyphs,
            motion: self.motion,
            posture: Posture::Terminal,
            beside: usize::from(self.cols) >= BESIDE_FROM,
        };
        let screen = self.turns.view(&view);
        let cells = Cells {
            glyphs: self.glyphs,
            width: Width::of(Some(usize::from(self.cols)), None),
            motion: self.motion,
            letters: match self.glyphs {
                Glyphs::Ascii => Letters::Ascii,
                Glyphs::Unicode => Letters::AsWritten,
            },
        };
        let sc = screen.cells(&cells, usize::from(self.rows));
        let cursor = sc.caret.map(|(r, c)| (c as u16, r as u16));
        let bytes = self.differ.diff(&sc.lines, self.cols, self.rows, cursor);
        if !bytes.is_empty() {
            self.parser.process(&bytes);
        }
        self.last_bytes = bytes;
        if self.last_laid != Some(sc.laid) {
            self.last_laid = Some(sc.laid);
            let out = self.turns.turn(Input::Laid(sc.laid));
            self.asks.extend(out.asks);
        }
    }
}
