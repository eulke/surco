//! Process environment detection for terminal capabilities, color policy,
//! glyph sets, motion, and column widths.

use std::io::IsTerminal;

use surco_core::glyphs::GlyphEnv;
use surco_core::{Cells, Glyphs, Letters, Motion, Width};
use surco_tokens::Ground;
use surco_tty::Paint;

use crate::policy::{
    ColorPolicy, ColorWhen, HYPERLINKS_VAR, LOOK_VAR, Links, LookChoice, ground_of, look_of,
};

/// Override environment variable names consulted during terminal detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EnvNames {
    /// Variable overriding color layer (`plain`, `16`, or `24`).
    pub look: &'static str,
    /// Variable overriding OSC 8 hyperlinks (`1` or `0`).
    pub hyperlinks: &'static str,
    /// Variable overriding glyph mode (`unicode` or `ascii`).
    pub glyphs: &'static str,
    /// Variable overriding motion mode (`moves` or `still`).
    pub motion: &'static str,
}

impl EnvNames {
    /// Default Surco environment variable names (`SURCO_LOOK`,
    /// `SURCO_HYPERLINKS`, `SURCO_GLYPHS`, `SURCO_MOTION`).
    pub const SURCO: Self = Self {
        look: LOOK_VAR,
        hyperlinks: HYPERLINKS_VAR,
        glyphs: surco_core::glyphs::OVERRIDE_VAR,
        motion: surco_core::motion::OVERRIDE_VAR,
    };

    /// Creates an [`EnvNames`] binding custom environment variable names.
    #[must_use]
    pub const fn new(
        look: &'static str,
        hyperlinks: &'static str,
        glyphs: &'static str,
        motion: &'static str,
    ) -> Self {
        Self {
            look,
            hyperlinks,
            glyphs,
            motion,
        }
    }
}

impl Default for EnvNames {
    fn default() -> Self {
        Self::SURCO
    }
}

/// Snapshot of terminal capabilities and user overrides detected from the
/// environment without performing any terminal escape queries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalEnv {
    stdout_tty: bool,
    stderr_tty: bool,
    columns: Option<usize>,
    no_color: bool,
    force: bool,
    off: bool,
    dumb: bool,
    links: Links,
    look_choice: Option<LookChoice>,
    truecolor: bool,
    ground: Ground,
    glyph_explicit: Option<String>,
    locale: Option<String>,
    term: Option<String>,
    glyphs: Glyphs,
    motion: Motion,
}

impl TerminalEnv {
    /// Detects terminal capabilities from the current process environment using
    /// [`EnvNames::SURCO`].
    #[must_use]
    pub fn detect() -> Self {
        Self::detect_with(&EnvNames::SURCO)
    }

    /// Detects terminal capabilities from the current process environment using
    /// custom `names`.
    #[must_use]
    pub fn detect_with(names: &EnvNames) -> Self {
        Self::from_lookup(
            |key| std::env::var(key).ok(),
            names,
            std::io::stdout().is_terminal(),
            std::io::stderr().is_terminal(),
        )
    }

    /// Builds a [`TerminalEnv`] from a pure lookup function without touching
    /// global process environment state.
    #[must_use]
    pub fn from_lookup<F>(
        mut lookup: F,
        names: &EnvNames,
        stdout_tty: bool,
        stderr_tty: bool,
    ) -> Self
    where
        F: FnMut(&str) -> Option<String>,
    {
        let term_raw = lookup("TERM");
        let glyph_explicit = lookup(names.glyphs);
        let mut set_var = |name: &str| lookup(name).filter(|value| !value.is_empty());

        let no_color = set_var("NO_COLOR").is_some();
        let force = set_var("CLICOLOR_FORCE").is_some_and(|value| value != "0");
        let off = set_var("CLICOLOR").is_some_and(|value| value == "0");
        let dumb = term_raw
            .as_deref()
            .filter(|v| !v.is_empty())
            .is_some_and(|value| value == "dumb");

        let links = detect_links(&mut set_var, names.hyperlinks);
        let look_choice = look_of(set_var(names.look).as_deref());
        let truecolor = set_var("COLORTERM")
            .as_deref()
            .is_some_and(|value| matches!(value, "truecolor" | "24bit"));
        let ground = ground_of(set_var("COLORFGBG").as_deref());

        let columns = set_var("COLUMNS")
            .and_then(|value| value.trim().parse::<usize>().ok())
            .filter(|cells| *cells > 0);

        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .into_iter()
            .find_map(&mut set_var);
        let glyph_env = GlyphEnv {
            explicit: glyph_explicit.clone(),
            locale: locale.clone(),
            term: term_raw.clone(),
        };
        let glyphs = Glyphs::select(&glyph_env);
        let motion = set_var(names.motion)
            .and_then(|v| v.parse::<Motion>().ok())
            .unwrap_or_default();

        Self {
            stdout_tty,
            stderr_tty,
            columns,
            no_color,
            force,
            off,
            dumb,
            links,
            look_choice,
            truecolor,
            ground,
            glyph_explicit,
            locale,
            term: term_raw,
            glyphs,
            motion,
        }
    }

    /// Builds a [`ColorPolicy`] combining these environment signals with `when`.
    #[must_use]
    pub fn color_policy(&self, when: ColorWhen) -> ColorPolicy {
        ColorPolicy {
            when,
            no_color: self.no_color,
            force: self.force,
            off: self.off,
            dumb: self.dumb,
            links: self.links,
            look: self.look_choice,
            truecolor: self.truecolor,
            ground: self.ground,
        }
    }

    /// Returns the raw [`GlyphEnv`] signals collected during detection.
    #[must_use]
    pub fn glyph_env(&self) -> GlyphEnv {
        GlyphEnv {
            explicit: self.glyph_explicit.clone(),
            locale: self.locale.clone(),
            term: self.term.clone(),
        }
    }

    /// Returns the resolved [`Glyphs`] mode (`Unicode` or `Ascii`).
    #[must_use]
    pub const fn glyphs(&self) -> Glyphs {
        self.glyphs
    }

    /// Returns the resolved [`Motion`] preference (`Moves` or `Still`).
    #[must_use]
    pub const fn motion(&self) -> Motion {
        self.motion
    }

    /// Returns the explicit `COLUMNS` override if set to a positive integer.
    #[must_use]
    pub const fn columns(&self) -> Option<usize> {
        self.columns
    }

    /// Returns `true` when `TERM=dumb` was observed.
    #[must_use]
    pub const fn is_dumb(&self) -> bool {
        self.dumb
    }

    /// Returns `true` when standard output is a terminal.
    #[must_use]
    pub const fn is_stdout_tty(&self) -> bool {
        self.stdout_tty
    }

    /// Returns `true` when standard error is a terminal.
    #[must_use]
    pub const fn is_stderr_tty(&self) -> bool {
        self.stderr_tty
    }

    /// Computes the [`Paint`] policy for a stream.
    #[must_use]
    pub fn paint(&self, terminal: bool, when: ColorWhen) -> Paint {
        self.color_policy(when).paint(terminal)
    }

    /// Builds a [`Cells`] context for a stream with optional measured column count.
    #[must_use]
    pub fn cells(&self, measured: Option<usize>) -> Cells {
        Cells {
            glyphs: self.glyphs,
            width: Width::of(measured, self.columns),
            motion: self.motion,
            letters: match self.glyphs {
                Glyphs::Ascii => Letters::Ascii,
                Glyphs::Unicode => Letters::AsWritten,
            },
        }
    }

    /// Builds a [`Cells`] context for an in-place row on a terminal `edge`
    /// cells wide.
    #[must_use]
    pub fn row_cells(&self, edge: usize) -> Cells {
        Cells {
            glyphs: self.glyphs,
            width: Width::row(edge, self.columns),
            motion: self.motion,
            letters: match self.glyphs {
                Glyphs::Ascii => Letters::Ascii,
                Glyphs::Unicode => Letters::AsWritten,
            },
        }
    }
}

pub(crate) fn detect_links(
    set_var: &mut impl FnMut(&str) -> Option<String>,
    hyperlinks_var: &str,
) -> Links {
    match set_var(hyperlinks_var).as_deref() {
        Some("1") => return Links::Forced,
        Some("0") => return Links::Refused,
        _ => {}
    }
    let program = set_var("TERM_PROGRAM");
    let vte = set_var("VTE_VERSION").and_then(|version| version.parse::<u32>().ok());
    let announced = matches!(program.as_deref(), Some("iTerm.app" | "WezTerm" | "vscode"))
        || vte.is_some_and(|version| version >= 5000)
        || set_var("KITTY_WINDOW_ID").is_some()
        || set_var("WT_SESSION").is_some();
    if announced {
        Links::Announced
    } else {
        Links::Unknown
    }
}
