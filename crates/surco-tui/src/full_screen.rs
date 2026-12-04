//! RAII full-screen terminal ownership and window-title restoration.
//!
//! [`FullScreen::held`] switches an interactive terminal into raw mode, enters
//! the alternate screen, enables bracketed paste and alternate scroll, hides the
//! cursor, and installs a chained panic hook so the terminal is restored even
//! when a release build aborts on panic.
//!
//! Mouse capture is intentionally omitted so terminal text selection and
//! copying remain functional.

use std::io::{self, IsTerminal, Write, stdout};
use std::panic::{self, PanicHookInfo};
use std::sync::{Arc, Mutex, PoisonError};

use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use surco_cli::paint::{
    ALT_SCREEN_OFF, ALT_SCREEN_ON, ALT_SCROLL_OFF, ALT_SCROLL_ON, HIDE_CURSOR, PASTE_OFF, PASTE_ON,
    SHOW_CURSOR, TITLE_RESTORED, title_saved,
};

type PanicHook = Box<dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static>;

/// RAII guard holding full-screen terminal ownership until dropped.
pub struct FullScreen {
    found: Option<Arc<PanicHook>>,
    title: WindowTitle,
}

impl FullScreen {
    /// Claims full-screen terminal ownership after verifying that both `stdin`
    /// and `stdout` refer to interactive terminals.
    ///
    /// Returns [`io::ErrorKind::NotConnected`] immediately without modifying
    /// terminal attributes when either stream is not a TTY.
    pub fn held() -> io::Result<FullScreen> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "terminal is not interactive",
            ));
        }
        let title = WindowTitle::default();
        hold(&title)?;
        let found: Arc<PanicHook> = Arc::new(panic::take_hook());
        let (previous, owed) = (Arc::clone(&found), title.clone());
        panic::set_hook(Box::new(move |info| {
            // Best-effort restore before delegating to the prior panic hook.
            let _ = give_back(&owed);
            previous(info);
        }));
        Ok(FullScreen {
            found: Some(found),
            title,
        })
    }

    /// Returns a handle to the tracked host window title.
    #[must_use]
    pub fn window_title(&self) -> WindowTitle {
        self.title.clone()
    }

    /// Suspends the process on `Ctrl-Z` (Unix `SIGTSTP`), restoring the host
    /// terminal before stopping and reclaiming full-screen mode upon resume.
    ///
    /// On non-Unix targets this is a no-op returning `Ok(())`.
    pub fn suspend(&mut self) -> io::Result<()> {
        #[cfg(unix)]
        {
            give_back(&self.title)?;
            nix::sys::signal::raise(nix::sys::signal::Signal::SIGTSTP)?;
            hold(&self.title)
        }
        #[cfg(not(unix))]
        {
            Ok(())
        }
    }
}

impl Drop for FullScreen {
    fn drop(&mut self) {
        // Best-effort restore on drop; errors cannot be surfaced from Drop.
        let _ = give_back(&self.title);
        // Never replace the panic hook while actively unwinding a panic.
        if std::thread::panicking() {
            return;
        }
        if let Some(found) = self.found.take() {
            drop(panic::take_hook());
            panic::set_hook(Box::new(move |info| found(info)));
        }
    }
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

    pub(crate) fn current(&self) -> Option<String> {
        self.given
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

fn hold(title: &WindowTitle) -> io::Result<()> {
    enable_raw_mode()?;
    let mut out = stdout();
    let held = [ALT_SCREEN_ON, PASTE_ON, HIDE_CURSOR, ALT_SCROLL_ON]
        .into_iter()
        .try_for_each(|escape| out.write_all(escape.as_bytes()))
        .and_then(|()| out.flush());
    if let Err(refused) = held {
        // Best-effort restore so partial setup does not leak raw mode or alt screen.
        let _ = give_back(title);
        return Err(refused);
    }
    Ok(())
}

fn give_back(title: &WindowTitle) -> io::Result<()> {
    let mut out = stdout();
    let steps = [
        out.write_all(ALT_SCROLL_OFF.as_bytes()),
        out.write_all(PASTE_OFF.as_bytes()),
        out.write_all(SHOW_CURSOR.as_bytes()),
        title.given_back(&mut out),
        out.write_all(ALT_SCREEN_OFF.as_bytes()),
        out.flush(),
        disable_raw_mode(),
    ];
    steps.into_iter().collect()
}

#[cfg(unix)]
pub(crate) use unix_events::UnixTerminalEvents as TerminalEvents;

#[cfg(not(unix))]
pub(crate) use fallback_events::FallbackTerminalEvents as TerminalEvents;

#[cfg(unix)]
mod unix_events {
    use std::collections::VecDeque;
    use std::fs::File;
    use std::io::{self, Read};
    use std::os::fd::AsFd;
    use std::time::{Duration, Instant};

    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
    use nix::errno::Errno;
    use nix::poll::{PollFd, PollFlags, PollTimeout, poll};

    // On Unix, read stdin via level-triggered nix::poll + direct unbuffered read(2)
    // and track terminal size via TIOCGWINSZ instead of crossterm 0.29's mio/kqueue
    // EventSource. crossterm's UnixInternalEventSource uses edge-triggered kqueue
    // (EV_CLEAR) and returns early on SIGNAL_TOKEN (SIGWINCH), dropping any
    // simultaneous TTY_TOKEN edge and stranding unread keystrokes in the kernel
    // buffer, and also spins on Ok(0)/EIO when a PTY master closes mid-poll.
    const RESIZE_CHECK_SLICE: Duration = Duration::from_millis(25);
    const ESC_GRACE: Duration = Duration::from_millis(20);
    const MAX_READ_BATCH: usize = 64 * 1024;
    const MAX_CSI_BYTES: usize = 256;
    const MAX_OSC_BYTES: usize = 4096;
    const MAX_PASTE_BYTES: usize = 1024 * 1024;

    pub(crate) struct UnixTerminalEvents {
        input: File,
        buf: Vec<u8>,
        queued: VecDeque<Event>,
        last_size: (u16, u16),
        saw_eof: bool,
    }

    impl UnixTerminalEvents {
        pub(crate) fn new() -> io::Result<Self> {
            let owned = io::stdin().as_fd().try_clone_to_owned()?;
            let input = File::from(owned);
            let last_size = crossterm::terminal::size()?;
            Ok(Self {
                input,
                buf: Vec::with_capacity(256),
                queued: VecDeque::with_capacity(16),
                last_size,
                saw_eof: false,
            })
        }

        #[cfg(test)]
        pub(super) fn from_file(input: File, last_size: (u16, u16)) -> Self {
            Self {
                input,
                buf: Vec::with_capacity(256),
                queued: VecDeque::with_capacity(16),
                last_size,
                saw_eof: false,
            }
        }

        pub(crate) fn poll_next(&mut self, timeout: Duration) -> io::Result<Option<Event>> {
            if let Some(ev) = self.queued.pop_front() {
                return Ok(Some(ev));
            }
            if !self.saw_eof {
                self.read_nonblocking_and_parse(timeout.is_zero())?;
                self.check_resize()?;
                if let Some(ev) = self.queued.pop_front() {
                    return Ok(Some(ev));
                }
            } else if !self.buf.is_empty() {
                parse_buffered_with(&mut self.buf, &mut self.queued, false, false);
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

            let deadline = Instant::now() + timeout;
            loop {
                self.check_resize()?;
                if let Some(ev) = self.queued.pop_front() {
                    return Ok(Some(ev));
                }
                if self.saw_eof && self.buf.is_empty() {
                    return Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "terminal input closed",
                    ));
                }

                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    if needs_esc_grace(&self.buf) {
                        parse_buffered_with(&mut self.buf, &mut self.queued, !self.saw_eof, false);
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
                            parse_buffered_with(
                                &mut self.buf,
                                &mut self.queued,
                                !self.saw_eof,
                                false,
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
                            parse_buffered_with(
                                &mut self.buf,
                                &mut self.queued,
                                !self.saw_eof,
                                !self.saw_eof,
                            );
                            if !self.saw_eof && needs_esc_grace(&self.buf) && self.queued.is_empty()
                            {
                                self.finish_incomplete_sequence()?;
                            }
                            self.check_resize()?;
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
                            parse_buffered_with(&mut self.buf, &mut self.queued, false, false);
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

        pub(crate) fn try_next(&mut self) -> io::Result<Option<Event>> {
            if let Some(ev) = self.queued.pop_front() {
                return Ok(Some(ev));
            }
            if self.saw_eof {
                if !self.buf.is_empty() {
                    parse_buffered_with(&mut self.buf, &mut self.queued, false, false);
                    if let Some(ev) = self.queued.pop_front() {
                        return Ok(Some(ev));
                    }
                }
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "terminal input closed",
                ));
            }
            self.read_nonblocking_and_parse(true)?;
            self.check_resize()?;
            Ok(self.queued.pop_front())
        }

        fn read_nonblocking_and_parse(&mut self, wait_esc_grace: bool) -> io::Result<()> {
            let mut fds = [PollFd::new(self.input.as_fd(), PollFlags::POLLIN)];
            loop {
                match poll(&mut fds, PollTimeout::ZERO) {
                    Err(Errno::EINTR) => continue,
                    Err(err) => return Err(io::Error::from(err)),
                    Ok(0) => {
                        if !self.buf.is_empty() {
                            if wait_esc_grace && needs_esc_grace(&self.buf) {
                                self.finish_incomplete_sequence()?;
                            } else {
                                parse_buffered_with(&mut self.buf, &mut self.queued, true, true);
                            }
                        }
                        return Ok(());
                    }
                    Ok(_) => {
                        let revents = fds[0].revents().unwrap_or(PollFlags::empty());
                        if revents.contains(PollFlags::POLLIN) {
                            self.drain_available_bytes()?;
                            parse_buffered_with(
                                &mut self.buf,
                                &mut self.queued,
                                !self.saw_eof,
                                !self.saw_eof,
                            );
                            if !self.saw_eof
                                && wait_esc_grace
                                && needs_esc_grace(&self.buf)
                                && self.queued.is_empty()
                            {
                                self.finish_incomplete_sequence()?;
                            }
                            self.check_resize()?;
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
                            parse_buffered_with(&mut self.buf, &mut self.queued, false, false);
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

        fn finish_incomplete_sequence(&mut self) -> io::Result<()> {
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
                            parse_buffered_with(
                                &mut self.buf,
                                &mut self.queued,
                                !self.saw_eof,
                                !self.saw_eof,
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
                parse_buffered_with(&mut self.buf, &mut self.queued, !self.saw_eof, false);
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

        fn check_resize(&mut self) -> io::Result<()> {
            match crossterm::terminal::size() {
                Ok(size) => {
                    if size != self.last_size {
                        self.last_size = size;
                        self.queued.push_back(Event::Resize(size.0, size.1));
                    }
                    Ok(())
                }
                Err(err) => {
                    // Never drop already-buffered or still-readable bytes when the PTY
                    // closes immediately after sending input (`POLLIN | POLLHUP`).
                    if !self.queued.is_empty() || !self.buf.is_empty() || self.has_pollin()? {
                        return Ok(());
                    }
                    self.ensure_alive()?;
                    Err(err)
                }
            }
        }

        fn has_pollin(&self) -> io::Result<bool> {
            let mut fds = [PollFd::new(self.input.as_fd(), PollFlags::POLLIN)];
            loop {
                match poll(&mut fds, PollTimeout::ZERO) {
                    Ok(0) => return Ok(false),
                    Ok(_) => {
                        let revents = fds[0].revents().unwrap_or(PollFlags::empty());
                        return Ok(revents.contains(PollFlags::POLLIN));
                    }
                    Err(Errno::EINTR) => continue,
                    Err(err) => return Err(io::Error::from(err)),
                }
            }
        }

        fn ensure_alive(&self) -> io::Result<()> {
            let mut fds = [PollFd::new(self.input.as_fd(), PollFlags::POLLIN)];
            loop {
                match poll(&mut fds, PollTimeout::ZERO) {
                    Ok(_) => {
                        let revents = fds[0].revents().unwrap_or(PollFlags::empty());
                        if revents.intersects(
                            PollFlags::POLLHUP | PollFlags::POLLERR | PollFlags::POLLNVAL,
                        ) {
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

    #[cfg(test)]
    pub(super) fn parse_buffered(buf: &mut Vec<u8>, out: &mut VecDeque<Event>, more_coming: bool) {
        parse_buffered_with(buf, out, more_coming, more_coming);
    }

    pub(super) fn parse_buffered_with(
        buf: &mut Vec<u8>,
        out: &mut VecDeque<Event>,
        wait_utf8: bool,
        wait_esc: bool,
    ) {
        while !buf.is_empty() {
            match parse_one(buf, wait_utf8, wait_esc) {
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

    fn parse_one(buf: &[u8], wait_utf8: bool, wait_esc: bool) -> ParseStep {
        let Some(&first) = buf.first() else {
            return ParseStep::NeedMore;
        };
        match first {
            b'\r' => ParseStep::Event(1, Event::Key(KeyCode::Enter.into())),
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
            b'\x1b' => parse_escape(buf, wait_utf8, wait_esc),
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

    fn parse_escape(buf: &[u8], wait_utf8: bool, wait_esc: bool) -> ParseStep {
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
            _ => match parse_one(&buf[1..], wait_utf8, wait_esc) {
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
            // Cursor position report `ESC [ Cy ; Cx R`, not `F3` with modifiers.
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

#[cfg(not(unix))]
mod fallback_events {
    use std::io;
    use std::time::Duration;

    use crossterm::event::Event;

    pub(crate) struct FallbackTerminalEvents;

    impl FallbackTerminalEvents {
        pub(crate) fn new() -> io::Result<Self> {
            Ok(Self)
        }

        pub(crate) fn poll_next(&mut self, timeout: Duration) -> io::Result<Option<Event>> {
            if crossterm::event::poll(timeout)? {
                Ok(Some(crossterm::event::read()?))
            } else {
                Ok(None)
            }
        }

        pub(crate) fn try_next(&mut self) -> io::Result<Option<Event>> {
            if crossterm::event::poll(Duration::ZERO)? {
                Ok(Some(crossterm::event::read()?))
            } else {
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests;
