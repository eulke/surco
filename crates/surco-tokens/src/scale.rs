//! Unitless typography, spacing, density, corner radius, elevation shadow, and
//! cubic-Bézier motion scales.
//!
//! No physical pixel (`px`) or web (`rem`) unit strings appear here; each host
//! translates these unitless ratios and integer grid steps into its native
//! coordinate system.

/// Font family role resolved by a host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    /// Proportional interface typeface.
    Sans,
    /// Monospace typeface used for code, diffs, diagrams, and tabular figures.
    Mono,
}

/// Font weight role resolved by a host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeWeight {
    Regular,
    Medium,
    Semibold,
    Bold,
}

impl TypeWeight {
    /// Standard numeric CSS/OpenType weight (`400`, `500`, `600`, `700`).
    #[must_use]
    pub const fn numeric(self) -> u16 {
        match self {
            Self::Regular => 400,
            Self::Medium => 500,
            Self::Semibold => 600,
            Self::Bold => 700,
        }
    }
}

/// Semantic typography role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeRole {
    Body,
    Label,
    Caption,
    Code,
    Title1,
    Title2,
    Title3,
}

impl TypeRole {
    /// All seven typography roles in canonical order.
    pub const ALL: [Self; 7] = [
        Self::Body,
        Self::Label,
        Self::Caption,
        Self::Code,
        Self::Title1,
        Self::Title2,
        Self::Title3,
    ];
}

/// Semantic corner radius step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RadiusStep {
    #[default]
    None,
    Xs,
    Sm,
    Md,
    Lg,
    Full,
}

/// Semantic animation timing token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionToken {
    /// Zero-duration immediate transition (`0ms`).
    Instant,
    /// Crisp micro-interaction such as border/hover highlight (`120ms`).
    Fast,
    /// Standard state transition (`180ms`).
    Normal,
    /// Deliberate panel or overlay reveal (`260ms`).
    Slow,
}

use crate::color::Rgba;

/// Unitless specification for one typography role.
///
/// - `ratio_milli`: size relative to the host's body base in thousandths (`1000` = `1.0x`).
/// - `line_height_milli`: line-height multiplier in thousandths (`1500` = `1.50`).
/// - `tracking_milli`: letter-spacing in thousandths of an em (`-25` = `-0.025em`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeStyle {
    pub ratio_milli: u16,
    pub weight: TypeWeight,
    pub line_height_milli: u16,
    pub tracking_milli: i16,
    pub face: Face,
}

impl TypeStyle {
    /// Resolves this role's size against a host body base size.
    #[must_use]
    pub fn size_from(self, body_size: f32) -> f32 {
        body_size * (f32::from(self.ratio_milli) / 1000.0)
    }

    /// Resolves this role's line height as a unitless multiplier.
    #[must_use]
    pub fn line_height(self) -> f32 {
        f32::from(self.line_height_milli) / 1000.0
    }

    /// Resolves this role's tracking (letter-spacing) in `em` units.
    #[must_use]
    pub fn tracking_em(self) -> f32 {
        f32::from(self.tracking_milli) / 1000.0
    }
}

/// Complete unitless typography scale mapped to [`TypeRole`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeScale {
    pub title1: TypeStyle,
    pub title2: TypeStyle,
    pub title3: TypeStyle,
    pub body: TypeStyle,
    pub label: TypeStyle,
    pub caption: TypeStyle,
    pub code: TypeStyle,
}

impl TypeScale {
    /// Default Surco typography scale calibrated to a 14px studio body base.
    pub const DEFAULT: Self = Self {
        title1: TypeStyle {
            ratio_milli: 1571,
            weight: TypeWeight::Semibold,
            line_height_milli: 1250,
            tracking_milli: -25,
            face: Face::Sans,
        },
        title2: TypeStyle {
            ratio_milli: 1286,
            weight: TypeWeight::Semibold,
            line_height_milli: 1300,
            tracking_milli: -15,
            face: Face::Sans,
        },
        title3: TypeStyle {
            ratio_milli: 1071,
            weight: TypeWeight::Semibold,
            line_height_milli: 1350,
            tracking_milli: -10,
            face: Face::Sans,
        },
        body: TypeStyle {
            ratio_milli: 1000,
            weight: TypeWeight::Regular,
            line_height_milli: 1500,
            tracking_milli: 0,
            face: Face::Sans,
        },
        label: TypeStyle {
            ratio_milli: 929,
            weight: TypeWeight::Medium,
            line_height_milli: 1350,
            tracking_milli: 0,
            face: Face::Sans,
        },
        caption: TypeStyle {
            ratio_milli: 857,
            weight: TypeWeight::Regular,
            line_height_milli: 1400,
            tracking_milli: 5,
            face: Face::Sans,
        },
        code: TypeStyle {
            ratio_milli: 929,
            weight: TypeWeight::Regular,
            line_height_milli: 1550,
            tracking_milli: 0,
            face: Face::Mono,
        },
    };

    /// Resolves the [`TypeStyle`] for `role`.
    #[must_use]
    pub const fn style(&self, role: TypeRole) -> TypeStyle {
        match role {
            TypeRole::Title1 => self.title1,
            TypeRole::Title2 => self.title2,
            TypeRole::Title3 => self.title3,
            TypeRole::Body => self.body,
            TypeRole::Label => self.label,
            TypeRole::Caption => self.caption,
            TypeRole::Code => self.code,
        }
    }
}

impl Default for TypeScale {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Semantic spacing step resolved on a 2px / `0.125rem` atomic half-unit grid.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Space {
    #[default]
    None,
    Xxs,
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
    Xxl,
}

impl Space {
    /// All eight spacing steps in ascending order.
    pub const ALL: [Self; 8] = [
        Self::None,
        Self::Xxs,
        Self::Xs,
        Self::Sm,
        Self::Md,
        Self::Lg,
        Self::Xl,
        Self::Xxl,
    ];
}

/// Unitless spacing multiples on a 2px (`0.125rem`) atomic grid unit.
///
/// With a graphical unit of `2.0`, the default steps (`1, 2, 4, 6, 8, 12, 16`)
/// resolve to `2, 4, 8, 12, 16, 24, 32`. With a web unit of `0.125` rem, they
/// resolve to `0.125, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0` rem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Spacing {
    pub xxs: u16,
    pub xs: u16,
    pub sm: u16,
    pub md: u16,
    pub lg: u16,
    pub xl: u16,
    pub xxl: u16,
}

impl Spacing {
    /// Default Surco unitless spacing multiples on a 2px / `0.125rem` atomic grid.
    pub const DEFAULT: Self = Self {
        xxs: 1,
        xs: 2,
        sm: 4,
        md: 6,
        lg: 8,
        xl: 12,
        xxl: 16,
    };

    /// Returns the atomic grid-unit multiple for `step`.
    #[must_use]
    pub const fn units(&self, step: Space) -> u16 {
        match step {
            Space::None => 0,
            Space::Xxs => self.xxs,
            Space::Xs => self.xs,
            Space::Sm => self.sm,
            Space::Md => self.md,
            Space::Lg => self.lg,
            Space::Xl => self.xl,
            Space::Xxl => self.xxl,
        }
    }

    /// Resolves `step` against a host atomic unit (`2.0` for px, `0.125` for rem).
    #[must_use]
    pub fn resolve(&self, step: Space, atomic_unit: f32) -> f32 {
        f32::from(self.units(step)) * atomic_unit
    }
}

impl Default for Spacing {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Interface control-padding density preset.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Density {
    /// Dense layout (`0.75x` control padding).
    Compact,
    /// Standard studio layout (`1.0x` control padding).
    #[default]
    Default,
    /// Airy layout (`1.25x` control padding).
    Comfortable,
}

impl Density {
    /// Control-padding multiplier in thousandths (`750`, `1000`, `1250`).
    #[must_use]
    pub const fn factor_milli(self) -> u16 {
        match self {
            Self::Compact => 750,
            Self::Default => 1000,
            Self::Comfortable => 1250,
        }
    }

    /// Control-padding multiplier as a floating-point factor.
    #[must_use]
    pub fn factor(self) -> f32 {
        f32::from(self.factor_milli()) / 1000.0
    }
}

/// Unitless corner radius steps on a 1px (`0.0625rem`) atomic unit.
///
/// [`RadiusStep::Full`] is a sentinel (`9999`) mapped directly by hosts as a
/// full pill radius rather than multiplied by the atomic unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Radius {
    pub none: u16,
    pub xs: u16,
    pub sm: u16,
    pub md: u16,
    pub lg: u16,
    pub full: u16,
}

impl Radius {
    /// Default Surco unitless corner radius steps (`0, 3, 6, 8, 12, 9999`).
    pub const DEFAULT: Self = Self {
        none: 0,
        xs: 3,
        sm: 6,
        md: 8,
        lg: 12,
        full: 9999,
    };

    /// Returns the raw step value for `step`.
    #[must_use]
    pub const fn units(&self, step: RadiusStep) -> u16 {
        match step {
            RadiusStep::None => self.none,
            RadiusStep::Xs => self.xs,
            RadiusStep::Sm => self.sm,
            RadiusStep::Md => self.md,
            RadiusStep::Lg => self.lg,
            RadiusStep::Full => self.full,
        }
    }

    /// Resolves `step` against a host 1px atomic unit (`1.0` for px, `0.0625` for rem).
    ///
    /// [`RadiusStep::Full`] returns `self.full` unscaled so hosts render a full pill.
    #[must_use]
    pub fn resolve(&self, step: RadiusStep, unit: f32) -> f32 {
        match step {
            RadiusStep::Full => f32::from(self.full),
            _ => f32::from(self.units(step)) * unit,
        }
    }
}

impl Default for Radius {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A single unitless elevation shadow layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShadowLayer {
    /// Logical vertical offset units.
    pub offset_y: i8,
    /// Logical blur radius units.
    pub blur: u8,
    /// Logical spread radius units.
    pub spread: i8,
    /// Shadow tint and opacity.
    pub color: Rgba,
}

/// Two-layer ambient + key elevation shadow descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElevationShadow {
    pub layers: [ShadowLayer; 2],
}

/// Three-level elevation shadow scale for raised controls, popovers, and dialogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShadowScale {
    /// Subtle elevation for raised controls and buttons.
    pub sm: ElevationShadow,
    /// Medium elevation for anchored menus, popovers, and notices.
    pub md: ElevationShadow,
    /// Deep elevation for modal dialogs and sheets.
    pub lg: ElevationShadow,
}

impl ShadowScale {
    /// Default shadow elevation scale calibrated for dark surfaces.
    pub const DARK: Self = Self {
        sm: ElevationShadow {
            layers: [
                ShadowLayer {
                    offset_y: 1,
                    blur: 2,
                    spread: 0,
                    color: Rgba(0, 0, 0, 82),
                },
                ShadowLayer {
                    offset_y: 1,
                    blur: 3,
                    spread: 0,
                    color: Rgba(0, 0, 0, 56),
                },
            ],
        },
        md: ElevationShadow {
            layers: [
                ShadowLayer {
                    offset_y: 4,
                    blur: 12,
                    spread: -2,
                    color: Rgba(0, 0, 0, 118),
                },
                ShadowLayer {
                    offset_y: 2,
                    blur: 4,
                    spread: -1,
                    color: Rgba(0, 0, 0, 77),
                },
            ],
        },
        lg: ElevationShadow {
            layers: [
                ShadowLayer {
                    offset_y: 12,
                    blur: 32,
                    spread: -4,
                    color: Rgba(0, 0, 0, 153),
                },
                ShadowLayer {
                    offset_y: 4,
                    blur: 10,
                    spread: -2,
                    color: Rgba(0, 0, 0, 102),
                },
            ],
        },
    };

    /// Default shadow elevation scale calibrated for light surfaces.
    pub const LIGHT: Self = Self {
        sm: ElevationShadow {
            layers: [
                ShadowLayer {
                    offset_y: 1,
                    blur: 2,
                    spread: 0,
                    color: Rgba(15, 17, 23, 18),
                },
                ShadowLayer {
                    offset_y: 1,
                    blur: 3,
                    spread: 0,
                    color: Rgba(15, 17, 23, 12),
                },
            ],
        },
        md: ElevationShadow {
            layers: [
                ShadowLayer {
                    offset_y: 4,
                    blur: 12,
                    spread: -2,
                    color: Rgba(15, 17, 23, 30),
                },
                ShadowLayer {
                    offset_y: 2,
                    blur: 4,
                    spread: -1,
                    color: Rgba(15, 17, 23, 18),
                },
            ],
        },
        lg: ElevationShadow {
            layers: [
                ShadowLayer {
                    offset_y: 12,
                    blur: 32,
                    spread: -4,
                    color: Rgba(15, 17, 23, 46),
                },
                ShadowLayer {
                    offset_y: 4,
                    blur: 10,
                    spread: -2,
                    color: Rgba(15, 17, 23, 24),
                },
            ],
        },
    };
}

/// Pure integer milli-unit cubic-Bézier easing control points `(x1, y1, x2, y2)`.
///
/// Storing thousandths (`200` = `0.2`, `1000` = `1.0`) preserves exact
/// `Copy + PartialEq + Eq + Hash` on [`MotionScale`] and [`crate::Theme`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CubicBezier(pub i16, pub i16, pub i16, pub i16);

impl CubicBezier {
    /// Converts the four milli-unit control points into normalized `f32` values.
    #[must_use]
    pub const fn as_f32s(self) -> [f32; 4] {
        [
            self.0 as f32 / 1000.0,
            self.1 as f32 / 1000.0,
            self.2 as f32 / 1000.0,
            self.3 as f32 / 1000.0,
        ]
    }
}

/// Millisecond motion durations and cubic-Bézier easing curves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MotionScale {
    /// Immediate transition duration (`0ms`).
    pub instant_ms: u16,
    /// Micro-interaction duration (`120ms`).
    pub fast_ms: u16,
    /// Standard transition duration (`180ms`).
    pub normal_ms: u16,
    /// Deliberate panel or overlay reveal duration (`260ms`).
    pub slow_ms: u16,
    /// Standard state-transition easing (`(200, 0, 0, 1000)`).
    pub standard: CubicBezier,
    /// Enter/reveal deceleration easing (`(0, 0, 200, 1000)`).
    pub enter: CubicBezier,
    /// Exit/dismiss acceleration easing (`(400, 0, 1000, 1000)`).
    pub exit: CubicBezier,
}

impl MotionScale {
    /// Default Surco motion duration and easing scale.
    pub const DEFAULT: Self = Self {
        instant_ms: 0,
        fast_ms: 120,
        normal_ms: 180,
        slow_ms: 260,
        standard: CubicBezier(200, 0, 0, 1000),
        enter: CubicBezier(0, 0, 200, 1000),
        exit: CubicBezier(400, 0, 1000, 1000),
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
