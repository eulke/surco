//! Extensible [`Theme`] palette definitions and layer style resolution.
//!
//! Built-in [`Theme::dark`] (`#15131a`) and [`Theme::light`] (`#fbfaf6`) themes
//! provide color, typography, spacing, radius, and motion tokens resolved by
//! every host.

use crate::color::{Ansi, Color, Ground, Layer, Rgb, Style};
use crate::roles::{ColoredFill, ColoredTone, Fill, Page, Syntax, Tone};
use crate::scale::{MotionScale, Radius, Spacing, TypeScale};

/// Resolved 24-bit colors for all non-code foreground tones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToneColors {
    pub strong: Rgb,
    pub muted: Rgb,
    pub faint: Rgb,
    pub done: Rgb,
    pub failed: Rgb,
    pub running: Rgb,
    pub needs_you: Rgb,
    pub caution: Rgb,
    pub added: Rgb,
    pub removed: Rgb,
}

/// Resolved 24-bit colors for all [`Syntax`] tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SyntaxColors {
    pub keyword: Rgb,
    pub ty: Rgb,
    pub function: Rgb,
    pub text: Rgb,
    pub number: Rgb,
    pub comment: Rgb,
    pub attribute: Rgb,
    pub macro_name: Rgb,
}

/// Resolved 24-bit colors for all [`Fill`] backgrounds and badge pill ink.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FillColors {
    pub tint: Rgb,
    pub selection: Rgb,
    pub code: Rgb,
    pub added: Rgb,
    pub removed: Rgb,
    pub pill_ink: Rgb,
}

/// Complete, extensible Surco design theme combining palette, typography,
/// spacing, radii, and motion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Theme {
    pub ground: Ground,
    pub page: Page,
    pub tones: ToneColors,
    pub syntax: SyntaxColors,
    pub fills: FillColors,
    pub typography: TypeScale,
    pub spacing: Spacing,
    pub radius: Radius,
    pub motion: MotionScale,
}

const DARK_THEME: Theme = Theme {
    ground: Ground::Dark,
    page: Page {
        ground: Rgb(21, 19, 26),
        panel: Rgb(27, 25, 34),
        ink: Rgb(231, 227, 220),
        rule: Rgb(42, 39, 50),
        wash: Rgb(34, 31, 41),
        focus: Rgb(220, 148, 234),
    },
    tones: ToneColors {
        strong: Rgb(255, 255, 255),
        muted: Rgb(148, 143, 134),
        faint: Rgb(101, 96, 105),
        done: Rgb(143, 206, 155),
        failed: Rgb(238, 139, 121),
        running: Rgb(121, 198, 220),
        needs_you: Rgb(220, 148, 234),
        caution: Rgb(232, 192, 99),
        added: Rgb(147, 199, 164),
        removed: Rgb(214, 156, 140),
    },
    syntax: SyntaxColors {
        keyword: Rgb(147, 169, 215),
        ty: Rgb(220, 191, 141),
        function: Rgb(159, 212, 202),
        text: Rgb(201, 183, 148),
        number: Rgb(220, 163, 127),
        comment: Rgb(132, 128, 135),
        attribute: Rgb(163, 167, 179),
        macro_name: Rgb(185, 198, 219),
    },
    fills: FillColors {
        tint: Rgb(36, 26, 43),
        selection: Rgb(48, 36, 58),
        code: Rgb(26, 24, 31),
        added: Rgb(36, 64, 47),
        removed: Rgb(70, 40, 43),
        pill_ink: Rgb(28, 18, 34),
    },
    typography: TypeScale::DEFAULT,
    spacing: Spacing::DEFAULT,
    radius: Radius::DEFAULT,
    motion: MotionScale::DEFAULT,
};

const LIGHT_THEME: Theme = Theme {
    ground: Ground::Light,
    page: Page {
        ground: Rgb(251, 250, 246),
        panel: Rgb(255, 255, 255),
        ink: Rgb(36, 33, 43),
        rule: Rgb(228, 224, 232),
        wash: Rgb(239, 237, 242),
        focus: Rgb(158, 47, 155),
    },
    tones: ToneColors {
        strong: Rgb(14, 12, 18),
        muted: Rgb(112, 106, 101),
        faint: Rgb(149, 145, 139),
        done: Rgb(41, 122, 67),
        failed: Rgb(190, 64, 46),
        running: Rgb(27, 116, 142),
        needs_you: Rgb(158, 47, 155),
        caution: Rgb(144, 99, 0),
        added: Rgb(41, 121, 66),
        removed: Rgb(180, 60, 44),
    },
    syntax: SyntaxColors {
        keyword: Rgb(61, 90, 166),
        ty: Rgb(138, 89, 17),
        function: Rgb(29, 120, 106),
        text: Rgb(118, 102, 58),
        number: Rgb(163, 87, 42),
        comment: Rgb(114, 110, 105),
        attribute: Rgb(61, 90, 166),
        macro_name: Rgb(29, 120, 106),
    },
    fills: FillColors {
        tint: Rgb(246, 233, 243),
        selection: Rgb(252, 245, 250),
        code: Rgb(244, 242, 238),
        added: Rgb(223, 240, 227),
        removed: Rgb(246, 222, 219),
        pill_ink: Rgb(255, 255, 255),
    },
    typography: TypeScale::DEFAULT,
    spacing: Spacing::DEFAULT,
    radius: Radius::DEFAULT,
    motion: MotionScale::DEFAULT,
};

impl Theme {
    /// Built-in dark Surco theme (`#15131a` ground).
    #[must_use]
    pub const fn dark() -> Self {
        DARK_THEME
    }

    /// Built-in light Surco theme (`#fbfaf6` ground).
    #[must_use]
    pub const fn light() -> Self {
        LIGHT_THEME
    }

    /// Built-in theme tuned for `ground`.
    #[must_use]
    pub const fn for_ground(ground: Ground) -> Self {
        match ground {
            Ground::Dark => Self::dark(),
            Ground::Light => Self::light(),
        }
    }

    /// Returns a copy of this theme with overridden [`Page`] surface tokens.
    #[must_use]
    pub const fn with_page(mut self, page: Page) -> Self {
        self.page = page;
        self
    }

    /// Returns a copy of this theme with `tone` overridden to `color`.
    #[must_use]
    pub const fn with_tone(mut self, tone: ColoredTone, color: Rgb) -> Self {
        match tone {
            ColoredTone::Strong => self.tones.strong = color,
            ColoredTone::Muted => self.tones.muted = color,
            ColoredTone::Faint => self.tones.faint = color,
            ColoredTone::Done => self.tones.done = color,
            ColoredTone::Failed => self.tones.failed = color,
            ColoredTone::Running => self.tones.running = color,
            ColoredTone::NeedsYou => self.tones.needs_you = color,
            ColoredTone::Caution => self.tones.caution = color,
            ColoredTone::Added => self.tones.added = color,
            ColoredTone::Removed => self.tones.removed = color,
        }
        self
    }

    /// Returns a copy of this theme with `syntax` overridden to `color`.
    #[must_use]
    pub const fn with_syntax(mut self, syntax: Syntax, color: Rgb) -> Self {
        match syntax {
            Syntax::Keyword => self.syntax.keyword = color,
            Syntax::Type => self.syntax.ty = color,
            Syntax::Function => self.syntax.function = color,
            Syntax::Text => self.syntax.text = color,
            Syntax::Number => self.syntax.number = color,
            Syntax::Comment => self.syntax.comment = color,
            Syntax::Attribute => self.syntax.attribute = color,
            Syntax::Macro => self.syntax.macro_name = color,
        }
        self
    }

    /// Returns a copy of this theme with `fill` overridden to `color`.
    #[must_use]
    pub const fn with_fill(mut self, fill: ColoredFill, color: Rgb) -> Self {
        match fill {
            ColoredFill::Tint => self.fills.tint = color,
            ColoredFill::Selection => self.fills.selection = color,
            ColoredFill::Code => self.fills.code = color,
            ColoredFill::Added => self.fills.added = color,
            ColoredFill::Removed => self.fills.removed = color,
        }
        self
    }

    /// Returns a copy of this theme with `pill_ink` overridden to `color`.
    #[must_use]
    pub const fn with_pill_ink(mut self, color: Rgb) -> Self {
        self.fills.pill_ink = color;
        self
    }

    /// Returns a copy of this theme with overridden [`TypeScale`] tokens.
    #[must_use]
    pub const fn with_typography(mut self, typography: TypeScale) -> Self {
        self.typography = typography;
        self
    }

    /// Returns a copy of this theme with overridden [`Spacing`] tokens.
    #[must_use]
    pub const fn with_spacing(mut self, spacing: Spacing) -> Self {
        self.spacing = spacing;
        self
    }

    /// Returns a copy of this theme with overridden [`Radius`] tokens.
    #[must_use]
    pub const fn with_radius(mut self, radius: Radius) -> Self {
        self.radius = radius;
        self
    }

    /// Returns a copy of this theme with overridden [`MotionScale`] tokens.
    #[must_use]
    pub const fn with_motion(mut self, motion: MotionScale) -> Self {
        self.motion = motion;
        self
    }

    /// Returns the 24-bit foreground color for `tone`, or `None` when it inherits surface ink.
    #[must_use]
    pub const fn tone_rgb(&self, tone: Tone) -> Option<Rgb> {
        match tone {
            Tone::Plain | Tone::Command => None,
            Tone::Strong => Some(self.tones.strong),
            Tone::Muted => Some(self.tones.muted),
            Tone::Faint => Some(self.tones.faint),
            Tone::Done => Some(self.tones.done),
            Tone::Failed => Some(self.tones.failed),
            Tone::Running => Some(self.tones.running),
            Tone::NeedsYou => Some(self.tones.needs_you),
            Tone::Caution => Some(self.tones.caution),
            Tone::Added => Some(self.tones.added),
            Tone::Removed => Some(self.tones.removed),
            Tone::Code(syntax) => Some(self.syntax_rgb(syntax)),
        }
    }

    /// Returns the 24-bit foreground color for `syntax`.
    #[must_use]
    pub const fn syntax_rgb(&self, syntax: Syntax) -> Rgb {
        match syntax {
            Syntax::Keyword => self.syntax.keyword,
            Syntax::Type => self.syntax.ty,
            Syntax::Function => self.syntax.function,
            Syntax::Text => self.syntax.text,
            Syntax::Number => self.syntax.number,
            Syntax::Comment => self.syntax.comment,
            Syntax::Attribute => self.syntax.attribute,
            Syntax::Macro => self.syntax.macro_name,
        }
    }

    /// Returns the 24-bit background color for `fill`, or `None` for [`Fill::Pill`].
    #[must_use]
    pub const fn fill_rgb(&self, fill: Fill) -> Option<Rgb> {
        match fill {
            Fill::Tint => Some(self.fills.tint),
            Fill::Selection => Some(self.fills.selection),
            Fill::Code => Some(self.fills.code),
            Fill::Added => Some(self.fills.added),
            Fill::Removed => Some(self.fills.removed),
            Fill::Pill => None,
        }
    }

    /// Resolves a span [`Style`] in `layer` for `tone`, preferring `own` fill over `line` fill.
    #[must_use]
    pub fn style(&self, layer: Layer, tone: Tone, own: Option<Fill>, line: Option<Fill>) -> Style {
        let (bold, dim, color) = ansi_style(tone);
        match layer {
            Layer::Ansi16 => Style {
                bold,
                dim,
                fg: color.map(Color::Ansi),
                bg: None,
            },
            Layer::Truecolor(_) => {
                let text = self.tone_rgb(tone);
                match (own, text) {
                    (Some(Fill::Pill), Some(bg_rgb)) => Style {
                        bold: true,
                        dim: false,
                        fg: Some(self.fills.pill_ink.into()),
                        bg: Some(bg_rgb.into()),
                    },
                    _ => Style {
                        bold,
                        dim: false,
                        fg: text.map(Color::from),
                        bg: own
                            .and_then(|fill| self.fill_rgb(fill))
                            .or_else(|| line.and_then(|fill| self.fill_rgb(fill)))
                            .map(Color::from),
                    },
                }
            }
        }
    }

    /// Returns the background [`Color`] used to erase the remainder of a line carrying `line` fill.
    #[must_use]
    pub fn erase(&self, layer: Layer, line: Option<Fill>) -> Option<Color> {
        match layer {
            Layer::Ansi16 => None,
            Layer::Truecolor(_) => line.and_then(|fill| self.fill_rgb(fill)).map(Color::from),
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

/// Resolves a span [`Style`] using the built-in theme for `layer`.
#[must_use]
pub fn style(layer: Layer, tone: Tone, own: Option<Fill>, line: Option<Fill>) -> Style {
    match layer {
        Layer::Ansi16 => Theme::dark().style(Layer::Ansi16, tone, own, line),
        Layer::Truecolor(ground) => Theme::for_ground(ground).style(layer, tone, own, line),
    }
}

/// Returns the background [`Color`] used to erase a line carrying `line` fill in the built-in theme.
#[must_use]
pub fn erase(layer: Layer, line: Option<Fill>) -> Option<Color> {
    match layer {
        Layer::Ansi16 => None,
        Layer::Truecolor(ground) => Theme::for_ground(ground).erase(layer, line),
    }
}

/// Returns the six named [`Page`] surface colors for `ground` as [`Color`] values.
#[must_use]
pub fn page(ground: Ground) -> [(&'static str, Color); 6] {
    Theme::for_ground(ground)
        .page
        .entries()
        .map(|(name, rgb)| (name, rgb.into()))
}

/// Maps `tone` to its ANSI-16 attributes: `(bold, dim, Option<Ansi>)`.
#[must_use]
pub const fn ansi_style(tone: Tone) -> (bool, bool, Option<Ansi>) {
    match tone {
        Tone::Plain => (false, false, None),
        Tone::Strong | Tone::Command => (true, false, None),
        Tone::Muted | Tone::Faint => (false, true, None),
        Tone::Done | Tone::Added => (false, false, Some(Ansi::Green)),
        Tone::Failed | Tone::Removed => (false, false, Some(Ansi::Red)),
        Tone::Running => (false, false, Some(Ansi::Cyan)),
        Tone::NeedsYou => (true, false, Some(Ansi::Magenta)),
        Tone::Caution => (false, false, Some(Ansi::Yellow)),
        Tone::Code(_) => (false, false, None),
    }
}
