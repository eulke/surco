//! Terminal host abstraction, live `crossterm` backend, deterministic
//! [`MockHost`], RAII [`TerminalGuard`], and panic/process [`restore_terminal`].

use std::collections::VecDeque;
use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use surco_core::{Look, Stroke, Theme};

use super::keys::to_stroke;
use crate::env::TerminalEnv;
use crate::paint::{
    ALT_SCREEN_OFF, ALT_SCREEN_ON, ALT_SCROLL_OFF, ALT_SCROLL_ON, ColorWhen, HIDE_CURSOR, HOME,
    PASTE_OFF, PASTE_ON, SHOW_CURSOR,
};

type PanicHook = Box<dyn Fn(&std::panic::PanicHookInfo<'_>) + Send + Sync>;

#[derive(Clone)]
struct RestoreFlags {
    raw: bool,
    alt: bool,
    hidden: Arc<AtomicBool>,
}

static RESTORE_STATE: Mutex<Option<RestoreFlags>> = Mutex::new(None);
static PREVIOUS_PANIC_HOOK: Mutex<Option<PanicHook>> = Mutex::new(None);

fn install_panic_hook() {
    let mut slot = PREVIOUS_PANIC_HOOK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if slot.is_some() {
        return;
    }
    let prev = std::panic::take_hook();
    *slot = Some(prev);
    std::panic::set_hook(Box::new(|info| {
        restore_terminal();
        let guard = PREVIOUS_PANIC_HOOK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(prev) = guard.as_ref() {
            prev(info);
        }
    }));
}

fn update_restore_state(raw: bool, alt: bool, hidden: &Arc<AtomicBool>) {
    let mut slot = RESTORE_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    if !raw && !alt && !hidden.load(Ordering::Acquire) {
        *slot = None;
    } else {
        *slot = Some(RestoreFlags {
            raw,
            alt,
            hidden: Arc::clone(hidden),
        });
    }
}

/// Restores terminal state (bracketed paste off, alternate screen off, visible
/// cursor, and raw mode disabled) if a [`CrosstermHost`] left it active.
///
/// Safe and idempotent to call from signal handlers, exit paths, or panic hooks
/// (including `panic = "abort"` release builds).
pub fn restore_terminal() {
    let Some(state) = RESTORE_STATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    else {
        return;
    };

    let mut stderr = io::stderr().lock();
    if state.raw {
        let _ = stderr.write_all(PASTE_OFF.as_bytes());
    }
    if state.alt {
        let _ = stderr.write_all(ALT_SCROLL_OFF.as_bytes());
        let _ = stderr.write_all(ALT_SCREEN_OFF.as_bytes());
    }
    if state.hidden.swap(false, Ordering::AcqRel) {
        let _ = stderr.write_all(SHOW_CURSOR.as_bytes());
    }
    let _ = stderr.flush();
    drop(stderr);

    if state.raw {
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

/// Input or resize event delivered by a [`PromptHost`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEvent {
    /// A translated keystroke.
    Stroke(Stroke),
    /// Bracketed-paste payload.
    Paste(String),
    /// Terminal viewport resized to `(columns, rows)`.
    Resize { columns: usize, rows: usize },
}

/// Terminal I/O backend driving inline prompts and live regions.
///
/// Implemented by [`CrosstermHost`] for live terminals and [`MockHost`] for
/// headless tests and golden verification.
pub trait PromptHost {
    /// Returns `true` when both input and output are interactive terminals
    /// capable of hosting raw-mode prompts.
    fn is_attended(&self) -> bool;

    /// Builds a [`Look`] configured for `columns` cells.
    fn look(&self, columns: usize) -> Look;

    /// Returns the current terminal size `(columns, rows)`.
    fn size(&self) -> io::Result<(usize, usize)>;

    /// Enables raw mode and bracketed paste.
    fn enter_raw(&mut self) -> io::Result<()>;

    /// Disables raw mode and bracketed paste, restoring the cursor.
    fn leave_raw(&mut self) -> io::Result<()>;

    /// Enters the alternate screen and alternate scroll mode.
    fn enter_alt_screen(&mut self) -> io::Result<()>;

    /// Leaves the alternate screen and restores alternate scroll mode.
    fn leave_alt_screen(&mut self) -> io::Result<()>;

    /// Drains any unread buffered input events before a prompt or step change.
    fn discard_pending(&mut self) -> io::Result<()>;

    /// Waits up to `timeout` for the next [`HostEvent`], returning `Ok(None)` on
    /// timeout.
    fn poll_event(&mut self, timeout: Duration) -> io::Result<Option<HostEvent>>;

    /// Writes raw ANSI/text bytes to the prompt output stream.
    fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()>;

    /// Flushes buffered bytes to the underlying output stream.
    fn flush(&mut self) -> io::Result<()>;

    /// Emits a finished line followed by a newline to scrollback.
    fn emit_line(&mut self, line: &str) -> io::Result<()>;

    /// Returns `SHOW_CURSOR` or `HIDE_CURSOR` only when cursor visibility
    /// actually changes, avoiding duplicate control escapes.
    fn cursor_escape(&self, shown: bool) -> &'static str;

    /// Returns `true` when an external cancellation signal has requested stop.
    fn should_stop(&self) -> bool {
        false
    }

    /// Returns an optional explicit [`Theme`] used when painting output lines.
    fn theme(&self) -> Option<&Theme> {
        None
    }
}

/// RAII guard restoring raw mode (and alternate screen if entered via this
/// guard) when dropped.
pub struct TerminalGuard<'a, H: PromptHost + ?Sized> {
    host: &'a mut H,
    raw_entered: bool,
    alt_entered: bool,
}

impl<'a, H: PromptHost + ?Sized> TerminalGuard<'a, H> {
    /// Enters raw mode on `host` and returns a guard that leaves raw mode on
    /// [`Drop`].
    pub fn raw(host: &'a mut H) -> io::Result<Self> {
        let mut guard = Self {
            host,
            raw_entered: false,
            alt_entered: false,
        };
        guard.host.enter_raw()?;
        guard.raw_entered = true;
        Ok(guard)
    }

    /// Enters the alternate screen on `host` while this guard is held.
    pub fn enter_alt(&mut self) -> io::Result<()> {
        if !self.alt_entered {
            self.host.enter_alt_screen()?;
            self.alt_entered = true;
        }
        Ok(())
    }

    /// Leaves the alternate screen early if entered via this guard.
    pub fn leave_alt(&mut self) -> io::Result<()> {
        if self.alt_entered {
            self.alt_entered = false;
            self.host.leave_alt_screen()?;
        }
        Ok(())
    }

    /// Returns a mutable reference to the underlying [`PromptHost`].
    pub fn host_mut(&mut self) -> &mut H {
        self.host
    }
}

impl<H: PromptHost + ?Sized> Drop for TerminalGuard<'_, H> {
    fn drop(&mut self) {
        if self.alt_entered {
            self.alt_entered = false;
            let _ = self.host.leave_alt_screen();
        }
        if self.raw_entered {
            self.raw_entered = false;
            let _ = self.host.leave_raw();
        }
    }
}

#[cfg(unix)]
const STDERR_SIZE_TTL: Duration = Duration::from_millis(500);

#[cfg(unix)]
fn probe_fd_alive(fd: std::os::fd::BorrowedFd<'_>, ignore_ebadf: bool) -> io::Result<()> {
    use std::fs::File;
    const EBADF: i32 = 9;
    let cloned = fd.try_clone_to_owned()?;
    let mut file = File::from(cloned);
    match file.write(&[]) {
        Ok(_) => Ok(()),
        Err(err)
            if ignore_ebadf
                && (err.kind() == io::ErrorKind::PermissionDenied
                    || err.raw_os_error() == Some(EBADF)) =>
        {
            Ok(())
        }
        Err(err) => Err(err),
    }
}

#[cfg(unix)]
fn poll_stdin_alive(fd: std::os::fd::BorrowedFd<'_>) -> io::Result<()> {
    use nix::errno::Errno;
    use nix::poll::{PollFd, PollFlags, PollTimeout, poll};

    let mut fds = [PollFd::new(fd, PollFlags::POLLIN)];
    loop {
        match poll(&mut fds, PollTimeout::ZERO) {
            Ok(_) => {
                let revents = fds[0].revents().unwrap_or(PollFlags::empty());
                if revents.intersects(PollFlags::POLLHUP | PollFlags::POLLERR | PollFlags::POLLNVAL)
                {
                    return Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "terminal input closed",
                    ));
                }
                return Ok(());
            }
            Err(Errno::EINTR) => continue,
            Err(err) => return Err(io::Error::from(err)),
        }
    }
}

#[cfg(unix)]
fn ensure_tty_alive() -> io::Result<()> {
    use std::os::fd::AsFd;
    if io::stderr().is_terminal() {
        probe_fd_alive(io::stderr().as_fd(), false)?;
    }
    if io::stdin().is_terminal() {
        poll_stdin_alive(io::stdin().as_fd())?;
        probe_fd_alive(io::stdin().as_fd(), true)?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn ensure_tty_alive() -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn stderr_tty_size() -> Option<(usize, usize)> {
    use std::os::fd::AsFd;
    use std::process::{Command, Stdio};

    let cloned = io::stderr().as_fd().try_clone_to_owned().ok()?;
    let output = Command::new("stty")
        .arg("size")
        .stdin(Stdio::from(cloned))
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = std::str::from_utf8(&output.stdout).ok()?;
    let mut parts = text.split_whitespace();
    let rows: usize = parts.next()?.parse().ok()?;
    let cols: usize = parts.next()?.parse().ok()?;
    (cols > 0 && rows > 0).then_some((cols, rows))
}

/// Live terminal backend powered by `crossterm`, writing inline prompts to
/// `stderr` while keeping `stdout` clean for structured command output.
pub struct CrosstermHost {
    env: TerminalEnv,
    color_when: ColorWhen,
    theme: Option<Theme>,
    stdin_tty: bool,
    stderr_tty: bool,
    raw_active: AtomicBool,
    alt_active: AtomicBool,
    hidden: Arc<AtomicBool>,
    cached_stderr_size: Mutex<Option<(Instant, (usize, usize))>>,
    stop: Option<Arc<AtomicBool>>,
}

impl CrosstermHost {
    /// Detects terminal capabilities from the environment and opens a host on
    /// `stdin` / `stderr`.
    #[must_use]
    pub fn detect() -> Self {
        Self::new(TerminalEnv::detect())
    }

    /// Creates a host using a pre-detected [`TerminalEnv`].
    #[must_use]
    pub fn new(env: TerminalEnv) -> Self {
        Self {
            stdin_tty: io::stdin().is_terminal(),
            stderr_tty: env.is_stderr_tty(),
            env,
            color_when: ColorWhen::Auto,
            theme: None,
            raw_active: AtomicBool::new(false),
            alt_active: AtomicBool::new(false),
            hidden: Arc::new(AtomicBool::new(false)),
            cached_stderr_size: Mutex::new(None),
            stop: None,
        }
    }

    /// Overrides the detected `stdin`/`stderr` TTY flags (useful in tests).
    #[must_use]
    pub const fn with_tty(mut self, stdin_tty: bool, stderr_tty: bool) -> Self {
        self.stdin_tty = stdin_tty;
        self.stderr_tty = stderr_tty;
        self
    }

    /// Sets the [`ColorWhen`] policy used by [`PromptHost::look`].
    #[must_use]
    pub const fn with_color(mut self, when: ColorWhen) -> Self {
        self.color_when = when;
        self
    }

    /// Binds an explicit [`Theme`] used when painting lines.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = Some(theme);
        self
    }

    /// Attaches an external cancellation flag polled by [`PromptHost::should_stop`].
    #[must_use]
    pub fn with_stop(mut self, stop: Arc<AtomicBool>) -> Self {
        self.stop = Some(stop);
        self
    }

    /// Returns the underlying [`TerminalEnv`].
    #[must_use]
    pub const fn env(&self) -> &TerminalEnv {
        &self.env
    }

    fn sync_restore_state(&self) {
        update_restore_state(
            self.raw_active.load(Ordering::Acquire),
            self.alt_active.load(Ordering::Acquire),
            &self.hidden,
        );
    }
}

impl Default for CrosstermHost {
    fn default() -> Self {
        Self::detect()
    }
}

impl Drop for CrosstermHost {
    fn drop(&mut self) {
        if self.alt_active.load(Ordering::Acquire) {
            let _ = self.leave_alt_screen();
        }
        if self.raw_active.load(Ordering::Acquire) {
            let _ = self.leave_raw();
        }
        if self.hidden.swap(false, Ordering::AcqRel) {
            let mut stderr = io::stderr().lock();
            let _ = stderr.write_all(SHOW_CURSOR.as_bytes());
            let _ = stderr.flush();
            drop(stderr);
            self.sync_restore_state();
        }
    }
}

impl PromptHost for CrosstermHost {
    fn is_attended(&self) -> bool {
        self.stdin_tty && self.stderr_tty && !self.env.is_dumb()
    }

    fn look(&self, columns: usize) -> Look {
        self.env.row_look(self.stderr_tty, columns, self.color_when)
    }

    fn size(&self) -> io::Result<(usize, usize)> {
        #[cfg(unix)]
        if !io::stdout().is_terminal() && io::stderr().is_terminal() {
            {
                let cache = self
                    .cached_stderr_size
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if let Some((at, size)) = *cache
                    && at.elapsed() < STDERR_SIZE_TTL
                {
                    return Ok(size);
                }
            }
            if let Some(size) = stderr_tty_size() {
                let mut cache = self
                    .cached_stderr_size
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                *cache = Some((Instant::now(), size));
                return Ok(size);
            }
        }
        if let Ok((cols, rows)) = crossterm::terminal::size()
            && cols > 0
            && rows > 0
        {
            return Ok((usize::from(cols), usize::from(rows)));
        }
        Ok((self.env.columns().unwrap_or(80), 24))
    }

    fn enter_raw(&mut self) -> io::Result<()> {
        if self.raw_active.load(Ordering::Acquire) {
            return Ok(());
        }
        ensure_tty_alive()?;
        install_panic_hook();
        crossterm::terminal::enable_raw_mode()?;
        self.raw_active.store(true, Ordering::Release);
        self.sync_restore_state();
        if let Err(err) = self
            .write_bytes(PASTE_ON.as_bytes())
            .and_then(|()| self.flush())
        {
            let _ = self.leave_raw();
            return Err(err);
        }
        Ok(())
    }

    fn leave_raw(&mut self) -> io::Result<()> {
        if !self.raw_active.swap(false, Ordering::AcqRel) {
            return Ok(());
        }
        let cursor = self.cursor_escape(true);
        let mut stderr = io::stderr().lock();
        let write_res = stderr
            .write_all(PASTE_OFF.as_bytes())
            .and_then(|()| stderr.write_all(cursor.as_bytes()))
            .and_then(|()| stderr.flush());
        drop(stderr);
        let raw_res = crossterm::terminal::disable_raw_mode();
        self.sync_restore_state();
        write_res.and(raw_res)
    }

    fn enter_alt_screen(&mut self) -> io::Result<()> {
        if self.alt_active.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        self.sync_restore_state();
        let mut stderr = io::stderr().lock();
        let res = stderr
            .write_all(ALT_SCREEN_ON.as_bytes())
            .and_then(|()| stderr.write_all(ALT_SCROLL_ON.as_bytes()))
            .and_then(|()| stderr.write_all(HOME.as_bytes()))
            .and_then(|()| stderr.flush());
        if res.is_err() {
            self.alt_active.store(false, Ordering::Release);
            self.sync_restore_state();
        }
        res
    }

    fn leave_alt_screen(&mut self) -> io::Result<()> {
        if !self.alt_active.swap(false, Ordering::AcqRel) {
            return Ok(());
        }
        let mut stderr = io::stderr().lock();
        let res = stderr
            .write_all(ALT_SCROLL_OFF.as_bytes())
            .and_then(|()| stderr.write_all(ALT_SCREEN_OFF.as_bytes()))
            .and_then(|()| stderr.flush());
        drop(stderr);
        self.sync_restore_state();
        res
    }

    fn discard_pending(&mut self) -> io::Result<()> {
        const MAX_DISCARD_EVENTS: usize = 4096;
        for _ in 0..MAX_DISCARD_EVENTS {
            ensure_tty_alive()?;
            if !crossterm::event::poll(Duration::ZERO)? {
                break;
            }
            ensure_tty_alive()?;
            let _ = crossterm::event::read()?;
        }
        Ok(())
    }

    fn poll_event(&mut self, timeout: Duration) -> io::Result<Option<HostEvent>> {
        const POLL_SLICE: Duration = Duration::from_millis(10);
        let deadline = Instant::now().checked_add(timeout);
        let ev = loop {
            if self.should_stop() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "prompt stopped"));
            }
            // Probe TTY liveness in short slices instead of blocking inside
            // crossterm::event::poll(timeout): crossterm 0.29's unix mio source
            // loops forever on Ok(0)/EIO if the PTY master closes mid-poll.
            ensure_tty_alive()?;
            if crossterm::event::poll(Duration::ZERO)? {
                ensure_tty_alive()?;
                break crossterm::event::read()?;
            }
            let remaining = deadline.map_or(Duration::MAX, |end| {
                end.saturating_duration_since(Instant::now())
            });
            if remaining.is_zero() {
                return Ok(None);
            }
            std::thread::sleep(remaining.min(POLL_SLICE));
        };
        let mut mapped = to_stroke(&ev);
        if let Some(HostEvent::Resize { columns, rows }) = &mut mapped {
            if !io::stdout().is_terminal() && io::stderr().is_terminal() {
                {
                    let mut cache = self
                        .cached_stderr_size
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    *cache = None;
                }
                #[cfg(unix)]
                if let Some((cols, row_count)) = stderr_tty_size() {
                    let mut cache = self
                        .cached_stderr_size
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    *cache = Some((Instant::now(), (cols, row_count)));
                    *columns = cols;
                    *rows = row_count;
                }
            } else if *columns > 0 && *rows > 0 {
                let mut cache = self
                    .cached_stderr_size
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                *cache = Some((Instant::now(), (*columns, *rows)));
            }
        }
        Ok(mapped)
    }

    fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut stderr = io::stderr().lock();
        stderr.write_all(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut stderr = io::stderr().lock();
        stderr.flush()
    }

    fn emit_line(&mut self, line: &str) -> io::Result<()> {
        let mut stderr = io::stderr().lock();
        stderr.write_all(line.as_bytes())?;
        stderr.write_all(b"\n")?;
        stderr.flush()
    }

    fn cursor_escape(&self, shown: bool) -> &'static str {
        match (shown, self.hidden.swap(!shown, Ordering::AcqRel)) {
            (true, true) => {
                self.sync_restore_state();
                SHOW_CURSOR
            }
            (false, false) => {
                install_panic_hook();
                self.sync_restore_state();
                HIDE_CURSOR
            }
            _ => "",
        }
    }

    fn should_stop(&self) -> bool {
        self.stop
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    fn theme(&self) -> Option<&Theme> {
        self.theme.as_ref()
    }
}

/// Deterministic in-memory [`PromptHost`] for unit tests and headless
/// interactive drivers.
#[derive(Debug)]
pub struct MockHost {
    size: (usize, usize),
    look: Look,
    theme: Option<Theme>,
    attended: bool,
    pending: VecDeque<HostEvent>,
    events: VecDeque<HostEvent>,
    eof_on_empty: bool,
    output: Vec<u8>,
    scrollback: Vec<String>,
    hidden: AtomicBool,
    raw_active: bool,
    alt_active: bool,
    enter_raw_count: usize,
    leave_raw_count: usize,
    enter_alt_count: usize,
    leave_alt_count: usize,
    discard_count: usize,
    stop: Arc<AtomicBool>,
}

impl MockHost {
    /// Creates an attended [`MockHost`] of `columns` by `rows` with
    /// [`Look::plain`] at `columns` width.
    #[must_use]
    pub fn new(columns: usize, rows: usize) -> Self {
        let mut look = Look::plain();
        look.width = surco_core::Width::row(columns, None);
        Self {
            size: (columns, rows),
            look,
            theme: None,
            attended: true,
            pending: VecDeque::new(),
            events: VecDeque::new(),
            eof_on_empty: false,
            output: Vec::new(),
            scrollback: Vec::new(),
            hidden: AtomicBool::new(false),
            raw_active: false,
            alt_active: false,
            enter_raw_count: 0,
            leave_raw_count: 0,
            enter_alt_count: 0,
            leave_alt_count: 0,
            discard_count: 0,
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Configures the base [`Look`] returned by [`PromptHost::look`].
    #[must_use]
    pub fn with_look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    /// Configures an explicit [`Theme`] returned by [`PromptHost::theme`].
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = Some(theme);
        self
    }

    /// Controls whether [`PromptHost::is_attended`] returns `true`.
    #[must_use]
    pub const fn with_attended(mut self, attended: bool) -> Self {
        self.attended = attended;
        self
    }

    /// Attaches an external cancellation flag.
    #[must_use]
    pub fn with_stop(mut self, stop: Arc<AtomicBool>) -> Self {
        self.stop = stop;
        self
    }

    /// Controls whether [`PromptHost::poll_event`] returns
    /// [`io::ErrorKind::UnexpectedEof`] once the scripted queue drains instead
    /// of returning `Ok(None)`.
    #[must_use]
    pub const fn with_eof_on_empty(mut self, eof_on_empty: bool) -> Self {
        self.eof_on_empty = eof_on_empty;
        self
    }

    /// Queues a pre-prompt pending [`HostEvent`] cleared by initial
    /// [`PromptHost::discard_pending`].
    pub fn push_pending_event(&mut self, event: HostEvent) {
        self.pending.push_back(event);
    }

    /// Queues pre-prompt pending [`Stroke`]s cleared by initial
    /// [`PromptHost::discard_pending`].
    pub fn push_pending_strokes(&mut self, strokes: impl IntoIterator<Item = Stroke>) {
        for stroke in strokes {
            self.pending.push_back(HostEvent::Stroke(stroke));
        }
    }

    /// Appends a single scripted [`HostEvent`].
    pub fn push_event(&mut self, event: HostEvent) {
        self.events.push_back(event);
    }

    /// Appends multiple scripted [`HostEvent`]s.
    pub fn push_events(&mut self, events: impl IntoIterator<Item = HostEvent>) {
        self.events.extend(events);
    }

    /// Appends a single scripted [`Stroke`].
    pub fn push_stroke(&mut self, stroke: Stroke) {
        self.events.push_back(HostEvent::Stroke(stroke));
    }

    /// Appends multiple scripted [`Stroke`]s.
    pub fn push_strokes(&mut self, strokes: impl IntoIterator<Item = Stroke>) {
        for stroke in strokes {
            self.events.push_back(HostEvent::Stroke(stroke));
        }
    }

    /// Updates the reported terminal dimensions `(columns, rows)`.
    pub fn set_size(&mut self, columns: usize, rows: usize) {
        self.size = (columns, rows);
    }

    /// Returns all raw ANSI/text bytes written via [`PromptHost::write_bytes`].
    #[must_use]
    pub fn output(&self) -> &[u8] {
        &self.output
    }

    /// Returns [`Self::output`] decoded with lossy UTF-8.
    #[must_use]
    pub fn output_str(&self) -> String {
        String::from_utf8_lossy(&self.output).into_owned()
    }

    /// Clears captured raw bytes (useful between sequential prompts).
    pub fn clear_output(&mut self) {
        self.output.clear();
    }

    /// Returns every line emitted via [`PromptHost::emit_line`].
    #[must_use]
    pub fn scrollback(&self) -> &[String] {
        &self.scrollback
    }

    /// Returns `true` while raw mode is active.
    #[must_use]
    pub const fn raw_active(&self) -> bool {
        self.raw_active
    }

    /// Returns `true` while the alternate screen is active.
    #[must_use]
    pub const fn alt_active(&self) -> bool {
        self.alt_active
    }

    /// Returns `true` when the cursor is currently hidden.
    #[must_use]
    pub fn cursor_hidden(&self) -> bool {
        self.hidden.load(Ordering::Acquire)
    }

    /// Number of times [`PromptHost::enter_raw`] transitioned to active.
    #[must_use]
    pub const fn enter_raw_count(&self) -> usize {
        self.enter_raw_count
    }

    /// Number of times [`PromptHost::leave_raw`] transitioned to inactive.
    #[must_use]
    pub const fn leave_raw_count(&self) -> usize {
        self.leave_raw_count
    }

    /// Number of times [`PromptHost::enter_alt_screen`] transitioned to active.
    #[must_use]
    pub const fn enter_alt_count(&self) -> usize {
        self.enter_alt_count
    }

    /// Number of times [`PromptHost::leave_alt_screen`] transitioned to inactive.
    #[must_use]
    pub const fn leave_alt_count(&self) -> usize {
        self.leave_alt_count
    }

    /// Number of times [`PromptHost::discard_pending`] was called.
    #[must_use]
    pub const fn discard_count(&self) -> usize {
        self.discard_count
    }

    /// Signals cancellation via the shared stop flag.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl PromptHost for MockHost {
    fn is_attended(&self) -> bool {
        self.attended
    }

    fn look(&self, columns: usize) -> Look {
        Look {
            width: surco_core::Width::row(columns, None),
            ..self.look
        }
    }

    fn size(&self) -> io::Result<(usize, usize)> {
        Ok(self.size)
    }

    fn enter_raw(&mut self) -> io::Result<()> {
        if !self.raw_active {
            self.raw_active = true;
            self.enter_raw_count += 1;
            self.output.extend_from_slice(PASTE_ON.as_bytes());
        }
        Ok(())
    }

    fn leave_raw(&mut self) -> io::Result<()> {
        if self.raw_active {
            self.raw_active = false;
            self.leave_raw_count += 1;
            self.output.extend_from_slice(PASTE_OFF.as_bytes());
            let cursor = self.cursor_escape(true);
            self.output.extend_from_slice(cursor.as_bytes());
        }
        Ok(())
    }

    fn enter_alt_screen(&mut self) -> io::Result<()> {
        if !self.alt_active {
            self.alt_active = true;
            self.enter_alt_count += 1;
            self.output.extend_from_slice(ALT_SCREEN_ON.as_bytes());
            self.output.extend_from_slice(ALT_SCROLL_ON.as_bytes());
            self.output.extend_from_slice(HOME.as_bytes());
        }
        Ok(())
    }

    fn leave_alt_screen(&mut self) -> io::Result<()> {
        if self.alt_active {
            self.alt_active = false;
            self.leave_alt_count += 1;
            self.output.extend_from_slice(ALT_SCROLL_OFF.as_bytes());
            self.output.extend_from_slice(ALT_SCREEN_OFF.as_bytes());
        }
        Ok(())
    }

    fn discard_pending(&mut self) -> io::Result<()> {
        self.discard_count += 1;
        self.pending.clear();
        if self.raw_active {
            self.events.clear();
        }
        Ok(())
    }

    fn poll_event(&mut self, _timeout: Duration) -> io::Result<Option<HostEvent>> {
        if self.should_stop() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "mock host stopped",
            ));
        }
        let Some(event) = self.pending.pop_front().or_else(|| self.events.pop_front()) else {
            if self.eof_on_empty {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "mock host event queue exhausted",
                ));
            }
            return Ok(None);
        };
        if let HostEvent::Resize { columns, rows } = event {
            self.size = (columns, rows);
        }
        Ok(Some(event))
    }

    fn write_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.output.extend_from_slice(bytes);
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn emit_line(&mut self, line: &str) -> io::Result<()> {
        self.scrollback.push(line.to_string());
        Ok(())
    }

    fn cursor_escape(&self, shown: bool) -> &'static str {
        match (shown, self.hidden.swap(!shown, Ordering::AcqRel)) {
            (true, true) => SHOW_CURSOR,
            (false, false) => HIDE_CURSOR,
            _ => "",
        }
    }

    fn should_stop(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    fn theme(&self) -> Option<&Theme> {
        self.theme.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EnvNames;

    #[test]
    fn crossterm_host_cursor_hide_syncs_and_drop_clears_restore_state() {
        restore_terminal();
        let env = TerminalEnv::from_lookup(|_| None, &EnvNames::SURCO, false, false);
        let host = CrosstermHost::new(env).with_tty(false, false);

        assert_eq!(host.cursor_escape(false), HIDE_CURSOR);
        assert!(host.hidden.load(Ordering::Acquire));
        {
            let guard = RESTORE_STATE.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(flags) = guard.as_ref() else {
                assert!(guard.is_some());
                return;
            };
            assert!(!flags.raw);
            assert!(!flags.alt);
            assert!(flags.hidden.load(Ordering::Acquire));
        }

        drop(host);
        let guard = RESTORE_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(guard.is_none());
    }
}
