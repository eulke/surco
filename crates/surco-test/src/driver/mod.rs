//! Unified headless keystroke `TestDriver` (`vt100`) for both
//! [`surco_tui`] full-screen apps and inline CLI prompts.

#[cfg(feature = "interact")]
pub mod interact;
pub mod tui;
pub mod vt;

#[cfg(feature = "interact")]
pub use interact::{InteractDriver, InteractRun};
pub use tui::{TuiDriver, draw_screen_vt};
pub use vt::{DriverError, VtScreen, VtTerminal, replay_frames, split_sync_frames};

#[cfg(feature = "interact")]
use surco_cli::interact::{Answered, MockHost};
#[cfg(feature = "interact")]
use surco_core::Answerable;
use surco_core::components::{Screen, ScreenLaid};
use surco_core::{Look, Theme};
use surco_tui::{App, RunConfig};

/// Entry point for creating headless `vt100` drivers over `surco-tui` and
/// (when `interact` is enabled) `surco-cli::interact`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TestDriver;

impl TestDriver {
    /// Launches a headless [`TuiDriver`] for `app` at `cols x rows` using
    /// [`RunConfig::default`].
    ///
    /// # Errors
    /// Returns [`DriverError`] on zero dimensions or terminal I/O failure.
    pub fn tui<A: App>(app: A, cols: u16, rows: u16) -> Result<TuiDriver<A>, DriverError> {
        TuiDriver::new(app, cols, rows)
    }

    /// Launches a headless [`TuiDriver`] for `app` at `cols x rows` using
    /// `config`.
    ///
    /// # Errors
    /// Returns [`DriverError`] on zero dimensions or terminal I/O failure.
    pub fn tui_with<A: App>(
        app: A,
        cols: u16,
        rows: u16,
        config: RunConfig,
    ) -> Result<TuiDriver<A>, DriverError> {
        TuiDriver::with_config(app, cols, rows, config)
    }

    /// Renders a single [`Screen`] via `surco_tui::draw_screen_ansi` and parses
    /// the output through a `(cols, rows)` [`VtTerminal`].
    ///
    /// # Errors
    /// Returns [`DriverError`] on zero dimensions or rendering failure.
    pub fn draw_screen(
        screen: &Screen,
        cols: u16,
        rows: u16,
        look: &Look,
        theme: Option<&Theme>,
    ) -> Result<(VtScreen, ScreenLaid, Vec<u8>), DriverError> {
        draw_screen_vt(screen, cols, rows, look, theme)
    }

    /// Launches a step-by-step [`InteractDriver`] for `prompt` on a fresh
    /// attended [`MockHost`] of `cols x rows`.
    ///
    /// # Errors
    /// Returns [`DriverError`] on zero dimensions or host failure.
    #[cfg(feature = "interact")]
    pub fn interact<P: Answerable>(
        prompt: P,
        cols: u16,
        rows: u16,
    ) -> Result<InteractDriver<P>, DriverError> {
        InteractDriver::new(prompt, cols, rows)
    }

    /// Launches a step-by-step [`InteractDriver`] for `prompt` using a
    /// caller-configured [`MockHost`].
    ///
    /// # Errors
    /// Returns [`DriverError`] if `host` is unattended, invalidly sized, or fails.
    #[cfg(feature = "interact")]
    pub fn interact_with_host<P: Answerable>(
        prompt: P,
        host: MockHost,
    ) -> Result<InteractDriver<P>, DriverError> {
        InteractDriver::with_host(prompt, host)
    }

    /// Executes a scripted `surco_cli::interact` workflow `f` against `host`
    /// and returns an [`InteractRun`] with VT100 frame replay and scrollback.
    ///
    /// # Errors
    /// Returns [`DriverError`] if `host.size()` is zero or exceeds `u16::MAX`.
    #[cfg(feature = "interact")]
    pub fn run_interact<T, F>(host: MockHost, f: F) -> Result<InteractRun<T>, DriverError>
    where
        F: FnOnce(&mut MockHost) -> Answered<T>,
    {
        InteractRun::run(host, f)
    }
}
