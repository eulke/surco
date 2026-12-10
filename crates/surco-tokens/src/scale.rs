//! Unitless typography, spacing, corner radius, and millisecond motion scales.
//!
//! Graphical hosts supply their own body size and spacing base (for example,
//! body size 14 and space base 4) and resolve every step from these pure ratios
//! and multiples.

/// Font family role resolved by a graphical host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    /// Proportional interface typeface.
    Sans,
    /// Monospace typeface used for code, diffs, diagrams, and tabular figures.
    Mono,
}

/// Font weight role resolved by a graphical host.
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

/// Unitless specification for one typography role.
///
/// `ratio_milli` is the size relative to the host's body size in thousandths
/// (`1000` = `1.0x`). `line_height_milli` is the line height relative to that
/// role's size in thousandths (`1500` = `1.5x`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeStyle {
    pub face: Face,
    pub ratio_milli: u16,
    pub weight: TypeWeight,
    pub line_height_milli: u16,
}

impl TypeStyle {
    /// Resolves this role's size against a host body size.
    #[must_use]
    pub fn size_from(self, body_size: f32) -> f32 {
        body_size * (f32::from(self.ratio_milli) / 1000.0)
    }

    /// Resolves this role's line height as a unitless multiplier.
    #[must_use]
    pub fn line_height(self) -> f32 {
        f32::from(self.line_height_milli) / 1000.0
    }
}

/// Complete typography scale mapped to [`TypeRole`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeScale {
    pub body: TypeStyle,
    pub label: TypeStyle,
    pub caption: TypeStyle,
    pub code: TypeStyle,
    pub title1: TypeStyle,
    pub title2: TypeStyle,
    pub title3: TypeStyle,
}

impl TypeScale {
    /// Default Surco typography scale.
    pub const DEFAULT: Self = Self {
        body: TypeStyle {
            face: Face::Sans,
            ratio_milli: 1000,
            weight: TypeWeight::Regular,
            line_height_milli: 1500,
        },
        label: TypeStyle {
            face: Face::Sans,
            ratio_milli: 857,
            weight: TypeWeight::Medium,
            line_height_milli: 1350,
        },
        caption: TypeStyle {
            face: Face::Sans,
            ratio_milli: 786,
            weight: TypeWeight::Regular,
            line_height_milli: 1350,
        },
        code: TypeStyle {
            face: Face::Mono,
            ratio_milli: 929,
            weight: TypeWeight::Regular,
            line_height_milli: 1450,
        },
        title1: TypeStyle {
            face: Face::Sans,
            ratio_milli: 1571,
            weight: TypeWeight::Semibold,
            line_height_milli: 1250,
        },
        title2: TypeStyle {
            face: Face::Sans,
            ratio_milli: 1286,
            weight: TypeWeight::Semibold,
            line_height_milli: 1300,
        },
        title3: TypeStyle {
            face: Face::Sans,
            ratio_milli: 1143,
            weight: TypeWeight::Medium,
            line_height_milli: 1350,
        },
    };

    /// Resolves the [`TypeStyle`] for `role`.
    #[must_use]
    pub const fn style(&self, role: TypeRole) -> TypeStyle {
        match role {
            TypeRole::Body => self.body,
            TypeRole::Label => self.label,
            TypeRole::Caption => self.caption,
            TypeRole::Code => self.code,
            TypeRole::Title1 => self.title1,
            TypeRole::Title2 => self.title2,
            TypeRole::Title3 => self.title3,
        }
    }
}

impl Default for TypeScale {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Semantic spacing step resolved as a multiple of the host's spacing base.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Space {
    #[default]
    None,
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
    Xxl,
}

/// Unitless spacing multiples of one host base unit.
///
/// With a host base of `4`, the default steps (`1, 2, 3, 4, 6, 8`) resolve to
/// `4, 8, 12, 16, 24, 32`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Spacing {
    pub xs: u16,
    pub sm: u16,
    pub md: u16,
    pub lg: u16,
    pub xl: u16,
    pub xxl: u16,
}

impl Spacing {
    /// Default Surco unitless spacing multiples.
    pub const DEFAULT: Self = Self {
        xs: 1,
        sm: 2,
        md: 3,
        lg: 4,
        xl: 6,
        xxl: 8,
    };

    /// Returns the base-unit multiple for `step`.
    #[must_use]
    pub const fn units(&self, step: Space) -> u16 {
        match step {
            Space::None => 0,
            Space::Xs => self.xs,
            Space::Sm => self.sm,
            Space::Md => self.md,
            Space::Lg => self.lg,
            Space::Xl => self.xl,
            Space::Xxl => self.xxl,
        }
    }

    /// Resolves `step` against a host base unit.
    #[must_use]
    pub fn resolve(&self, step: Space, base: f32) -> f32 {
        f32::from(self.units(step)) * base
    }
}

impl Default for Spacing {
    fn default() -> Self {
        Self::DEFAULT
    }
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

/// Unitless corner radius multiples of half a host base unit.
///
/// With a host space base of `4` (half-base `2`), the default steps
/// (`0, 1, 2, 3, 4, full`) resolve to `0, 2, 4, 6, 8`, and capsule full.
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
    /// Default Surco unitless corner radius multiples.
    pub const DEFAULT: Self = Self {
        none: 0,
        xs: 1,
        sm: 2,
        md: 3,
        lg: 4,
        full: 9999,
    };

    /// Returns the raw step multiple for `step`.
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

    /// Resolves `step` against a host space base unit (`half_base = base / 2.0`).
    #[must_use]
    pub fn resolve(&self, step: RadiusStep, base: f32) -> f32 {
        match step {
            RadiusStep::Full => f32::from(self.full),
            _ => f32::from(self.units(step)) * (base * 0.5),
        }
    }
}

impl Default for Radius {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Semantic animation timing token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
