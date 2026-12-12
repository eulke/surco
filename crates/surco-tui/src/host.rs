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

/// Maximum queued wake events coalesced into a single frame before painting.
const MAX_COALESCED_EVENTS: usize = 64;

enum Wake {
    Tty(Event),
    Mail,
    Close(Closing),
}

enum WakeControl {
    Continue,
    Break,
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

        let mut needs_draw = false;
        let first_was_suspend = matches!(wake, Some(Wake::Tty(Event::Suspend)));
        let mut control = apply_wake(
            wake,
            &mut turns,
            &mut differ,
            &mut screen_guard,
            &mut cols,
            &mut rows,
            started_at,
            &mut next_pulse_at,
            &mut needs_draw,
        )?;

        // Coalesce burst input, resize, and news wakes already queued in the
        // channel so rapid key repeats or resize drags paint once per burst.
        if matches!(control, WakeControl::Continue) && turns.leaving().is_none() {
            control = drain_coalesced_wakes(&rx, first_was_suspend, |extra| {
                let next = apply_wake(
                    Some(extra),
                    &mut turns,
                    &mut differ,
                    &mut screen_guard,
                    &mut cols,
                    &mut rows,
                    started_at,
                    &mut next_pulse_at,
                    &mut needs_draw,
                )?;
                Ok((next, turns.leaving().is_some()))
            })?;
        }

        if matches!(control, WakeControl::Break) || turns.leaving().is_some() {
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

fn drain_coalesced_wakes<F>(
    rx: &mpsc::Receiver<Wake>,
    first_was_suspend: bool,
    mut apply: F,
) -> io::Result<WakeControl>
where
    F: FnMut(Wake) -> io::Result<(WakeControl, bool)>,
{
    if first_was_suspend {
        return Ok(WakeControl::Continue);
    }
    let mut coalesced = 0usize;
    while coalesced < MAX_COALESCED_EVENTS {
        let Ok(extra) = rx.try_recv() else {
            break;
        };
        coalesced += 1;
        let is_suspend = matches!(extra, Wake::Tty(Event::Suspend));
        let (control, is_leaving) = apply(extra)?;
        if matches!(control, WakeControl::Break) || is_leaving || is_suspend {
            return Ok(control);
        }
    }
    Ok(WakeControl::Continue)
}

#[allow(clippy::too_many_arguments)]
fn apply_wake<A: App, P: Performs<A>>(
    wake: Option<Wake>,
    turns: &mut Turns<A, P>,
    differ: &mut FrameDiffer,
    screen_guard: &mut FullScreen,
    cols: &mut u16,
    rows: &mut u16,
    started_at: Instant,
    next_pulse_at: &mut Option<Instant>,
    needs_draw: &mut bool,
) -> io::Result<WakeControl> {
    match wake {
        Some(Wake::Tty(Event::Stroke(stroke))) => {
            let out = turns.turn(Input::Key(stroke));
            execute_asks(&out.asks, screen_guard)?;
            let mail = turns.drain_news();
            execute_asks(&mail, screen_guard)?;
            *needs_draw |= out.handled || !mail.is_empty();
        }
        Some(Wake::Tty(Event::Paste(text))) => {
            let out = turns.turn(Input::Paste(text));
            execute_asks(&out.asks, screen_guard)?;
            let mail = turns.drain_news();
            execute_asks(&mail, screen_guard)?;
            *needs_draw |= out.handled || !mail.is_empty();
        }
        Some(Wake::Tty(Event::Resize { columns, rows: r })) => {
            *cols = columns;
            *rows = r;
            differ.reset();
            *needs_draw = true;
        }
        Some(Wake::Tty(Event::Suspend)) => {
            screen_guard.suspend()?;
            let (c, r) = screen_guard.size().unwrap_or((*cols, *rows));
            *cols = c;
            *rows = r;
            differ.reset();
            let out = turns.turn(Input::Pulse(now_tick(started_at)));
            execute_asks(&out.asks, screen_guard)?;
            *needs_draw = true;
        }
        Some(Wake::Tty(Event::Closed)) => {
            let asks = turns.close(Closing::TerminalEnded);
            execute_asks(&asks, screen_guard)?;
            return Ok(WakeControl::Break);
        }
        Some(Wake::Mail) => {
            let asks = turns.drain_news();
            execute_asks(&asks, screen_guard)?;
            *needs_draw = true;
        }
        Some(Wake::Close(reason)) => {
            let asks = turns.close(reason);
            execute_asks(&asks, screen_guard)?;
            return Ok(WakeControl::Break);
        }
        None => {
            let out = turns.turn(Input::Pulse(now_tick(started_at)));
            execute_asks(&out.asks, screen_guard)?;
            let mail = turns.drain_news();
            execute_asks(&mail, screen_guard)?;
            *next_pulse_at = turns.pulse().map(|d| Instant::now() + d);
            *needs_draw |= out.handled || !mail.is_empty();
        }
    }
    Ok(WakeControl::Continue)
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
        width: Width::exact(usize::from(cols).max(1)),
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
        // `FrameDiffer::diff()` is the single owner of `SYNC_BEGIN`..`SYNC_END`.
        guard.write_frame(&bytes)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::Stroke;

    #[test]
    fn burst_coalescing_batches_events_and_stops_on_suspend_or_close() {
        let (tx, rx) = mpsc::channel();
        for _ in 0..10 {
            tx.send(Wake::Tty(Event::Stroke(Stroke::Down)))
                .expect("send down");
        }
        let mut applied = 0usize;
        let ctrl = drain_coalesced_wakes(&rx, false, |_| {
            applied += 1;
            Ok((WakeControl::Continue, false))
        })
        .expect("coalesce burst");
        assert!(matches!(ctrl, WakeControl::Continue));
        assert_eq!(applied, 10, "all 10 queued strokes coalesce before 1 paint");

        // Initial suspend must skip coalescing so the post-resume redraw runs first.
        tx.send(Wake::Tty(Event::Stroke(Stroke::Char('j'))))
            .expect("send queued stroke");
        let mut skipped = 0usize;
        let ctrl = drain_coalesced_wakes(&rx, true, |_| {
            skipped += 1;
            Ok((WakeControl::Continue, false))
        })
        .expect("skip after initial suspend");
        assert!(matches!(ctrl, WakeControl::Continue));
        assert_eq!(skipped, 0);
        assert!(rx.try_recv().is_ok(), "queued event remains for next turn");

        // Mid-burst suspend stops coalescing immediately without consuming trailing strokes.
        tx.send(Wake::Tty(Event::Stroke(Stroke::Down)))
            .expect("send before suspend");
        tx.send(Wake::Tty(Event::Suspend)).expect("send suspend");
        tx.send(Wake::Tty(Event::Stroke(Stroke::Char('x'))))
            .expect("send after suspend");
        let mut seen = 0usize;
        let ctrl = drain_coalesced_wakes(&rx, false, |_| {
            seen += 1;
            Ok((WakeControl::Continue, false))
        })
        .expect("stop at suspend");
        assert!(matches!(ctrl, WakeControl::Continue));
        assert_eq!(seen, 2);
        assert!(matches!(
            rx.try_recv(),
            Ok(Wake::Tty(Event::Stroke(Stroke::Char('x'))))
        ));
    }
}
