//! Elm/GPUI-style full-screen application loop, synchronous and optional async
//! runners, synchronized terminal output, and headless driver helpers.

#[cfg(feature = "async")]
use std::future::Future;
use std::io::{self, Write, stdout};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crossterm::event::Event;
#[cfg(all(feature = "async", not(unix)))]
use futures_core::Stream;
use ratatui::backend::{Backend, CrosstermBackend};
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::{TerminalOptions, Viewport};
use surco_cli::paint::{BELL, SYNC_BEGIN, SYNC_END};
use surco_cli::{ColorWhen, Terminal, TerminalEnv};
use surco_core::components::{Screen, ScreenLaid};
use surco_core::{Doc, Look, Stroke, Theme, Width};

use crate::drawn::{default_room_needed, drawn_with_cursor};
use crate::full_screen::{FullScreen, WindowTitle};
use crate::keys;
use crate::layout;

const POLL_SLICE: Duration = Duration::from_millis(100);

/// Whether the terminal currently meets the minimum layout dimensions
/// (`60 x 14`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Room {
    #[default]
    Enough,
    Short,
}

/// How an application session terminated cleanly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit<E> {
    /// Closed voluntarily by user or application action.
    Left,
    /// Interrupted via `Ctrl-C` / [`Outcome::Interrupt`].
    Interrupted,
    /// External shutdown signal or stop hook triggered with payload `E`.
    AskedToEnd(E),
}

/// Terminal failure distinct from clean [`Exit`] outcomes.
#[derive(Debug)]
pub enum TerminalFailure {
    /// Failed before acquiring or sizing the alternate screen; caller can fall
    /// back to plain CLI output.
    Unheld(io::Error),
    /// Failed during an active full-screen session; terminal restoration was
    /// attempted before returning.
    Lost(io::Error),
}

impl std::fmt::Display for TerminalFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unheld(error) => write!(f, "the terminal would not be held: {error}"),
            Self::Lost(error) => write!(
                f,
                "the terminal failed while the application was open: {error}"
            ),
        }
    }
}

impl std::error::Error for TerminalFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unheld(error) | Self::Lost(error) => Some(error),
        }
    }
}

/// Events delivered to [`App::update`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TuiEvent<E> {
    /// Keyboard or bracketed-paste stroke.
    Stroke(Stroke),
    /// Terminal crossed the minimum layout threshold (`60 x 14`).
    Room(Room),
    /// Viewport scroll metrics changed after rendering.
    Laid(ScreenLaid),
    /// Periodic timer tick requested by [`App::tick_every`].
    Tick,
    /// Host terminal resized to `(columns, rows)`.
    Resize { columns: u16, rows: u16 },
    /// Application-defined background or channel event.
    App(E),
}

/// Control flow returned by [`App::update`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Outcome {
    #[default]
    Continue,
    Leave,
    Interrupt,
}

/// Result of [`App::update`]: control flow [`Outcome`] plus optional bell request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Action {
    pub outcome: Outcome,
    pub bell: bool,
}

impl Action {
    /// Continue running without ringing the terminal bell.
    #[must_use]
    pub const fn keep() -> Self {
        Self {
            outcome: Outcome::Continue,
            bell: false,
        }
    }

    /// Leave the application cleanly (`Exit::Left` or `Exit::Interrupted` on Ctrl-C).
    #[must_use]
    pub const fn leave() -> Self {
        Self {
            outcome: Outcome::Leave,
            bell: false,
        }
    }

    /// End the application with `Exit::Interrupted`.
    #[must_use]
    pub const fn interrupt() -> Self {
        Self {
            outcome: Outcome::Interrupt,
            bell: false,
        }
    }

    /// Ring the terminal bell after the next rendered frame (when enabled in [`RunConfig`]).
    #[must_use]
    pub const fn with_bell(mut self) -> Self {
        self.bell = true;
        self
    }
}

/// Elm/GPUI-style full-screen application model.
pub trait App {
    /// Custom event payload forwarded via [`TuiEvent::App`].
    type Event;

    /// Handles a single event and returns the next control [`Action`].
    fn update(&mut self, event: TuiEvent<Self::Event>) -> Action;

    /// Produces a [`Screen`] snapshot for the supplied [`Look`] (whose `width`
    /// reflects the inner terminal column count).
    fn view(&self, look: &Look) -> Screen;

    /// Whether a text field is currently focused so bracketed pastes emit
    /// strokes rather than being ignored.
    fn typing(&self) -> bool {
        false
    }

    /// Optional periodic interval on which [`TuiEvent::Tick`] is delivered.
    fn tick_every(&self) -> Option<Duration> {
        None
    }

    /// Fallback document shown when the terminal is smaller than `60 x 14`.
    fn room_needed(&self, least: (usize, usize), has: (usize, usize)) -> Doc {
        default_room_needed(least, has)
    }
}

/// Configuration for running an [`App`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunConfig {
    pub look: Look,
    pub theme: Option<Theme>,
    pub bell: bool,
}

impl Default for RunConfig {
    fn default() -> Self {
        Self::new(Look::default())
    }
}

impl RunConfig {
    /// Creates a configuration using `look`, default theme, and bell disabled.
    #[must_use]
    pub const fn new(look: Look) -> Self {
        Self {
            look,
            theme: None,
            bell: false,
        }
    }

    /// Derives [`Look`] from a detected [`TerminalEnv`] and color policy choice.
    #[must_use]
    pub fn from_env(env: &TerminalEnv, when: ColorWhen) -> Self {
        Self::new(env.look(true, None, when))
    }

    /// Overrides the 24-bit [`Theme`] used when painting cells.
    #[must_use]
    pub const fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = Some(theme);
        self
    }

    /// Enables or disables ringing the terminal bell on [`Action::with_bell`].
    #[must_use]
    pub const fn with_bell(mut self, bell: bool) -> Self {
        self.bell = bell;
        self
    }
}

/// Full-screen application runner holding [`RunConfig`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Application {
    config: RunConfig,
}

impl Application {
    /// Creates an [`Application`] runner from `config`.
    #[must_use]
    pub const fn new(config: RunConfig) -> Self {
        Self { config }
    }

    /// Returns the active [`RunConfig`].
    #[must_use]
    pub const fn config(&self) -> &RunConfig {
        &self.config
    }

    /// Holds the terminal and runs `app` synchronously until it exits.
    pub fn run<A: App>(&self, app: &mut A) -> Result<Exit<()>, TerminalFailure> {
        run(app, self.config)
    }

    /// Holds the terminal and runs `app` synchronously until it exits or
    /// `should_stop` returns `Some(E)`.
    pub fn run_with_stop<A, E, F>(
        &self,
        app: &mut A,
        should_stop: F,
    ) -> Result<Exit<E>, TerminalFailure>
    where
        A: App,
        F: FnMut() -> Option<E>,
    {
        run_with_stop(app, self.config, should_stop)
    }

    /// Holds the terminal and runs `app` asynchronously over terminal events,
    /// an external `events_rx` channel, optional `tick_every`, and `asked_to_end`.
    #[cfg(feature = "async")]
    pub async fn run_async<A, E>(
        &self,
        app: &mut A,
        events_rx: tokio::sync::mpsc::UnboundedReceiver<A::Event>,
        asked_to_end: impl Future<Output = E>,
    ) -> Result<Exit<E>, TerminalFailure>
    where
        A: App,
    {
        run_async(app, self.config, events_rx, asked_to_end).await
    }
}

/// Holds the terminal and runs `app` synchronously until it leaves or is
/// interrupted.
pub fn run<A: App>(app: &mut A, config: RunConfig) -> Result<Exit<()>, TerminalFailure> {
    run_with_stop(app, config, || None)
}

/// Holds the terminal and runs `app` synchronously until it leaves, is
/// interrupted, or `should_stop` returns `Some(E)`.
pub fn run_with_stop<A, E, F>(
    app: &mut A,
    config: RunConfig,
    should_stop: F,
) -> Result<Exit<E>, TerminalFailure>
where
    A: App,
    F: FnMut() -> Option<E>,
{
    let full_screen = FullScreen::held().map_err(TerminalFailure::Unheld)?;
    let drawing = Synchronized::default();
    let terminal = ratatui::Terminal::new(CrosstermBackend::new(drawing.clone()))
        .map_err(TerminalFailure::Unheld)?;
    held_sync((full_screen, terminal, drawing), config, app, should_stop)
        .map_err(TerminalFailure::Lost)
}

fn held_sync<A, E, F>(
    (mut full_screen, mut terminal, drawing): (FullScreen, Drawing, Synchronized),
    config: RunConfig,
    app: &mut A,
    mut should_stop: F,
) -> io::Result<Exit<E>>
where
    A: App,
    F: FnMut() -> Option<E>,
{
    let mut running = Running::new(config, drawing, full_screen.window_title());
    let mut events = crate::full_screen::TerminalEvents::new()?;
    let mut next_tick = app
        .tick_every()
        .map(|period| (period, Instant::now() + period));

    loop {
        if let Some(exit) = running.draw(&mut terminal, app, &mut stdout())? {
            return Ok(exit);
        }
        if let Some(ended) = should_stop() {
            return Ok(Exit::AskedToEnd(ended));
        }

        let timeout = match next_tick {
            Some((_, deadline)) => deadline
                .saturating_duration_since(Instant::now())
                .min(POLL_SLICE),
            None => POLL_SLICE,
        };

        if let Some(first) = events.poll_next(timeout)? {
            if let Some(exit) = running.handle_terminal_event(
                app,
                first,
                Some((&mut full_screen, &mut terminal)),
            )? {
                return Ok(exit);
            }
            while let Some(queued) = events.try_next()? {
                if let Some(exit) = running.handle_terminal_event(
                    app,
                    queued,
                    Some((&mut full_screen, &mut terminal)),
                )? {
                    return Ok(exit);
                }
            }
        }

        if let Some((period, deadline)) = &mut next_tick {
            let now = Instant::now();
            if now >= *deadline {
                // Skip missed ticks rather than bursting queued ticks after a pause.
                *deadline = now + *period;
                if let Some(exit) = running.dispatch_event(app, TuiEvent::Tick, false) {
                    return Ok(exit);
                }
            }
        } else if let Some(period) = app.tick_every() {
            next_tick = Some((period, Instant::now() + period));
        }
    }
}

/// Holds the terminal and runs `app` asynchronously until it leaves, is
/// interrupted, `events_rx` yields an exit, or `asked_to_end` resolves.
#[cfg(feature = "async")]
pub async fn run_async<A, E>(
    app: &mut A,
    config: RunConfig,
    events_rx: tokio::sync::mpsc::UnboundedReceiver<A::Event>,
    asked_to_end: impl Future<Output = E>,
) -> Result<Exit<E>, TerminalFailure>
where
    A: App,
{
    let full_screen = FullScreen::held().map_err(TerminalFailure::Unheld)?;
    let drawing = Synchronized::default();
    let terminal = ratatui::Terminal::new(CrosstermBackend::new(drawing.clone()))
        .map_err(TerminalFailure::Unheld)?;
    held_async(
        (full_screen, terminal, drawing),
        config,
        app,
        events_rx,
        asked_to_end,
    )
    .await
    .map_err(TerminalFailure::Lost)
}

#[cfg(all(feature = "async", unix))]
async fn held_async<A, E>(
    (mut full_screen, mut terminal, drawing): (FullScreen, Drawing, Synchronized),
    config: RunConfig,
    app: &mut A,
    mut events_rx: tokio::sync::mpsc::UnboundedReceiver<A::Event>,
    asked_to_end: impl Future<Output = E>,
) -> io::Result<Exit<E>>
where
    A: App,
{
    use std::sync::atomic::{AtomicBool, Ordering};

    struct ReaderGuard {
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for ReaderGuard {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    let mut events = crate::full_screen::TerminalEvents::new()?;
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop);
    let (term_tx, mut term_rx) = tokio::sync::mpsc::unbounded_channel();
    let handle = std::thread::Builder::new()
        .name("surco-tui-events".to_string())
        .spawn(move || {
            const READER_SLICE: Duration = Duration::from_millis(25);
            while !thread_stop.load(Ordering::Acquire) {
                match events.poll_next(READER_SLICE) {
                    Ok(Some(first)) => {
                        if term_tx.send(Ok(first)).is_err() {
                            break;
                        }
                        loop {
                            match events.try_next() {
                                Ok(Some(ev)) => {
                                    if term_tx.send(Ok(ev)).is_err() {
                                        return;
                                    }
                                }
                                Ok(None) => break,
                                Err(err) => {
                                    let _ = term_tx.send(Err(err));
                                    return;
                                }
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(err) => {
                        let _ = term_tx.send(Err(err));
                        break;
                    }
                }
            }
        })?;
    let _reader_guard = ReaderGuard {
        stop,
        handle: Some(handle),
    };

    let mut running = Running::new(config, drawing, full_screen.window_title());
    let mut cadence = app.tick_every().map(|period| {
        let mut interval = tokio::time::interval(period);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        interval
    });
    let mut app_channel_open = true;
    tokio::pin!(asked_to_end);

    loop {
        if let Some(exit) = running.draw(&mut terminal, app, &mut stdout())? {
            return Ok(exit);
        }

        enum Arrived<Ev> {
            Terminal(Event),
            App(Ev),
            Tick,
        }

        let arrived = tokio::select! {
            ended = &mut asked_to_end => return Ok(Exit::AskedToEnd(ended)),
            event = term_rx.recv() => match event {
                Some(Ok(event)) => Arrived::Terminal(event),
                Some(Err(error)) => return Err(error),
                None => return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "terminal event stream closed",
                )),
            },
            maybe_ev = events_rx.recv(), if app_channel_open => match maybe_ev {
                Some(ev) => Arrived::App(ev),
                None => {
                    app_channel_open = false;
                    continue;
                }
            },
            _ = async {
                match cadence.as_mut() {
                    Some(interval) => interval.tick().await,
                    None => std::future::pending().await,
                }
            } => Arrived::Tick,
        };

        match arrived {
            Arrived::Terminal(event) => {
                if let Some(exit) = running.handle_terminal_event(
                    app,
                    event,
                    Some((&mut full_screen, &mut terminal)),
                )? {
                    return Ok(exit);
                }
                while let Ok(next) = term_rx.try_recv() {
                    match next {
                        Ok(ev) => {
                            if let Some(exit) = running.handle_terminal_event(
                                app,
                                ev,
                                Some((&mut full_screen, &mut terminal)),
                            )? {
                                return Ok(exit);
                            }
                        }
                        Err(err) => return Err(err),
                    }
                }
            }
            Arrived::App(ev) => {
                if let Some(exit) = running.dispatch_event(app, TuiEvent::App(ev), false) {
                    return Ok(exit);
                }
            }
            Arrived::Tick => {
                if let Some(exit) = running.dispatch_event(app, TuiEvent::Tick, false) {
                    return Ok(exit);
                }
            }
        }

        while let Ok(ev) = events_rx.try_recv() {
            if let Some(exit) = running.dispatch_event(app, TuiEvent::App(ev), false) {
                return Ok(exit);
            }
        }
    }
}

#[cfg(all(feature = "async", not(unix)))]
async fn held_async<A, E>(
    (mut full_screen, mut terminal, drawing): (FullScreen, Drawing, Synchronized),
    config: RunConfig,
    app: &mut A,
    mut events_rx: tokio::sync::mpsc::UnboundedReceiver<A::Event>,
    asked_to_end: impl Future<Output = E>,
) -> io::Result<Exit<E>>
where
    A: App,
{
    let mut events = crossterm::event::EventStream::new();
    let mut running = Running::new(config, drawing, full_screen.window_title());
    let mut cadence = app.tick_every().map(|period| {
        let mut interval = tokio::time::interval(period);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        interval
    });
    let mut app_channel_open = true;
    tokio::pin!(asked_to_end);

    loop {
        if let Some(exit) = running.draw(&mut terminal, app, &mut stdout())? {
            return Ok(exit);
        }

        enum Arrived<Ev> {
            Terminal(Event),
            App(Ev),
            Tick,
        }

        let arrived = tokio::select! {
            ended = &mut asked_to_end => return Ok(Exit::AskedToEnd(ended)),
            event = std::future::poll_fn(|cx| std::pin::Pin::new(&mut events).poll_next(cx)) => match event {
                Some(Ok(event)) => Arrived::Terminal(event),
                Some(Err(error)) => return Err(error),
                None => return Ok(Exit::Left),
            },
            maybe_ev = events_rx.recv(), if app_channel_open => match maybe_ev {
                Some(ev) => Arrived::App(ev),
                None => {
                    app_channel_open = false;
                    continue;
                }
            },
            _ = async {
                match cadence.as_mut() {
                    Some(interval) => interval.tick().await,
                    None => std::future::pending().await,
                }
            } => Arrived::Tick,
        };

        match arrived {
            Arrived::Terminal(event) => {
                if let Some(exit) = running.handle_terminal_event(
                    app,
                    event,
                    Some((&mut full_screen, &mut terminal)),
                )? {
                    return Ok(exit);
                }
            }
            Arrived::App(ev) => {
                if let Some(exit) = running.dispatch_event(app, TuiEvent::App(ev), false) {
                    return Ok(exit);
                }
            }
            Arrived::Tick => {
                if let Some(exit) = running.dispatch_event(app, TuiEvent::Tick, false) {
                    return Ok(exit);
                }
            }
        }

        while let Ok(ev) = events_rx.try_recv() {
            if let Some(exit) = running.dispatch_event(app, TuiEvent::App(ev), false) {
                return Ok(exit);
            }
        }
    }
}

type Drawing = ratatui::Terminal<CrosstermBackend<Synchronized>>;

struct Running {
    config: RunConfig,
    drawing: Synchronized,
    room: Room,
    laid: Option<ScreenLaid>,
    on_screen: Option<(Buffer, Option<Position>)>,
    last_cursor: Option<Position>,
    title: WindowTitle,
    ringing: bool,
}

impl Running {
    fn new(config: RunConfig, drawing: Synchronized, title: WindowTitle) -> Self {
        Self {
            config,
            drawing,
            room: Room::Enough,
            laid: None,
            on_screen: None,
            last_cursor: None,
            title,
            ringing: false,
        }
    }

    fn dispatch_event<A: App, E>(
        &mut self,
        app: &mut A,
        event: TuiEvent<A::Event>,
        interrupted: bool,
    ) -> Option<Exit<E>> {
        let action = app.update(event);
        if action.bell && self.config.bell {
            self.ringing = true;
        }
        match action.outcome {
            Outcome::Continue => None,
            Outcome::Leave => Some(if interrupted {
                Exit::Interrupted
            } else {
                Exit::Left
            }),
            Outcome::Interrupt => Some(Exit::Interrupted),
        }
    }

    fn handle_terminal_event<A: App, E>(
        &mut self,
        app: &mut A,
        event: Event,
        held: Option<(&mut FullScreen, &mut Drawing)>,
    ) -> io::Result<Option<Exit<E>>> {
        let strokes = match event {
            Event::Key(key) if keys::suspends(key) => {
                if let Some((full_screen, terminal)) = held {
                    full_screen.suspend()?;
                    drawn_afresh(terminal)?;
                    self.on_screen = None;
                }
                return Ok(None);
            }
            Event::Key(key) => keys::stroke(key).into_iter().collect(),
            Event::Paste(text) => keys::pasted(&text, app.typing()),
            Event::Resize(columns, rows) => {
                return Ok(self.dispatch_event(app, TuiEvent::Resize { columns, rows }, false));
            }
            Event::FocusGained | Event::FocusLost | Event::Mouse(_) => Vec::new(),
        };

        for stroke in strokes {
            let interrupted = stroke == Stroke::Interrupt;
            if let Some(exit) = self.dispatch_event(app, TuiEvent::Stroke(stroke), interrupted) {
                return Ok(Some(exit));
            }
        }
        Ok(None)
    }

    fn draw<A: App, E>(
        &mut self,
        terminal: &mut Drawing,
        app: &mut A,
        out: &mut impl Write,
    ) -> io::Result<Option<Exit<E>>> {
        let look = self.config.look;
        let theme = self.config.theme.as_ref();
        let mut laid = ScreenLaid::default();
        let mut cursor = None;
        let mut title = None;
        let mut room = self.room;
        let completed = terminal.draw(|frame| {
            room = layout::room(frame.area());
            let columns = usize::from(layout::inner_columns(frame.area().width));
            let screen = app.view(&Look {
                width: Width::exact(columns),
                ..look
            });
            let (next_laid, next_cursor) =
                drawn_with_cursor(frame, &screen, &look, theme, &|least, has| {
                    app.room_needed(least, has)
                });
            laid = next_laid;
            cursor = next_cursor;
            title = Terminal::on(look).window_title(&screen);
        })?;
        self.last_cursor = cursor;
        let cells = completed.buffer.clone();
        let unchanged = self
            .on_screen
            .as_ref()
            .is_some_and(|(prev_cells, prev_cursor)| {
                *prev_cursor == cursor && *prev_cells == cells
            });
        if unchanged {
            self.drawing.discarded();
        } else {
            self.drawing.written(out)?;
            self.on_screen = Some((cells, cursor));
        }
        self.title.give(title.as_deref(), out)?;
        if std::mem::take(&mut self.ringing) {
            out.write_all(BELL.as_bytes()).and_then(|()| out.flush())?;
        }
        if self.room != room {
            self.room = room;
            if let Some(exit) = self.dispatch_event(app, TuiEvent::Room(room), false) {
                return Ok(Some(exit));
            }
        }
        if self.laid == Some(laid) {
            return Ok(None);
        }
        self.laid = Some(laid);
        Ok(self.dispatch_event(app, TuiEvent::Laid(laid), false))
    }
}

/// Resizes the Ratatui buffer to the current terminal dimensions without
/// querying cursor position (unlike `Terminal::clear`).
fn drawn_afresh(terminal: &mut Drawing) -> io::Result<()> {
    let size = terminal.size()?;
    terminal.resize(Rect::from((Position::ORIGIN, size)))
}

/// Buffered synchronized terminal writer wrapping frames in `SYNC_BEGIN`..`SYNC_END`.
///
/// Unchanged frames discard the buffer and write zero bytes.
#[derive(Debug, Clone, Default)]
pub struct Synchronized {
    drawing: Arc<Mutex<Vec<u8>>>,
}

impl Synchronized {
    /// Writes buffered bytes wrapped in `SYNC_BEGIN`..`SYNC_END` to `out` and
    /// clears the buffer. Writes zero bytes when the buffer is empty.
    pub fn written(&self, out: &mut impl Write) -> io::Result<()> {
        let mut drawing = self.drawing.lock().unwrap_or_else(PoisonError::into_inner);
        if drawing.is_empty() {
            return Ok(());
        }
        out.write_all(SYNC_BEGIN.as_bytes())
            .and_then(|()| out.write_all(&drawing))
            .and_then(|()| out.write_all(SYNC_END.as_bytes()))
            .and_then(|()| out.flush())?;
        drawing.clear();
        Ok(())
    }

    /// Drops any buffered bytes without writing to the terminal.
    pub fn discarded(&self) {
        self.drawing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

impl Write for Synchronized {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.drawing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Headless driver for testing [`App`] implementations and `vt100` verification
/// without claiming a real TTY.
pub struct HeadlessApp<A: App> {
    app: A,
    running: Running,
    terminal: Drawing,
    out: Vec<u8>,
    last_buffer: Buffer,
}

impl<A: App> HeadlessApp<A> {
    /// Creates a headless application at fixed `cols x rows` viewport dimensions.
    pub fn new(app: A, cols: u16, rows: u16, config: RunConfig) -> io::Result<Self> {
        let drawing = Synchronized::default();
        let terminal = fixed(&drawing, cols, rows)?;
        let running = Running::new(config, drawing, WindowTitle::default());
        Ok(Self {
            app,
            running,
            terminal,
            out: Vec::new(),
            last_buffer: Buffer::empty(Rect::new(0, 0, cols, rows)),
        })
    }

    /// Renders one frame and appends synchronized ANSI bytes (if changed) to the
    /// captured output buffer.
    pub fn render(&mut self) -> io::Result<Option<Exit<()>>> {
        let exit = self
            .running
            .draw(&mut self.terminal, &mut self.app, &mut self.out)?;
        if let Some((buffer, _)) = &self.running.on_screen {
            self.last_buffer = buffer.clone();
        }
        Ok(exit)
    }

    /// Delivers a raw [`crossterm::event::Event`] (handling `Resize` on the
    /// fixed viewport too).
    pub fn send_event(&mut self, event: Event) -> io::Result<Option<Exit<()>>> {
        if let Event::Resize(cols, rows) = event {
            self.resized(cols, rows)?;
        }
        self.running
            .handle_terminal_event(&mut self.app, event, None)
    }

    /// Delivers a [`Stroke`] directly to [`App::update`].
    pub fn send_stroke(&mut self, stroke: Stroke) -> Option<Exit<()>> {
        let interrupted = stroke == Stroke::Interrupt;
        self.running
            .dispatch_event(&mut self.app, TuiEvent::Stroke(stroke), interrupted)
    }

    /// Delivers an application-defined `A::Event` to [`App::update`].
    pub fn send_app_event(&mut self, event: A::Event) -> Option<Exit<()>> {
        self.running
            .dispatch_event(&mut self.app, TuiEvent::App(event), false)
    }

    /// Delivers a [`TuiEvent::Tick`] to [`App::update`].
    pub fn tick(&mut self) -> Option<Exit<()>> {
        self.running
            .dispatch_event(&mut self.app, TuiEvent::Tick, false)
    }

    /// Resizes the headless viewport to `cols x rows` and notifies [`App::update`].
    pub fn resize(&mut self, cols: u16, rows: u16) -> io::Result<Option<Exit<()>>> {
        self.resized(cols, rows)?;
        Ok(self.running.dispatch_event(
            &mut self.app,
            TuiEvent::Resize {
                columns: cols,
                rows,
            },
            false,
        ))
    }

    /// Lays the viewport out afresh at `cols x rows` and clears the screen under it.
    ///
    /// Not [`ratatui::Terminal::resize`]: on a fixed viewport it asks the backend for
    /// the size of the process's own terminal, which fails where there is none and
    /// otherwise makes the bytes depend on the window the driver runs in.
    fn resized(&mut self, cols: u16, rows: u16) -> io::Result<()> {
        self.terminal = fixed(&self.running.drawing, cols, rows)?;
        self.terminal.backend_mut().clear()?;
        self.running.on_screen = None;
        Ok(())
    }

    /// Returns the most recently rendered Ratatui [`Buffer`].
    #[must_use]
    pub fn buffer(&self) -> &Buffer {
        &self.last_buffer
    }

    /// Returns the cursor position placed on the most recent frame, if any.
    #[must_use]
    pub fn cursor(&self) -> Option<Position> {
        self.running.last_cursor
    }

    /// Returns all accumulated ANSI output bytes written since creation or the
    /// last [`HeadlessApp::take_output`] call.
    #[must_use]
    pub fn output(&self) -> &[u8] {
        &self.out
    }

    /// Drains and returns all accumulated ANSI output bytes.
    pub fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out)
    }

    /// Returns a shared reference to the inner [`App`].
    #[must_use]
    pub fn app(&self) -> &A {
        &self.app
    }

    /// Returns a mutable reference to the inner [`App`].
    pub fn app_mut(&mut self) -> &mut A {
        &mut self.app
    }

    /// Returns the last observed [`Room`] threshold state.
    #[must_use]
    pub fn room(&self) -> Room {
        self.running.room
    }

    /// Returns the last observed [`ScreenLaid`] snapshot, if any.
    #[must_use]
    pub fn laid(&self) -> Option<ScreenLaid> {
        self.running.laid
    }

    /// Returns the host window title currently tracked by [`WindowTitle`].
    #[must_use]
    pub fn window_title(&self) -> Option<String> {
        self.running.title.current()
    }
}

/// A terminal drawing into `drawing` at a fixed `cols x rows` viewport.
fn fixed(drawing: &Synchronized, cols: u16, rows: u16) -> io::Result<Drawing> {
    let options = TerminalOptions {
        viewport: Viewport::Fixed(Rect::new(0, 0, cols, rows)),
    };
    ratatui::Terminal::with_options(CrosstermBackend::new(drawing.clone()), options)
}

/// Renders a single [`Screen`] into synchronized ANSI bytes, returning
/// `(ansi_bytes, laid_metrics, rendered_buffer)`.
pub fn draw_screen_ansi(
    screen: &Screen,
    cols: u16,
    rows: u16,
    look: &Look,
    theme: Option<&Theme>,
) -> io::Result<(Vec<u8>, ScreenLaid, Buffer)> {
    let drawing = Synchronized::default();
    let mut terminal = fixed(&drawing, cols, rows)?;
    let mut laid = ScreenLaid::default();
    let completed = terminal.draw(|frame| {
        let inner = usize::from(layout::inner_columns(frame.area().width));
        let frame_look = Look {
            width: Width::exact(inner),
            ..*look
        };
        laid = crate::drawn::drawn_with(frame, screen, &frame_look, theme, &default_room_needed);
    })?;
    let buffer = completed.buffer.clone();
    let mut out = Vec::new();
    drawing.written(&mut out)?;
    let title = Terminal::on(*look).window_title(screen);
    if let Some(title) = title.as_deref() {
        WindowTitle::default().give(Some(title), &mut out)?;
    }
    Ok((out, laid, buffer))
}

#[cfg(test)]
mod tests;
