//! CLI color preference flag (`--color auto|always|never`).

/// When `--color` paints ANSI escape sequences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum ColorWhen {
    /// Emit color on interactive terminals unless disabled by environment overrides.
    #[default]
    Auto,
    /// Always emit color, even when writing to pipes.
    Always,
    /// Never emit color or hyperlinks.
    Never,
}
