//! Full-screen terminal application runner over [`surco_core::Turns`] and
//! [`surco_tty`].

use std::fmt;
use std::io;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use surco_core::components::screen::BESIDE_FROM;
use surco_core::{
    App, Ask, Cells, Closing, Glyphs, Input, Leaving, Letters, Mailbox, Motion, Performs, Posture,
    ScreenLaid, Tick, Timestamp, Turns, View, Width,
};
use surco_tokens::Theme;
use surco_tty::{Event, FullScreen, Paint, Reader};

use crate::backend::{FrameDiffer, default_theme_for_paint};

/// Column threshold at which a terminal arranges `Screen.side` beside
/// `Screen.main`.
pub const BESIDE_MIN_COLUMNS: usize = BESIDE_FROM;

/// Default minimum terminal dimensions `(columns, rows)` before falling back to
/// [`App::room_needed`].
pub const DEFAULT_MIN_SIZE: (usize, usize) = (40, 10);

/// Configuration passed to [`run`].
#[derive(Clone)]
pub struct Config {
    pub glyphs: Glyphs,
    pub paint: Paint,
    pub theme: Theme,
    pub motion: Motion,
    pub minimum: (usize, usize),
    pub shutdown: Option<Shutdown>,
}

impl Default for Config {
    fn default() -> Self {
        Self::new(Glyphs::Unicode, Paint::Plain, Motion::Moves)
    }
}

impl Config {
    /// Creates a [`Config`] with the built-in theme for `paint`'s ground.
    #[must_use]
    pub fn new(glyphs: Glyphs, paint: Paint, motion: Motion) -> Self {
        Self {
            glyphs,
            paint,
            theme: default_theme_for_paint(paint),
            motion,
            minimum: DEFAULT_MIN_SIZE,
            shutdown: None,
        }
    }

    /// Sets the minimum terminal dimensions `(columns, rows)` before displaying
    /// [`App::room_needed`].
    #[must_use]
    pub const fn with_minimum(mut self, columns: usize, rows: usize) -> Self {
        self.minimum = (columns, rows);
        self
    }

    /// Sets a custom [`Theme`] used when 24-bit color is active.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Attaches an external [`Shutdown`] handle that another thread may trigger
    /// to end the run cleanly (for example from a signal handler or parent
    /// supervisor).
    #[must_use]
    pub fn with_shutdown(mut self, shutdown: Shutdown) -> Self {
        self.shutdown = Some(shutdown);
        self
    }
}

/// Cloneable handle used by another thread to close a running [`run`] loop
/// cleanly with a [`Closing`] reason.
#[derive(Clone, Default)]
pub struct Shutdown {
    inner: Arc<Mutex<ShutdownInner>>,
}

#[derive(Default)]
struct ShutdownInner {
    pending: Option<Closing>,
    wake: Option<mpsc::Sender<Wake>>,
}

impl Shutdown {
    /// Creates a new armed [`Shutdown`] handle.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Signals the host to deliver `Input::Closing(reason)` and exit cleanly.
    pub fn close(&self, reason: Closing) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.pending = Some(reason);
            if let Some(tx) = &guard.wake {
                let _ = tx.send(Wake::Close(reason));
            }
        }
    }

    fn bind(&self, tx: mpsc::Sender<Wake>) {
        if let Ok(mut guard) = self.inner.lock() {
            let pending = guard.pending;
            guard.wake = Some(tx.clone());
            if let Some(reason) = pending {
                let _ = tx.send(Wake::Close(reason));
            }
        }
    }
}

/// Failure returned by [`run`] when the terminal cannot be acquired or written.
#[derive(Debug)]
pub enum Failure {
    /// Standard input or output is not an interactive terminal.
    NotInteractive,
    /// Underlying terminal I/O failure.
    Io(io::Error),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInteractive => write!(f, "terminal is not interactive"),
            Self::Io(err) => write!(f, "terminal I/O error: {err}"),
        }
    }
}

impl std::error::Error for Failure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::NotInteractive => None,
        }
    }
}

impl From<io::Error> for Failure {
    fn from(err: io::Error) -> Self {
        if err.kind() == io::ErrorKind::NotConnected {
            Self::NotInteractive
        } else {
            Self::Io(err)
        }
    }
}

enum Wake {
    Tty(Event),
    Mail,
    Close(Closing),
}

/// Runs `app` full-screen in the current interactive terminal, blocking the
/// calling thread until the application asks to leave or closes from outside.
pub fn run<A: App>(
    app: A,
    performer: impl Performs<A>,
    config: Config,
) -> Result<Leaving, Failure> {
    let mut screen_guard = FullScreen::held()?;
    let (mut cols, mut rows) = screen_guard.size().unwrap_or((80, 24));

    let (tx, rx) = mpsc::channel::<Wake>();
    if let Some(shutdown) = &config.shutdown {
        shutdown.bind(tx.clone());
    }

    let mail_tx = tx.clone();
    let mailbox = Mailbox::new(Some(Arc::new(move || {
        let _ = mail_tx.send(Wake::Mail);
    })));

    let tty_tx = tx;
    let reader = Reader::spawn_into(move |ev| {
        let _ = tty_tx.send(Wake::Tty(ev));
    })?;

    let mut turns = Turns::new(app, performer, mailbox);
    let mut differ = FrameDiffer::new(config.paint, config.theme);
    let started_at = Instant::now();
    let mut last_laid: Option<ScreenLaid> = None;
    let mut last_fits: Option<bool> = None;

    // Step 1: Posture -> initial Pulse -> first frame before any user input.
    let init_asks = turns.start(Posture::Terminal, now_tick(started_at));
    execute_asks(&init_asks, &screen_guard)?;
    let news_asks = turns.drain_news();
    execute_asks(&news_asks, &screen_guard)?;

    if let Some(leaving) = turns.leaving() {
        reader.shutdown();
        return Ok(leaving);
    }

    draw_once(
        &mut turns,
        &mut differ,
        &screen_guard,
        &config,
        cols,
        rows,
        &mut last_laid,
        &mut last_fits,
    )?;

    let mut next_pulse_at = turns.pulse().map(|d| Instant::now() + d);

    // Step 2..5: Wait without polling when idle (`pulse() == None`).
    loop {
        if let Some(leaving) = turns.leaving() {
            reader.shutdown();
            return Ok(leaving);
        }

        let wake = match next_pulse_at {
            None => match rx.recv() {
                Ok(w) => Some(w),
                Err(_) => Some(Wake::Close(Closing::TerminalEnded)),
            },
            Some(deadline) => {
                let rem = deadline.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    None
                } else {
                    match rx.recv_timeout(rem) {
                        Ok(w) => Some(w),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            Some(Wake::Close(Closing::TerminalEnded))
                        }
                    }
                }
            }
        };

        let needs_draw = match wake {
            Some(Wake::Tty(Event::Stroke(stroke))) => {
                let out = turns.turn(Input::Key(stroke));
                execute_asks(&out.asks, &screen_guard)?;
                let mail = turns.drain_news();
                execute_asks(&mail, &screen_guard)?;
                out.handled || !mail.is_empty()
            }
            Some(Wake::Tty(Event::Paste(text))) => {
                let out = turns.turn(Input::Paste(text));
                execute_asks(&out.asks, &screen_guard)?;
                let mail = turns.drain_news();
                execute_asks(&mail, &screen_guard)?;
                out.handled || !mail.is_empty()
            }
            Some(Wake::Tty(Event::Resize { columns, rows: r })) => {
                cols = columns;
                rows = r;
                differ.reset();
                true
            }
            Some(Wake::Tty(Event::Suspend)) => {
                screen_guard.suspend()?;
                let (c, r) = screen_guard.size().unwrap_or((cols, rows));
                cols = c;
                rows = r;
                differ.reset();
                let out = turns.turn(Input::Pulse(now_tick(started_at)));
                execute_asks(&out.asks, &screen_guard)?;
                true
            }
            Some(Wake::Tty(Event::Closed)) => {
                let asks = turns.close(Closing::TerminalEnded);
                execute_asks(&asks, &screen_guard)?;
                break;
            }
            Some(Wake::Mail) => {
                let asks = turns.drain_news();
                execute_asks(&asks, &screen_guard)?;
                true
            }
            Some(Wake::Close(reason)) => {
                let asks = turns.close(reason);
                execute_asks(&asks, &screen_guard)?;
                break;
            }
            None => {
                let out = turns.turn(Input::Pulse(now_tick(started_at)));
                execute_asks(&out.asks, &screen_guard)?;
                let mail = turns.drain_news();
                execute_asks(&mail, &screen_guard)?;
                next_pulse_at = turns.pulse().map(|d| Instant::now() + d);
                out.handled || !mail.is_empty()
            }
        };

        if turns.leaving().is_some() {
            break;
        }

        // Refresh pulse schedule if the app turned pulse on or off.
        match (turns.pulse(), next_pulse_at) {
            (None, _) => next_pulse_at = None,
            (Some(interval), None) => next_pulse_at = Some(Instant::now() + interval),
            (Some(_), Some(_)) => {}
        }

        if needs_draw {
            draw_once(
                &mut turns,
                &mut differ,
                &screen_guard,
                &config,
                cols,
                rows,
                &mut last_laid,
                &mut last_fits,
            )?;
        }
    }

    let leaving = turns.leaving().unwrap_or(Leaving::Interrupted);
    reader.shutdown();
    Ok(leaving)
}

#[allow(clippy::too_many_arguments)]
fn draw_once<A: App, P: Performs<A>>(
    turns: &mut Turns<A, P>,
    differ: &mut FrameDiffer,
    guard: &FullScreen,
    config: &Config,
    cols: u16,
    rows: u16,
    last_laid: &mut Option<ScreenLaid>,
    last_fits: &mut Option<bool>,
) -> io::Result<()> {
    let view = View {
        glyphs: config.glyphs,
        motion: config.motion,
        posture: Posture::Terminal,
        beside: usize::from(cols) >= BESIDE_MIN_COLUMNS,
    };
    let screen = turns.view(&view);
    guard.set_title(screen.title.as_deref())?;

    let cells = Cells {
        glyphs: config.glyphs,
        width: Width::of(Some(usize::from(cols)), None),
        motion: config.motion,
        letters: match config.glyphs {
            Glyphs::Ascii => Letters::Ascii,
            Glyphs::Unicode => Letters::AsWritten,
        },
    };

    let (min_cols, min_rows) = config.minimum;
    let fits = usize::from(cols) >= min_cols && usize::from(rows) >= min_rows;
    if *last_fits != Some(fits) {
        *last_fits = Some(fits);
        let out = turns.turn(Input::Fits(fits));
        execute_asks(&out.asks, guard)?;
    }

    let (lines, caret, laid) = if fits {
        let sc = screen.cells(&cells, usize::from(rows));
        (sc.lines, sc.caret, sc.laid)
    } else {
        let fallback = turns
            .app()
            .room_needed((min_cols, min_rows), (usize::from(cols), usize::from(rows)));
        (fallback.cells(&cells), None, ScreenLaid::default())
    };

    let cursor = caret.map(|(r, c)| (c as u16, r as u16));
    let bytes = differ.diff(&lines, cols, rows, cursor);
    if !bytes.is_empty() {
        guard.write_synchronized(&bytes)?;
    }

    if *last_laid != Some(laid) {
        *last_laid = Some(laid);
        let out = turns.turn(Input::Laid(laid));
        execute_asks(&out.asks, guard)?;
    }
    Ok(())
}

fn execute_asks(asks: &[Ask], guard: &FullScreen) -> io::Result<()> {
    for ask in asks {
        match ask {
            Ask::Bell => guard.ring_bell()?,
            Ask::Copy(text) => guard.copy_clipboard(text)?,
            Ask::Navigate(_) | Ask::Notify { .. } | Ask::Leave(_) => {}
        }
    }
    Ok(())
}

fn now_tick(started_at: Instant) -> Tick {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    Tick {
        elapsed: started_at.elapsed(),
        now: Timestamp::from_millis(millis),
    }
}
