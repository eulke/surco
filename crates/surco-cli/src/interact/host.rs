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
const STDERR_SIZE_TTL: Duration = Duration::from_millis(200);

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
fn ensure_stderr_alive() -> io::Result<()> {
    use std::os::fd::AsFd;
    if io::stderr().is_terminal() {
        probe_fd_alive(io::stderr().as_fd(), false)?;
    }
    Ok(())
}

#[cfg(unix)]
fn ensure_tty_alive() -> io::Result<()> {
    use std::os::fd::AsFd;
    ensure_stderr_alive()?;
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

/// Live terminal backend writing inline prompts to `stderr` while keeping
/// `stdout` clean for structured command output.
///
/// On Unix, input is polled and read directly via `nix::poll` and unbuffered
/// `std::fs::File::read` on `stdin` rather than `crossterm::event::{poll, read}`
/// so closed PTYs (`POLLHUP` / `Ok(0)` / `EIO`) and `SIGWINCH` transitions
/// never spin or drop events.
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
    #[cfg(unix)]
    unix_events: Option<unix_events::UnixHostEvents>,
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
            #[cfg(unix)]
            unix_events: None,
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
        #[cfg(unix)]
        {
            ensure_stderr_alive()?;
            if self.unix_events.is_none() {
                let initial_size = self.size().ok();
                self.unix_events = Some(unix_events::UnixHostEvents::new(initial_size)?);
            }
            if let Some(events) = self.unix_events.as_mut() {
                return events.discard_pending();
            }
            Ok(())
        }
        #[cfg(not(unix))]
        {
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
    }

    fn poll_event(&mut self, timeout: Duration) -> io::Result<Option<HostEvent>> {
        #[cfg(unix)]
        {
            if self.should_stop() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "prompt stopped"));
            }
            ensure_stderr_alive()?;
            if self.unix_events.is_none() {
                let initial_size = self.size().ok();
                self.unix_events = Some(unix_events::UnixHostEvents::new(initial_size)?);
            }
            let raw_active = self.raw_active.load(Ordering::Acquire);
            let Some(events) = self.unix_events.as_mut() else {
                return Ok(None);
            };
            events.poll_next(
                timeout,
                raw_active,
                &self.cached_stderr_size,
                self.stop.as_deref(),
            )
        }
        #[cfg(not(unix))]
        {
            const POLL_SLICE: Duration = Duration::from_millis(10);
            let deadline = Instant::now().checked_add(timeout);
            let ev = loop {
                if self.should_stop() {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "prompt stopped"));
                }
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
            if let Some(HostEvent::Resize { columns, rows }) = &mut mapped
                && *columns > 0
                && *rows > 0
            {
                let mut cache = self
                    .cached_stderr_size
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                *cache = Some((Instant::now(), (*columns, *rows)));
            }
            Ok(mapped)
        }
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

#[cfg(unix)]
mod unix_events {
    use std::collections::VecDeque;
    use std::fs::File;
    use std::io::{self, IsTerminal, Read};
    use std::os::fd::AsFd;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
    use nix::errno::Errno;
    use nix::poll::{PollFd, PollFlags, PollTimeout, poll};

    use super::{HostEvent, STDERR_SIZE_TTL, ensure_stderr_alive, stderr_tty_size, to_stroke};

    // Level-triggered nix::poll + direct unbuffered File::read(2) on stdin.
    // crossterm 0.29's Unix mio/kqueue source loops forever on Ok(0)/EIO if a
    // PTY master closes in the TOCTOU window between liveness probing and
    // crossterm::event::poll, and can drop keystrokes on simultaneous SIGWINCH.
    const RESIZE_CHECK_SLICE: Duration = Duration::from_millis(25);
    const ESC_GRACE: Duration = Duration::from_millis(20);
    const MAX_READ_BATCH: usize = 64 * 1024;
    const MAX_DISCARD_BATCHES: usize = 64;
    const MAX_CSI_BYTES: usize = 256;
    const MAX_OSC_BYTES: usize = 4096;
    const MAX_PASTE_BYTES: usize = 1024 * 1024;

    pub(super) struct UnixHostEvents {
        input: File,
        buf: Vec<u8>,
        queued: VecDeque<HostEvent>,
        last_size: Option<(usize, usize)>,
        saw_eof: bool,
    }

    impl UnixHostEvents {
        pub(super) fn new(initial_size: Option<(usize, usize)>) -> io::Result<Self> {
            let owned = io::stdin().as_fd().try_clone_to_owned()?;
            Ok(Self::from_file(File::from(owned), initial_size))
        }

        pub(super) fn from_file(input: File, initial_size: Option<(usize, usize)>) -> Self {
            Self {
                input,
                buf: Vec::with_capacity(256),
                queued: VecDeque::with_capacity(16),
                last_size: initial_size,
                saw_eof: false,
            }
        }

        pub(super) fn discard_pending(&mut self) -> io::Result<()> {
            self.queued.clear();
            self.buf.clear();
            if self.saw_eof {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "terminal input closed",
                ));
            }
            for _ in 0..MAX_DISCARD_BATCHES {
                ensure_stderr_alive()?;
                let mut fds = [PollFd::new(self.input.as_fd(), PollFlags::POLLIN)];
                match poll(&mut fds, PollTimeout::ZERO) {
                    Err(Errno::EINTR) => continue,
                    Err(err) => return Err(io::Error::from(err)),
                    Ok(0) => break,
                    Ok(_) => {
                        let revents = fds[0].revents().unwrap_or(PollFlags::empty());
                        if revents.contains(PollFlags::POLLIN) {
                            let res = self.drain_available_bytes();
                            self.buf.clear();
                            res?;
                            if self.saw_eof {
                                return Err(io::Error::new(
                                    io::ErrorKind::BrokenPipe,
                                    "terminal input closed",
                                ));
                            }
                        } else if revents.intersects(
                            PollFlags::POLLHUP | PollFlags::POLLERR | PollFlags::POLLNVAL,
                        ) {
                            self.saw_eof = true;
                            return Err(io::Error::new(
                                io::ErrorKind::BrokenPipe,
                                "terminal input closed",
                            ));
                        } else {
                            break;
                        }
                    }
                }
            }
            Ok(())
        }

        pub(super) fn poll_next(
            &mut self,
            timeout: Duration,
            raw_active: bool,
            cached_stderr_size: &Mutex<Option<(Instant, (usize, usize))>>,
            stop: Option<&AtomicBool>,
        ) -> io::Result<Option<HostEvent>> {
            if let Some(ev) = self.queued.pop_front() {
                return Ok(Some(ev));
            }
            if !self.saw_eof {
                self.read_nonblocking_and_parse(timeout.is_zero(), raw_active)?;
                self.check_resize(cached_stderr_size)?;
                if let Some(ev) = self.queued.pop_front() {
                    return Ok(Some(ev));
                }
            } else if !self.buf.is_empty() {
                parse_and_queue(&mut self.buf, &mut self.queued, false, false, raw_active);
                if let Some(ev) = self.queued.pop_front() {
                    return Ok(Some(ev));
                }
            }
            if self.saw_eof && self.buf.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "terminal input closed",
                ));
            }
            if timeout.is_zero() {
                return Ok(None);
            }

            let deadline = Instant::now().checked_add(timeout);
            loop {
                if stop.is_some_and(|flag| flag.load(Ordering::Acquire)) {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "prompt stopped"));
                }
                ensure_stderr_alive()?;
                self.check_resize(cached_stderr_size)?;
                if let Some(ev) = self.queued.pop_front() {
                    return Ok(Some(ev));
                }
                if self.saw_eof && self.buf.is_empty() {
                    return Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "terminal input closed",
                    ));
                }

                let remaining = deadline.map_or(Duration::MAX, |end| {
                    end.saturating_duration_since(Instant::now())
                });
                if remaining.is_zero() {
                    if needs_esc_grace(&self.buf) {
                        parse_and_queue(
                            &mut self.buf,
                            &mut self.queued,
                            !self.saw_eof,
                            false,
                            raw_active,
                        );
                        if let Some(ev) = self.queued.pop_front() {
                            return Ok(Some(ev));
                        }
                    }
                    return Ok(None);
                }

                let slice = if needs_esc_grace(&self.buf) {
                    remaining.min(ESC_GRACE)
                } else {
                    remaining.min(RESIZE_CHECK_SLICE)
                };

                let mut fds = [PollFd::new(self.input.as_fd(), PollFlags::POLLIN)];
                match poll(&mut fds, to_poll_timeout(slice)) {
                    Err(Errno::EINTR) => continue,
                    Err(err) => return Err(io::Error::from(err)),
                    Ok(0) => {
                        if needs_esc_grace(&self.buf) {
                            parse_and_queue(
                                &mut self.buf,
                                &mut self.queued,
                                !self.saw_eof,
                                false,
                                raw_active,
                            );
                            if let Some(ev) = self.queued.pop_front() {
                                return Ok(Some(ev));
                            }
                        }
                    }
                    Ok(_) => {
                        let revents = fds[0].revents().unwrap_or(PollFlags::empty());
                        if revents.contains(PollFlags::POLLIN) {
                            self.drain_available_bytes()?;
                            parse_and_queue(
                                &mut self.buf,
                                &mut self.queued,
                                !self.saw_eof,
                                !self.saw_eof,
                                raw_active,
                            );
                            if !self.saw_eof && needs_esc_grace(&self.buf) && self.queued.is_empty()
                            {
                                self.finish_incomplete_sequence(raw_active)?;
                            }
                            self.check_resize(cached_stderr_size)?;
                            if let Some(ev) = self.queued.pop_front() {
                                return Ok(Some(ev));
                            }
                            if self.saw_eof && self.buf.is_empty() {
                                return Err(io::Error::new(
                                    io::ErrorKind::BrokenPipe,
                                    "terminal input closed",
                                ));
                            }
                        } else if revents.intersects(
                            PollFlags::POLLHUP | PollFlags::POLLERR | PollFlags::POLLNVAL,
                        ) {
                            self.saw_eof = true;
                            parse_and_queue(
                                &mut self.buf,
                                &mut self.queued,
                                false,
                                false,
                                raw_active,
                            );
                            if let Some(ev) = self.queued.pop_front() {
                                return Ok(Some(ev));
                            }
                            return Err(io::Error::new(
                                io::ErrorKind::BrokenPipe,
                                "terminal input closed",
                            ));
                        }
                    }
                }
            }
        }

        fn read_nonblocking_and_parse(
            &mut self,
            wait_esc_grace: bool,
            raw_active: bool,
        ) -> io::Result<()> {
            let mut fds = [PollFd::new(self.input.as_fd(), PollFlags::POLLIN)];
            loop {
                match poll(&mut fds, PollTimeout::ZERO) {
                    Err(Errno::EINTR) => continue,
                    Err(err) => return Err(io::Error::from(err)),
                    Ok(0) => {
                        if !self.buf.is_empty() {
                            if wait_esc_grace && needs_esc_grace(&self.buf) {
                                self.finish_incomplete_sequence(raw_active)?;
                            } else {
                                parse_and_queue(
                                    &mut self.buf,
                                    &mut self.queued,
                                    true,
                                    true,
                                    raw_active,
                                );
                            }
                        }
                        return Ok(());
                    }
                    Ok(_) => {
                        let revents = fds[0].revents().unwrap_or(PollFlags::empty());
                        if revents.contains(PollFlags::POLLIN) {
                            self.drain_available_bytes()?;
                            parse_and_queue(
                                &mut self.buf,
                                &mut self.queued,
                                !self.saw_eof,
                                !self.saw_eof,
                                raw_active,
                            );
                            if !self.saw_eof
                                && wait_esc_grace
                                && needs_esc_grace(&self.buf)
                                && self.queued.is_empty()
                            {
                                self.finish_incomplete_sequence(raw_active)?;
                            }
                            if self.saw_eof && self.buf.is_empty() && self.queued.is_empty() {
                                return Err(io::Error::new(
                                    io::ErrorKind::BrokenPipe,
                                    "terminal input closed",
                                ));
                            }
                            return Ok(());
                        }
                        if revents.intersects(
                            PollFlags::POLLHUP | PollFlags::POLLERR | PollFlags::POLLNVAL,
                        ) {
                            self.saw_eof = true;
                            parse_and_queue(
                                &mut self.buf,
                                &mut self.queued,
                                false,
                                false,
                                raw_active,
                            );
                            if self.queued.is_empty() {
                                return Err(io::Error::new(
                                    io::ErrorKind::BrokenPipe,
                                    "terminal input closed",
                                ));
                            }
                            return Ok(());
                        }
                        return Ok(());
                    }
                }
            }
        }

        fn finish_incomplete_sequence(&mut self, raw_active: bool) -> io::Result<()> {
            let grace_end = Instant::now() + ESC_GRACE;
            while needs_esc_grace(&self.buf) && self.queued.is_empty() && !self.saw_eof {
                let remaining = grace_end.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break;
                }
                let mut fds = [PollFd::new(self.input.as_fd(), PollFlags::POLLIN)];
                match poll(&mut fds, to_poll_timeout(remaining)) {
                    Err(Errno::EINTR) => continue,
                    Err(err) => return Err(io::Error::from(err)),
                    Ok(0) => break,
                    Ok(_) => {
                        let revents = fds[0].revents().unwrap_or(PollFlags::empty());
                        if revents.contains(PollFlags::POLLIN) {
                            self.drain_available_bytes()?;
                            parse_and_queue(
                                &mut self.buf,
                                &mut self.queued,
                                !self.saw_eof,
                                !self.saw_eof,
                                raw_active,
                            );
                        } else if revents.intersects(
                            PollFlags::POLLHUP | PollFlags::POLLERR | PollFlags::POLLNVAL,
                        ) {
                            self.saw_eof = true;
                            break;
                        } else {
                            break;
                        }
                    }
                }
            }
            if self.queued.is_empty() && !self.buf.is_empty() {
                parse_and_queue(
                    &mut self.buf,
                    &mut self.queued,
                    !self.saw_eof,
                    false,
                    raw_active,
                );
            }
            Ok(())
        }

        fn drain_available_bytes(&mut self) -> io::Result<()> {
            let mut tmp = [0u8; 4096];
            let mut total = 0usize;
            loop {
                match self.input.read(&mut tmp) {
                    Ok(0) => {
                        self.saw_eof = true;
                        break;
                    }
                    Ok(n) => {
                        self.buf.extend_from_slice(&tmp[..n]);
                        total += n;
                        if total >= MAX_READ_BATCH {
                            break;
                        }
                    }
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                    Err(err) => {
                        self.saw_eof = true;
                        if self.buf.is_empty() && self.queued.is_empty() {
                            return Err(io::Error::new(io::ErrorKind::BrokenPipe, err));
                        }
                        break;
                    }
                }

                let mut fds = [PollFd::new(self.input.as_fd(), PollFlags::POLLIN)];
                let ready = loop {
                    match poll(&mut fds, PollTimeout::ZERO) {
                        Err(Errno::EINTR) => continue,
                        Err(err) => return Err(io::Error::from(err)),
                        Ok(0) => break false,
                        Ok(_) => {
                            let revents = fds[0].revents().unwrap_or(PollFlags::empty());
                            if revents.contains(PollFlags::POLLIN) {
                                break true;
                            }
                            if revents.intersects(
                                PollFlags::POLLHUP | PollFlags::POLLERR | PollFlags::POLLNVAL,
                            ) {
                                self.saw_eof = true;
                            }
                            break false;
                        }
                    }
                };
                if !ready {
                    break;
                }
            }
            Ok(())
        }

        fn check_resize(
            &mut self,
            cached_stderr_size: &Mutex<Option<(Instant, (usize, usize))>>,
        ) -> io::Result<()> {
            ensure_stderr_alive()?;
            let current = query_terminal_size(cached_stderr_size);
            if let Some((columns, rows)) = current {
                if let Some(prev) = self.last_size {
                    if (columns, rows) != prev {
                        self.last_size = Some((columns, rows));
                        self.queued.push_back(HostEvent::Resize { columns, rows });
                    }
                } else {
                    self.last_size = Some((columns, rows));
                }
            }
            Ok(())
        }
    }

    fn query_terminal_size(
        cached_stderr_size: &Mutex<Option<(Instant, (usize, usize))>>,
    ) -> Option<(usize, usize)> {
        if !io::stdout().is_terminal() && io::stderr().is_terminal() {
            {
                let cache = cached_stderr_size
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if let Some((at, size)) = *cache
                    && at.elapsed() < STDERR_SIZE_TTL
                {
                    return Some(size);
                }
            }
            let size = stderr_tty_size()?;
            let mut cache = cached_stderr_size
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            *cache = Some((Instant::now(), size));
            return Some(size);
        }
        if let Ok((cols, rows)) = crossterm::terminal::size()
            && cols > 0
            && rows > 0
        {
            let size = (usize::from(cols), usize::from(rows));
            let mut cache = cached_stderr_size
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            *cache = Some((Instant::now(), size));
            return Some(size);
        }
        None
    }

    fn to_poll_timeout(timeout: Duration) -> PollTimeout {
        if timeout.is_zero() {
            PollTimeout::ZERO
        } else if let Ok(ms) = u32::try_from(timeout.as_millis()) {
            PollTimeout::try_from(ms.max(1)).unwrap_or(PollTimeout::MAX)
        } else {
            PollTimeout::MAX
        }
    }

    fn needs_esc_grace(buf: &[u8]) -> bool {
        buf.first() == Some(&b'\x1b')
            && !buf.starts_with(b"\x1b[200~")
            && !(buf.len() > 1 && is_incomplete_utf8(&buf[1..]))
    }

    fn is_incomplete_utf8(buf: &[u8]) -> bool {
        let Some(&first) = buf.first() else {
            return false;
        };
        let expected_len = match first {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => return false,
        };
        buf.len() < expected_len
            && buf
                .iter()
                .skip(1)
                .all(|&byte| (byte & 0b1100_0000) == 0b1000_0000)
    }

    #[derive(Debug, PartialEq, Eq)]
    enum ParseStep {
        Event(usize, Event),
        Skip(usize),
        NeedMore,
    }

    fn parse_and_queue(
        buf: &mut Vec<u8>,
        out: &mut VecDeque<HostEvent>,
        wait_utf8: bool,
        wait_esc: bool,
        raw_active: bool,
    ) {
        let mut raw_events = VecDeque::new();
        parse_buffered_with(buf, &mut raw_events, wait_utf8, wait_esc, raw_active);
        for ev in raw_events {
            if let Some(mapped) = to_stroke(&ev) {
                out.push_back(mapped);
            }
        }
    }

    pub(super) fn parse_buffered_with(
        buf: &mut Vec<u8>,
        out: &mut VecDeque<Event>,
        wait_utf8: bool,
        wait_esc: bool,
        raw_active: bool,
    ) {
        while !buf.is_empty() {
            match parse_one(buf, wait_utf8, wait_esc, raw_active) {
                ParseStep::Event(consumed, ev) => {
                    buf.drain(..consumed);
                    out.push_back(ev);
                }
                ParseStep::Skip(consumed) => {
                    buf.drain(..consumed);
                }
                ParseStep::NeedMore => break,
            }
        }
    }

    fn parse_one(buf: &[u8], wait_utf8: bool, wait_esc: bool, raw_active: bool) -> ParseStep {
        let Some(&first) = buf.first() else {
            return ParseStep::NeedMore;
        };
        match first {
            b'\r' => ParseStep::Event(1, Event::Key(KeyCode::Enter.into())),
            b'\n' if !raw_active => ParseStep::Event(1, Event::Key(KeyCode::Enter.into())),
            b'\t' => ParseStep::Event(1, Event::Key(KeyCode::Tab.into())),
            b'\x7f' => ParseStep::Event(1, Event::Key(KeyCode::Backspace.into())),
            b'\0' => ParseStep::Event(
                1,
                Event::Key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL)),
            ),
            c @ b'\x01'..=b'\x1a' => ParseStep::Event(
                1,
                Event::Key(KeyEvent::new(
                    KeyCode::Char(char::from(c - 0x01 + b'a')),
                    KeyModifiers::CONTROL,
                )),
            ),
            c @ b'\x1c'..=b'\x1f' => ParseStep::Event(
                1,
                Event::Key(KeyEvent::new(
                    KeyCode::Char(char::from(c - 0x1c + b'4')),
                    KeyModifiers::CONTROL,
                )),
            ),
            b'\x1b' => parse_escape(buf, wait_utf8, wait_esc, raw_active),
            _ => parse_utf8(buf, wait_utf8),
        }
    }

    fn char_key(ch: char) -> KeyEvent {
        let modifiers = if ch.is_uppercase() {
            KeyModifiers::SHIFT
        } else {
            KeyModifiers::NONE
        };
        KeyEvent::new(KeyCode::Char(ch), modifiers)
    }

    fn parse_utf8(buf: &[u8], wait_utf8: bool) -> ParseStep {
        let first = buf[0];
        if first.is_ascii() {
            return ParseStep::Event(1, Event::Key(char_key(char::from(first))));
        }
        let expected_len = match first {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => return ParseStep::Skip(1),
        };
        for &byte in buf.iter().take(expected_len).skip(1) {
            if (byte & 0b1100_0000) != 0b1000_0000 {
                return ParseStep::Skip(1);
            }
        }
        if buf.len() < expected_len {
            return if wait_utf8 {
                ParseStep::NeedMore
            } else {
                ParseStep::Skip(1)
            };
        }
        match std::str::from_utf8(&buf[..expected_len]) {
            Ok(s) => match s.chars().next() {
                Some(ch) => ParseStep::Event(expected_len, Event::Key(char_key(ch))),
                None => ParseStep::Skip(expected_len),
            },
            Err(_) => ParseStep::Skip(1),
        }
    }

    fn parse_escape(buf: &[u8], wait_utf8: bool, wait_esc: bool, raw_active: bool) -> ParseStep {
        if buf.len() == 1 {
            return if wait_esc {
                ParseStep::NeedMore
            } else {
                ParseStep::Event(1, Event::Key(KeyCode::Esc.into()))
            };
        }
        match buf[1] {
            b'[' => parse_csi(buf, wait_utf8, wait_esc),
            b'O' => {
                if buf.len() == 2 {
                    return if wait_esc {
                        ParseStep::NeedMore
                    } else {
                        ParseStep::Event(
                            2,
                            Event::Key(KeyEvent::new(
                                KeyCode::Char('O'),
                                KeyModifiers::ALT | KeyModifiers::SHIFT,
                            )),
                        )
                    };
                }
                let code = match buf[2] {
                    b'A' => Some(KeyCode::Up),
                    b'B' => Some(KeyCode::Down),
                    b'C' => Some(KeyCode::Right),
                    b'D' => Some(KeyCode::Left),
                    b'H' => Some(KeyCode::Home),
                    b'F' => Some(KeyCode::End),
                    val @ b'P'..=b'S' => Some(KeyCode::F(1 + (val - b'P'))),
                    _ => None,
                };
                match code {
                    Some(k) => ParseStep::Event(3, Event::Key(k.into())),
                    None => ParseStep::Skip(3),
                }
            }
            b'\x1b' => ParseStep::Event(1, Event::Key(KeyCode::Esc.into())),
            b']' | b'P' | b'^' | b'_' => {
                if buf.len() == 2 && !wait_esc {
                    return ParseStep::Event(
                        2,
                        Event::Key(KeyEvent::new(
                            KeyCode::Char(char::from(buf[1])),
                            KeyModifiers::ALT,
                        )),
                    );
                }
                let bel = buf[2..]
                    .iter()
                    .position(|&b| b == b'\x07')
                    .map(|p| 2 + p + 1);
                let st = buf[2..]
                    .windows(2)
                    .position(|w| w == b"\x1b\\")
                    .map(|p| 2 + p + 2);
                match (bel, st) {
                    (Some(a), Some(b)) => return ParseStep::Skip(a.min(b)),
                    (Some(a), None) | (None, Some(a)) => return ParseStep::Skip(a),
                    (None, None) => {}
                }
                if wait_esc && buf.len() < MAX_OSC_BYTES {
                    ParseStep::NeedMore
                } else {
                    ParseStep::Skip(2)
                }
            }
            _ => match parse_one(&buf[1..], wait_utf8, wait_esc, raw_active) {
                ParseStep::Event(n, Event::Key(mut key)) => {
                    key.modifiers |= KeyModifiers::ALT;
                    ParseStep::Event(1 + n, Event::Key(key))
                }
                ParseStep::Event(n, other) => ParseStep::Event(1 + n, other),
                ParseStep::Skip(n) => ParseStep::Skip(1 + n),
                ParseStep::NeedMore => ParseStep::NeedMore,
            },
        }
    }

    fn parse_csi(buf: &[u8], wait_utf8: bool, wait_esc: bool) -> ParseStep {
        if buf.len() == 2 {
            return if wait_esc {
                ParseStep::NeedMore
            } else {
                ParseStep::Event(
                    2,
                    Event::Key(KeyEvent::new(KeyCode::Char('['), KeyModifiers::ALT)),
                )
            };
        }
        if buf.starts_with(b"\x1b[200~") {
            let body = &buf[6..];
            if let Some(pos) = body.windows(6).position(|w| w == b"\x1b[201~") {
                let text = String::from_utf8_lossy(&body[..pos]).into_owned();
                return ParseStep::Event(6 + pos + 6, Event::Paste(text));
            }
            if wait_utf8 && buf.len() < MAX_PASTE_BYTES {
                return ParseStep::NeedMore;
            }
            let text = String::from_utf8_lossy(body).into_owned();
            return ParseStep::Event(buf.len(), Event::Paste(text));
        }
        if buf[2] == b'[' {
            if buf.len() == 3 {
                return if wait_esc {
                    ParseStep::NeedMore
                } else {
                    ParseStep::Skip(3)
                };
            }
            if let val @ b'A'..=b'E' = buf[3] {
                return ParseStep::Event(4, Event::Key(KeyCode::F(1 + (val - b'A')).into()));
            }
            return ParseStep::Skip(4);
        }
        if buf[2] == b'M' {
            if buf.len() < 6 {
                return if wait_esc {
                    ParseStep::NeedMore
                } else {
                    ParseStep::Skip(buf.len())
                };
            }
            return ParseStep::Skip(6);
        }

        let Some(rel_end) = buf[2..].iter().position(|&b| (0x40..=0x7E).contains(&b)) else {
            return if wait_esc && buf.len() < MAX_CSI_BYTES {
                ParseStep::NeedMore
            } else {
                ParseStep::Skip(buf.len().min(MAX_CSI_BYTES))
            };
        };

        let end = 2 + rel_end;
        let consumed = end + 1;
        let final_byte = buf[end];

        if end == 2 {
            return match final_byte {
                b'A' => ParseStep::Event(consumed, Event::Key(KeyCode::Up.into())),
                b'B' => ParseStep::Event(consumed, Event::Key(KeyCode::Down.into())),
                b'C' => ParseStep::Event(consumed, Event::Key(KeyCode::Right.into())),
                b'D' => ParseStep::Event(consumed, Event::Key(KeyCode::Left.into())),
                b'H' => ParseStep::Event(consumed, Event::Key(KeyCode::Home.into())),
                b'F' => ParseStep::Event(consumed, Event::Key(KeyCode::End.into())),
                b'Z' => ParseStep::Event(
                    consumed,
                    Event::Key(KeyEvent::new_with_kind(
                        KeyCode::BackTab,
                        KeyModifiers::SHIFT,
                        KeyEventKind::Press,
                    )),
                ),
                b'I' => ParseStep::Event(consumed, Event::FocusGained),
                b'O' => ParseStep::Event(consumed, Event::FocusLost),
                b'P' => ParseStep::Event(consumed, Event::Key(KeyCode::F(1).into())),
                b'Q' => ParseStep::Event(consumed, Event::Key(KeyCode::F(2).into())),
                b'S' => ParseStep::Event(consumed, Event::Key(KeyCode::F(4).into())),
                _ => ParseStep::Skip(consumed),
            };
        }

        let Ok(params) = std::str::from_utf8(&buf[2..end]) else {
            return ParseStep::Skip(consumed);
        };
        if params.starts_with(['?', '>', '<', '=']) {
            return ParseStep::Skip(consumed);
        }

        match final_byte {
            b'~' => parse_csi_tilde(params, consumed),
            b'u' => parse_csi_u(params, consumed),
            b'A' | b'B' | b'C' | b'D' | b'F' | b'H' | b'P' | b'Q' | b'R' | b'S' => {
                parse_csi_modified(params, final_byte, consumed)
            }
            _ => ParseStep::Skip(consumed),
        }
    }

    fn parse_modifiers(mask: u8) -> KeyModifiers {
        let bits = mask.saturating_sub(1);
        let mut modifiers = KeyModifiers::empty();
        if bits & 1 != 0 {
            modifiers |= KeyModifiers::SHIFT;
        }
        if bits & 2 != 0 {
            modifiers |= KeyModifiers::ALT;
        }
        if bits & 4 != 0 {
            modifiers |= KeyModifiers::CONTROL;
        }
        if bits & 8 != 0 {
            modifiers |= KeyModifiers::SUPER;
        }
        if bits & 16 != 0 {
            modifiers |= KeyModifiers::HYPER;
        }
        if bits & 32 != 0 {
            modifiers |= KeyModifiers::META;
        }
        modifiers
    }

    fn parse_modifiers_state(mask: u8) -> KeyEventState {
        let bits = mask.saturating_sub(1);
        let mut state = KeyEventState::empty();
        if bits & 64 != 0 {
            state |= KeyEventState::CAPS_LOCK;
        }
        if bits & 128 != 0 {
            state |= KeyEventState::NUM_LOCK;
        }
        state
    }

    fn parse_kind(kind: u8) -> KeyEventKind {
        match kind {
            2 => KeyEventKind::Repeat,
            3 => KeyEventKind::Release,
            _ => KeyEventKind::Press,
        }
    }

    fn parse_mod_and_kind(
        part: Option<&str>,
    ) -> Option<(KeyModifiers, KeyEventKind, KeyEventState)> {
        let raw = part?;
        let mut sub = raw.split(':');
        let mask: u8 = sub.next()?.parse().ok()?;
        let kind = sub
            .next()
            .and_then(|s| s.parse::<u8>().ok())
            .map_or(KeyEventKind::Press, parse_kind);
        Some((parse_modifiers(mask), kind, parse_modifiers_state(mask)))
    }

    fn parse_csi_tilde(params: &str, consumed: usize) -> ParseStep {
        let mut split = params.split(';');
        let Some(first) = split.next().and_then(|s| s.parse::<u8>().ok()) else {
            return ParseStep::Skip(consumed);
        };
        let (modifiers, kind, state) = parse_mod_and_kind(split.next()).unwrap_or((
            KeyModifiers::NONE,
            KeyEventKind::Press,
            KeyEventState::NONE,
        ));
        let keycode = match first {
            1 | 7 => KeyCode::Home,
            2 => KeyCode::Insert,
            3 => KeyCode::Delete,
            4 | 8 => KeyCode::End,
            5 => KeyCode::PageUp,
            6 => KeyCode::PageDown,
            v @ 11..=15 => KeyCode::F(v - 10),
            v @ 17..=21 => KeyCode::F(v - 11),
            v @ 23..=26 => KeyCode::F(v - 12),
            v @ 28..=29 => KeyCode::F(v - 15),
            v @ 31..=34 => KeyCode::F(v - 17),
            _ => return ParseStep::Skip(consumed),
        };
        ParseStep::Event(
            consumed,
            Event::Key(KeyEvent::new_with_kind_and_state(
                keycode, modifiers, kind, state,
            )),
        )
    }

    fn parse_csi_modified(params: &str, final_byte: u8, consumed: usize) -> ParseStep {
        let mut split = params.split(';');
        let first_part = split.next();
        if final_byte == b'R' && !matches!(first_part, Some("" | "1")) {
            return ParseStep::Skip(consumed);
        }
        let (modifiers, kind, state) = parse_mod_and_kind(split.next()).unwrap_or((
            KeyModifiers::NONE,
            KeyEventKind::Press,
            KeyEventState::NONE,
        ));
        let keycode = match final_byte {
            b'A' => KeyCode::Up,
            b'B' => KeyCode::Down,
            b'C' => KeyCode::Right,
            b'D' => KeyCode::Left,
            b'F' => KeyCode::End,
            b'H' => KeyCode::Home,
            b'P' => KeyCode::F(1),
            b'Q' => KeyCode::F(2),
            b'R' => KeyCode::F(3),
            b'S' => KeyCode::F(4),
            _ => return ParseStep::Skip(consumed),
        };
        ParseStep::Event(
            consumed,
            Event::Key(KeyEvent::new_with_kind_and_state(
                keycode, modifiers, kind, state,
            )),
        )
    }

    fn parse_csi_u(params: &str, consumed: usize) -> ParseStep {
        let mut split = params.split(';');
        let mut codepoints = split.next().unwrap_or_default().split(':');
        let Some(codepoint) = codepoints.next().and_then(|s| s.parse::<u32>().ok()) else {
            return ParseStep::Skip(consumed);
        };
        let (mut modifiers, kind, state) = parse_mod_and_kind(split.next()).unwrap_or((
            KeyModifiers::NONE,
            KeyEventKind::Press,
            KeyEventState::NONE,
        ));
        let Some(ch) = char::from_u32(codepoint) else {
            return ParseStep::Skip(consumed);
        };
        let mut keycode = match ch {
            '\x1b' => KeyCode::Esc,
            '\r' => KeyCode::Enter,
            '\t' if modifiers.contains(KeyModifiers::SHIFT) => KeyCode::BackTab,
            '\t' => KeyCode::Tab,
            '\x7f' => KeyCode::Backspace,
            other => KeyCode::Char(other),
        };
        if modifiers.contains(KeyModifiers::SHIFT)
            && let Some(shifted) = codepoints
                .next()
                .and_then(|s| s.parse::<u32>().ok())
                .and_then(char::from_u32)
        {
            keycode = KeyCode::Char(shifted);
            modifiers.set(KeyModifiers::SHIFT, false);
        }
        ParseStep::Event(
            consumed,
            Event::Key(KeyEvent::new_with_kind_and_state(
                keycode, modifiers, kind, state,
            )),
        )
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

    #[cfg(unix)]
    #[test]
    fn unix_host_parser_decodes_keys_csi_u_utf8_paste_and_osc_st_bel() {
        use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

        let mut buf =
            b"qQ\r\t\x7f\x03\x1b[27u\x1b[13u\x1b[99;5u\x1b[Z\x1b[5~\x1b[6~\x1bOH\x1bOF".to_vec();
        let mut out = VecDeque::new();
        unix_events::parse_buffered_with(&mut buf, &mut out, false, false, true);
        assert!(buf.is_empty());
        assert_eq!(
            out.into_iter().collect::<Vec<_>>(),
            vec![
                Event::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)),
                Event::Key(KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::SHIFT)),
                Event::Key(KeyCode::Enter.into()),
                Event::Key(KeyCode::Tab.into()),
                Event::Key(KeyCode::Backspace.into()),
                Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
                Event::Key(KeyEvent::new_with_kind_and_state(
                    KeyCode::Esc,
                    KeyModifiers::NONE,
                    KeyEventKind::Press,
                    crossterm::event::KeyEventState::NONE,
                )),
                Event::Key(KeyEvent::new_with_kind_and_state(
                    KeyCode::Enter,
                    KeyModifiers::NONE,
                    KeyEventKind::Press,
                    crossterm::event::KeyEventState::NONE,
                )),
                Event::Key(KeyEvent::new_with_kind_and_state(
                    KeyCode::Char('c'),
                    KeyModifiers::CONTROL,
                    KeyEventKind::Press,
                    crossterm::event::KeyEventState::NONE,
                )),
                Event::Key(KeyEvent::new_with_kind(
                    KeyCode::BackTab,
                    KeyModifiers::SHIFT,
                    KeyEventKind::Press,
                )),
                Event::Key(KeyEvent::new_with_kind_and_state(
                    KeyCode::PageUp,
                    KeyModifiers::NONE,
                    KeyEventKind::Press,
                    crossterm::event::KeyEventState::NONE,
                )),
                Event::Key(KeyEvent::new_with_kind_and_state(
                    KeyCode::PageDown,
                    KeyModifiers::NONE,
                    KeyEventKind::Press,
                    crossterm::event::KeyEventState::NONE,
                )),
                Event::Key(KeyCode::Home.into()),
                Event::Key(KeyCode::End.into()),
            ]
        );

        // Split UTF-8 is preserved across ESC grace flush (`wait_esc = false`),
        // and ST-terminated OSC never swallows subsequent keystrokes before BEL.
        let mut buf = b"\xe2\x82".to_vec();
        let mut out = VecDeque::new();
        unix_events::parse_buffered_with(&mut buf, &mut out, true, false, true);
        assert_eq!(buf, b"\xe2\x82");
        assert!(out.is_empty());
        buf.extend_from_slice(b"\xac\x1b]11;rgb:1515/1313/1a1a\x1b\\q\x07\x1b[200~hi\x1b[201~");
        unix_events::parse_buffered_with(&mut buf, &mut out, true, true, true);
        assert!(buf.is_empty());
        assert_eq!(
            out.into_iter().collect::<Vec<_>>(),
            vec![
                Event::Key(KeyEvent::new(KeyCode::Char('€'), KeyModifiers::NONE)),
                Event::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)),
                Event::Key(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL)),
                Event::Paste("hi".to_string()),
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn unix_host_events_drains_pollin_pollhup_then_returns_broken_pipe() {
        use std::io::{ErrorKind, Write};
        use std::os::fd::OwnedFd;

        let (reader, mut writer) = std::io::pipe().expect("pipe");
        writer.write_all(b"y\r").expect("write input");
        drop(writer);

        let cache = Mutex::new(None);
        let mut events = unix_events::UnixHostEvents::from_file(
            std::fs::File::from(OwnedFd::from(reader)),
            Some((80, 24)),
        );
        assert_eq!(
            events
                .poll_next(Duration::from_millis(50), true, &cache, None)
                .expect("deliver 'y'"),
            Some(HostEvent::Stroke(Stroke::Insert('y')))
        );
        assert_eq!(
            events
                .poll_next(Duration::from_millis(50), true, &cache, None)
                .expect("deliver Enter"),
            Some(HostEvent::Stroke(Stroke::Enter))
        );
        let err = events
            .poll_next(Duration::from_millis(50), true, &cache, None)
            .expect_err("closed pipe must return BrokenPipe after draining");
        assert_eq!(err.kind(), ErrorKind::BrokenPipe);
    }

    #[cfg(unix)]
    #[test]
    fn unix_host_events_discard_pending_clears_open_and_rejects_closed_pipe() {
        use std::io::{ErrorKind, Write};
        use std::os::fd::OwnedFd;

        let (reader, mut writer) = std::io::pipe().expect("pipe");
        writer.write_all(b"stale").expect("write stale");

        let cache = Mutex::new(None);
        let mut events = unix_events::UnixHostEvents::from_file(
            std::fs::File::from(OwnedFd::from(reader)),
            Some((80, 24)),
        );
        events.discard_pending().expect("discard on open pipe");
        assert_eq!(
            events
                .poll_next(Duration::ZERO, true, &cache, None)
                .expect("no stale events remain"),
            None
        );

        drop(writer);
        let err = events
            .discard_pending()
            .expect_err("discard on closed pipe returns BrokenPipe");
        assert_eq!(err.kind(), ErrorKind::BrokenPipe);
    }
}
