//! Unified terminal device: raw mode, [`RawTerminal`] lifecycle with `$EDITOR`
//! handoff (`leave`/`reenter`), [`InlineRegion`] RAII guard, window-title
//! tracking, `Ctrl+Z` suspend/resume, and pauseable cross-platform [`Reader`].
//!
//! On Unix, input is read by a dedicated thread blocked in `poll(2)` on stdin
//! and a wake pipe. `SIGWINCH`, `pause()`, and stop requests write to the wake
//! pipe so an idle reader has zero periodic timer wakeups; the only short
//! timeout is a single 20 ms grace wait after a lone ESC byte to distinguish
//! `Esc` from a multi-byte escape sequence. Crossterm's kqueue reader is
//! deliberately bypassed on Unix because edge-triggered `EV_CLEAR` can drop
//! simultaneous TTY input on `SIGWINCH` and spin when a PTY closes mid-poll.
//!
//! On Windows, raw mode and events use `crossterm` polled in 25 ms slices so a
//! paused or stopped reader always yields promptly without blocking.

use std::io::{self, IsTerminal, Write, stdout};
use std::panic::{self, PanicHookInfo};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};
use std::thread::{self, JoinHandle};

use crate::control::{
    ALT_SCREEN_OFF, ALT_SCREEN_ON, ALT_SCROLL_OFF, ALT_SCROLL_ON, BELL, CLEAR_DOWN, CursorShape,
    FOCUS_EVENTS_OFF, FOCUS_EVENTS_ON, HIDE_CURSOR, KITTY_KEYBOARD_OFF, KITTY_KEYBOARD_ON,
    PASTE_OFF, PASTE_ON, SGR_MOUSE_OFF, SGR_MOUSE_ON, SHOW_CURSOR, SYNC_BEGIN, SYNC_END,
    TITLE_RESTORED, cursor_shape, osc52_copy, right, title_saved, up,
};
use crate::input::TtyEvent;

type PanicHook = Box<dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static>;

/// Returns `true` when both standard input and standard output are interactive
/// terminals.
#[must_use]
pub fn is_interactive() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

/// Queries the current terminal dimensions `(columns, rows)`.
pub fn terminal_size() -> io::Result<(u16, u16)> {
    platform::terminal_size()
}

/// Tracks the window title pushed to the host terminal so identical titles are
/// deduplicated and replaced or cleared titles restore the original title once.
#[derive(Debug, Clone, Default)]
pub struct WindowTitle {
    given: Arc<Mutex<Option<String>>>,
}

impl WindowTitle {
    /// Emits title escape sequences to `out` only when `title` differs from the
    /// last sent title.
    pub fn give(&self, title: Option<&str>, out: &mut impl Write) -> io::Result<()> {
        let told = {
            let mut given = self.given.lock().unwrap_or_else(PoisonError::into_inner);
            if given.as_deref() == title {
                return Ok(());
            }
            let back = if given.is_some() { TITLE_RESTORED } else { "" };
            *given = title.map(str::to_string);
            format!("{back}{}", title.map(title_saved).unwrap_or_default())
        };
        out.write_all(told.as_bytes())?;
        out.flush()
    }

    /// Restores the host window's original title if one was previously saved.
    pub fn given_back(&self, out: &mut impl Write) -> io::Result<()> {
        let given = self
            .given
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        match given {
            Some(_) => out.write_all(TITLE_RESTORED.as_bytes()),
            None => Ok(()),
        }
    }

    /// Returns the currently active title, if any.
    #[must_use]
    pub fn current(&self) -> Option<String> {
        self.given
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Protocol options configured when entering raw mode via [`RawTerminal::enter`].
///
/// Only protocols enabled here are pushed on entry and popped on teardown; in
/// particular, Kitty keyboard enhancement (`ESC [ < u`) is NEVER popped unless
/// `kitty_keyboard` was explicitly enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawOptions {
    pub alt_screen: bool,
    pub kitty_keyboard: bool,
    pub sgr_mouse: bool,
    pub focus_events: bool,
    pub bracketed_paste: bool,
}

impl Default for RawOptions {
    fn default() -> Self {
        Self {
            alt_screen: true,
            kitty_keyboard: false,
            sgr_mouse: false,
            focus_events: false,
            bracketed_paste: true,
        }
    }
}

impl RawOptions {
    #[must_use]
    pub const fn alt_screen(mut self, enabled: bool) -> Self {
        self.alt_screen = enabled;
        self
    }

    #[must_use]
    pub const fn kitty_keyboard(mut self, enabled: bool) -> Self {
        self.kitty_keyboard = enabled;
        self
    }

    #[must_use]
    pub const fn sgr_mouse(mut self, enabled: bool) -> Self {
        self.sgr_mouse = enabled;
        self
    }

    #[must_use]
    pub const fn focus_events(mut self, enabled: bool) -> Self {
        self.focus_events = enabled;
        self
    }

    #[must_use]
    pub const fn bracketed_paste(mut self, enabled: bool) -> Self {
        self.bracketed_paste = enabled;
        self
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ActiveModes {
    raw_mode: bool,
    alt_screen: bool,
    kitty_keyboard: bool,
    sgr_mouse: bool,
    focus_events: bool,
    bracketed_paste: bool,
    cursor_hidden: bool,
}

impl ActiveModes {
    fn any_active(self) -> bool {
        self.raw_mode
            || self.alt_screen
            || self.kitty_keyboard
            || self.sgr_mouse
            || self.focus_events
            || self.bracketed_paste
            || self.cursor_hidden
    }
}

fn build_enter_sequences(options: RawOptions) -> String {
    let mut seq = String::new();
    if options.alt_screen {
        seq.push_str(ALT_SCREEN_ON);
        seq.push_str(ALT_SCROLL_ON);
    }
    if options.bracketed_paste {
        seq.push_str(PASTE_ON);
    }
    if options.kitty_keyboard {
        seq.push_str(KITTY_KEYBOARD_ON);
    }
    if options.sgr_mouse {
        seq.push_str(SGR_MOUSE_ON);
    }
    if options.focus_events {
        seq.push_str(FOCUS_EVENTS_ON);
    }
    seq.push_str(HIDE_CURSOR);
    seq
}

fn build_leave_sequences(modes: ActiveModes) -> String {
    let mut seq = String::new();
    if modes.focus_events {
        seq.push_str(FOCUS_EVENTS_OFF);
    }
    if modes.sgr_mouse {
        seq.push_str(SGR_MOUSE_OFF);
    }
    if modes.kitty_keyboard {
        seq.push_str(KITTY_KEYBOARD_OFF);
    }
    if modes.bracketed_paste {
        seq.push_str(PASTE_OFF);
    }
    if modes.alt_screen {
        seq.push_str(ALT_SCROLL_OFF);
    }
    if modes.any_active() {
        seq.push_str(cursor_shape(CursorShape::Default));
        seq.push_str(SHOW_CURSOR);
    }
    seq
}

/// RAII guard owning raw mode and optional terminal protocols until dropped.
///
/// Tracks exact enabled flags so teardown only disables protocols that were
/// enabled, resets `DECSCUSR` to the terminal default, shows the cursor,
/// restores the window title, and restores cooked termios even on panic.
///
/// Supports clean external tool handoff (`$VISUAL`/`$EDITOR`) via [`leave`],
/// [`reenter`], and [`with_released_terminal`], as well as Unix `Ctrl+Z` job
/// control via [`suspend`].
///
/// [`leave`]: Self::leave
/// [`reenter`]: Self::reenter
/// [`with_released_terminal`]: Self::with_released_terminal
/// [`suspend`]: Self::suspend
pub struct RawTerminal {
    options: RawOptions,
    active: Arc<Mutex<ActiveModes>>,
    found: Option<Arc<PanicHook>>,
    title: WindowTitle,
    suspended_title: Option<String>,
}

impl RawTerminal {
    /// Claims raw terminal ownership using `options` after checking that stdin
    /// and stdout are interactive terminals.
    pub fn enter(options: RawOptions) -> io::Result<Self> {
        if !is_interactive() {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "terminal is not interactive",
            ));
        }
        let active = Arc::new(Mutex::new(ActiveModes::default()));
        let title = WindowTitle::default();
        enter_modes(options, &active, &title)?;
        let found: Arc<PanicHook> = Arc::new(panic::take_hook());
        let (previous, owed_active, owed_title) =
            (Arc::clone(&found), Arc::clone(&active), title.clone());
        panic::set_hook(Box::new(move |info| {
            let _ = leave_modes(&owed_active, &owed_title);
            previous(info);
        }));
        Ok(Self {
            options,
            active,
            found: Some(found),
            title,
            suspended_title: None,
        })
    }

    /// Returns the configured [`RawOptions`].
    #[must_use]
    pub const fn options(&self) -> RawOptions {
        self.options
    }

    /// Returns `true` while raw mode and configured protocols are active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .any_active()
    }

    /// Returns a handle to the tracked host window title.
    #[must_use]
    pub fn window_title(&self) -> WindowTitle {
        self.title.clone()
    }

    /// Queries the current terminal dimensions `(columns, rows)`.
    pub fn size(&self) -> io::Result<(u16, u16)> {
        terminal_size()
    }

    /// Updates the terminal window title when it differs from the previous one.
    pub fn set_title(&self, title: Option<&str>) -> io::Result<()> {
        let mut out = stdout().lock();
        self.title.give(title, &mut out)
    }

    /// Updates the terminal cursor shape via `DECSCUSR`.
    pub fn set_cursor_shape(&self, shape: CursorShape) -> io::Result<()> {
        let mut out = stdout().lock();
        out.write_all(cursor_shape(shape).as_bytes())?;
        out.flush()
    }

    /// Copies `text` to the host clipboard via OSC 52.
    pub fn copy_clipboard(&self, text: &str) -> io::Result<()> {
        let mut out = stdout().lock();
        out.write_all(osc52_copy(text).as_bytes())?;
        out.flush()
    }

    /// Rings the terminal bell.
    pub fn ring_bell(&self) -> io::Result<()> {
        let mut out = stdout().lock();
        out.write_all(BELL.as_bytes())?;
        out.flush()
    }

    /// Writes a pre-encoded frame wrapped in synchronized update markers (`BSU`/`ESU`).
    pub fn write_synchronized(&self, bytes: &[u8]) -> io::Result<()> {
        let mut out = stdout().lock();
        out.write_all(SYNC_BEGIN.as_bytes())?;
        out.write_all(bytes)?;
        out.write_all(SYNC_END.as_bytes())?;
        out.flush()
    }

    /// Writes and flushes an already-synchronized frame payload directly to
    /// stdout without adding a duplicate `BSU`/`ESU` wrapper.
    pub fn write_frame(&self, bytes: &[u8]) -> io::Result<()> {
        let mut out = stdout().lock();
        out.write_all(bytes)?;
        out.flush()
    }

    /// Temporarily releases raw mode, alternate screen, and all enabled input
    /// protocols **without** raising `SIGTSTP`.
    ///
    /// Designed for spawning external interactive programs (`$VISUAL`/`$EDITOR`).
    /// Pair with [`Reader::pause`] before invoking the child process and call
    /// [`reenter`] followed by [`Reader::resume`] afterwards, or use
    /// [`with_released_terminal`].
    ///
    /// [`reenter`]: Self::reenter
    /// [`with_released_terminal`]: Self::with_released_terminal
    pub fn leave(&mut self) -> io::Result<()> {
        if !self.is_active() {
            return Ok(());
        }
        self.suspended_title = self.title.current();
        leave_modes(&self.active, &self.title)
    }

    /// Reclaims raw mode and all configured protocols after [`leave`].
    ///
    /// [`leave`]: Self::leave
    pub fn reenter(&mut self) -> io::Result<()> {
        if self.is_active() {
            return Ok(());
        }
        enter_modes(self.options, &self.active, &self.title)?;
        if let Some(title) = self.suspended_title.take() {
            self.set_title(Some(&title))?;
        }
        Ok(())
    }

    /// Runs `f` with the terminal temporarily restored to cooked mode and
    /// `reader` (if provided) paused so the child process owns stdin cleanly.
    pub fn with_released_terminal<T, F>(&mut self, reader: Option<&Reader>, f: F) -> io::Result<T>
    where
        F: FnOnce() -> T,
    {
        if let Some(r) = reader {
            r.pause();
        }
        if let Err(err) = self.leave() {
            if let Some(r) = reader {
                r.resume();
            }
            return Err(err);
        }
        let result = f();
        let reenter_res = self.reenter();
        if let Some(r) = reader {
            r.resume();
        }
        reenter_res?;
        Ok(result)
    }

    /// Suspends the process on `Ctrl+Z` (Unix `SIGTSTP`), releasing the
    /// terminal before stopping and reclaiming it upon `SIGCONT`. No-op on Windows.
    pub fn suspend(&mut self) -> io::Result<()> {
        self.suspend_with_reader(None)
    }

    /// Like [`suspend`], pausing `reader` across `SIGTSTP`/`SIGCONT` so the
    /// shell never races the reader thread for stdin.
    ///
    /// [`suspend`]: Self::suspend
    pub fn suspend_with_reader(&mut self, reader: Option<&Reader>) -> io::Result<()> {
        #[cfg(unix)]
        {
            self.with_released_terminal(reader, platform::suspend_self)?
        }
        #[cfg(not(unix))]
        {
            let _ = reader;
            Ok(())
        }
    }
}

impl Drop for RawTerminal {
    fn drop(&mut self) {
        let _ = leave_modes(&self.active, &self.title);
        if thread::panicking() {
            return;
        }
        if let Some(found) = self.found.take() {
            drop(panic::take_hook());
            panic::set_hook(Box::new(move |info| found(info)));
        }
    }
}

fn enter_modes(
    options: RawOptions,
    active: &Mutex<ActiveModes>,
    title: &WindowTitle,
) -> io::Result<()> {
    platform::enable_raw_mode()?;
    {
        let mut guard = active.lock().unwrap_or_else(PoisonError::into_inner);
        guard.raw_mode = true;
    }
    let seq = build_enter_sequences(options);
    let mut out = stdout();
    let write_res = out
        .write_all(seq.as_bytes())
        .and_then(|()| out.flush())
        .and_then(|()| {
            if options.sgr_mouse {
                platform::enable_mouse_capture()
            } else {
                Ok(())
            }
        });
    {
        let mut guard = active.lock().unwrap_or_else(PoisonError::into_inner);
        guard.alt_screen = options.alt_screen;
        guard.kitty_keyboard = options.kitty_keyboard;
        guard.sgr_mouse = options.sgr_mouse;
        guard.focus_events = options.focus_events;
        guard.bracketed_paste = options.bracketed_paste;
        guard.cursor_hidden = true;
    }
    if let Err(err) = write_res {
        let _ = leave_modes(active, title);
        return Err(err);
    }
    Ok(())
}

fn leave_modes(active: &Mutex<ActiveModes>, title: &WindowTitle) -> io::Result<()> {
    let snapshot = {
        let mut guard = active.lock().unwrap_or_else(PoisonError::into_inner);
        let snap = *guard;
        *guard = ActiveModes::default();
        snap
    };
    if !snapshot.any_active() {
        return Ok(());
    }
    let mut out = stdout();
    let seq = build_leave_sequences(snapshot);
    let mut steps = vec![out.write_all(seq.as_bytes()), title.given_back(&mut out)];
    if snapshot.sgr_mouse {
        steps.push(platform::disable_mouse_capture());
    }
    if snapshot.alt_screen {
        steps.push(out.write_all(ALT_SCREEN_OFF.as_bytes()));
    }
    steps.push(out.flush());
    if snapshot.raw_mode {
        steps.push(platform::disable_raw_mode());
    }
    steps.into_iter().collect()
}

/// RAII guard for drawing a live region in place beneath the current terminal
/// cursor without entering the alternate screen.
pub struct InlineRegion {
    raw: bool,
    found: Option<Arc<PanicHook>>,
    drawn_rows: usize,
    cursor_row: usize,
    cursor_hidden: bool,
}

impl InlineRegion {
    /// Opens an interactive inline region (enabling raw mode and bracketed
    /// paste, hiding the cursor, and chaining a panic hook).
    pub fn interactive() -> io::Result<Self> {
        if !is_interactive() {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "terminal is not interactive",
            ));
        }
        hold_inline()?;
        let found: Arc<PanicHook> = Arc::new(panic::take_hook());
        let previous = Arc::clone(&found);
        panic::set_hook(Box::new(move |info| {
            let _ = release_inline(true);
            previous(info);
        }));
        Ok(Self {
            raw: true,
            found: Some(found),
            drawn_rows: 0,
            cursor_row: 0,
            cursor_hidden: true,
        })
    }

    /// Opens a non-raw inline live region on an output terminal (no raw mode,
    /// no paste mode).
    #[must_use]
    pub fn passive() -> Self {
        Self {
            raw: false,
            found: None,
            drawn_rows: 0,
            cursor_row: 0,
            cursor_hidden: false,
        }
    }

    /// Redraws the region in place with `lines` (already painted) and optional
    /// visible cursor at `(row, column)` relative to the top of the region.
    pub fn draw(
        &mut self,
        out: &mut impl Write,
        lines: &[String],
        cursor: Option<(usize, usize)>,
    ) -> io::Result<()> {
        let mut frame = String::new();
        frame.push_str(SYNC_BEGIN);
        frame.push_str(HIDE_CURSOR);
        frame.push('\r');
        frame.push_str(&up(self.cursor_row));
        frame.push_str(CLEAR_DOWN);
        let nl = if self.raw { "\r\n" } else { "\n" };
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                frame.push_str(nl);
            }
            frame.push_str(line);
        }
        let last_row = lines.len().saturating_sub(1);
        if let Some((row, col)) = cursor {
            let clamped_row = row.min(last_row);
            frame.push('\r');
            frame.push_str(&up(last_row.saturating_sub(clamped_row)));
            frame.push_str(&right(col));
            frame.push_str(SHOW_CURSOR);
            self.cursor_row = clamped_row;
            self.cursor_hidden = false;
        } else {
            self.cursor_row = last_row;
            self.cursor_hidden = true;
        }
        frame.push_str(SYNC_END);
        out.write_all(frame.as_bytes())?;
        out.flush()?;
        self.drawn_rows = lines.len();
        Ok(())
    }

    /// Erases the currently drawn region, restores cursor visibility if hidden,
    /// and leaves the cursor at its top row.
    pub fn clear(&mut self, out: &mut impl Write) -> io::Result<()> {
        if self.drawn_rows == 0 && !self.cursor_hidden {
            return Ok(());
        }
        let mut seq = String::new();
        if self.drawn_rows > 0 {
            seq.push('\r');
            seq.push_str(&up(self.cursor_row));
            seq.push_str(CLEAR_DOWN);
        }
        if self.cursor_hidden {
            seq.push_str(SHOW_CURSOR);
        }
        out.write_all(seq.as_bytes())?;
        out.flush()?;
        self.drawn_rows = 0;
        self.cursor_row = 0;
        self.cursor_hidden = false;
        Ok(())
    }

    /// Restores cursor visibility on `out` if hidden by an earlier [`Self::draw`].
    pub fn show_cursor_if_hidden(&mut self, out: &mut impl Write) -> io::Result<()> {
        if self.cursor_hidden {
            out.write_all(SHOW_CURSOR.as_bytes())?;
            out.flush()?;
            self.cursor_hidden = false;
        }
        Ok(())
    }

    /// Suspends the process on `Ctrl+Z` (Unix `SIGTSTP`), clearing the inline
    /// region and restoring cursor visibility (plus raw mode when interactive)
    /// before stopping, then reclaiming raw mode upon resume. No-op on Windows.
    pub fn suspend(&mut self, out: &mut impl Write) -> io::Result<()> {
        #[cfg(unix)]
        {
            self.clear(out)?;
            if self.raw {
                release_inline(true)?;
                platform::suspend_self()?;
                hold_inline()?;
                self.cursor_hidden = true;
            } else {
                platform::suspend_self()?;
            }
            Ok(())
        }
        #[cfg(not(unix))]
        {
            let _ = out;
            Ok(())
        }
    }
}

fn hold_inline() -> io::Result<()> {
    platform::enable_raw_mode()?;
    let mut out = stdout();
    let held = [PASTE_ON, HIDE_CURSOR]
        .into_iter()
        .try_for_each(|s| out.write_all(s.as_bytes()))
        .and_then(|()| out.flush());
    if let Err(err) = held {
        let _ = release_inline(true);
        return Err(err);
    }
    Ok(())
}

impl Drop for InlineRegion {
    fn drop(&mut self) {
        if self.raw {
            let _ = release_inline(true);
            if !thread::panicking()
                && let Some(found) = self.found.take()
            {
                drop(panic::take_hook());
                panic::set_hook(Box::new(move |info| found(info)));
            }
        }
    }
}

fn release_inline(raw: bool) -> io::Result<()> {
    let mut out = stdout();
    let mut steps = vec![
        out.write_all(PASTE_OFF.as_bytes()),
        out.write_all(cursor_shape(CursorShape::Default).as_bytes()),
        out.write_all(SHOW_CURSOR.as_bytes()),
        out.flush(),
    ];
    if raw {
        steps.push(platform::disable_raw_mode());
    }
    steps.into_iter().collect()
}

#[derive(Debug, Default)]
struct PauseState {
    requested: bool,
    parked: bool,
    stopped: bool,
}

#[derive(Clone)]
struct PauseGate {
    state: Arc<(Mutex<PauseState>, Condvar)>,
}

impl PauseGate {
    fn new() -> Self {
        Self {
            state: Arc::new((Mutex::new(PauseState::default()), Condvar::new())),
        }
    }

    fn is_requested(&self) -> bool {
        self.state
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .requested
    }

    fn request_pause_and_wait(&self, wake_fn: impl FnOnce()) {
        let (lock, cvar) = &*self.state;
        let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.stopped {
            return;
        }
        guard.requested = true;
        drop(guard);
        wake_fn();
        let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        while guard.requested && !guard.parked && !guard.stopped {
            guard = cvar.wait(guard).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn resume(&self) {
        let (lock, cvar) = &*self.state;
        let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        guard.requested = false;
        cvar.notify_all();
    }

    fn mark_stopped(&self) {
        let (lock, cvar) = &*self.state;
        let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        guard.stopped = true;
        guard.requested = false;
        cvar.notify_all();
    }

    /// Parks the reader thread while `requested && !stopped`. Returns `true` if
    /// the thread parked at least once.
    fn park_if_requested(&self) -> bool {
        let (lock, cvar) = &*self.state;
        let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        if !guard.requested || guard.stopped {
            return false;
        }
        guard.parked = true;
        cvar.notify_all();
        while guard.requested && !guard.stopped {
            guard = cvar.wait(guard).unwrap_or_else(PoisonError::into_inner);
        }
        guard.parked = false;
        true
    }
}

/// Thread-safe handle used to stop a running [`Reader`] cleanly from another
/// thread.
#[derive(Clone)]
pub struct StopHandle {
    stopped: Arc<AtomicBool>,
    pause: PauseGate,
    #[cfg(unix)]
    wake: Arc<Mutex<Option<std::fs::File>>>,
}

impl StopHandle {
    fn wake_reader(&self) {
        #[cfg(unix)]
        if let Ok(guard) = self.wake.lock()
            && let Some(mut file) = guard.as_ref()
        {
            let _ = file.write_all(&[1u8]);
        }
    }

    /// Signals the associated [`Reader`] thread to stop immediately.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.pause.mark_stopped();
        self.wake_reader();
    }
}

/// Background terminal input reader.
///
/// Delivers decoded [`TtyEvent`]s via a callback or channel, supports
/// synchronous [`pause`](Self::pause) / [`resume`](Self::resume) so external
/// child processes (`$VISUAL`/`$EDITOR`) never race stdin, and stops cleanly on
/// drop or when [`StopHandle::stop`] is called.
pub struct Reader {
    stop: StopHandle,
    wakeups: Arc<AtomicU64>,
    #[cfg(unix)]
    sigwinch_id: Option<signal_hook::SigId>,
    thread: Option<JoinHandle<()>>,
}

impl Reader {
    /// Spawns a reader on standard input, returning the reader and an `mpsc`
    /// receiver of [`TtyEvent`]s.
    pub fn spawn() -> io::Result<(Self, mpsc::Receiver<TtyEvent>)> {
        let (tx, rx) = mpsc::channel();
        let reader = Self::spawn_into(move |ev| {
            let _ = tx.send(ev);
        })?;
        Ok((reader, rx))
    }

    /// Spawns a reader on standard input delivering events to `sink`.
    pub fn spawn_into<F>(sink: F) -> io::Result<Self>
    where
        F: FnMut(TtyEvent) + Send + 'static,
    {
        platform::spawn_reader(sink)
    }

    /// Spawns a reader over an arbitrary Unix file descriptor (used by PTY
    /// tests and harnesses without modifying process stdin).
    #[cfg(unix)]
    pub fn spawn_from_fd<F>(
        input: std::os::fd::OwnedFd,
        initial_size: (u16, u16),
        sink: F,
    ) -> io::Result<Self>
    where
        F: FnMut(TtyEvent) + Send + 'static,
    {
        platform::spawn_reader_from_fd(input, initial_size, false, sink)
    }

    /// Pauses the reader thread and blocks until it is parked off `stdin`.
    ///
    /// Once `pause()` returns, no bytes will be read from the underlying input
    /// descriptor until [`resume`](Self::resume) is called.
    pub fn pause(&self) {
        self.stop
            .pause
            .request_pause_and_wait(|| self.stop.wake_reader());
    }

    /// Resumes a paused reader thread.
    pub fn resume(&self) {
        self.stop.pause.resume();
    }

    /// Returns a cloneable [`StopHandle`] for ending the reader externally.
    #[must_use]
    pub fn stop_handle(&self) -> StopHandle {
        self.stop.clone()
    }

    /// Returns the number of `poll` wakeups observed by the reader thread so
    /// far (used by idle-wakeup tests and benchmarks).
    #[must_use]
    pub fn wakeup_count(&self) -> u64 {
        self.wakeups.load(Ordering::Relaxed)
    }

    /// Stops the reader and waits for its thread to exit.
    pub fn shutdown(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.stop.stop();
        #[cfg(unix)]
        if let Some(sig_id) = self.sigwinch_id.take() {
            signal_hook::low_level::unregister(sig_id);
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

#[cfg(unix)]
mod platform {
    use std::fs::File;
    use std::io::{self, Read};
    use std::os::fd::{AsFd, OwnedFd};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};
    use std::thread;
    use std::time::{Duration, Instant};

    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
    use rustix::io::Errno;
    use rustix::pipe::pipe;
    use rustix::process::{Signal, getpid, kill_process};
    use rustix::termios::{OptionalActions, Termios, tcgetattr, tcgetwinsize, tcsetattr};

    use super::{PauseGate, Reader, StopHandle};
    use crate::input::TtyEvent;
    use crate::parse::{Parsed, Parser};

    const ESC_GRACE: Duration = Duration::from_millis(20);
    const MAX_READ_BATCH: usize = 64 * 1024;

    static SAVED_TERMIOS: OnceLock<Mutex<Option<Termios>>> = OnceLock::new();

    fn saved_slot() -> &'static Mutex<Option<Termios>> {
        SAVED_TERMIOS.get_or_init(|| Mutex::new(None))
    }

    pub(super) fn enable_raw_mode() -> io::Result<()> {
        let stdin = io::stdin();
        let orig = tcgetattr(&stdin).map_err(io::Error::from)?;
        let mut slot = saved_slot().lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_none() {
            *slot = Some(orig.clone());
        }
        let mut raw = orig;
        raw.make_raw();
        tcsetattr(&stdin, OptionalActions::Now, &raw).map_err(io::Error::from)
    }

    pub(super) fn disable_raw_mode() -> io::Result<()> {
        let orig = saved_slot()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(termios) = orig {
            let stdin = io::stdin();
            tcsetattr(&stdin, OptionalActions::Now, &termios).map_err(io::Error::from)?;
        }
        Ok(())
    }

    pub(super) fn terminal_size() -> io::Result<(u16, u16)> {
        let ws = tcgetwinsize(io::stdout())
            .or_else(|_| tcgetwinsize(io::stdin()))
            .or_else(|_| tcgetwinsize(io::stderr()))
            .map_err(io::Error::from)?;
        Ok((ws.ws_col, ws.ws_row))
    }

    pub(super) fn enable_mouse_capture() -> io::Result<()> {
        Ok(())
    }

    pub(super) fn disable_mouse_capture() -> io::Result<()> {
        Ok(())
    }

    pub(super) fn suspend_self() -> io::Result<()> {
        kill_process(getpid(), Signal::TSTP).map_err(io::Error::from)
    }

    fn set_nonblocking(fd: &OwnedFd) -> io::Result<()> {
        let flags = fcntl_getfl(fd).map_err(io::Error::from)?;
        fcntl_setfl(fd, flags | OFlags::NONBLOCK).map_err(io::Error::from)
    }

    pub(super) fn spawn_reader<F>(sink: F) -> io::Result<Reader>
    where
        F: FnMut(TtyEvent) + Send + 'static,
    {
        let input = io::stdin().as_fd().try_clone_to_owned()?;
        let initial_size = terminal_size().unwrap_or((80, 24));
        spawn_reader_from_fd(input, initial_size, true, sink)
    }

    pub(super) fn spawn_reader_from_fd<F>(
        input_fd: OwnedFd,
        initial_size: (u16, u16),
        register_sigwinch: bool,
        mut sink: F,
    ) -> io::Result<Reader>
    where
        F: FnMut(TtyEvent) + Send + 'static,
    {
        let (wake_read_fd, wake_write_fd) = pipe().map_err(io::Error::from)?;
        set_nonblocking(&wake_read_fd)?;
        set_nonblocking(&wake_write_fd)?;

        let sigwinch_id = if register_sigwinch {
            let sig_write = File::from(wake_write_fd.try_clone()?);
            Some(signal_hook::low_level::pipe::register(
                signal_hook::consts::SIGWINCH,
                sig_write,
            )?)
        } else {
            None
        };

        let wake_write = Arc::new(Mutex::new(Some(File::from(wake_write_fd))));
        let stopped = Arc::new(AtomicBool::new(false));
        let pause = PauseGate::new();
        let wakeups = Arc::new(AtomicU64::new(0));
        let stop = StopHandle {
            stopped: Arc::clone(&stopped),
            pause: pause.clone(),
            wake: Arc::clone(&wake_write),
        };

        let wakeups_thread = Arc::clone(&wakeups);
        let pause_thread = pause;
        let handle = thread::Builder::new()
            .name("surco-tty-reader".to_string())
            .spawn(move || {
                let mut input = File::from(input_fd);
                let mut wake_read = File::from(wake_read_fd);
                let mut parser = Parser::new();
                let mut last_size = initial_size;
                let mut saw_eof = false;
                let mut esc_deadline: Option<Instant> = None;

                while !stopped.load(Ordering::SeqCst) {
                    if pause_thread.park_if_requested() {
                        drain_pipe(&mut wake_read);
                        if register_sigwinch
                            && let Ok(size) = terminal_size()
                            && size != last_size
                        {
                            last_size = size;
                            sink(TtyEvent::Resize(size.0, size.1));
                        }
                        continue;
                    }
                    // Flush queued parsed events first.
                    while let Some(ev) = parser.pop() {
                        sink(map_parsed(ev));
                    }
                    if saw_eof && !parser.has_buffered() {
                        sink(TtyEvent::Closed);
                        break;
                    }
                    if !saw_eof && parser.needs_esc_grace() {
                        if esc_deadline.is_none() {
                            esc_deadline = Some(Instant::now() + ESC_GRACE);
                        }
                    } else {
                        esc_deadline = None;
                    }

                    let timeout = if let Some(deadline) = esc_deadline {
                        let rem = deadline.saturating_duration_since(Instant::now());
                        if rem.is_zero() {
                            parser.parse(!saw_eof, false);
                            esc_deadline = None;
                            while let Some(ev) = parser.pop() {
                                sink(map_parsed(ev));
                            }
                            continue;
                        }
                        Some(Timespec {
                            tv_sec: rem.as_secs() as i64,
                            tv_nsec: rem.subsec_nanos() as i64,
                        })
                    } else {
                        None
                    };

                    let mut fds = [
                        PollFd::new(&input, PollFlags::IN),
                        PollFd::new(&wake_read, PollFlags::IN),
                    ];
                    match poll(&mut fds, timeout.as_ref()) {
                        Err(Errno::INTR) => continue,
                        Err(_) => {
                            sink(TtyEvent::Closed);
                            break;
                        }
                        Ok(0) => {
                            wakeups_thread.fetch_add(1, Ordering::Relaxed);
                            if esc_deadline.is_some() {
                                parser.parse(!saw_eof, false);
                                esc_deadline = None;
                            }
                            continue;
                        }
                        Ok(_) => {
                            wakeups_thread.fetch_add(1, Ordering::Relaxed);
                            let in_rev = fds[0].revents();
                            let wake_rev = fds[1].revents();

                            if wake_rev.contains(PollFlags::IN) {
                                drain_pipe(&mut wake_read);
                                if stopped.load(Ordering::SeqCst) {
                                    break;
                                }
                                if pause_thread.is_requested() {
                                    // Yield immediately without touching input_fd so
                                    // child processes never lose keystrokes.
                                    continue;
                                }
                                if register_sigwinch
                                    && let Ok(size) = terminal_size()
                                    && size != last_size
                                {
                                    last_size = size;
                                    sink(TtyEvent::Resize(size.0, size.1));
                                }
                            }

                            if pause_thread.is_requested() {
                                continue;
                            }

                            if in_rev.contains(PollFlags::IN) {
                                drain_input(&mut input, &mut parser, &mut saw_eof);
                                parser.parse(!saw_eof, !saw_eof);
                                if !saw_eof && parser.needs_esc_grace() && !parser.has_queued() {
                                    if esc_deadline.is_none() {
                                        esc_deadline = Some(Instant::now() + ESC_GRACE);
                                    }
                                } else {
                                    esc_deadline = None;
                                }
                            } else if in_rev
                                .intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL)
                            {
                                saw_eof = true;
                                parser.parse(false, false);
                                esc_deadline = None;
                            }
                        }
                    }
                }
                pause_thread.mark_stopped();
            })?;

        Ok(Reader {
            stop,
            wakeups,
            sigwinch_id,
            thread: Some(handle),
        })
    }

    fn map_parsed(ev: Parsed) -> TtyEvent {
        match ev {
            Parsed::Key(k) => TtyEvent::Key(k),
            Parsed::Mouse(m) => TtyEvent::Mouse(m),
            Parsed::Paste(t) => TtyEvent::Paste(t),
            Parsed::FocusGained => TtyEvent::FocusGained,
            Parsed::FocusLost => TtyEvent::FocusLost,
            Parsed::Suspend => TtyEvent::Suspend,
        }
    }

    fn drain_pipe(pipe: &mut File) {
        let mut buf = [0u8; 64];
        while matches!(pipe.read(&mut buf), Ok(n) if n > 0) {}
    }

    fn drain_input(input: &mut File, parser: &mut Parser, saw_eof: &mut bool) {
        let mut tmp = [0u8; 4096];
        let mut total = 0usize;
        loop {
            match input.read(&mut tmp) {
                Ok(0) => {
                    *saw_eof = true;
                    break;
                }
                Ok(n) => {
                    parser.push_bytes(&tmp[..n]);
                    total += n;
                    if total >= MAX_READ_BATCH {
                        break;
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    *saw_eof = true;
                    break;
                }
            }

            let zero = Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            let mut fds = [PollFd::new(&*input, PollFlags::IN)];
            let ready = loop {
                match poll(&mut fds, Some(&zero)) {
                    Err(Errno::INTR) => continue,
                    Ok(0) | Err(_) => break false,
                    Ok(_) => {
                        let rev = fds[0].revents();
                        if rev.contains(PollFlags::IN) {
                            break true;
                        }
                        if rev.intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL) {
                            *saw_eof = true;
                        }
                        break false;
                    }
                }
            };
            if !ready {
                break;
            }
        }
    }
}

#[cfg(not(unix))]
mod platform {
    use std::io;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::thread;
    use std::time::Duration;

    use crossterm::event::{
        DisableMouseCapture, EnableMouseCapture, Event as CtEvent, KeyCode as CtKeyCode,
        KeyEvent as CtKeyEvent, KeyEventKind, KeyModifiers as CtModifiers,
        MouseButton as CtMouseButton, MouseEvent as CtMouseEvent, MouseEventKind as CtMouseKind,
    };

    use super::{PauseGate, Reader, StopHandle};
    use crate::input::{
        KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseKind, TtyEvent,
    };

    const WINDOWS_POLL_SLICE: Duration = Duration::from_millis(25);
    const MAX_PASTE_BYTES: usize = 1024 * 1024;

    pub(super) fn enable_raw_mode() -> io::Result<()> {
        crossterm::terminal::enable_raw_mode()
    }

    pub(super) fn disable_raw_mode() -> io::Result<()> {
        crossterm::terminal::disable_raw_mode()
    }

    pub(super) fn enable_mouse_capture() -> io::Result<()> {
        crossterm::execute!(io::stdout(), EnableMouseCapture)
    }

    pub(super) fn disable_mouse_capture() -> io::Result<()> {
        crossterm::execute!(io::stdout(), DisableMouseCapture)
    }

    pub(super) fn terminal_size() -> io::Result<(u16, u16)> {
        crossterm::terminal::size()
    }

    pub(super) fn spawn_reader<F>(mut sink: F) -> io::Result<Reader>
    where
        F: FnMut(TtyEvent) + Send + 'static,
    {
        let stopped = Arc::new(AtomicBool::new(false));
        let pause = PauseGate::new();
        let wakeups = Arc::new(AtomicU64::new(0));
        let stop = StopHandle {
            stopped: Arc::clone(&stopped),
            pause: pause.clone(),
        };
        let wakeups_thread = Arc::clone(&wakeups);
        let pause_thread = pause;
        let handle = thread::Builder::new()
            .name("surco-tty-reader".to_string())
            .spawn(move || {
                while !stopped.load(Ordering::SeqCst) {
                    if pause_thread.park_if_requested() {
                        continue;
                    }
                    match crossterm::event::poll(WINDOWS_POLL_SLICE) {
                        Ok(false) => {
                            wakeups_thread.fetch_add(1, Ordering::Relaxed);
                        }
                        Ok(true) => {
                            wakeups_thread.fetch_add(1, Ordering::Relaxed);
                            if pause_thread.is_requested() || stopped.load(Ordering::SeqCst) {
                                continue;
                            }
                            match crossterm::event::read() {
                                Ok(ev) => {
                                    if let Some(mapped) = map_crossterm(ev) {
                                        sink(mapped);
                                    }
                                }
                                Err(_) => {
                                    sink(TtyEvent::Closed);
                                    break;
                                }
                            }
                        }
                        Err(_) => {
                            sink(TtyEvent::Closed);
                            break;
                        }
                    }
                }
                pause_thread.mark_stopped();
            })?;
        Ok(Reader {
            stop,
            wakeups,
            thread: Some(handle),
        })
    }

    fn map_mods(ct: CtModifiers) -> KeyModifiers {
        let mut mods = KeyModifiers::NONE;
        if ct.contains(CtModifiers::SHIFT) {
            mods |= KeyModifiers::SHIFT;
        }
        if ct.contains(CtModifiers::CONTROL) {
            mods |= KeyModifiers::CONTROL;
        }
        if ct.contains(CtModifiers::ALT) {
            mods |= KeyModifiers::ALT;
        }
        if ct.contains(CtModifiers::SUPER) {
            mods |= KeyModifiers::SUPER;
        }
        mods
    }

    fn cap_utf8_paste(mut text: String) -> String {
        if text.len() <= MAX_PASTE_BYTES {
            return text;
        }
        let mut cut = MAX_PASTE_BYTES;
        while cut > 0 && !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        text
    }

    fn map_crossterm(ev: CtEvent) -> Option<TtyEvent> {
        match ev {
            CtEvent::Key(key) => map_key(key),
            CtEvent::Mouse(mouse) => map_mouse(mouse).map(TtyEvent::Mouse),
            CtEvent::Paste(text) => Some(TtyEvent::Paste(cap_utf8_paste(text))),
            CtEvent::Resize(cols, rows) => Some(TtyEvent::Resize(cols, rows)),
            CtEvent::FocusGained => Some(TtyEvent::FocusGained),
            CtEvent::FocusLost => Some(TtyEvent::FocusLost),
        }
    }

    fn map_key(key: CtKeyEvent) -> Option<TtyEvent> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        let mods = map_mods(key.modifiers);
        let code = match key.code {
            CtKeyCode::Char(ch) if !ch.is_control() => KeyCode::Char(ch),
            CtKeyCode::Enter => KeyCode::Enter,
            CtKeyCode::Esc => KeyCode::Esc,
            CtKeyCode::Tab => KeyCode::Tab,
            CtKeyCode::BackTab => return Some(TtyEvent::Key(KeyEvent::plain(KeyCode::BackTab))),
            CtKeyCode::Backspace => KeyCode::Backspace,
            CtKeyCode::Delete => KeyCode::Delete,
            CtKeyCode::Insert => KeyCode::Insert,
            CtKeyCode::Home => KeyCode::Home,
            CtKeyCode::End => KeyCode::End,
            CtKeyCode::PageUp => KeyCode::PageUp,
            CtKeyCode::PageDown => KeyCode::PageDown,
            CtKeyCode::Up => KeyCode::Up,
            CtKeyCode::Down => KeyCode::Down,
            CtKeyCode::Left => KeyCode::Left,
            CtKeyCode::Right => KeyCode::Right,
            CtKeyCode::F(n @ 1..=12) => KeyCode::F(n),
            _ => return None,
        };
        let ev = KeyEvent::new(code, mods);
        if ev.is_ctrl_z() {
            return Some(TtyEvent::Suspend);
        }
        if code == KeyCode::Tab && mods == KeyModifiers::SHIFT {
            return Some(TtyEvent::Key(KeyEvent::plain(KeyCode::BackTab)));
        }
        // Windows AltGr (`CONTROL | ALT`) or plain `SHIFT` with printable character -> plain Char.
        if let KeyCode::Char(ch) = code
            && (mods == KeyModifiers::SHIFT || mods == (KeyModifiers::CONTROL | KeyModifiers::ALT))
        {
            return Some(TtyEvent::Key(KeyEvent::plain(KeyCode::Char(ch))));
        }
        Some(TtyEvent::Key(ev))
    }

    fn map_button(btn: CtMouseButton) -> MouseButton {
        match btn {
            CtMouseButton::Left => MouseButton::Left,
            CtMouseButton::Right => MouseButton::Right,
            CtMouseButton::Middle => MouseButton::Middle,
        }
    }

    fn map_mouse(mouse: CtMouseEvent) -> Option<MouseEvent> {
        let (kind, button) = match mouse.kind {
            CtMouseKind::Down(b) => (MouseKind::Down, Some(map_button(b))),
            CtMouseKind::Up(b) => (MouseKind::Up, Some(map_button(b))),
            CtMouseKind::Drag(b) => (MouseKind::Drag, Some(map_button(b))),
            CtMouseKind::Moved => (MouseKind::Move, None),
            CtMouseKind::ScrollUp => (MouseKind::ScrollUp, None),
            CtMouseKind::ScrollDown => (MouseKind::ScrollDown, None),
            CtMouseKind::ScrollLeft | CtMouseKind::ScrollRight => return None,
        };
        Some(MouseEvent {
            kind,
            button,
            col: mouse.column,
            row: mouse.row,
            modifiers: map_mods(mouse.modifiers),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_terminal_teardown_never_pops_kitty_when_not_enabled() {
        let default_opts = RawOptions::default();
        let enter = build_enter_sequences(default_opts);
        assert!(enter.contains(ALT_SCREEN_ON));
        assert!(enter.contains(PASTE_ON));
        assert!(!enter.contains(KITTY_KEYBOARD_ON));
        assert!(!enter.contains(SGR_MOUSE_ON));
        assert!(!enter.contains(FOCUS_EVENTS_ON));

        let leave = build_leave_sequences(ActiveModes {
            raw_mode: true,
            alt_screen: true,
            kitty_keyboard: false,
            sgr_mouse: false,
            focus_events: false,
            bracketed_paste: true,
            cursor_hidden: true,
        });
        assert!(!leave.contains(KITTY_KEYBOARD_OFF));
        assert!(!leave.contains(SGR_MOUSE_OFF));
        assert!(!leave.contains(FOCUS_EVENTS_OFF));
        assert!(leave.contains(PASTE_OFF));
        assert!(leave.contains(cursor_shape(CursorShape::Default)));
        assert!(leave.contains(SHOW_CURSOR));
    }

    #[test]
    fn raw_terminal_teardown_pops_every_enabled_protocol() {
        let all_opts = RawOptions::default()
            .kitty_keyboard(true)
            .sgr_mouse(true)
            .focus_events(true);
        let enter = build_enter_sequences(all_opts);
        assert!(enter.contains(KITTY_KEYBOARD_ON));
        assert!(enter.contains(SGR_MOUSE_ON));
        assert!(enter.contains(FOCUS_EVENTS_ON));

        let leave = build_leave_sequences(ActiveModes {
            raw_mode: true,
            alt_screen: true,
            kitty_keyboard: true,
            sgr_mouse: true,
            focus_events: true,
            bracketed_paste: true,
            cursor_hidden: true,
        });
        assert!(leave.contains(KITTY_KEYBOARD_OFF));
        assert!(leave.contains(SGR_MOUSE_OFF));
        assert!(leave.contains(FOCUS_EVENTS_OFF));
        assert!(leave.contains(PASTE_OFF));
        assert!(leave.contains(ALT_SCROLL_OFF));
        assert!(leave.contains(cursor_shape(CursorShape::Default)));
        assert!(leave.contains(SHOW_CURSOR));
    }

    #[cfg(unix)]
    #[test]
    fn reader_pause_and_resume_yields_fd_without_stealing_bytes() {
        use std::io::Read;
        use std::time::Duration;

        let (read_fd, write_fd) = rustix::pipe::pipe().expect("pipe");
        let consumer_fd = read_fd.try_clone().expect("clone read fd");
        let mut writer = std::fs::File::from(write_fd);
        let mut consumer = std::fs::File::from(consumer_fd);

        let (tx, rx) = mpsc::channel();
        let reader = Reader::spawn_from_fd(read_fd, (80, 24), move |ev| {
            let _ = tx.send(ev);
        })
        .expect("spawn reader");

        writer.write_all(b"a").expect("write a");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(TtyEvent::Key(crate::input::KeyEvent::plain(
                crate::input::KeyCode::Char('a')
            )))
        );

        // Pause reader: bytes written now must NOT be stolen by the reader thread.
        reader.pause();
        writer.write_all(b"editor").expect("write editor");
        thread::sleep(Duration::from_millis(30));
        assert!(
            rx.try_recv().is_err(),
            "paused reader must not consume bytes meant for a child process"
        );

        let mut stolen_check = [0u8; 6];
        consumer
            .read_exact(&mut stolen_check)
            .expect("child process reads all bytes untouched");
        assert_eq!(&stolen_check, b"editor");

        // Resume reader: subsequent input flows normally again, including SGR mouse + focus.
        reader.resume();
        writer
            .write_all(b"\x1b[I\x1b[<0;4;2Mb")
            .expect("write resumed");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(TtyEvent::FocusGained)
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(TtyEvent::Mouse(crate::input::MouseEvent {
                kind: crate::input::MouseKind::Down,
                button: Some(crate::input::MouseButton::Left),
                col: 3,
                row: 1,
                modifiers: crate::input::KeyModifiers::NONE,
            }))
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(TtyEvent::Key(crate::input::KeyEvent::plain(
                crate::input::KeyCode::Char('b')
            )))
        );

        // Dropping while paused must shut down cleanly without deadlocking.
        reader.pause();
        reader.shutdown();
    }
}
