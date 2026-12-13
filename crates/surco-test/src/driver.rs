//! Cross-platform pseudo-terminal test driver built over `portable-pty` and
//! `vt100` for end-to-end CLI and terminal application testing.

use std::io::{self, Read, Write};
use std::num::NonZeroU16;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use portable_pty::{
    Child, CommandBuilder, ExitStatus, MasterPty, NativePtySystem, PtySize, PtySystem,
};

const DSR_QUERY: &[u8] = &[0x1b, b'[', b'6', b'n'];
const DSR_REPLY: &[u8] = &[0x1b, b'[', b'1', b';', b'1', b'R'];

/// Live pseudo-terminal harness that spawns a child binary at an exact
/// unclamped `(cols, rows)` size, feeds terminal output through `vt100`,
/// answers Windows ConPTY DSR cursor queries automatically, and collects both
/// raw PTY output and rendered screen rows.
pub struct PtyDriver {
    master: Option<Box<dyn MasterPty + Send>>,
    writer: Option<Box<dyn Write + Send>>,
    child: Box<dyn Child + Send + Sync>,
    rx: mpsc::Receiver<Vec<u8>>,
    reader_thread: Option<JoinHandle<()>>,
    vt: vt100::Parser,
    cols: u16,
    rows: u16,
    captured: Vec<u8>,
    dsr_cursor: usize,
}

impl PtyDriver {
    /// Spawns `cmd` inside a fresh pseudo-terminal of size `(cols, rows)`.
    pub fn spawn(cmd: CommandBuilder, cols: u16, rows: u16) -> io::Result<Self> {
        let safe_cols = cols.max(1);
        let safe_rows = rows.max(1);
        let pty_system = NativePtySystem::default();
        let pair = pty_system
            .openpty(PtySize {
                rows: safe_rows,
                cols: safe_cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(io::Error::other)?;

        let child = pair.slave.spawn_command(cmd).map_err(io::Error::other)?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().map_err(io::Error::other)?;
        let writer = pair.master.take_writer().map_err(io::Error::other)?;

        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let reader_thread = thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        });

        let nz_rows = NonZeroU16::new(safe_rows).unwrap_or(NonZeroU16::MIN);
        let nz_cols = NonZeroU16::new(safe_cols).unwrap_or(NonZeroU16::MIN);
        Ok(Self {
            master: Some(pair.master),
            writer: Some(writer),
            child,
            rx,
            reader_thread: Some(reader_thread),
            vt: vt100::Parser::new(nz_rows, nz_cols, 0),
            cols: safe_cols,
            rows: safe_rows,
            captured: Vec::new(),
            dsr_cursor: 0,
        })
    }

    /// Sends raw bytes to the child's pseudo-terminal input.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        if let Some(w) = &mut self.writer {
            w.write_all(bytes)?;
            w.flush()?;
        }
        Ok(())
    }

    /// Resizes the pseudo-terminal and virtual `vt100` screen.
    pub fn resize(&mut self, cols: u16, rows: u16) -> io::Result<()> {
        self.cols = cols.max(1);
        self.rows = rows.max(1);
        if let Some(master) = &self.master {
            master
                .resize(PtySize {
                    rows: self.rows,
                    cols: self.cols,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(io::Error::other)?;
        }
        let nz_rows = NonZeroU16::new(self.rows).unwrap_or(NonZeroU16::MIN);
        let nz_cols = NonZeroU16::new(self.cols).unwrap_or(NonZeroU16::MIN);
        self.vt.screen_mut().set_size(nz_rows, nz_cols);
        Ok(())
    }

    /// Waits up to `timeout` until `needle` appears in either the rendered
    /// virtual screen or raw PTY output.
    pub fn wait_for(&mut self, needle: &str, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            self.pump_nonblocking();
            if self.screen_text().contains(needle) || self.captured_text().contains(needle) {
                return true;
            }
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let slice = rem.min(Duration::from_millis(50));
            if let Ok(chunk) = self.rx.recv_timeout(slice) {
                self.ingest(&chunk);
            }
        }
    }

    /// Waits up to `timeout` for the child process to exit, draining any
    /// remaining buffered output before returning its [`ExitStatus`].
    pub fn wait_exit(&mut self, timeout: Duration) -> io::Result<ExitStatus> {
        let deadline = Instant::now() + timeout;
        let status = loop {
            self.pump_nonblocking();
            if let Some(status) = self.child.try_wait()? {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "timed out waiting for PTY child exit; captured: {:?}",
                        self.captured_text()
                    ),
                ));
            }
            let rem = deadline.saturating_duration_since(Instant::now());
            let slice = rem.min(Duration::from_millis(25));
            if let Ok(chunk) = self.rx.recv_timeout(slice) {
                self.ingest(&chunk);
            }
        };

        // Drain any remaining bytes flushed right as the child exited.
        let drain_deadline = Instant::now() + Duration::from_millis(250);
        while let Some(rem) = drain_deadline.checked_duration_since(Instant::now()) {
            match self.rx.recv_timeout(rem.min(Duration::from_millis(25))) {
                Ok(chunk) => self.ingest(&chunk),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if self.rx.try_recv().is_err() {
                        break;
                    }
                }
            }
        }
        self.close_handles();
        Ok(status)
    }

    /// Returns the current visible text rendered on the virtual `vt100` screen.
    #[must_use]
    pub fn screen_text(&self) -> String {
        self.vt.screen().contents()
    }

    /// Returns every visible row on the virtual `vt100` screen.
    #[must_use]
    pub fn rows(&self) -> Vec<String> {
        self.vt.screen().rows(0, self.cols).collect()
    }

    /// Returns all raw bytes read from the PTY master so far.
    #[must_use]
    pub fn captured_bytes(&self) -> &[u8] {
        &self.captured
    }

    /// Returns all raw PTY output decoded lossily as UTF-8.
    #[must_use]
    pub fn captured_text(&self) -> String {
        String::from_utf8_lossy(&self.captured).into_owned()
    }

    fn pump_nonblocking(&mut self) {
        while let Ok(chunk) = self.rx.try_recv() {
            self.ingest(&chunk);
        }
    }

    fn ingest(&mut self, chunk: &[u8]) {
        self.captured.extend_from_slice(chunk);
        self.vt.process(chunk);
        self.respond_dsr();
    }

    fn respond_dsr(&mut self) {
        let slice = &self.captured[self.dsr_cursor..];
        let mut i = 0;
        while i + DSR_QUERY.len() <= slice.len() {
            if &slice[i..i + DSR_QUERY.len()] == DSR_QUERY {
                if let Some(w) = &mut self.writer {
                    let _ = w.write_all(DSR_REPLY);
                    let _ = w.flush();
                }
                i += DSR_QUERY.len();
            } else {
                i += 1;
            }
        }
        self.dsr_cursor = self.captured.len().saturating_sub(DSR_QUERY.len() - 1);
    }

    fn close_handles(&mut self) {
        drop(self.writer.take());
        drop(self.master.take());
        if let Some(handle) = self.reader_thread.take() {
            let _ = handle.join();
        }
        while let Ok(chunk) = self.rx.try_recv() {
            self.captured.extend_from_slice(&chunk);
            self.vt.process(&chunk);
        }
    }
}

impl Drop for PtyDriver {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.close_handles();
    }
}
