//! Resolved 24-bit desktop theme, spacing/radius scales, and panel chrome
//! derived from [`surco_tokens::Theme`].

use surco_core::{Fill, Ground, Page, PanelBorder, PanelStyle, Rgb, Syntax, Tone};
use surco_tokens::{
    FillColors, MotionScale, MotionToken, Radius, Spacing, SyntaxColors, ToneColors, WcagError,
    assert_wcag_floors,
};

use crate::style::Style;
use crate::viewport::Insets;

/// Semantic spacing step resolved to logical pixels via [`Theme::spacing_px`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Space {
    /// Zero logical pixels (`0px`).
    None,
    /// Extra-small spacing (`Spacing::xs_px`).
    Xs,
    /// Small spacing (`Spacing::sm_px`).
    Sm,
    /// Medium spacing (`Spacing::md_px`).
    Md,
    /// Large spacing (`Spacing::lg_px`).
    Lg,
    /// Extra-large spacing (`Spacing::xl_px`).
    Xl,
    /// Double extra-large spacing (`Spacing::xxl_px`).
    Xxl,
}

/// Semantic corner radius step resolved to logical pixels via [`Theme::radius_px`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Corner {
    /// Square corners (`Radius::none_px`).
    None,
    /// Extra-small radius (`Radius::xs_px`).
    Xs,
    /// Small radius (`Radius::sm_px`).
    Sm,
    /// Medium radius (`Radius::md_px`).
    Md,
    /// Large radius (`Radius::lg_px`).
    Lg,
    /// Pill/capsule cap (`Radius::full_px`).
    Full,
}

/// Resolved desktop panel styling with 24-bit colors and logical-pixel metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResolvedPanelStyle {
    /// Structural border treatment.
    pub border: PanelBorder,
    /// Resolved border or accent-edge color, if bordered.
    pub border_color: Option<Rgb>,
    /// Outer stroke width in logical pixels (`0` or `1`).
    pub border_width_px: u16,
    /// Left accent bar thickness in logical pixels when [`PanelBorder::AccentEdge`] is active.
    pub accent_bar_width_px: u16,
    /// Interior background fill color, if any.
    pub bg: Option<Rgb>,
    /// Corner radius in logical pixels.
    pub radius_px: u16,
    /// Interior padding in logical pixels.
    pub padding_px: Insets,
}

/// Desktop theme contract wrapping [`surco_tokens::Theme`] and resolving every
/// role unconditionally to 24-bit [`Rgb`] colors and logical-pixel scales.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Theme {
    tokens: surco_tokens::Theme,
}

impl Theme {
    /// Built-in dark desktop theme (`#15131a` ground).
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            tokens: surco_tokens::Theme::dark(),
        }
    }

    /// Built-in light desktop theme (`#fbfaf6` ground).
    #[must_use]
    pub const fn light() -> Self {
        Self {
            tokens: surco_tokens::Theme::light(),
        }
    }

    /// Returns the built-in theme matching `ground`.
    #[must_use]
    pub const fn for_ground(ground: Ground) -> Self {
        Self {
            tokens: surco_tokens::Theme::for_ground(ground),
        }
    }

    /// Wraps a custom [`surco_tokens::Theme`] for desktop rendering.
    #[must_use]
    pub const fn new(tokens: surco_tokens::Theme) -> Self {
        Self { tokens }
    }

    /// Underlying [`surco_tokens::Theme`] token set.
    #[must_use]
    pub const fn tokens(&self) -> &surco_tokens::Theme {
        &self.tokens
    }

    /// Active surface polarity (`Dark` or `Light`).
    #[must_use]
    pub const fn ground(&self) -> Ground {
        self.tokens.ground
    }

    /// Page surface colors (`ground`, `panel`, `ink`, `rule`, `wash`).
    #[must_use]
    pub const fn page(&self) -> Page {
        self.tokens.page
    }

    /// Semantic foreground colors.
    #[must_use]
    pub const fn tones(&self) -> ToneColors {
        self.tokens.tones
    }

    /// Syntax highlighting colors.
    #[must_use]
    pub const fn syntax(&self) -> SyntaxColors {
        self.tokens.syntax
    }

    /// Semantic fill colors.
    #[must_use]
    pub const fn fills(&self) -> FillColors {
        self.tokens.fills
    }

    /// Spacing token scale.
    #[must_use]
    pub const fn spacing(&self) -> Spacing {
        self.tokens.spacing
    }

    /// Corner radius token scale.
    #[must_use]
    pub const fn radius(&self) -> Radius {
        self.tokens.radius
    }

    /// Motion duration token scale.
    #[must_use]
    pub const fn motion(&self) -> MotionScale {
        self.tokens.motion
    }

    /// Resolves `space` to logical pixels.
    #[must_use]
    pub const fn spacing_px(&self, space: Space) -> u16 {
        match space {
            Space::None => 0,
            Space::Xs => self.tokens.spacing.xs_px,
            Space::Sm => self.tokens.spacing.sm_px,
            Space::Md => self.tokens.spacing.md_px,
            Space::Lg => self.tokens.spacing.lg_px,
            Space::Xl => self.tokens.spacing.xl_px,
            Space::Xxl => self.tokens.spacing.xxl_px,
        }
    }

    /// Maps a unit-based layout gap (as used on [`surco_core::Element`]) to logical pixels.
    #[must_use]
    pub const fn gap_px(&self, gap_steps: u16) -> u16 {
        match gap_steps {
            0 => 0,
            1 => self.tokens.spacing.xs_px,
            2 => self.tokens.spacing.sm_px,
            3 => self.tokens.spacing.md_px,
            _ => self.tokens.spacing.lg_px,
        }
    }

    /// Resolves `corner` to logical pixels.
    #[must_use]
    pub const fn radius_px(&self, corner: Corner) -> u16 {
        match corner {
            Corner::None => self.tokens.radius.none_px,
            Corner::Xs => self.tokens.radius.xs_px,
            Corner::Sm => self.tokens.radius.sm_px,
            Corner::Md => self.tokens.radius.md_px,
            Corner::Lg => self.tokens.radius.lg_px,
            Corner::Full => self.tokens.radius.full_px,
        }
    }

    /// Resolves `token` to a transition duration in milliseconds.
    #[must_use]
    pub const fn duration_ms(&self, token: MotionToken) -> u16 {
        self.tokens.motion.duration_ms(token)
    }

    /// Resolves a semantic [`Tone`] unconditionally to a 24-bit [`Rgb`] foreground color.
    #[must_use]
    pub const fn tone_color(&self, tone: Tone) -> Rgb {
        match self.tokens.tone_rgb(tone) {
            Some(rgb) => rgb,
            None => self.tokens.page.ink,
        }
    }

    /// Resolves a [`Syntax`] role to its 24-bit [`Rgb`] color.
    #[must_use]
    pub const fn syntax_color(&self, syntax: Syntax) -> Rgb {
        self.tokens.syntax_rgb(syntax)
    }

    /// Resolves a [`Fill`] background role (using `tone` when `fill` is [`Fill::Pill`])
    /// to a 24-bit [`Rgb`] color.
    #[must_use]
    pub const fn fill_color(&self, fill: Fill, tone: Tone) -> Rgb {
        match fill {
            Fill::Pill => self.tone_color(tone),
            Fill::Tint | Fill::Selection | Fill::Code | Fill::Added | Fill::Removed => {
                match self.tokens.fill_rgb(fill) {
                    Some(rgb) => rgb,
                    None => self.tokens.page.wash,
                }
            }
        }
    }

    /// Resolves typography and 24-bit colors for `tone` and optional fill hierarchy.
    #[must_use]
    pub fn style(&self, tone: Tone, own_fill: Option<Fill>, line_fill: Option<Fill>) -> Style {
        Style::resolve(self, tone, own_fill, line_fill)
    }

    /// Resolves typography and 24-bit colors for a [`surco_core::Span`].
    #[must_use]
    pub fn span_style(&self, span: &surco_core::Span, line_fill: Option<Fill>) -> Style {
        Style::for_span(self, span, line_fill)
    }

    /// Resolves a [`PanelStyle`] into pixel geometry and 24-bit colors.
    #[must_use]
    pub fn panel_style(&self, panel: &PanelStyle) -> ResolvedPanelStyle {
        let padding_px = match panel.padding {
            0 => Insets::ZERO,
            1 => Insets::symmetric(self.tokens.spacing.sm_px, self.tokens.spacing.md_px),
            _ => Insets::symmetric(self.tokens.spacing.md_px, self.tokens.spacing.lg_px),
        };
        let border_color = match panel.border {
            PanelBorder::None => None,
            PanelBorder::Square | PanelBorder::Rounded | PanelBorder::AccentEdge => Some(
                panel
                    .border_tone
                    .map_or(self.tokens.page.rule, |tone| self.tone_color(tone)),
            ),
        };
        let (border_width_px, accent_bar_width_px, radius_px) = match panel.border {
            PanelBorder::None => (0, 0, self.tokens.radius.md_px),
            PanelBorder::Square => (1, 0, self.tokens.radius.none_px),
            PanelBorder::Rounded => (1, 0, self.tokens.radius.lg_px),
            PanelBorder::AccentEdge => (0, 3, self.tokens.radius.sm_px),
        };
        let bg = panel
            .fill
            .map(|fill| self.fill_color(fill, panel.border_tone.unwrap_or(Tone::Plain)));
        ResolvedPanelStyle {
            border: panel.border,
            border_color,
            border_width_px,
            accent_bar_width_px,
            bg,
            radius_px,
            padding_px,
        }
    }

    /// Validates that this theme meets all Surco WCAG 2.x contrast ratio floors.
    pub fn validate_wcag(&self) -> Result<(), WcagError> {
        assert_wcag_floors(&self.tokens)
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

impl From<surco_tokens::Theme> for Theme {
    fn from(tokens: surco_tokens::Theme) -> Self {
        Self::new(tokens)
    }
}

impl AsRef<surco_tokens::Theme> for Theme {
    fn as_ref(&self) -> &surco_tokens::Theme {
        &self.tokens
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_themes_pass_wcag_and_resolve_all_tokens() {
        let dark = Theme::dark();
        let light = Theme::light();
        assert_eq!(dark.ground(), Ground::Dark);
        assert_eq!(light.ground(), Ground::Light);
        assert!(dark.validate_wcag().is_ok());
        assert!(light.validate_wcag().is_ok());

        assert_eq!(dark.tone_color(Tone::Plain), dark.page().ink);
        assert_eq!(dark.tone_color(Tone::Command), dark.page().ink);
        assert_eq!(dark.tone_color(Tone::Done), dark.tones().done);
        assert_eq!(
            dark.tone_color(Tone::Code(Syntax::Keyword)),
            dark.syntax().keyword
        );
        assert_eq!(
            dark.fill_color(Fill::Pill, Tone::Running),
            dark.tones().running
        );
        assert_eq!(dark.fill_color(Fill::Tint, Tone::Plain), dark.fills().tint);

        assert_eq!(dark.spacing_px(Space::None), 0);
        assert_eq!(dark.spacing_px(Space::Md), 12);
        assert_eq!(dark.radius_px(Corner::Lg), 8);
        assert_eq!(dark.duration_ms(MotionToken::Fast), 120);
    }

    #[test]
    fn broken_contrast_theme_returns_wcag_error() {
        let mut bad = *Theme::dark().tokens();
        bad.tones.muted = bad.page.ground;
        let desktop_bad = Theme::new(bad);
        assert!(desktop_bad.validate_wcag().is_err());
    }

    #[test]
    fn panel_style_resolves_all_four_border_variants() {
        let theme = Theme::dark();

        let none = theme.panel_style(&PanelStyle::tinted());
        assert_eq!(none.border, PanelBorder::None);
        assert_eq!(none.border_width_px, 0);
        assert_eq!(none.border_color, None);
        assert_eq!(none.bg, Some(theme.fills().tint));

        let square = theme.panel_style(&PanelStyle::bordered());
        assert_eq!(square.border_width_px, 1);
        assert_eq!(square.radius_px, theme.radius().none_px);

        let rounded = theme.panel_style(&PanelStyle::rounded());
        assert_eq!(rounded.border_width_px, 1);
        assert_eq!(rounded.radius_px, theme.radius().lg_px);

        let accent = theme.panel_style(&PanelStyle::accent(Tone::NeedsYou));
        assert_eq!(accent.accent_bar_width_px, 3);
        assert_eq!(accent.border_color, Some(theme.tones().needs_you));
        assert_eq!(accent.bg, Some(theme.fills().tint));
    }
}
