//! Unified terminal device: raw mode, full-screen and inline-region RAII
//! guards, window-title tracking, Ctrl-Z suspend/resume, and event reader.
//!
//! On Unix, input is read by a dedicated thread blocked in `poll(2)` on stdin
//! and a wake pipe. `SIGWINCH` and stop requests write to the wake pipe so an
//! idle reader has zero periodic timer wakeups; the only short timeout is a
//! single 20 ms grace wait after a lone ESC byte to distinguish Escape from a
//! multi-byte escape sequence. Crossterm 0.29's kqueue reader is deliberately
//! bypassed on Unix because edge-triggered `EV_CLEAR` can drop simultaneous
//! TTY input on `SIGWINCH` and spin when a PTY closes mid-poll.
//!
//! On Windows, raw mode and events use `crossterm` polled in 50 ms slices so a
//! blocked reader always exits promptly when the host stops.

use std::io::{self, IsTerminal, Write, stdout};
use std::panic::{self, PanicHookInfo};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::{self, JoinHandle};

use surco_core::Stroke;

use crate::control::{
    ALT_SCREEN_OFF, ALT_SCREEN_ON, ALT_SCROLL_OFF, ALT_SCROLL_ON, BELL, CLEAR_DOWN, HIDE_CURSOR,
    PASTE_OFF, PASTE_ON, SHOW_CURSOR, SYNC_BEGIN, SYNC_END, TITLE_RESTORED, osc52_copy, right,
    title_saved, up,
};

type PanicHook = Box<dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static>;

/// An input or lifecycle event emitted by the terminal device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A decoded keystroke.
    Stroke(Stroke),
    /// A bracketed-paste payload.
    Paste(String),
    /// The terminal dimensions changed.
    Resize { columns: u16, rows: u16 },
    /// Unix suspend chord (`Ctrl-Z`).
    Suspend,
    /// Terminal input reached EOF or hung up.
    Closed,
}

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

/// RAII guard holding full-screen terminal ownership until dropped.
///
/// Switches an interactive terminal into raw mode, enters the alternate screen,
/// enables bracketed paste and alternate scroll, hides the cursor, and chains a
/// panic hook so the terminal is restored even on panic. Mouse capture stays
/// disabled so native terminal text selection keeps working.
pub struct FullScreen {
    found: Option<Arc<PanicHook>>,
    title: WindowTitle,
}

impl FullScreen {
    /// Claims full-screen terminal ownership after checking that stdin and
    /// stdout are interactive terminals.
    pub fn held() -> io::Result<Self> {
        if !is_interactive() {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "terminal is not interactive",
            ));
        }
        let title = WindowTitle::default();
        hold_full_screen(&title)?;
        let found: Arc<PanicHook> = Arc::new(panic::take_hook());
        let (previous, owed) = (Arc::clone(&found), title.clone());
        panic::set_hook(Box::new(move |info| {
            let _ = release_full_screen(&owed);
            previous(info);
        }));
        Ok(Self {
            found: Some(found),
            title,
        })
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

    /// Writes a pre-encoded full-screen frame wrapped in synchronized update
    /// markers (`BSU`/`ESU`).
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

    /// Suspends the process on `Ctrl-Z` (Unix `SIGTSTP`), restoring the host
    /// terminal before stopping and reclaiming full-screen mode upon resume.
    /// No-op on Windows.
    pub fn suspend(&mut self) -> io::Result<()> {
        #[cfg(unix)]
        {
            let saved_title = self.title.current();
            release_full_screen(&self.title)?;
            platform::suspend_self()?;
            hold_full_screen(&self.title)?;
            if let Some(title) = saved_title.as_deref() {
                self.set_title(Some(title))?;
            }
            Ok(())
        }
        #[cfg(not(unix))]
        {
            Ok(())
        }
    }
}

impl Drop for FullScreen {
    fn drop(&mut self) {
        let _ = release_full_screen(&self.title);
        if thread::panicking() {
            return;
        }
        if let Some(found) = self.found.take() {
            drop(panic::take_hook());
            panic::set_hook(Box::new(move |info| found(info)));
        }
    }
}

fn hold_full_screen(title: &WindowTitle) -> io::Result<()> {
    platform::enable_raw_mode()?;
    let mut out = stdout();
    let held = [ALT_SCREEN_ON, PASTE_ON, HIDE_CURSOR, ALT_SCROLL_ON]
        .into_iter()
        .try_for_each(|escape| out.write_all(escape.as_bytes()))
        .and_then(|()| out.flush());
    if let Err(refused) = held {
        let _ = release_full_screen(title);
        return Err(refused);
    }
    Ok(())
}

fn release_full_screen(title: &WindowTitle) -> io::Result<()> {
    let mut out = stdout();
    let steps = [
        out.write_all(ALT_SCROLL_OFF.as_bytes()),
        out.write_all(PASTE_OFF.as_bytes()),
        out.write_all(SHOW_CURSOR.as_bytes()),
        title.given_back(&mut out),
        out.write_all(ALT_SCREEN_OFF.as_bytes()),
        out.flush(),
        platform::disable_raw_mode(),
    ];
    steps.into_iter().collect()
}

/// RAII guard for drawing an interactive prompt or live region in place beneath
/// the current terminal cursor without entering the alternate screen.
pub struct InlineRegion {
    raw: bool,
    found: Option<Arc<PanicHook>>,
    drawn_rows: usize,
    cursor_row: usize,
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
        } else {
            self.cursor_row = last_row;
        }
        frame.push_str(SYNC_END);
        out.write_all(frame.as_bytes())?;
        out.flush()?;
        self.drawn_rows = lines.len();
        Ok(())
    }

    /// Erases the currently drawn region and leaves the cursor at its top row.
    pub fn clear(&mut self, out: &mut impl Write) -> io::Result<()> {
        if self.drawn_rows == 0 {
            return Ok(());
        }
        let mut seq = String::new();
        seq.push('\r');
        seq.push_str(&up(self.cursor_row));
        seq.push_str(CLEAR_DOWN);
        out.write_all(seq.as_bytes())?;
        out.flush()?;
        self.drawn_rows = 0;
        self.cursor_row = 0;
        Ok(())
    }

    /// Suspends the process on `Ctrl-Z` (Unix `SIGTSTP`), clearing the inline
    /// region and restoring terminal modes before stopping, then reclaiming raw
    /// mode and bracketed paste upon resume. No-op on Windows or passive regions.
    pub fn suspend(&mut self, out: &mut impl Write) -> io::Result<()> {
        #[cfg(unix)]
        {
            if !self.raw {
                return Ok(());
            }
            self.clear(out)?;
            release_inline(true)?;
            platform::suspend_self()?;
            hold_inline()?;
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
        out.write_all(SHOW_CURSOR.as_bytes()),
        out.flush(),
    ];
    if raw {
        steps.push(platform::disable_raw_mode());
    }
    steps.into_iter().collect()
}

/// Thread-safe handle used to stop a running [`Reader`] cleanly from another
/// thread.
#[derive(Clone)]
pub struct StopHandle {
    stopped: Arc<AtomicBool>,
    #[cfg(unix)]
    wake: Arc<Mutex<Option<std::fs::File>>>,
}

impl StopHandle {
    /// Signals the associated [`Reader`] thread to stop immediately.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        #[cfg(unix)]
        if let Ok(guard) = self.wake.lock()
            && let Some(mut file) = guard.as_ref()
        {
            let _ = file.write_all(&[1u8]);
        }
    }
}

/// Background terminal input reader.
///
/// Delivers decoded [`Event`]s via a callback or channel and stops cleanly on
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
    /// receiver of [`Event`]s.
    pub fn spawn() -> io::Result<(Self, mpsc::Receiver<Event>)> {
        let (tx, rx) = mpsc::channel();
        let reader = Self::spawn_into(move |ev| {
            let _ = tx.send(ev);
        })?;
        Ok((reader, rx))
    }

    /// Spawns a reader on standard input delivering events to `sink`.
    pub fn spawn_into<F>(sink: F) -> io::Result<Self>
    where
        F: FnMut(Event) + Send + 'static,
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
        F: FnMut(Event) + Send + 'static,
    {
        platform::spawn_reader_from_fd(input, initial_size, false, sink)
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

    use super::{Event, Reader, StopHandle};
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
            .map_err(io::Error::from)?;
        Ok((ws.ws_col, ws.ws_row))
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
        F: FnMut(Event) + Send + 'static,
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
        F: FnMut(Event) + Send + 'static,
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
        let wakeups = Arc::new(AtomicU64::new(0));
        let stop = StopHandle {
            stopped: Arc::clone(&stopped),
            wake: Arc::clone(&wake_write),
        };

        let wakeups_thread = Arc::clone(&wakeups);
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
                    // Flush queued parsed events first.
                    while let Some(ev) = parser.pop() {
                        sink(map_parsed(ev));
                    }
                    if saw_eof && !parser.has_buffered() {
                        sink(Event::Closed);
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
                            sink(Event::Closed);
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
                                if register_sigwinch
                                    && let Ok(size) = terminal_size()
                                    && size != last_size
                                {
                                    last_size = size;
                                    sink(Event::Resize {
                                        columns: size.0,
                                        rows: size.1,
                                    });
                                }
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
            })?;

        Ok(Reader {
            stop,
            wakeups,
            sigwinch_id,
            thread: Some(handle),
        })
    }

    fn map_parsed(ev: Parsed) -> Event {
        match ev {
            Parsed::Stroke(s) => Event::Stroke(s),
            Parsed::Paste(t) => Event::Paste(t),
            Parsed::Suspend => Event::Suspend,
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

    use crossterm::event::{Event as CtEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
    use surco_core::{Key, Mods, Stroke};

    use super::{Event, Reader, StopHandle};

    const WINDOWS_POLL_SLICE: Duration = Duration::from_millis(50);

    pub(super) fn enable_raw_mode() -> io::Result<()> {
        crossterm::terminal::enable_raw_mode()
    }

    pub(super) fn disable_raw_mode() -> io::Result<()> {
        crossterm::terminal::disable_raw_mode()
    }

    pub(super) fn terminal_size() -> io::Result<(u16, u16)> {
        crossterm::terminal::size()
    }

    pub(super) fn spawn_reader<F>(mut sink: F) -> io::Result<Reader>
    where
        F: FnMut(Event) + Send + 'static,
    {
        let stopped = Arc::new(AtomicBool::new(false));
        let wakeups = Arc::new(AtomicU64::new(0));
        let stop = StopHandle {
            stopped: Arc::clone(&stopped),
        };
        let wakeups_thread = Arc::clone(&wakeups);
        let handle = thread::Builder::new()
            .name("surco-tty-reader".to_string())
            .spawn(move || {
                while !stopped.load(Ordering::SeqCst) {
                    match crossterm::event::poll(WINDOWS_POLL_SLICE) {
                        Ok(false) => {
                            wakeups_thread.fetch_add(1, Ordering::Relaxed);
                        }
                        Ok(true) => {
                            wakeups_thread.fetch_add(1, Ordering::Relaxed);
                            match crossterm::event::read() {
                                Ok(ev) => {
                                    if let Some(mapped) = map_crossterm(ev) {
                                        sink(mapped);
                                    }
                                }
                                Err(_) => {
                                    sink(Event::Closed);
                                    break;
                                }
                            }
                        }
                        Err(_) => {
                            sink(Event::Closed);
                            break;
                        }
                    }
                }
            })?;
        Ok(Reader {
            stop,
            wakeups,
            thread: Some(handle),
        })
    }

    fn map_crossterm(ev: CtEvent) -> Option<Event> {
        match ev {
            CtEvent::Key(key) => map_key(key).map(Event::Stroke),
            CtEvent::Paste(text) => Some(Event::Paste(text)),
            CtEvent::Resize(columns, rows) => Some(Event::Resize { columns, rows }),
            CtEvent::FocusGained | CtEvent::FocusLost | CtEvent::Mouse(_) => None,
        }
    }

    fn map_key(key: KeyEvent) -> Option<Stroke> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        let mods = Mods {
            control: key.modifiers.contains(KeyModifiers::CONTROL),
            alt: key.modifiers.contains(KeyModifiers::ALT),
            shift: key.modifiers.contains(KeyModifiers::SHIFT),
            command: key.modifiers.contains(KeyModifiers::SUPER),
        };
        let control_only = mods.control && !mods.alt;
        match key.code {
            KeyCode::Char('c' | 'C') if control_only && !mods.command => Some(Stroke::Interrupt),
            KeyCode::Char(ch)
                if !ch.is_control()
                    && ((!mods.control && !mods.alt && !mods.command)
                        || (mods.control && mods.alt && !mods.command)) =>
            {
                Some(Stroke::Char(ch))
            }
            KeyCode::Char(ch) if !ch.is_control() => Some(Stroke::Chord(mods, Key::Char(ch))),
            KeyCode::Enter if !mods.any() => Some(Stroke::Enter),
            KeyCode::Enter => Some(Stroke::Chord(mods, Key::Enter)),
            KeyCode::Esc => Some(Stroke::Decline),
            KeyCode::Backspace if !mods.any() => Some(Stroke::Backspace),
            KeyCode::Backspace => Some(Stroke::Chord(mods, Key::Backspace)),
            KeyCode::Delete if !mods.any() => Some(Stroke::Delete),
            KeyCode::Delete => Some(Stroke::Chord(mods, Key::Delete)),
            KeyCode::Left if !mods.any() => Some(Stroke::Left),
            KeyCode::Left => Some(Stroke::Chord(mods, Key::Left)),
            KeyCode::Right if !mods.any() => Some(Stroke::Right),
            KeyCode::Right => Some(Stroke::Chord(mods, Key::Right)),
            KeyCode::Up if !mods.any() => Some(Stroke::Up),
            KeyCode::Up => Some(Stroke::Chord(mods, Key::Up)),
            KeyCode::Down if !mods.any() => Some(Stroke::Down),
            KeyCode::Down => Some(Stroke::Chord(mods, Key::Down)),
            KeyCode::Home if !mods.any() => Some(Stroke::Home),
            KeyCode::Home => Some(Stroke::Chord(mods, Key::Home)),
            KeyCode::End if !mods.any() => Some(Stroke::End),
            KeyCode::End => Some(Stroke::Chord(mods, Key::End)),
            KeyCode::PageUp if !mods.any() => Some(Stroke::PageUp),
            KeyCode::PageUp => Some(Stroke::Chord(mods, Key::PageUp)),
            KeyCode::PageDown if !mods.any() => Some(Stroke::PageDown),
            KeyCode::PageDown => Some(Stroke::Chord(mods, Key::PageDown)),
            KeyCode::Tab if mods == Mods::SHIFT => Some(Stroke::BackTab),
            KeyCode::Tab if !mods.any() => Some(Stroke::Tab),
            KeyCode::Tab => Some(Stroke::Chord(mods, Key::Tab)),
            KeyCode::BackTab => Some(Stroke::BackTab),
            _ => None,
        }
    }
}
