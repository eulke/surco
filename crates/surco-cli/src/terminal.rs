//! Stream renderer: draws a [`Document`] into painted ANSI or plain-text output.

use std::io::{self, Write};

use surco_core::Document;
use surco_term::{ColorDepth, GlyphSet, TermOptions, render_document, render_plain};
use surco_tokens::Theme;
use surco_tty::{EnvNames, render_ansi, render_ansi_lines};

use crate::env::TerminalEnv;
use crate::policy::ColorWhen;

/// Terminal stream surface that renders [`Document`] values at exact unclamped
/// `u16` widths.
#[derive(Debug, Clone)]
pub struct Terminal {
    width: u16,
    theme: Theme,
    color_depth: ColorDepth,
    glyphs: GlyphSet,
    hyperlinks: bool,
}

impl Terminal {
    /// Detects stdout capabilities from the live environment using
    /// [`EnvNames::SURCO`] and [`ColorWhen::Auto`].
    #[must_use]
    pub fn detect() -> Self {
        Self::detect_with(&EnvNames::SURCO, ColorWhen::Auto)
    }

    /// Detects stdout capabilities from the live environment using custom
    /// `names` and `--color` flag `when`.
    #[must_use]
    pub fn detect_with(names: &EnvNames, when: ColorWhen) -> Self {
        let env = TerminalEnv::detect_with(names);
        Self::from_env(&env, env.is_stdout_tty(), when)
    }

    /// Builds a [`Terminal`] from a pre-detected [`TerminalEnv`].
    #[must_use]
    pub fn from_env(env: &TerminalEnv, is_tty: bool, when: ColorWhen) -> Self {
        Self {
            width: env.cols(),
            theme: env.theme(),
            color_depth: env.color_depth(is_tty, when),
            glyphs: env.glyphs(),
            hyperlinks: env.hyperlinks(is_tty, when),
        }
    }

    /// Creates a [`Terminal`] with explicit width, theme, color depth, glyph
    /// set, and hyperlink setting. Width is honored verbatim (never clamped).
    #[must_use]
    pub fn new(
        width: u16,
        theme: Theme,
        color_depth: ColorDepth,
        glyphs: GlyphSet,
        hyperlinks: bool,
    ) -> Self {
        Self {
            width,
            theme,
            color_depth,
            glyphs,
            hyperlinks,
        }
    }

    /// Overrides the [`Theme`] used when rendering.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Overrides the target width in terminal columns (unclamped).
    #[must_use]
    pub const fn with_width(mut self, width: u16) -> Self {
        self.width = width;
        self
    }

    /// Returns the configured column width.
    #[must_use]
    pub const fn width(&self) -> u16 {
        self.width
    }

    /// Returns the configured [`Theme`].
    #[must_use]
    pub const fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Returns the configured [`ColorDepth`].
    #[must_use]
    pub const fn color_depth(&self) -> ColorDepth {
        self.color_depth
    }

    /// Returns the configured [`GlyphSet`].
    #[must_use]
    pub const fn glyphs(&self) -> GlyphSet {
        self.glyphs
    }

    /// Returns whether OSC 8 hyperlinks are enabled.
    #[must_use]
    pub const fn hyperlinks(&self) -> bool {
        self.hyperlinks
    }

    /// Renders `doc` into a newline-joined string (with trailing newline when
    /// non-empty).
    #[must_use]
    pub fn draw(&self, doc: &Document) -> String {
        let opts = TermOptions::new(self.width, &self.theme)
            .color_depth(self.color_depth)
            .glyphs(self.glyphs);
        let grid = render_document(doc, &opts);
        if grid.height() == 0 {
            return String::new();
        }
        let mut out = if self.color_depth == ColorDepth::Plain {
            render_plain(&grid)
        } else {
            render_ansi(&grid, &self.theme, self.color_depth, self.hyperlinks)
        };
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out
    }

    /// Renders `doc` into individual painted lines (without trailing `\n`).
    #[must_use]
    pub fn draw_lines(&self, doc: &Document) -> Vec<String> {
        let opts = TermOptions::new(self.width, &self.theme)
            .color_depth(self.color_depth)
            .glyphs(self.glyphs);
        let grid = render_document(doc, &opts);
        if self.color_depth == ColorDepth::Plain {
            if grid.height() == 0 {
                return Vec::new();
            }
            render_plain(&grid)
                .split('\n')
                .map(ToOwned::to_owned)
                .collect()
        } else {
            render_ansi_lines(&grid, &self.theme, self.color_depth, self.hyperlinks)
        }
    }

    /// Writes `doc` to `out` and flushes.
    pub fn write_to(&self, doc: &Document, out: &mut impl Write) -> io::Result<()> {
        let rendered = self.draw(doc);
        out.write_all(rendered.as_bytes())?;
        out.flush()
    }
}
