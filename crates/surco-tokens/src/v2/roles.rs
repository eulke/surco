//! Surface-agnostic semantic palettes and closed visual role enums.
//!
//! Every palette struct holds pure `Copy + Eq + Hash` color values with zero
//! host-specific CSS, ANSI, or coordinate strings.

use crate::v2::color::{Rgb, Rgba};

/// Layered surface backgrounds ordered from deepest backdrop to floating overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SurfacePalette {
    /// Deepest application backdrop / workspace ground.
    pub canvas: Rgb,
    /// Primary content surface (cards, panels, main region).
    pub base: Rgb,
    /// Recessed surface (sidebars, table headers, code blocks, input tracks).
    pub subtle: Rgb,
    /// Elevated control surface, sticky toolbars, and raised hover surfaces.
    pub raised: Rgb,
    /// Floating layers (dialogs, confirmations, sheets, anchored popovers, notices).
    pub overlay: Rgb,
    /// Translucent backdrop painted behind blocking modal layers.
    pub scrim: Rgba,
}

/// Foreground ink hierarchy for text and iconography across content surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InkPalette {
    /// High-emphasis headings and active labels (`>= 10.0:1` on content surfaces).
    pub primary: Rgb,
    /// Default readable prose and table cells (`>= 4.5:1` AA, `>= 7.0:1` AAA in high contrast).
    pub body: Rgb,
    /// Secondary metadata, descriptions, captions, and placeholders (`>= 4.5:1`).
    pub muted: Rgb,
    /// Intentionally subdued disabled labels and icons (`~2.6-3.2:1`).
    pub disabled: Rgb,
    /// High-contrast foreground painted over solid accent and semantic fills (`>= 4.5:1`).
    pub inverse: Rgb,
}

/// Structural rules, control outlines, and keyboard focus rings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BorderPalette {
    /// Hairline dividers, table row rules, and chart gridlines.
    pub subtle: Rgb,
    /// Standard card, panel, input, and control borders.
    pub default: Rgb,
    /// Highlighted control borders and prominent structural dividers (`>= 3.0:1` vs `base`).
    pub strong: Rgb,
    /// Keyboard focus ring, visually distinct from warning/danger and accent borders (`>= 3.0:1`).
    pub focus: Rgb,
}

/// Interactive control state surfaces and primary action fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ControlPalette {
    /// Subtle highlight background for hovered or cursor-highlighted controls.
    pub highlight: Rgb,
    /// Pressed/active control surface shift.
    pub active: Rgb,
    /// Selected row/item/chip fill (perceptual OKLCH `|ΔL| >= 0.045` vs `base` and `canvas`).
    pub selected: Rgb,
    /// Crisp border on selected chips, cards, and active tabs.
    pub selected_border: Rgb,
    /// Background fill for disabled inputs and controls.
    pub disabled_bg: Rgb,
    /// Solid fill for primary actions.
    pub primary_bg: Rgb,
    /// Highlighted solid fill for primary actions.
    pub primary_highlight: Rgb,
    /// Pressed solid fill for primary actions.
    pub primary_active: Rgb,
    /// Foreground ink painted over primary action fills (`>= 4.5:1`).
    pub primary_ink: Rgb,
}

/// Closed set of domain-neutral semantic foreground/status tones.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Standard body ink.
    #[default]
    Default,
    /// High-emphasis primary ink.
    Strong,
    /// Secondary muted ink.
    Muted,
    /// Primary interactive / brand highlight.
    Accent,
    /// Positive, complete, passing status.
    Success,
    /// Caution, degraded, attention-needed status.
    Warning,
    /// Error, destructive, failed status.
    Danger,
    /// Neutral informational / active status.
    Info,
}

impl Tone {
    /// All eight semantic tones in canonical order.
    pub const ALL: [Self; 8] = [
        Self::Default,
        Self::Strong,
        Self::Muted,
        Self::Accent,
        Self::Success,
        Self::Warning,
        Self::Danger,
        Self::Info,
    ];
}

/// Four coordinated color slots for a semantic tone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToneTriplet {
    /// Solid fill (solid badges, semantic buttons, chart accents, active switches).
    pub solid: Rgb,
    /// Readable foreground ink (`>= 4.5:1` on `base`, `subtle`, `overlay`, and `bg`).
    pub fg: Rgb,
    /// Soft tinted fill (soft badges, callout banners, subtle highlights).
    pub bg: Rgb,
    /// Semantic border for callouts, alerts, and invalid inputs.
    pub border: Rgb,
}

/// Semantic color triplets for the five chromatic tone families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SemanticTones {
    pub accent: ToneTriplet,
    pub success: ToneTriplet,
    pub warning: ToneTriplet,
    pub danger: ToneTriplet,
    pub info: ToneTriplet,
}

/// Coordinated foreground, line-wash, and inline word-emphasis fills for code diffs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiffPalette {
    pub added_fg: Rgb,
    pub added_bg: Rgb,
    pub added_emphasis: Rgb,
    pub removed_fg: Rgb,
    pub removed_bg: Rgb,
    pub removed_emphasis: Rgb,
}

/// Eight perceptually distinct categorical series colors for charts and diagrams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DataVizPalette {
    pub series: [Rgb; 8],
}

impl DataVizPalette {
    /// Returns the series color for `index`, wrapping cleanly modulo `8`.
    #[must_use]
    pub const fn at(&self, index: usize) -> Rgb {
        self.series[index % 8]
    }
}

/// Closed set of eight lexical syntax roles highlighted on `surfaces.subtle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Syntax {
    Keyword,
    Type,
    Function,
    String,
    Number,
    Comment,
    Attribute,
    Macro,
}

impl Syntax {
    /// All eight syntax roles in canonical order.
    pub const ALL: [Self; 8] = [
        Self::Keyword,
        Self::Type,
        Self::Function,
        Self::String,
        Self::Number,
        Self::Comment,
        Self::Attribute,
        Self::Macro,
    ];
}

/// Distinct 24-bit sRGB colors for all eight [`Syntax`] roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SyntaxPalette {
    pub keyword: Rgb,
    pub ty: Rgb,
    pub function: Rgb,
    pub string: Rgb,
    pub number: Rgb,
    pub comment: Rgb,
    pub attribute: Rgb,
    pub macro_name: Rgb,
}

impl SyntaxPalette {
    /// Resolves the [`Rgb`] color for `role`.
    #[must_use]
    pub const fn color(&self, role: Syntax) -> Rgb {
        match role {
            Syntax::Keyword => self.keyword,
            Syntax::Type => self.ty,
            Syntax::Function => self.function,
            Syntax::String => self.string,
            Syntax::Number => self.number,
            Syntax::Comment => self.comment,
            Syntax::Attribute => self.attribute,
            Syntax::Macro => self.macro_name,
        }
    }

    /// Returns all eight syntax colors in [`Syntax::ALL`] order.
    #[must_use]
    pub const fn all_colors(&self) -> [Rgb; 8] {
        [
            self.keyword,
            self.ty,
            self.function,
            self.string,
            self.number,
            self.comment,
            self.attribute,
            self.macro_name,
        ]
    }
}
