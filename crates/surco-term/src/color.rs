//! Terminal color capabilities, semantic cell styling, and perceptual
//! OKLCH/Oklab quantization into ANSI-16, ANSI-256, and 24-bit truecolor.
//!
//! This module emits zero escape sequences; it computes pure color indices and
//! resolved style values consumed by `surco-tty` and terminal host renderers.

use std::sync::LazyLock;

use surco_tokens::{Oklch, Rgb, Rgba, Syntax, Theme, Tone};

/// Terminal color capability level.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ColorDepth {
    /// Monochrome plain output (no foreground or background colors).
    Plain,
    /// Standard 16-color ANSI palette (omits most subtle background washes).
    Ansi16,
    /// Standard xterm 256-color palette (216-color cube + 24 grayscale steps).
    Ansi256,
    /// Full 24-bit RGB truecolor.
    #[default]
    Truecolor,
}

/// Standard 16 ANSI color slots with numeric SGR foreground/background codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ansi16 {
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    White,
    BrightBlack,
    BrightRed,
    BrightGreen,
    BrightYellow,
    BrightBlue,
    BrightMagenta,
    BrightCyan,
    BrightWhite,
}

impl Ansi16 {
    /// All 16 standard ANSI slots in palette index order (`0..16`).
    pub const ALL: [Self; 16] = [
        Self::Black,
        Self::Red,
        Self::Green,
        Self::Yellow,
        Self::Blue,
        Self::Magenta,
        Self::Cyan,
        Self::White,
        Self::BrightBlack,
        Self::BrightRed,
        Self::BrightGreen,
        Self::BrightYellow,
        Self::BrightBlue,
        Self::BrightMagenta,
        Self::BrightCyan,
        Self::BrightWhite,
    ];

    /// Numeric SGR foreground code (`30..=37` or `90..=97`).
    #[must_use]
    pub const fn sgr_fg_code(self) -> u8 {
        match self {
            Self::Black => 30,
            Self::Red => 31,
            Self::Green => 32,
            Self::Yellow => 33,
            Self::Blue => 34,
            Self::Magenta => 35,
            Self::Cyan => 36,
            Self::White => 37,
            Self::BrightBlack => 90,
            Self::BrightRed => 91,
            Self::BrightGreen => 92,
            Self::BrightYellow => 93,
            Self::BrightBlue => 94,
            Self::BrightMagenta => 95,
            Self::BrightCyan => 96,
            Self::BrightWhite => 97,
        }
    }

    /// Numeric SGR background code (`40..=47` or `100..=107`).
    #[must_use]
    pub const fn sgr_bg_code(self) -> u8 {
        self.sgr_fg_code() + 10
    }

    /// Representative sRGB color for perceptual ANSI-16 matching.
    #[must_use]
    pub const fn reference_rgb(self) -> Rgb {
        match self {
            Self::Black => Rgb(0, 0, 0),
            Self::Red => Rgb(205, 49, 49),
            Self::Green => Rgb(13, 188, 121),
            Self::Yellow => Rgb(205, 173, 0),
            Self::Blue => Rgb(36, 114, 200),
            Self::Magenta => Rgb(188, 63, 188),
            Self::Cyan => Rgb(17, 168, 205),
            Self::White => Rgb(229, 229, 229),
            Self::BrightBlack => Rgb(102, 102, 102),
            Self::BrightRed => Rgb(241, 76, 76),
            Self::BrightGreen => Rgb(35, 209, 139),
            Self::BrightYellow => Rgb(245, 245, 67),
            Self::BrightBlue => Rgb(59, 142, 234),
            Self::BrightMagenta => Rgb(214, 112, 214),
            Self::BrightCyan => Rgb(41, 184, 219),
            Self::BrightWhite => Rgb(255, 255, 255),
        }
    }
}

/// Quantized terminal color value emitted for a [`ColorDepth`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TermColor {
    /// Inherit the terminal's default foreground or background.
    #[default]
    Default,
    /// One of the 16 standard ANSI palette slots.
    Ansi16(Ansi16),
    /// One of the fixed xterm 256-color indices (`16..=255`).
    Ansi256(u8),
    /// Exact 24-bit RGB triple.
    Rgb(u8, u8, u8),
}

/// Semantic background fill role carried on a terminal [`crate::Cell`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CellBg {
    SurfaceCanvas,
    SurfaceBase,
    SurfaceSubtle,
    SurfaceRaised,
    SurfaceOverlay,
    Scrim,
    ControlHighlight,
    ControlSelected,
    ToneBg(Tone),
    ToneSolid(Tone),
    /// Ink of the tone as a ground, for the full part of a bar.
    ToneFg(Tone),
    /// [`Theme::tone_soft`] as a ground, for the lighter part of a bar.
    ToneSoft(Tone),
    /// [`Theme::track`], for the unused length of a bar.
    Track,
    DiffAdded,
    DiffRemoved,
    DiffAddedEmphasis,
    DiffRemovedEmphasis,
    Focused,
}

/// Semantic style attached to each [`crate::Cell`] independent of [`ColorDepth`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct CellStyle {
    pub tone: Option<Tone>,
    /// Draws `tone` in [`Theme::tone_soft`]. Under 24-bit color the two shades can
    /// round to one, and with 16 colors they always do: tell them apart there with
    /// the character.
    pub soft: bool,
    pub syntax: Option<Syntax>,
    pub bg: Option<CellBg>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub reverse: bool,
    pub inverse_ink: bool,
    pub focus_border: bool,
}

impl CellStyle {
    /// Default unstyled cell.
    #[must_use]
    pub const fn plain() -> Self {
        Self {
            tone: None,
            soft: false,
            syntax: None,
            bg: None,
            bold: false,
            dim: false,
            italic: false,
            underline: false,
            strikethrough: false,
            reverse: false,
            inverse_ink: false,
            focus_border: false,
        }
    }

    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }

    #[must_use]
    pub const fn soft(mut self) -> Self {
        self.soft = true;
        self
    }

    #[must_use]
    pub const fn syntax(mut self, syntax: Syntax) -> Self {
        self.syntax = Some(syntax);
        self
    }

    #[must_use]
    pub const fn bg(mut self, bg: CellBg) -> Self {
        self.bg = Some(bg);
        self
    }

    #[must_use]
    pub const fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    #[must_use]
    pub const fn dim(mut self) -> Self {
        self.dim = true;
        self
    }

    #[must_use]
    pub const fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    #[must_use]
    pub const fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    #[must_use]
    pub const fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }

    #[must_use]
    pub const fn reverse(mut self) -> Self {
        self.reverse = true;
        self
    }

    #[must_use]
    pub const fn inverse_ink(mut self) -> Self {
        self.inverse_ink = true;
        self
    }

    #[must_use]
    pub const fn focus_border(mut self) -> Self {
        self.focus_border = true;
        self
    }
}

/// Concrete quantized foreground, background, and text attributes for terminal painting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ResolvedTermStyle {
    pub fg: TermColor,
    pub bg: TermColor,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub reverse: bool,
}

type Oklab = (f32, f32, f32);

/// Perceptual Oklab `(L, a, b)` coordinates converted from an sRGB [`Rgb`] via [`Oklch`].
fn rgb_to_oklab(rgb: Rgb) -> Oklab {
    let oklch = Oklch::from_srgb(rgb);
    let h_rad = oklch.h.to_radians();
    (oklch.l, oklch.c * h_rad.cos(), oklch.c * h_rad.sin())
}

fn oklab_dist_sq(x: Oklab, y: Oklab) -> f32 {
    let dl = x.0 - y.0;
    let da = x.1 - y.1;
    let db = x.2 - y.2;
    dl * dl + da * da + db * db
}

/// Returns the fixed standard sRGB color for an xterm 256-color index `16..=255`.
#[must_use]
pub const fn ansi256_rgb(index: u8) -> Rgb {
    if index < 16 {
        return Ansi16::ALL[index as usize].reference_rgb();
    }
    if index < 232 {
        const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
        let cube = index - 16;
        let r = LEVELS[(cube / 36) as usize];
        let g = LEVELS[((cube % 36) / 6) as usize];
        let b = LEVELS[(cube % 6) as usize];
        Rgb(r, g, b)
    } else {
        let gray = 8 + (index - 232) * 10;
        Rgb(gray, gray, gray)
    }
}

static ANSI16_TABLE: LazyLock<[(Ansi16, Oklch, Oklab); 16]> = LazyLock::new(|| {
    let mut out = [(
        Ansi16::Black,
        Oklch {
            l: 0.0,
            c: 0.0,
            h: 0.0,
        },
        (0.0, 0.0, 0.0),
    ); 16];
    let mut i = 0;
    while i < 16 {
        let slot = Ansi16::ALL[i];
        let rgb = slot.reference_rgb();
        out[i] = (slot, Oklch::from_srgb(rgb), rgb_to_oklab(rgb));
        i += 1;
    }
    out
});

static ANSI256_LAB: LazyLock<[(u8, Oklab); 240]> = LazyLock::new(|| {
    let mut out = [(16u8, (0.0, 0.0, 0.0)); 240];
    let mut i = 0usize;
    while i < 240 {
        let idx = (16 + i) as u8;
        out[i] = (idx, rgb_to_oklab(ansi256_rgb(idx)));
        i += 1;
    }
    out
});

/// Finds the perceptually closest [`Ansi16`] slot to `rgb` in Oklab space.
///
/// Preserves chromatic identity for saturated colors (chroma `>= 0.035`) so
/// dark semantic tones on light grounds never collapse onto achromatic grays,
/// while mapping neutral colors onto the 4 achromatic ANSI-16 slots by lightness.
#[must_use]
pub fn nearest_ansi16(rgb: Rgb) -> Ansi16 {
    let oklch = Oklch::from_srgb(rgb);
    let target = rgb_to_oklab(rgb);
    let is_chromatic = oklch.c >= 0.035;

    let mut best = if is_chromatic {
        Ansi16::Blue
    } else {
        Ansi16::White
    };
    let mut best_dist = f32::INFINITY;

    for &(slot, slot_oklch, lab) in ANSI16_TABLE.iter() {
        let slot_is_neutral = matches!(
            slot,
            Ansi16::Black | Ansi16::BrightBlack | Ansi16::White | Ansi16::BrightWhite
        );
        if is_chromatic && slot_is_neutral {
            continue;
        }
        if !is_chromatic && !slot_is_neutral {
            continue;
        }
        let d = if is_chromatic {
            // Prioritize OKLCH hue accuracy ahead of lightness so terminal themes
            // preserve semantic hue families on both light and dark grounds while
            // lightness distinguishes base vs Bright* slots within each hue.
            let raw_dh = (oklch.h - slot_oklch.h).abs();
            let hue_norm = raw_dh.min(360.0 - raw_dh) / 180.0;
            let dl = oklch.l - slot_oklch.l;
            hue_norm * hue_norm + 0.08 * dl * dl
        } else {
            oklab_dist_sq(target, lab)
        };
        if d < best_dist {
            best_dist = d;
            best = slot;
        }
    }
    best
}

/// Finds the perceptually closest xterm 256-color index (`16..=255`) to `rgb` in Oklab space.
#[must_use]
pub fn nearest_ansi256(rgb: Rgb) -> u8 {
    let target = rgb_to_oklab(rgb);
    let mut best = 16u8;
    let mut best_dist = f32::INFINITY;
    for &(idx, lab) in ANSI256_LAB.iter() {
        let d = oklab_dist_sq(target, lab);
        if d < best_dist {
            best_dist = d;
            best = idx;
        }
    }
    best
}

/// Quantizes `rgb` into a [`TermColor`] appropriate for `depth`.
#[must_use]
pub fn quantize(rgb: Rgb, depth: ColorDepth) -> TermColor {
    match depth {
        ColorDepth::Plain => TermColor::Default,
        ColorDepth::Ansi16 => TermColor::Ansi16(nearest_ansi16(rgb)),
        ColorDepth::Ansi256 => TermColor::Ansi256(nearest_ansi256(rgb)),
        ColorDepth::Truecolor => TermColor::Rgb(rgb.0, rgb.1, rgb.2),
    }
}

/// Quantized terminal surface palette mapped from [`surco_tokens::SurfacePalette`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermSurfacePalette {
    pub canvas: TermColor,
    pub base: TermColor,
    pub subtle: TermColor,
    pub raised: TermColor,
    pub overlay: TermColor,
}

/// Quantized terminal ink palette mapped from [`surco_tokens::InkPalette`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermInkPalette {
    pub primary: TermColor,
    pub body: TermColor,
    pub muted: TermColor,
    pub disabled: TermColor,
    pub inverse: TermColor,
}

/// Quantized terminal border palette mapped from [`surco_tokens::BorderPalette`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermBorderPalette {
    pub subtle: TermColor,
    pub default: TermColor,
    pub strong: TermColor,
    pub focus: TermColor,
}

/// Quantized terminal interactive control palette mapped from [`surco_tokens::ControlPalette`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermControlPalette {
    pub highlight: TermColor,
    pub active: TermColor,
    pub selected: TermColor,
    pub selected_border: TermColor,
    pub primary_bg: TermColor,
    pub primary_ink: TermColor,
}

/// Quantized four-slot semantic tone triplet for terminal hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermToneTriplet {
    pub solid: TermColor,
    pub fg: TermColor,
    pub bg: TermColor,
    pub border: TermColor,
}

/// Quantized chromatic tone triplets mapped from [`surco_tokens::SemanticTones`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermSemanticTones {
    pub accent: TermToneTriplet,
    pub info: TermToneTriplet,
    pub success: TermToneTriplet,
    pub warning: TermToneTriplet,
    pub danger: TermToneTriplet,
}

/// Quantized code diff palette mapped from [`surco_tokens::DiffPalette`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermDiffPalette {
    pub added_fg: TermColor,
    pub added_bg: TermColor,
    pub added_emphasis: TermColor,
    pub removed_fg: TermColor,
    pub removed_bg: TermColor,
    pub removed_emphasis: TermColor,
}

/// Quantized syntax highlighting palette mapped from [`surco_tokens::SyntaxPalette`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermSyntaxPalette {
    pub keyword: TermColor,
    pub ty: TermColor,
    pub function: TermColor,
    pub string: TermColor,
    pub number: TermColor,
    pub comment: TermColor,
    pub attribute: TermColor,
    pub macro_name: TermColor,
}

/// Complete quantized terminal palette derived from a [`Theme`] and [`ColorDepth`].
///
/// Native terminal consumers map `TermColor` 1:1 into their terminal style types
/// without duplicating perceptual OKLCH quantization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermPalette {
    pub depth: ColorDepth,
    pub surfaces: TermSurfacePalette,
    pub ink: TermInkPalette,
    pub borders: TermBorderPalette,
    pub controls: TermControlPalette,
    pub tones: TermSemanticTones,
    pub diff: TermDiffPalette,
    pub syntax: TermSyntaxPalette,
    pub dataviz: [TermColor; 8],
}

impl TermPalette {
    /// Quantizes every semantic slot of `theme` once for `depth`.
    #[must_use]
    pub fn from_theme(theme: &Theme, depth: ColorDepth) -> Self {
        let q = |rgb: Rgb| quantize(rgb, depth);
        let qt = |t: surco_tokens::ToneTriplet| TermToneTriplet {
            solid: q(t.solid),
            fg: q(t.fg),
            bg: q(t.bg),
            border: q(t.border),
        };
        let s = theme.dataviz.series;
        Self {
            depth,
            surfaces: TermSurfacePalette {
                canvas: q(theme.surfaces.canvas),
                base: q(theme.surfaces.base),
                subtle: q(theme.surfaces.subtle),
                raised: q(theme.surfaces.raised),
                overlay: q(theme.surfaces.overlay),
            },
            ink: TermInkPalette {
                primary: q(theme.ink.primary),
                body: q(theme.ink.body),
                muted: q(theme.ink.muted),
                disabled: q(theme.ink.disabled),
                inverse: q(theme.ink.inverse),
            },
            borders: TermBorderPalette {
                subtle: q(theme.borders.subtle),
                default: q(theme.borders.default),
                strong: q(theme.borders.strong),
                focus: q(theme.borders.focus),
            },
            controls: TermControlPalette {
                highlight: q(theme.controls.highlight),
                active: q(theme.controls.active),
                selected: q(theme.controls.selected),
                selected_border: q(theme.controls.selected_border),
                primary_bg: q(theme.controls.primary_bg),
                primary_ink: q(theme.controls.primary_ink),
            },
            tones: TermSemanticTones {
                accent: qt(theme.tones.accent),
                info: qt(theme.tones.info),
                success: qt(theme.tones.success),
                warning: qt(theme.tones.warning),
                danger: qt(theme.tones.danger),
            },
            diff: TermDiffPalette {
                added_fg: q(theme.diff.added_fg),
                added_bg: q(theme.diff.added_bg),
                added_emphasis: q(theme.diff.added_emphasis),
                removed_fg: q(theme.diff.removed_fg),
                removed_bg: q(theme.diff.removed_bg),
                removed_emphasis: q(theme.diff.removed_emphasis),
            },
            syntax: TermSyntaxPalette {
                keyword: q(theme.syntax.keyword),
                ty: q(theme.syntax.ty),
                function: q(theme.syntax.function),
                string: q(theme.syntax.string),
                number: q(theme.syntax.number),
                comment: q(theme.syntax.comment),
                attribute: q(theme.syntax.attribute),
                macro_name: q(theme.syntax.macro_name),
            },
            dataviz: [
                q(s[0]),
                q(s[1]),
                q(s[2]),
                q(s[3]),
                q(s[4]),
                q(s[5]),
                q(s[6]),
                q(s[7]),
            ],
        }
    }
}

/// Alpha-blends a translucent [`Rgba`] over opaque `backdrop` in sRGB space.
#[must_use]
pub fn blend_over(fg: Rgba, backdrop: Rgb) -> Rgb {
    let a = u16::from(fg.3);
    let inv = 255u16 - a;
    let mix = |f: u8, b: u8| -> u8 { ((u16::from(f) * a + u16::from(b) * inv + 127) / 255) as u8 };
    Rgb(
        mix(fg.0, backdrop.0),
        mix(fg.1, backdrop.1),
        mix(fg.2, backdrop.2),
    )
}

/// Resolves a semantic [`CellStyle`] against `theme` and `depth` into concrete [`ResolvedTermStyle`].
#[must_use]
pub fn resolve_cell_style(style: CellStyle, theme: &Theme, depth: ColorDepth) -> ResolvedTermStyle {
    if matches!(depth, ColorDepth::Plain) {
        return ResolvedTermStyle {
            fg: TermColor::Default,
            bg: TermColor::Default,
            bold: false,
            dim: false,
            italic: false,
            underline: false,
            strikethrough: false,
            reverse: false,
        };
    }

    let fg_rgb = if style.inverse_ink {
        Some(theme.ink.inverse)
    } else if style.focus_border {
        Some(theme.borders.focus)
    } else if let Some(syntax) = style.syntax {
        Some(theme.syntax_rgb(syntax))
    } else {
        style.tone.map(|t| match depth {
            ColorDepth::Ansi256 | ColorDepth::Truecolor if style.soft => theme.tone_soft(t),
            ColorDepth::Plain
            | ColorDepth::Ansi16
            | ColorDepth::Ansi256
            | ColorDepth::Truecolor => theme.tone_fg(t),
        })
    };

    let bg_rgb = style.bg.map(|bg| match bg {
        CellBg::SurfaceCanvas => theme.surfaces.canvas,
        CellBg::SurfaceBase => theme.surfaces.base,
        CellBg::SurfaceSubtle => theme.surfaces.subtle,
        CellBg::SurfaceRaised => theme.surfaces.raised,
        CellBg::SurfaceOverlay => theme.surfaces.overlay,
        CellBg::Scrim => blend_over(theme.surfaces.scrim, theme.surfaces.canvas),
        CellBg::ControlHighlight => theme.controls.highlight,
        CellBg::ControlSelected => theme.controls.selected,
        CellBg::ToneBg(t) => theme
            .tone_triplet(t)
            .map_or(theme.surfaces.subtle, |tr| tr.bg),
        CellBg::ToneSolid(t) => theme
            .tone_triplet(t)
            .map_or(theme.controls.primary_bg, |tr| tr.solid),
        CellBg::ToneFg(t) => theme.tone_fg(t),
        CellBg::ToneSoft(t) => theme.tone_soft(t),
        CellBg::Track => theme.track(),
        CellBg::DiffAdded => theme.diff.added_bg,
        CellBg::DiffRemoved => theme.diff.removed_bg,
        CellBg::DiffAddedEmphasis => theme.diff.added_emphasis,
        CellBg::DiffRemovedEmphasis => theme.diff.removed_emphasis,
        CellBg::Focused => theme.borders.focus,
    });

    let mut dim = style.dim;
    let mut reverse = style.reverse;

    let (fg, bg) = match depth {
        ColorDepth::Plain => (TermColor::Default, TermColor::Default),
        ColorDepth::Ansi16 => {
            // In ANSI-16, omit subtle surface background fills to respect the user's
            // terminal background while preserving selection/solid emphasis cleanly.
            let fg_term = match style.tone {
                Some(Tone::Muted)
                    if style.syntax.is_none() && !style.inverse_ink && !style.focus_border =>
                {
                    dim = true;
                    TermColor::Default
                }
                _ => fg_rgb.map_or(TermColor::Default, |rgb| quantize(rgb, depth)),
            };
            let bg_term = match style.bg {
                Some(CellBg::ControlSelected) => {
                    reverse = true;
                    TermColor::Default
                }
                Some(CellBg::ToneSolid(t)) => {
                    let solid = theme
                        .tone_triplet(t)
                        .map_or(theme.controls.primary_bg, |tr| tr.solid);
                    quantize(solid, depth)
                }
                _ => TermColor::Default,
            };
            (fg_term, bg_term)
        }
        ColorDepth::Ansi256 | ColorDepth::Truecolor => (
            fg_rgb.map_or(TermColor::Default, |rgb| quantize(rgb, depth)),
            bg_rgb.map_or(TermColor::Default, |rgb| quantize(rgb, depth)),
        ),
    };

    ResolvedTermStyle {
        fg,
        bg,
        bold: style.bold,
        dim,
        italic: style.italic,
        underline: style.underline,
        strikethrough: style.strikethrough,
        reverse,
    }
}
