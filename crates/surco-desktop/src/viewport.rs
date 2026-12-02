//! Logical-pixel geometry and responsive viewport breakpoints for desktop
//! rendering contracts.

/// Two-dimensional extent in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Size {
    /// Horizontal width in logical pixels.
    pub width_px: u32,
    /// Vertical height in logical pixels.
    pub height_px: u32,
}

impl Size {
    /// Creates a [`Size`] of `width_px` by `height_px` logical pixels.
    #[must_use]
    pub const fn new(width_px: u32, height_px: u32) -> Self {
        Self {
            width_px,
            height_px,
        }
    }
}

/// Four-edge padding or margin insets in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Insets {
    /// Top inset in logical pixels.
    pub top_px: u16,
    /// Right inset in logical pixels.
    pub right_px: u16,
    /// Bottom inset in logical pixels.
    pub bottom_px: u16,
    /// Left inset in logical pixels.
    pub left_px: u16,
}

impl Insets {
    /// Zero insets on all four edges.
    pub const ZERO: Self = Self {
        top_px: 0,
        right_px: 0,
        bottom_px: 0,
        left_px: 0,
    };

    /// Uniform inset `px` on all four edges.
    #[must_use]
    pub const fn all(px: u16) -> Self {
        Self {
            top_px: px,
            right_px: px,
            bottom_px: px,
            left_px: px,
        }
    }

    /// Symmetric `vertical_px` (top/bottom) and `horizontal_px` (left/right) insets.
    #[must_use]
    pub const fn symmetric(vertical_px: u16, horizontal_px: u16) -> Self {
        Self {
            top_px: vertical_px,
            right_px: horizontal_px,
            bottom_px: vertical_px,
            left_px: horizontal_px,
        }
    }
}

/// Axis-aligned bounding rectangle in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Bounds {
    /// Leading X coordinate in logical pixels.
    pub x_px: i32,
    /// Top Y coordinate in logical pixels.
    pub y_px: i32,
    /// Rectangle width in logical pixels.
    pub width_px: u32,
    /// Rectangle height in logical pixels.
    pub height_px: u32,
}

impl Bounds {
    /// Creates a [`Bounds`] rectangle from origin and dimensions in logical pixels.
    #[must_use]
    pub const fn new(x_px: i32, y_px: i32, width_px: u32, height_px: u32) -> Self {
        Self {
            x_px,
            y_px,
            width_px,
            height_px,
        }
    }

    /// Returns the size `(width_px, height_px)` of these bounds.
    #[must_use]
    pub const fn size(self) -> Size {
        Size::new(self.width_px, self.height_px)
    }
}

/// Desktop window viewport geometry and responsive layout thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Viewport {
    /// Current window client area in logical pixels.
    pub size: Size,
    /// Minimum viewport width in logical pixels required to dock a companion side region.
    pub side_breakpoint_px: u32,
    /// Maximum reading column width in logical pixels for centered content.
    pub content_max_width_px: u32,
    /// Whether the host OS or user requests reduced motion.
    pub reduced_motion: bool,
}

impl Viewport {
    /// Default minimum width in logical pixels before docking a side pane.
    pub const DEFAULT_SIDE_BREAKPOINT_PX: u32 = 960;
    /// Default maximum reading column width in logical pixels.
    pub const DEFAULT_CONTENT_MAX_WIDTH_PX: u32 = 880;

    /// Creates a viewport of `width_px` by `height_px` logical pixels with
    /// default responsive thresholds and full motion enabled.
    #[must_use]
    pub const fn new(width_px: u32, height_px: u32) -> Self {
        Self {
            size: Size::new(width_px, height_px),
            side_breakpoint_px: Self::DEFAULT_SIDE_BREAKPOINT_PX,
            content_max_width_px: Self::DEFAULT_CONTENT_MAX_WIDTH_PX,
            reduced_motion: false,
        }
    }

    /// Overrides the logical-pixel width threshold for docking a side region.
    #[must_use]
    pub const fn with_side_breakpoint(mut self, side_breakpoint_px: u32) -> Self {
        self.side_breakpoint_px = side_breakpoint_px;
        self
    }

    /// Overrides the maximum centered reading column width in logical pixels.
    #[must_use]
    pub const fn with_content_max_width(mut self, content_max_width_px: u32) -> Self {
        self.content_max_width_px = content_max_width_px;
        self
    }

    /// Sets whether reduced motion is active for transitions.
    #[must_use]
    pub const fn with_reduced_motion(mut self, reduced_motion: bool) -> Self {
        self.reduced_motion = reduced_motion;
        self
    }

    /// Returns `true` when the viewport is wide enough to dock a companion side
    /// region beside the main content.
    #[must_use]
    pub const fn shows_side(&self) -> bool {
        self.size.width_px >= self.side_breakpoint_px
    }

    /// Returns the effective reading width clamped to [`Self::content_max_width_px`].
    #[must_use]
    pub const fn effective_content_width_px(&self) -> u32 {
        if self.size.width_px < self.content_max_width_px {
            self.size.width_px
        } else {
            self.content_max_width_px
        }
    }
}

impl Default for Viewport {
    fn default() -> Self {
        Self::new(1280, 800)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_side_breakpoint_and_content_width_behave_cleanly() {
        let narrow = Viewport::new(959, 720);
        assert!(!narrow.shows_side());
        assert_eq!(narrow.effective_content_width_px(), 880);

        let compact = Viewport::new(640, 480);
        assert!(!compact.shows_side());
        assert_eq!(compact.effective_content_width_px(), 640);

        let wide = Viewport::new(960, 720).with_reduced_motion(true);
        assert!(wide.shows_side());
        assert!(wide.reduced_motion);
        assert_eq!(wide.effective_content_width_px(), 880);

        let custom = Viewport::default()
            .with_side_breakpoint(1100)
            .with_content_max_width(720);
        assert!(custom.shows_side());
        assert_eq!(custom.effective_content_width_px(), 720);
    }

    #[test]
    fn insets_and_bounds_constructors_preserve_pixels() {
        assert_eq!(Insets::ZERO, Insets::all(0));
        let sym = Insets::symmetric(8, 16);
        assert_eq!(sym.top_px, 8);
        assert_eq!(sym.bottom_px, 8);
        assert_eq!(sym.left_px, 16);
        assert_eq!(sym.right_px, 16);

        let bounds = Bounds::new(10, 20, 400, 300);
        assert_eq!(bounds.size(), Size::new(400, 300));
    }
}
