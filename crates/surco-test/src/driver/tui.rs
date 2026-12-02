//! Headless [`surco_tui::App`] driver pairing [`HeadlessApp`] with
//! [`VtTerminal`] and layout invariant assertions.

use crossterm::event::Event;
use surco_core::components::{Screen, ScreenLaid};
use surco_core::{Glyphs, Look, Stroke, Theme};
use surco_tui::layout::{MARGIN, SIDE_FROM};
use surco_tui::{App, Exit, HeadlessApp, Room, RunConfig, draw_screen_ansi};

use super::vt::{DriverError, VtScreen, VtTerminal};

/// Headless driver for testing [`surco_tui::App`] implementations across
/// keystrokes, pastes, events, ticks, resizes, themes, and VT100 snapshots.
pub struct TuiDriver<A: App> {
    headless: HeadlessApp<A>,
    vt: VtTerminal,
    cols: u16,
    rows: u16,
    last_delta: Vec<u8>,
    history: Vec<u8>,
    last_exit: Option<Exit<()>>,
}

impl<A: App> TuiDriver<A> {
    /// Creates a [`TuiDriver`] with [`RunConfig::default`] and performs the
    /// initial frame render.
    ///
    /// # Errors
    /// Returns [`DriverError::InvalidSize`] when `cols == 0` or `rows == 0`,
    /// or [`DriverError::Io`] if initializing or drawing the headless terminal
    /// fails.
    pub fn new(app: A, cols: u16, rows: u16) -> Result<Self, DriverError> {
        Self::with_config(app, cols, rows, RunConfig::default())
    }

    /// Creates a [`TuiDriver`] with an explicit [`RunConfig`] and performs the
    /// initial frame render.
    ///
    /// # Errors
    /// Returns [`DriverError::InvalidSize`] when `cols == 0` or `rows == 0`,
    /// or [`DriverError::Io`] if initializing or drawing the headless terminal
    /// fails.
    pub fn with_config(
        app: A,
        cols: u16,
        rows: u16,
        config: RunConfig,
    ) -> Result<Self, DriverError> {
        let vt = VtTerminal::new(cols, rows)?;
        let headless = HeadlessApp::new(app, cols, rows, config)?;
        let mut driver = Self {
            headless,
            vt,
            cols,
            rows,
            last_delta: Vec::new(),
            history: Vec::new(),
            last_exit: None,
        };
        let _ = driver.render()?;
        Ok(driver)
    }

    /// Renders one frame, feeding any newly emitted ANSI bytes into the VT100
    /// emulator.
    ///
    /// # Errors
    /// Returns [`DriverError::Io`] if drawing fails.
    pub fn render(&mut self) -> Result<Option<Exit<()>>, DriverError> {
        let exit = self.headless.render()?;
        let delta = self.headless.take_output();
        if !delta.is_empty() {
            self.vt.process(&delta);
            self.history.extend_from_slice(&delta);
        }
        self.last_delta = delta;
        if exit.is_some() {
            self.last_exit = exit;
        }
        Ok(exit)
    }

    /// Repeatedly renders up to `max_passes` times until `Room`/`Laid` feedback
    /// stabilizes with zero emitted bytes or the app exits.
    ///
    /// # Errors
    /// Returns [`DriverError::Io`] if any render pass fails.
    pub fn settle(&mut self, max_passes: usize) -> Result<Option<Exit<()>>, DriverError> {
        for _ in 0..max_passes {
            if let Some(exit) = self.last_exit {
                return Ok(Some(exit));
            }
            let exit = self.render()?;
            if exit.is_some() || self.last_delta.is_empty() {
                return Ok(exit);
            }
        }
        Ok(self.last_exit)
    }

    /// Dispatches a single [`Stroke`] and re-renders if the app continues.
    ///
    /// # Errors
    /// Returns [`DriverError::Io`] if rendering fails.
    pub fn press(&mut self, stroke: Stroke) -> Result<Option<Exit<()>>, DriverError> {
        if let Some(exit) = self.headless.send_stroke(stroke) {
            self.last_exit = Some(exit);
            return Ok(Some(exit));
        }
        self.render()
    }

    /// Dispatches each stroke in `strokes` sequentially, rendering after each
    /// stroke and stopping early if the app exits.
    ///
    /// # Errors
    /// Returns [`DriverError::Io`] if rendering fails.
    pub fn press_all(
        &mut self,
        strokes: impl IntoIterator<Item = Stroke>,
    ) -> Result<Option<Exit<()>>, DriverError> {
        for stroke in strokes {
            if let Some(exit) = self.press(stroke)? {
                return Ok(Some(exit));
            }
        }
        Ok(None)
    }

    /// Types printable characters (`\n` -> `Enter`, `\t` -> `Tab`) one stroke at
    /// a time.
    ///
    /// # Errors
    /// Returns [`DriverError::Io`] if rendering fails.
    pub fn type_text(&mut self, text: &str) -> Result<Option<Exit<()>>, DriverError> {
        for ch in text.chars() {
            let stroke = match ch {
                '\n' | '\r' => Stroke::Enter,
                '\t' => Stroke::Tab,
                other if !other.is_control() => Stroke::Insert(other),
                _ => continue,
            };
            if let Some(exit) = self.press(stroke)? {
                return Ok(Some(exit));
            }
        }
        Ok(None)
    }

    /// Injects a bracketed-paste [`Event::Paste`] through [`HeadlessApp::send_event`],
    /// exercising `App::typing()` gating and `\r\n`/`\n` -> `Stroke::PastedBreak`.
    ///
    /// # Errors
    /// Returns [`DriverError::Io`] if handling the event or rendering fails.
    pub fn paste(&mut self, text: &str) -> Result<Option<Exit<()>>, DriverError> {
        self.send_event(Event::Paste(text.to_string()))
    }

    /// Injects a raw [`crossterm::event::Event`] through
    /// [`HeadlessApp::send_event`] and re-renders if the app continues.
    ///
    /// # Errors
    /// Returns [`DriverError::InvalidSize`] on zero resize dimensions, or
    /// [`DriverError::Io`] if handling the event or rendering fails.
    pub fn send_event(&mut self, event: Event) -> Result<Option<Exit<()>>, DriverError> {
        if let Event::Resize(cols, rows) = event {
            self.vt.set_size(cols, rows)?;
            self.cols = cols;
            self.rows = rows;
        }
        if let Some(exit) = self.headless.send_event(event)? {
            self.last_exit = Some(exit);
            return Ok(Some(exit));
        }
        self.render()
    }

    /// Dispatches an application-defined `A::Event` and re-renders if the app
    /// continues.
    ///
    /// # Errors
    /// Returns [`DriverError::Io`] if rendering fails.
    pub fn send_app_event(&mut self, event: A::Event) -> Result<Option<Exit<()>>, DriverError> {
        if let Some(exit) = self.headless.send_app_event(event) {
            self.last_exit = Some(exit);
            return Ok(Some(exit));
        }
        self.render()
    }

    /// Dispatches [`surco_tui::TuiEvent::Tick`] and re-renders if the app
    /// continues.
    ///
    /// # Errors
    /// Returns [`DriverError::Io`] if rendering fails.
    pub fn tick(&mut self) -> Result<Option<Exit<()>>, DriverError> {
        if let Some(exit) = self.headless.tick() {
            self.last_exit = Some(exit);
            return Ok(Some(exit));
        }
        self.render()
    }

    /// Resizes both [`HeadlessApp`] and [`VtTerminal`] to `cols x rows` and
    /// renders the resized frame.
    ///
    /// # Errors
    /// Returns [`DriverError::InvalidSize`] when `cols == 0` or `rows == 0`,
    /// or [`DriverError::Io`] if resizing or rendering fails.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<Option<Exit<()>>, DriverError> {
        self.vt.set_size(cols, rows)?;
        self.cols = cols;
        self.rows = rows;
        if let Some(exit) = self.headless.resize(cols, rows)? {
            self.last_exit = Some(exit);
            return Ok(Some(exit));
        }
        self.render()
    }

    /// Captures the current [`VtScreen`] snapshot.
    #[must_use]
    pub fn screen(&self) -> VtScreen {
        self.vt.snapshot()
    }

    /// Returns a shared reference to the underlying [`VtTerminal`].
    #[must_use]
    pub const fn vt(&self) -> &VtTerminal {
        &self.vt
    }

    /// Returns a shared reference to the underlying [`HeadlessApp`].
    #[must_use]
    pub const fn headless(&self) -> &HeadlessApp<A> {
        &self.headless
    }

    /// Returns the zero-based `(row, col)` cursor position from the most recent
    /// frame, if a text field placed the cursor.
    #[must_use]
    pub fn cursor(&self) -> Option<(u16, u16)> {
        self.headless.cursor().map(|pos| (pos.y, pos.x))
    }

    /// Returns the most recently observed [`Room`] threshold state.
    #[must_use]
    pub fn room(&self) -> Room {
        self.headless.room()
    }

    /// Returns the most recently observed [`ScreenLaid`] metrics, if laid out.
    #[must_use]
    pub fn laid(&self) -> Option<ScreenLaid> {
        self.headless.laid()
    }

    /// Returns the currently tracked window title, if any.
    #[must_use]
    pub fn window_title(&self) -> Option<String> {
        self.headless.window_title()
    }

    /// Returns the current viewport `(cols, rows)`.
    #[must_use]
    pub const fn size(&self) -> (u16, u16) {
        (self.cols, self.rows)
    }

    /// Returns a shared reference to the inner [`App`].
    #[must_use]
    pub fn app(&self) -> &A {
        self.headless.app()
    }

    /// Returns a mutable reference to the inner [`App`].
    pub fn app_mut(&mut self) -> &mut A {
        self.headless.app_mut()
    }

    /// Returns the raw ANSI bytes emitted by the most recent [`Self::render`].
    #[must_use]
    pub fn last_delta(&self) -> &[u8] {
        &self.last_delta
    }

    /// Returns all raw ANSI bytes emitted across the lifetime of this driver.
    #[must_use]
    pub fn history(&self) -> &[u8] {
        &self.history
    }

    /// Returns the [`Exit`] recorded if the application has terminated.
    #[must_use]
    pub const fn last_exit(&self) -> Option<Exit<()>> {
        self.last_exit
    }

    /// Checks that `needle` appears in the current [`VtScreen`].
    ///
    /// # Errors
    /// Returns [`DriverError::Assertion`] if `needle` is missing.
    pub fn check_contains(&self, needle: &str) -> Result<(), DriverError> {
        let screen = self.screen();
        if screen.holds(needle) {
            Ok(())
        } else {
            Err(DriverError::Assertion(format!(
                "expected screen to contain {needle:?}, got:\n{}",
                screen.contents
            )))
        }
    }

    /// Checks that `needle` does not appear in the current [`VtScreen`].
    ///
    /// # Errors
    /// Returns [`DriverError::Assertion`] if `needle` is present.
    pub fn check_not_contains(&self, needle: &str) -> Result<(), DriverError> {
        let screen = self.screen();
        if !screen.holds(needle) {
            Ok(())
        } else {
            Err(DriverError::Assertion(format!(
                "expected screen NOT to contain {needle:?}, got:\n{}",
                screen.contents
            )))
        }
    }

    /// Checks that every cell in both the Ratatui buffer and [`VtScreen`] is
    /// pure ASCII.
    ///
    /// # Errors
    /// Returns [`DriverError::Assertion`] if any non-ASCII glyph appears.
    pub fn check_ascii(&self) -> Result<(), DriverError> {
        let buf = self.headless.buffer();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                let sym = buf[(x, y)].symbol();
                if !sym.is_ascii() {
                    return Err(DriverError::Assertion(format!(
                        "non-ASCII symbol {sym:?} in Ratatui buffer at ({x}, {y})"
                    )));
                }
            }
        }
        let screen = self.screen();
        if !screen.is_ascii() {
            return Err(DriverError::Assertion(format!(
                "non-ASCII characters in VT100 screen:\n{}",
                screen.contents
            )));
        }
        Ok(())
    }

    /// Verifies layout invariants for the current frame under `look`:
    /// - When [`Glyphs::Ascii`], all buffer cells and VT100 rows are pure ASCII.
    /// - When [`Room::Enough`], outer horizontal margins (`x < MARGIN` and
    ///   `x >= cols - MARGIN`) remain blank on every row except the top rule
    ///   row (`y == 1`).
    /// - Side region layout respects [`SIDE_FROM`] (`102` columns).
    ///
    /// # Errors
    /// Returns [`DriverError::Assertion`] if any invariant fails.
    pub fn check_layout_invariants(&self, look: &Look) -> Result<(), DriverError> {
        if look.glyphs == Glyphs::Ascii {
            self.check_ascii()?;
        }
        let buf = self.headless.buffer();
        if buf.area.width != self.cols || buf.area.height != self.rows {
            return Err(DriverError::Assertion(format!(
                "buffer size {}x{} does not match driver size {}x{}",
                buf.area.width, buf.area.height, self.cols, self.rows
            )));
        }
        if self.room() == Room::Short {
            let screen = self.screen();
            if screen.contents.trim().is_empty() {
                return Err(DriverError::Assertion(
                    "Room::Short frame rendered empty room_needed message".to_string(),
                ));
            }
            return Ok(());
        }
        for y in 0..self.rows {
            if y == 1 {
                continue;
            }
            for x in (0..MARGIN).chain(self.cols.saturating_sub(MARGIN)..self.cols) {
                let sym = buf[(x, y)].symbol();
                if sym != " " {
                    return Err(DriverError::Assertion(format!(
                        "outer margin cell ({x}, {y}) at {}x{} contained {sym:?}",
                        self.cols, self.rows
                    )));
                }
            }
        }
        if let Some(laid) = self.laid()
            && self.cols < SIDE_FROM
            && laid.side.is_some()
        {
            return Err(DriverError::Assertion(format!(
                "side region remained laid out at width {} < {SIDE_FROM}",
                self.cols
            )));
        }
        Ok(())
    }

    /// Panics unless `needle` is visible on the current screen.
    #[track_caller]
    #[allow(clippy::panic)]
    pub fn assert_contains(&self, needle: &str) {
        if let Err(err) = self.check_contains(needle) {
            panic!("{err}");
        }
    }

    /// Panics unless `needle` is absent from the current screen.
    #[track_caller]
    #[allow(clippy::panic)]
    pub fn assert_not_contains(&self, needle: &str) {
        if let Err(err) = self.check_not_contains(needle) {
            panic!("{err}");
        }
    }

    /// Panics unless the current frame is pure ASCII.
    #[track_caller]
    #[allow(clippy::panic)]
    pub fn assert_ascii(&self) {
        if let Err(err) = self.check_ascii() {
            panic!("{err}");
        }
    }

    /// Panics unless [`Self::check_layout_invariants`] succeeds.
    #[track_caller]
    #[allow(clippy::panic)]
    pub fn assert_layout_invariants(&self, look: &Look) {
        if let Err(err) = self.check_layout_invariants(look) {
            panic!("{err}");
        }
    }
}

/// Renders a static [`Screen`] via [`draw_screen_ansi`] and parses the
/// synchronized output through a `(cols, rows)` [`VtTerminal`].
///
/// # Errors
/// Returns [`DriverError::InvalidSize`] when `cols == 0` or `rows == 0`,
/// or [`DriverError::Io`] if rendering fails.
pub fn draw_screen_vt(
    screen: &Screen,
    cols: u16,
    rows: u16,
    look: &Look,
    theme: Option<&Theme>,
) -> Result<(VtScreen, ScreenLaid, Vec<u8>), DriverError> {
    let mut vt = VtTerminal::new(cols, rows)?;
    let (bytes, laid, _) = draw_screen_ansi(screen, cols, rows, look, theme)?;
    vt.process(&bytes);
    Ok((vt.snapshot(), laid, bytes))
}
