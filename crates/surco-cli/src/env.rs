//! Thin CLI environment wrapper over [`surco_tty::TerminalCaps`].

use surco_term::{ColorDepth, GlyphSet};
use surco_tokens::{Ground, Theme};
pub use surco_tty::EnvNames;
use surco_tty::{HyperlinkPolicy, TerminalCaps};

use crate::policy::ColorWhen;

/// Snapshot of terminal capabilities and CLI override preferences detected
/// without emitting escape queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalEnv {
    caps: TerminalCaps,
}

impl TerminalEnv {
    /// Detects terminal capabilities from the live process environment using
    /// [`EnvNames::SURCO`].
    #[must_use]
    pub fn detect() -> Self {
        Self {
            caps: TerminalCaps::detect(),
        }
    }

    /// Detects terminal capabilities from the live process environment using
    /// custom `names`.
    #[must_use]
    pub fn detect_with(names: &EnvNames) -> Self {
        Self {
            caps: TerminalCaps::detect_with(names),
        }
    }

    /// Builds a [`TerminalEnv`] from a pure lookup closure without touching
    /// process environment state.
    #[must_use]
    pub fn from_lookup<F>(lookup: F, names: &EnvNames, stdout_tty: bool, stderr_tty: bool) -> Self
    where
        F: FnMut(&str) -> Option<String>,
    {
        Self {
            caps: TerminalCaps::from_lookup(lookup, names, stdout_tty, stderr_tty, None),
        }
    }

    /// Builds a [`TerminalEnv`] from a pure lookup closure and explicit
    /// measured `(cols, rows)`.
    #[must_use]
    pub fn from_lookup_with_size<F>(
        lookup: F,
        names: &EnvNames,
        stdout_tty: bool,
        stderr_tty: bool,
        measured_size: Option<(u16, u16)>,
    ) -> Self
    where
        F: FnMut(&str) -> Option<String>,
    {
        Self {
            caps: TerminalCaps::from_lookup(lookup, names, stdout_tty, stderr_tty, measured_size),
        }
    }

    /// Wraps an already-detected [`TerminalCaps`].
    #[must_use]
    pub const fn from_caps(caps: TerminalCaps) -> Self {
        Self { caps }
    }

    /// Returns the underlying [`TerminalCaps`].
    #[must_use]
    pub const fn caps(&self) -> &TerminalCaps {
        &self.caps
    }

    /// Resolves the effective [`ColorDepth`] for a stream (`terminal` says
    /// whether the target stream is a TTY) under `when`.
    #[must_use]
    pub const fn color_depth(&self, terminal: bool, when: ColorWhen) -> ColorDepth {
        match when {
            ColorWhen::Never => ColorDepth::Plain,
            ColorWhen::Always => self.caps.forced_color_depth,
            ColorWhen::Auto => {
                if self.caps.is_tty == terminal {
                    self.caps.color_depth
                } else if terminal && !self.caps.is_dumb {
                    // Stderr may be a TTY while stdout is piped: only enable color
                    // when auto color wasn't disabled by NO_COLOR/plain/CLICOLOR=0.
                    if matches!(self.caps.color_depth, ColorDepth::Plain) {
                        ColorDepth::Plain
                    } else {
                        self.caps.forced_color_depth
                    }
                } else {
                    ColorDepth::Plain
                }
            }
        }
    }

    /// Resolves whether OSC 8 hyperlinks should be emitted for a stream under `when`.
    #[must_use]
    pub const fn hyperlinks(&self, terminal: bool, when: ColorWhen) -> bool {
        if matches!(self.color_depth(terminal, when), ColorDepth::Plain) {
            return false;
        }
        matches!(
            (self.caps.hyperlink_policy, terminal),
            (HyperlinkPolicy::Forced, _) | (HyperlinkPolicy::Announced, true)
        )
    }

    /// Returns the resolved [`GlyphSet`] (`Unicode` or `Ascii`).
    #[must_use]
    pub const fn glyphs(&self) -> GlyphSet {
        self.caps.glyphs
    }

    /// Returns `true` when reduced/still motion was requested.
    #[must_use]
    pub const fn reduced_motion(&self) -> bool {
        self.caps.reduced_motion
    }

    /// Returns the detected dark/light terminal ground polarity.
    #[must_use]
    pub const fn ground(&self) -> Ground {
        self.caps.ground
    }

    /// Returns the built-in dark or light [`Theme`] matching [`Self::ground`].
    #[must_use]
    pub fn theme(&self) -> Theme {
        Theme::for_ground(self.caps.ground)
    }

    /// Returns the exact unclamped terminal width in columns.
    #[must_use]
    pub const fn cols(&self) -> u16 {
        self.caps.cols
    }

    /// Returns the exact unclamped terminal height in rows.
    #[must_use]
    pub const fn rows(&self) -> u16 {
        self.caps.rows
    }

    /// Returns `true` when `TERM=dumb` was observed.
    #[must_use]
    pub const fn is_dumb(&self) -> bool {
        self.caps.is_dumb
    }

    /// Returns `true` when standard output is a terminal.
    #[must_use]
    pub const fn is_stdout_tty(&self) -> bool {
        self.caps.is_tty
    }

    /// Returns `true` when standard error is a terminal.
    #[must_use]
    pub const fn is_stderr_tty(&self) -> bool {
        self.caps.stderr_tty
    }
}
