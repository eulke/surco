//! Spacing, corner radius, and motion duration token scales.

/// Cell-based terminal spacing and pixel-based graphical spacing steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Spacing {
    /// Nested indentation step in terminal cells.
    pub indent_cells: u16,
    /// Horizontal gap between adjacent panes or columns in terminal cells.
    pub apart_cells: u16,
    /// Gap between a label column and its value column in terminal cells.
    pub gap_cells: u16,
    /// Extra-small spacing in logical pixels (`4px`).
    pub xs_px: u16,
    /// Small spacing in logical pixels (`8px`).
    pub sm_px: u16,
    /// Medium spacing in logical pixels (`12px`).
    pub md_px: u16,
    /// Large spacing in logical pixels (`16px`).
    pub lg_px: u16,
    /// Extra-large spacing in logical pixels (`24px`).
    pub xl_px: u16,
    /// Double extra-large spacing in logical pixels (`32px`).
    pub xxl_px: u16,
}

impl Spacing {
    /// Default Surco spacing scale.
    pub const DEFAULT: Self = Self {
        indent_cells: 2,
        apart_cells: 2,
        gap_cells: 3,
        xs_px: 4,
        sm_px: 8,
        md_px: 12,
        lg_px: 16,
        xl_px: 24,
        xxl_px: 32,
    };
}

impl Default for Spacing {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Corner radius scale in logical pixels for graphical surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Radius {
    /// Square corners (`0px`).
    pub none_px: u16,
    /// Extra-small radius for bar segments and inline diff marks (`2px`).
    pub xs_px: u16,
    /// Small radius for pills, badges, and keycaps (`4px`).
    pub sm_px: u16,
    /// Medium radius for regions, segmented controls, and command buttons (`6px`).
    pub md_px: u16,
    /// Large radius for cards, dialogs, and code blocks (`8px`).
    pub lg_px: u16,
    /// Pill/capsule cap (`9999px`).
    pub full_px: u16,
}

impl Radius {
    /// Default Surco corner radius scale.
    pub const DEFAULT: Self = Self {
        none_px: 0,
        xs_px: 2,
        sm_px: 4,
        md_px: 6,
        lg_px: 8,
        full_px: 9999,
    };
}

impl Default for Radius {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Semantic animation timing token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MotionToken {
    /// Zero-duration immediate transition (`0ms`).
    Instant,
    /// Crisp micro-interaction such as border/hover highlight (`120ms`).
    Fast,
    /// Standard state transition (`200ms`).
    Normal,
    /// Deliberate panel or overlay reveal (`320ms`).
    Slow,
}

/// Millisecond durations mapped to [`MotionToken`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MotionScale {
    /// Duration for [`MotionToken::Instant`] (`0ms`).
    pub instant_ms: u16,
    /// Duration for [`MotionToken::Fast`] (`120ms`).
    pub fast_ms: u16,
    /// Duration for [`MotionToken::Normal`] (`200ms`).
    pub normal_ms: u16,
    /// Duration for [`MotionToken::Slow`] (`320ms`).
    pub slow_ms: u16,
}

impl MotionScale {
    /// Default Surco motion duration scale.
    pub const DEFAULT: Self = Self {
        instant_ms: 0,
        fast_ms: 120,
        normal_ms: 200,
        slow_ms: 320,
    };

    /// Resolves the duration in milliseconds for `token`.
    #[must_use]
    pub const fn duration_ms(&self, token: MotionToken) -> u16 {
        match token {
            MotionToken::Instant => self.instant_ms,
            MotionToken::Fast => self.fast_ms,
            MotionToken::Normal => self.normal_ms,
            MotionToken::Slow => self.slow_ms,
        }
    }
}

impl Default for MotionScale {
    fn default() -> Self {
        Self::DEFAULT
    }
}
