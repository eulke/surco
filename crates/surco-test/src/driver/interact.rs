//! Step-by-step and batch headless drivers for [`surco_cli::interact`]
//! inline prompts and [`surco_cli::interact::LiveRegion`].

use std::io;

use surco_cli::Terminal;
use surco_cli::interact::{Answered, MockHost, NoAnswer, Place, PromptHost, pasted_strokes};
use surco_core::{Answerable, Press, Stroke};

use super::vt::{DriverError, VtScreen, VtTerminal, replay_frames, split_sync_frames};

/// Step-by-step headless driver for any [`Answerable`] inline prompt from
/// [`surco_cli::interact`], capturing live [`Place`] redraws in [`VtTerminal`].
pub struct InteractDriver<P: Answerable> {
    host: MockHost,
    place: Place,
    prompt: P,
    vt: VtTerminal,
    cols: u16,
    rows: u16,
    fed_bytes: usize,
    last_delta: Vec<u8>,
    last_frame: Vec<u8>,
    outcome: Option<Answered<P::Answer>>,
    finished: bool,
}

impl<P: Answerable> InteractDriver<P> {
    /// Creates an [`InteractDriver`] backed by a fresh attended [`MockHost`] of
    /// `cols x rows`, enters raw mode, and draws the initial prompt frame.
    ///
    /// # Errors
    /// Returns [`DriverError::InvalidSize`] when `cols == 0` or `rows == 0`,
    /// or [`DriverError::Io`] / [`DriverError::Prompt`] on host error.
    pub fn new(prompt: P, cols: u16, rows: u16) -> Result<Self, DriverError> {
        let host = MockHost::new(usize::from(cols), usize::from(rows));
        Self::with_host(prompt, host)
    }

    /// Creates an [`InteractDriver`] using a caller-configured [`MockHost`],
    /// enters raw mode, and draws the initial prompt frame.
    ///
    /// # Errors
    /// Returns [`DriverError::Prompt`] with `NotConnected` when `!host.is_attended()`,
    /// [`DriverError::InvalidSize`] when `host.size()` is zero or exceeds `u16::MAX`,
    /// or [`DriverError::Io`] on host error.
    pub fn with_host(prompt: P, mut host: MockHost) -> Result<Self, DriverError> {
        if !host.is_attended() {
            return Err(DriverError::Prompt(NoAnswer::Unreadable(io::Error::new(
                io::ErrorKind::NotConnected,
                "not an interactive terminal",
            ))));
        }
        let (cols_sz, rows_sz) = host.size()?;
        let cols = u16::try_from(cols_sz).map_err(|_| DriverError::InvalidSize {
            cols: u16::MAX,
            rows: u16::MAX,
        })?;
        let rows = u16::try_from(rows_sz).map_err(|_| DriverError::InvalidSize {
            cols: u16::MAX,
            rows: u16::MAX,
        })?;
        let vt = VtTerminal::new(cols, rows)?;

        host.discard_pending()?;
        host.enter_raw()?;

        let mut driver = Self {
            host,
            place: Place::default(),
            prompt,
            vt,
            cols,
            rows,
            fed_bytes: 0,
            last_delta: Vec::new(),
            last_frame: Vec::new(),
            outcome: None,
            finished: false,
        };
        driver.redraw_and_feed()?;
        Ok(driver)
    }

    fn redraw_and_feed(&mut self) -> Result<(), DriverError> {
        let (columns, rows) = self.host.size()?;
        let look = self.host.look(columns);
        let block = self.prompt.block(&look);
        let mut terminal = Terminal::on(look);
        if let Some(theme) = self.host.theme().cloned() {
            terminal = terminal.with_theme(theme);
        }
        let placed = terminal.held(&block, columns, rows);
        if let Some(laid) = placed.laid {
            self.prompt.laid(laid);
        }
        self.place.draw(&mut self.host, &placed, &look)?;
        self.feed_new_bytes();
        Ok(())
    }

    fn feed_new_bytes(&mut self) {
        let out = self.host.output();
        if self.fed_bytes < out.len() {
            let delta = &out[self.fed_bytes..];
            self.vt.process(delta);
            self.last_delta = delta.to_vec();
            if let Some(frame) = split_sync_frames(delta).last() {
                self.last_frame = frame.to_vec();
            }
            self.fed_bytes = out.len();
        } else {
            self.last_delta.clear();
        }
    }

    fn finish_with(&mut self, answer: Answered<P::Answer>) -> Result<(), DriverError> {
        let erase_res = self.place.erase(&mut self.host);
        let leave_res = self.host.leave_raw();
        self.feed_new_bytes();
        self.outcome = Some(answer);
        self.finished = true;
        erase_res?;
        leave_res?;
        Ok(())
    }

    /// Sends one [`Stroke`] to the prompt, returning `Ok(true)` if the prompt
    /// remains active or `Ok(false)` once it completes (`Answer`, `Decline`, or
    /// `Interrupt`).
    ///
    /// # Errors
    /// Returns [`DriverError::AlreadyFinished`] if the prompt already ended, or
    /// [`DriverError::Io`] on host error.
    pub fn press(&mut self, stroke: Stroke) -> Result<bool, DriverError> {
        if self.finished {
            return Err(DriverError::AlreadyFinished);
        }
        if self.host.should_stop() {
            self.finish_with(Err(NoAnswer::Interrupted))?;
            return Ok(false);
        }
        if stroke == Stroke::Ignored {
            return Ok(true);
        }
        match self.prompt.press(stroke) {
            Press::Stay | Press::Moved => {
                self.redraw_and_feed()?;
                Ok(true)
            }
            Press::Answer(value) => {
                self.finish_with(Ok(value))?;
                Ok(false)
            }
            Press::Decline => {
                self.finish_with(Err(NoAnswer::Declined))?;
                Ok(false)
            }
            Press::Interrupt => {
                self.finish_with(Err(NoAnswer::Interrupted))?;
                Ok(false)
            }
        }
    }

    /// Sends a sequence of [`Stroke`]s, stopping as soon as the prompt finishes.
    ///
    /// # Errors
    /// Returns [`DriverError::AlreadyFinished`] if already finished, or
    /// [`DriverError::Io`] on host error.
    pub fn press_all(
        &mut self,
        strokes: impl IntoIterator<Item = Stroke>,
    ) -> Result<bool, DriverError> {
        if self.finished {
            return Err(DriverError::AlreadyFinished);
        }
        for stroke in strokes {
            if !self.press(stroke)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Types printable text (`\n` -> `Enter`, `\t` -> `Tab`) one stroke at a
    /// time, stopping early if the prompt finishes.
    ///
    /// # Errors
    /// Returns [`DriverError::AlreadyFinished`] if already finished, or
    /// [`DriverError::Io`] on host error.
    pub fn type_text(&mut self, text: &str) -> Result<bool, DriverError> {
        if self.finished {
            return Err(DriverError::AlreadyFinished);
        }
        for ch in text.chars() {
            let stroke = match ch {
                '\n' | '\r' => Stroke::Enter,
                '\t' => Stroke::Tab,
                other if !other.is_control() => Stroke::Insert(other),
                _ => continue,
            };
            if !self.press(stroke)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Delivers a bracketed-paste string using the same `prompt.typing()` guard
    /// and [`pasted_strokes`] folding as [`surco_cli::interact::hold`].
    ///
    /// # Errors
    /// Returns [`DriverError::AlreadyFinished`] if already finished, or
    /// [`DriverError::Io`] on host error.
    pub fn paste(&mut self, text: &str) -> Result<bool, DriverError> {
        if self.finished {
            return Err(DriverError::AlreadyFinished);
        }
        if !self.prompt.typing() {
            return Ok(true);
        }
        let mut changed = false;
        for stroke in pasted_strokes(text, true) {
            changed = true;
            match self.prompt.press(stroke) {
                Press::Stay | Press::Moved => {}
                Press::Answer(value) => {
                    self.finish_with(Ok(value))?;
                    return Ok(false);
                }
                Press::Decline => {
                    self.finish_with(Err(NoAnswer::Declined))?;
                    return Ok(false);
                }
                Press::Interrupt => {
                    self.finish_with(Err(NoAnswer::Interrupted))?;
                    return Ok(false);
                }
            }
        }
        if changed {
            self.redraw_and_feed()?;
        }
        Ok(true)
    }

    /// Resizes the host terminal to `cols x rows` and triggers a [`Place`]
    /// redraw.
    ///
    /// Note that `vt100` `0.18` does not reflow previously wrapped lines on
    /// shrink; use [`Self::current_frame_screen`] to inspect the clean rendered
    /// frame at the new dimensions alongside [`Place::climb`].
    ///
    /// # Errors
    /// Returns [`DriverError::AlreadyFinished`] if finished,
    /// [`DriverError::InvalidSize`] when `cols == 0` or `rows == 0`, or
    /// [`DriverError::Io`] on host error.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), DriverError> {
        if self.finished {
            return Err(DriverError::AlreadyFinished);
        }
        self.vt.set_size(cols, rows)?;
        self.cols = cols;
        self.rows = rows;
        self.host.set_size(usize::from(cols), usize::from(rows));
        self.redraw_and_feed()
    }

    /// Returns a snapshot of the continuous [`VtTerminal`] stream.
    #[must_use]
    pub fn screen(&self) -> VtScreen {
        self.vt.snapshot()
    }

    /// Parses only the latest synchronized frame (`SYNC_BEGIN..SYNC_END`) in a
    /// fresh `(cols, rows)` [`VtTerminal`], avoiding `vt100 0.18` non-reflow
    /// artifacts across wrapping width shrinks.
    ///
    /// # Errors
    /// Returns [`DriverError::InvalidSize`] if current size is invalid.
    pub fn current_frame_screen(&self) -> Result<VtScreen, DriverError> {
        let mut fresh = VtTerminal::new(self.cols, self.rows)?;
        fresh.process(&self.last_frame);
        Ok(fresh.snapshot())
    }

    /// Returns a shared reference to the continuous [`VtTerminal`].
    #[must_use]
    pub const fn vt(&self) -> &VtTerminal {
        &self.vt
    }

    /// Returns a shared reference to the underlying [`MockHost`].
    #[must_use]
    pub const fn host(&self) -> &MockHost {
        &self.host
    }

    /// Returns a mutable reference to the underlying [`MockHost`].
    pub fn host_mut(&mut self) -> &mut MockHost {
        &mut self.host
    }

    /// Returns the incremental [`Place`] redraw tracker.
    #[must_use]
    pub const fn place(&self) -> &Place {
        &self.place
    }

    /// Returns a shared reference to the inner [`Answerable`] prompt.
    #[must_use]
    pub const fn prompt(&self) -> &P {
        &self.prompt
    }

    /// Returns a mutable reference to the inner [`Answerable`] prompt.
    pub fn prompt_mut(&mut self) -> &mut P {
        &mut self.prompt
    }

    /// Returns `true` after the prompt has finished and erased itself.
    #[must_use]
    pub const fn is_finished(&self) -> bool {
        self.finished
    }

    /// Returns the raw ANSI bytes produced by the most recent step.
    #[must_use]
    pub fn last_delta(&self) -> &[u8] {
        &self.last_delta
    }

    /// Returns the raw bytes inside the latest `SYNC_BEGIN..SYNC_END` frame.
    #[must_use]
    pub fn last_frame(&self) -> &[u8] {
        &self.last_frame
    }

    /// Returns the finished prompt outcome if completed.
    #[must_use]
    pub const fn outcome(&self) -> Option<&Answered<P::Answer>> {
        self.outcome.as_ref()
    }

    /// Consumes the driver and returns the prompt outcome, or
    /// [`DriverError::Assertion`] if the prompt has not finished yet.
    ///
    /// # Errors
    /// Returns [`DriverError::Assertion`] if called before completion.
    pub fn into_outcome(self) -> Result<Answered<P::Answer>, DriverError> {
        self.outcome
            .ok_or_else(|| DriverError::Assertion("prompt has not finished yet".to_string()))
    }

    /// Checks that `needle` appears in [`Self::current_frame_screen`].
    ///
    /// # Errors
    /// Returns [`DriverError::Assertion`] if `needle` is missing, or
    /// [`DriverError::InvalidSize`] on invalid dimensions.
    pub fn check_contains(&self, needle: &str) -> Result<(), DriverError> {
        let frame = self.current_frame_screen()?;
        if frame.holds(needle) {
            Ok(())
        } else {
            Err(DriverError::Assertion(format!(
                "expected current prompt frame to contain {needle:?}, got:\n{}",
                frame.contents
            )))
        }
    }

    /// Checks that [`Self::current_frame_screen`] contains only ASCII characters.
    ///
    /// # Errors
    /// Returns [`DriverError::Assertion`] if any non-ASCII glyph appears.
    pub fn check_ascii(&self) -> Result<(), DriverError> {
        let frame = self.current_frame_screen()?;
        if frame.is_ascii() {
            Ok(())
        } else {
            Err(DriverError::Assertion(format!(
                "non-ASCII characters in prompt frame:\n{}",
                frame.contents
            )))
        }
    }
}

/// Captured outcome, host state, and VT100 replay helpers from running a
/// scripted `surco_cli::interact` workflow via
/// [`TestDriver::run_interact`](super::TestDriver::run_interact).
pub struct InteractRun<T> {
    /// Result returned by the prompt function.
    pub result: Answered<T>,
    /// Final [`MockHost`] state containing raw ANSI output and scrollback lines.
    pub host: MockHost,
    /// Host terminal columns at the start of the run.
    pub cols: u16,
    /// Host terminal rows at the start of the run.
    pub rows: u16,
}

impl<T> InteractRun<T> {
    /// Runs `f` against `host` and captures the resulting output and scrollback.
    ///
    /// # Errors
    /// Returns [`DriverError::InvalidSize`] when `host.size()` is zero or
    /// exceeds `u16::MAX`, or [`DriverError::Io`] if querying `host.size()` fails.
    pub fn run<F>(mut host: MockHost, f: F) -> Result<Self, DriverError>
    where
        F: FnOnce(&mut MockHost) -> Answered<T>,
    {
        let (cols_sz, rows_sz) = host.size()?;
        let cols = u16::try_from(cols_sz).map_err(|_| DriverError::InvalidSize {
            cols: u16::MAX,
            rows: u16::MAX,
        })?;
        let rows = u16::try_from(rows_sz).map_err(|_| DriverError::InvalidSize {
            cols: u16::MAX,
            rows: u16::MAX,
        })?;
        let _ = VtTerminal::new(cols, rows)?;
        let result = f(&mut host);
        Ok(Self {
            result,
            host,
            cols,
            rows,
        })
    }

    /// Replays all synchronized frames (`SYNC_BEGIN..SYNC_END`) written to
    /// `host` through a `(cols, rows)` [`VtTerminal`].
    ///
    /// # Errors
    /// Returns [`DriverError::InvalidSize`] when `cols == 0` or `rows == 0`.
    pub fn frames(&self) -> Result<Vec<VtScreen>, DriverError> {
        replay_frames(self.cols, self.rows, self.host.output())
    }

    /// Processes the complete raw ANSI output written to `host` into a fresh
    /// `(cols, rows)` [`VtTerminal`] and returns its final [`VtScreen`].
    ///
    /// # Errors
    /// Returns [`DriverError::InvalidSize`] when `cols == 0` or `rows == 0`.
    pub fn final_screen(&self) -> Result<VtScreen, DriverError> {
        let mut vt = VtTerminal::new(self.cols, self.rows)?;
        vt.process(self.host.output());
        Ok(vt.snapshot())
    }

    /// Returns all lines emitted to scrollback via [`PromptHost::emit_line`].
    #[must_use]
    pub fn scrollback(&self) -> &[String] {
        self.host.scrollback()
    }

    /// Consumes the run and returns the prompt [`Answered<T>`] result.
    pub fn into_result(self) -> Answered<T> {
        self.result
    }
}
