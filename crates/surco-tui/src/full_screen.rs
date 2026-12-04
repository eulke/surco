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
use std::time::Duration;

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
pub(crate) fn ensure_input_alive() -> io::Result<()> {
    use std::os::fd::AsFd;

    use nix::errno::Errno;
    use nix::poll::{PollFd, PollFlags, PollTimeout, poll};

    let stdin = io::stdin();
    let mut fds = [PollFd::new(stdin.as_fd(), PollFlags::POLLIN)];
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

#[cfg(not(unix))]
pub(crate) fn ensure_input_alive() -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
pub(crate) fn poll_input_ready(timeout: Duration) -> io::Result<bool> {
    use std::os::fd::AsFd;

    use nix::errno::Errno;
    use nix::poll::{PollFd, PollFlags, PollTimeout, poll};

    // Wait via nix::poll instead of blocking inside crossterm::event::poll(timeout):
    // crossterm 0.29's unix mio reader loops indefinitely on Ok(0)/EIO when the
    // PTY master closes mid-poll.
    let stdin = io::stdin();
    let mut fds = [PollFd::new(stdin.as_fd(), PollFlags::POLLIN)];
    let poll_timeout = if timeout.is_zero() {
        PollTimeout::ZERO
    } else if let Ok(ms) = u32::try_from(timeout.as_millis()) {
        PollTimeout::try_from(ms.max(1)).unwrap_or(PollTimeout::MAX)
    } else {
        PollTimeout::MAX
    };

    match poll(&mut fds, poll_timeout) {
        Ok(0) => Ok(false),
        Ok(_) => {
            let revents = fds[0].revents().unwrap_or(PollFlags::empty());
            if revents.intersects(PollFlags::POLLHUP | PollFlags::POLLERR | PollFlags::POLLNVAL) {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "terminal input closed",
                ));
            }
            Ok(revents.contains(PollFlags::POLLIN))
        }
        Err(Errno::EINTR) => {
            ensure_input_alive()?;
            Ok(true)
        }
        Err(err) => Err(io::Error::from(err)),
    }
}

#[cfg(not(unix))]
pub(crate) fn poll_input_ready(timeout: Duration) -> io::Result<bool> {
    crossterm::event::poll(timeout)
}

#[cfg(test)]
mod tests;
