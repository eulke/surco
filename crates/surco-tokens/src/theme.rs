//! Complete value-based [`Theme`] and OKLCH-verified built-in presets.
//!
//! All four built-in presets ([`Theme::dark`], [`Theme::light`],
//! [`Theme::high_contrast_dark`], and [`Theme::high_contrast_light`]) are
//! generated from OKLCH lightness/chroma/hue targets and verified against every
//! multi-surface contrast invariant in [`crate::wcag::assert_wcag_aa_floors`].

use crate::color::{Ground, Rgb, Rgba};
use crate::roles::{
    BorderPalette, ControlPalette, DataVizPalette, DiffPalette, InkPalette, SemanticTones,
    SurfacePalette, Syntax, SyntaxPalette, Tone, ToneTriplet,
};
use crate::scale::{MotionScale, Radius, ShadowScale, Spacing, TypeScale};

/// Complete surface-agnostic design system theme.
///
/// Every field is pure integer or byte data so `Theme` implements
/// `Copy + PartialEq + Eq + Hash` for cheap, deterministic host caching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Theme {
    /// Polarity (`Dark` or `Light`) for hosts and accessibility validation.
    pub ground: Ground,
    /// Whether this theme targets WCAG AAA high-contrast body floors (`>= 7.0:1`).
    pub high_contrast: bool,
    pub surfaces: SurfacePalette,
    pub ink: InkPalette,
    pub borders: BorderPalette,
    pub controls: ControlPalette,
    pub tones: SemanticTones,
    pub diff: DiffPalette,
    pub dataviz: DataVizPalette,
    pub syntax: SyntaxPalette,
    pub typography: TypeScale,
    pub spacing: Spacing,
    pub radius: Radius,
    pub shadows: ShadowScale,
    pub motion: MotionScale,
}

/// Share of ink in [`Theme::tone_soft`], in percent: enough for 3:1 against the
/// track, and little enough for 1.4:1 against the ink, in the five tones of color
/// of the four built-in themes. A neutral tone keeps less.
pub const TONE_SOFT_PERCENT: u16 = 70;

impl Theme {
    /// Default dark theme calibrated in OKLCH space.
    #[must_use]
    pub const fn dark() -> Self {
        DARK
    }

    /// Default light theme calibrated in OKLCH space.
    #[must_use]
    pub const fn light() -> Self {
        LIGHT
    }

    /// High-contrast dark theme targeting WCAG AAA body legibility (`>= 7.0:1`).
    #[must_use]
    pub const fn high_contrast_dark() -> Self {
        HIGH_CONTRAST_DARK
    }

    /// High-contrast light theme targeting WCAG AAA body legibility (`>= 7.0:1`).
    #[must_use]
    pub const fn high_contrast_light() -> Self {
        HIGH_CONTRAST_LIGHT
    }

    /// Returns the built-in theme matching `ground`.
    #[must_use]
    pub const fn for_ground(ground: Ground) -> Self {
        match ground {
            Ground::Dark => Self::dark(),
            Ground::Light => Self::light(),
        }
    }

    /// Returns the built-in high-contrast theme matching `ground`.
    #[must_use]
    pub const fn high_contrast_for_ground(ground: Ground) -> Self {
        match ground {
            Ground::Dark => Self::high_contrast_dark(),
            Ground::Light => Self::high_contrast_light(),
        }
    }

    /// Returns `true` when this theme renders on a dark polarity.
    #[must_use]
    pub const fn is_dark(&self) -> bool {
        matches!(self.ground, Ground::Dark)
    }

    /// Returns the foreground [`Rgb`] ink for a semantic [`Tone`].
    #[must_use]
    pub const fn tone_fg(&self, tone: Tone) -> Rgb {
        match tone {
            Tone::Default => self.ink.body,
            Tone::Strong => self.ink.primary,
            Tone::Muted => self.ink.muted,
            Tone::Accent => self.tones.accent.fg,
            Tone::Success => self.tones.success.fg,
            Tone::Warning => self.tones.warning.fg,
            Tone::Danger => self.tones.danger.fg,
            Tone::Info => self.tones.info.fg,
        }
    }

    /// Ground the unused length of a bar is drawn in.
    #[must_use]
    pub const fn track(&self) -> Rgb {
        self.borders.subtle
    }

    /// Returns the shade of `tone` for the softer part of a bar, beside the one in
    /// [`Theme::tone_fg`]: [`TONE_SOFT_PERCENT`] of the ink over the
    /// [`Theme::track`], mixed in sRGB.
    #[must_use]
    pub const fn tone_soft(&self, tone: Tone) -> Rgb {
        const fn mix(ink: u8, track: u8) -> u8 {
            let ink = ink as u16 * TONE_SOFT_PERCENT;
            let track = track as u16 * (100 - TONE_SOFT_PERCENT);
            ((ink + track + 50) / 100) as u8
        }
        let (ink, track) = (self.tone_fg(tone), self.track());
        Rgb(
            mix(ink.0, track.0),
            mix(ink.1, track.1),
            mix(ink.2, track.2),
        )
    }

    /// Returns the coordinated [`ToneTriplet`] for chromatic tones, or `None`
    /// for neutral ink tones (`Default`, `Strong`, `Muted`).
    #[must_use]
    pub const fn tone_triplet(&self, tone: Tone) -> Option<ToneTriplet> {
        match tone {
            Tone::Default | Tone::Strong | Tone::Muted => None,
            Tone::Accent => Some(self.tones.accent),
            Tone::Success => Some(self.tones.success),
            Tone::Warning => Some(self.tones.warning),
            Tone::Danger => Some(self.tones.danger),
            Tone::Info => Some(self.tones.info),
        }
    }

    /// Resolves the syntax highlight color for `role`.
    #[must_use]
    pub const fn syntax_rgb(&self, role: Syntax) -> Rgb {
        self.syntax.color(role)
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

const DARK: Theme = Theme {
    ground: Ground::Dark,
    high_contrast: false,
    surfaces: SurfacePalette {
        canvas: Rgb(7, 9, 13),
        base: Rgb(16, 19, 24),
        subtle: Rgb(11, 13, 18),
        raised: Rgb(24, 27, 33),
        overlay: Rgb(29, 32, 39),
        scrim: Rgba(0, 0, 0, 143),
    },
    ink: InkPalette {
        primary: Rgb(237, 240, 246),
        body: Rgb(211, 214, 221),
        muted: Rgb(148, 152, 161),
        disabled: Rgb(93, 96, 103),
        inverse: Rgb(250, 252, 255),
    },
    borders: BorderPalette {
        subtle: Rgb(34, 37, 44),
        default: Rgb(47, 51, 59),
        strong: Rgb(98, 104, 114),
        focus: Rgb(0, 192, 236),
    },
    controls: ControlPalette {
        highlight: Rgb(26, 30, 38),
        active: Rgb(34, 38, 48),
        selected: Rgb(20, 34, 61),
        selected_border: Rgb(81, 133, 233),
        disabled_bg: Rgb(13, 14, 18),
        primary_bg: Rgb(34, 95, 215),
        primary_highlight: Rgb(43, 104, 225),
        primary_active: Rgb(21, 79, 195),
        primary_ink: Rgb(250, 252, 255),
    },
    tones: SemanticTones {
        accent: ToneTriplet {
            solid: Rgb(34, 95, 215),
            fg: Rgb(139, 180, 255),
            bg: Rgb(15, 29, 56),
            border: Rgb(67, 113, 200),
        },
        success: ToneTriplet {
            solid: Rgb(0, 116, 57),
            fg: Rgb(97, 205, 132),
            bg: Rgb(7, 34, 16),
            border: Rgb(28, 125, 67),
        },
        warning: ToneTriplet {
            solid: Rgb(144, 92, 0),
            fg: Rgb(248, 174, 70),
            bg: Rgb(46, 26, 0),
            border: Rgb(171, 111, 0),
        },
        danger: ToneTriplet {
            solid: Rgb(186, 36, 45),
            fg: Rgb(255, 138, 132),
            bg: Rgb(54, 16, 15),
            border: Rgb(192, 72, 71),
        },
        info: ToneTriplet {
            solid: Rgb(0, 111, 151),
            fg: Rgb(68, 194, 251),
            bg: Rgb(0, 32, 47),
            border: Rgb(0, 122, 165),
        },
    },
    diff: DiffPalette {
        added_fg: Rgb(117, 215, 141),
        added_bg: Rgb(9, 32, 15),
        added_emphasis: Rgb(3, 49, 19),
        removed_fg: Rgb(255, 154, 151),
        removed_bg: Rgb(49, 15, 16),
        removed_emphasis: Rgb(74, 18, 21),
    },
    dataviz: DataVizPalette {
        series: [
            Rgb(92, 148, 255),
            Rgb(0, 191, 165),
            Rgb(229, 163, 35),
            Rgb(242, 105, 102),
            Rgb(185, 133, 241),
            Rgb(100, 192, 106),
            Rgb(2, 188, 237),
            Rgb(233, 112, 185),
        ],
    },
    syntax: SyntaxPalette {
        keyword: Rgb(193, 148, 255),
        ty: Rgb(0, 206, 215),
        function: Rgb(110, 182, 255),
        string: Rgb(130, 207, 122),
        number: Rgb(251, 168, 64),
        comment: Rgb(139, 145, 157),
        attribute: Rgb(239, 140, 207),
        macro_name: Rgb(255, 145, 124),
    },
    typography: TypeScale::DEFAULT,
    spacing: Spacing::DEFAULT,
    radius: Radius::DEFAULT,
    shadows: ShadowScale::DARK,
    motion: MotionScale::DEFAULT,
};

const LIGHT: Theme = Theme {
    ground: Ground::Light,
    high_contrast: false,
    surfaces: SurfacePalette {
        canvas: Rgb(248, 250, 253),
        base: Rgb(255, 255, 255),
        subtle: Rgb(238, 240, 244),
        raised: Rgb(255, 255, 255),
        overlay: Rgb(255, 255, 255),
        scrim: Rgba(15, 17, 23, 92),
    },
    ink: InkPalette {
        primary: Rgb(19, 22, 29),
        body: Rgb(42, 46, 53),
        muted: Rgb(94, 98, 107),
        disabled: Rgb(140, 143, 151),
        inverse: Rgb(253, 253, 255),
    },
    borders: BorderPalette {
        subtle: Rgb(224, 227, 232),
        default: Rgb(200, 204, 211),
        strong: Rgb(126, 132, 140),
        focus: Rgb(0, 127, 161),
    },
    controls: ControlPalette {
        highlight: Rgb(239, 242, 247),
        active: Rgb(227, 232, 240),
        selected: Rgb(216, 229, 253),
        selected_border: Rgb(52, 107, 214),
        disabled_bg: Rgb(241, 242, 245),
        primary_bg: Rgb(23, 83, 203),
        primary_highlight: Rgb(8, 70, 189),
        primary_active: Rgb(1, 60, 170),
        primary_ink: Rgb(253, 253, 255),
    },
    tones: SemanticTones {
        accent: ToneTriplet {
            solid: Rgb(23, 83, 203),
            fg: Rgb(17, 76, 191),
            bg: Rgb(227, 237, 255),
            border: Rgb(125, 164, 237),
        },
        success: ToneTriplet {
            solid: Rgb(0, 108, 53),
            fg: Rgb(0, 98, 47),
            bg: Rgb(225, 244, 229),
            border: Rgb(108, 180, 129),
        },
        warning: ToneTriplet {
            solid: Rgb(143, 85, 0),
            fg: Rgb(124, 73, 0),
            bg: Rgb(255, 237, 219),
            border: Rgb(220, 155, 87),
        },
        danger: ToneTriplet {
            solid: Rgb(181, 29, 41),
            fg: Rgb(169, 19, 34),
            bg: Rgb(255, 232, 230),
            border: Rgb(236, 135, 129),
        },
        info: ToneTriplet {
            solid: Rgb(0, 104, 141),
            fg: Rgb(0, 95, 129),
            bg: Rgb(222, 242, 253),
            border: Rgb(86, 174, 217),
        },
    },
    diff: DiffPalette {
        added_fg: Rgb(0, 87, 37),
        added_bg: Rgb(227, 246, 230),
        added_emphasis: Rgb(194, 234, 201),
        removed_fg: Rgb(156, 4, 33),
        removed_bg: Rgb(255, 235, 233),
        removed_emphasis: Rgb(255, 209, 207),
    },
    dataviz: DataVizPalette {
        series: [
            Rgb(38, 94, 203),
            Rgb(0, 116, 101),
            Rgb(159, 103, 0),
            Rgb(186, 42, 49),
            Rgb(125, 68, 178),
            Rgb(16, 120, 35),
            Rgb(0, 119, 154),
            Rgb(168, 52, 127),
        ],
    },
    syntax: SyntaxPalette {
        keyword: Rgb(106, 45, 168),
        ty: Rgb(0, 99, 106),
        function: Rgb(0, 87, 167),
        string: Rgb(6, 105, 27),
        number: Rgb(138, 73, 0),
        comment: Rgb(96, 101, 111),
        attribute: Rgb(146, 37, 115),
        macro_name: Rgb(169, 28, 32),
    },
    typography: TypeScale::DEFAULT,
    spacing: Spacing::DEFAULT,
    radius: Radius::DEFAULT,
    shadows: ShadowScale::LIGHT,
    motion: MotionScale::DEFAULT,
};

const HIGH_CONTRAST_DARK: Theme = Theme {
    ground: Ground::Dark,
    high_contrast: true,
    surfaces: SurfacePalette {
        canvas: Rgb(1, 2, 2),
        base: Rgb(7, 8, 11),
        subtle: Rgb(4, 4, 6),
        raised: Rgb(15, 16, 20),
        overlay: Rgb(20, 22, 26),
        scrim: Rgba(0, 0, 0, 184),
    },
    ink: InkPalette {
        primary: Rgb(255, 255, 255),
        body: Rgb(233, 235, 239),
        muted: Rgb(184, 186, 192),
        disabled: Rgb(114, 116, 121),
        inverse: Rgb(1, 2, 2),
    },
    borders: BorderPalette {
        subtle: Rgb(58, 61, 67),
        default: Rgb(101, 105, 112),
        strong: Rgb(173, 177, 186),
        focus: Rgb(0, 227, 254),
    },
    controls: ControlPalette {
        highlight: Rgb(22, 25, 33),
        active: Rgb(31, 36, 46),
        selected: Rgb(10, 29, 66),
        selected_border: Rgb(154, 190, 255),
        disabled_bg: Rgb(5, 6, 8),
        primary_bg: Rgb(124, 170, 255),
        primary_highlight: Rgb(149, 187, 255),
        primary_active: Rgb(92, 148, 255),
        primary_ink: Rgb(1, 2, 2),
    },
    tones: SemanticTones {
        accent: ToneTriplet {
            solid: Rgb(124, 170, 255),
            fg: Rgb(182, 208, 255),
            bg: Rgb(8, 24, 55),
            border: Rgb(134, 177, 255),
        },
        success: ToneTriplet {
            solid: Rgb(79, 198, 120),
            fg: Rgb(131, 234, 161),
            bg: Rgb(0, 30, 10),
            border: Rgb(89, 196, 124),
        },
        warning: ToneTriplet {
            solid: Rgb(244, 170, 44),
            fg: Rgb(255, 204, 133),
            bg: Rgb(37, 22, 0),
            border: Rgb(240, 172, 61),
        },
        danger: ToneTriplet {
            solid: Rgb(255, 120, 115),
            fg: Rgb(255, 183, 177),
            bg: Rgb(50, 6, 7),
            border: Rgb(255, 132, 126),
        },
        info: ToneTriplet {
            solid: Rgb(35, 187, 248),
            fg: Rgb(152, 219, 255),
            bg: Rgb(0, 27, 40),
            border: Rgb(50, 188, 247),
        },
    },
    diff: DiffPalette {
        added_fg: Rgb(139, 236, 161),
        added_bg: Rgb(0, 26, 6),
        added_emphasis: Rgb(0, 44, 15),
        removed_fg: Rgb(255, 185, 182),
        removed_bg: Rgb(42, 6, 8),
        removed_emphasis: Rgb(70, 9, 15),
    },
    dataviz: DataVizPalette {
        series: [
            Rgb(144, 183, 255),
            Rgb(55, 225, 196),
            Rgb(255, 194, 91),
            Rgb(255, 144, 137),
            Rgb(209, 168, 255),
            Rgb(129, 221, 133),
            Rgb(107, 215, 255),
            Rgb(255, 150, 211),
        ],
    },
    syntax: SyntaxPalette {
        keyword: Rgb(213, 186, 255),
        ty: Rgb(58, 233, 242),
        function: Rgb(162, 207, 255),
        string: Rgb(154, 232, 146),
        number: Rgb(255, 201, 142),
        comment: Rgb(172, 177, 187),
        attribute: Rgb(255, 174, 228),
        macro_name: Rgb(255, 186, 172),
    },
    typography: TypeScale::DEFAULT,
    spacing: Spacing::DEFAULT,
    radius: Radius::DEFAULT,
    shadows: ShadowScale::DARK,
    motion: MotionScale::DEFAULT,
};

const HIGH_CONTRAST_LIGHT: Theme = Theme {
    ground: Ground::Light,
    high_contrast: true,
    surfaces: SurfacePalette {
        canvas: Rgb(252, 252, 254),
        base: Rgb(255, 255, 255),
        subtle: Rgb(235, 237, 240),
        raised: Rgb(255, 255, 255),
        overlay: Rgb(255, 255, 255),
        scrim: Rgba(15, 17, 23, 138),
    },
    ink: InkPalette {
        primary: Rgb(1, 2, 2),
        body: Rgb(12, 13, 17),
        muted: Rgb(59, 62, 69),
        disabled: Rgb(114, 116, 123),
        inverse: Rgb(255, 255, 255),
    },
    borders: BorderPalette {
        subtle: Rgb(174, 177, 182),
        default: Rgb(112, 117, 124),
        strong: Rgb(57, 61, 69),
        focus: Rgb(0, 95, 121),
    },
    controls: ControlPalette {
        highlight: Rgb(231, 235, 242),
        active: Rgb(216, 222, 232),
        selected: Rgb(202, 221, 255),
        selected_border: Rgb(0, 53, 157),
        disabled_bg: Rgb(238, 240, 243),
        primary_bg: Rgb(0, 50, 149),
        primary_highlight: Rgb(0, 40, 124),
        primary_active: Rgb(0, 32, 103),
        primary_ink: Rgb(255, 255, 255),
    },
    tones: SemanticTones {
        accent: ToneTriplet {
            solid: Rgb(0, 50, 149),
            fg: Rgb(0, 46, 138),
            bg: Rgb(222, 234, 255),
            border: Rgb(32, 85, 190),
        },
        success: ToneTriplet {
            solid: Rgb(0, 75, 34),
            fg: Rgb(0, 67, 30),
            bg: Rgb(222, 243, 227),
            border: Rgb(0, 110, 53),
        },
        warning: ToneTriplet {
            solid: Rgb(100, 58, 0),
            fg: Rgb(87, 50, 0),
            bg: Rgb(255, 235, 215),
            border: Rgb(145, 86, 0),
        },
        danger: ToneTriplet {
            solid: Rgb(131, 0, 20),
            fg: Rgb(120, 0, 17),
            bg: Rgb(255, 230, 228),
            border: Rgb(177, 38, 45),
        },
        info: ToneTriplet {
            solid: Rgb(0, 70, 97),
            fg: Rgb(0, 63, 87),
            bg: Rgb(217, 241, 255),
            border: Rgb(0, 104, 141),
        },
    },
    diff: DiffPalette {
        added_fg: Rgb(0, 60, 23),
        added_bg: Rgb(223, 246, 226),
        added_emphasis: Rgb(185, 231, 193),
        removed_fg: Rgb(110, 0, 20),
        removed_bg: Rgb(255, 232, 231),
        removed_emphasis: Rgb(255, 202, 199),
    },
    dataviz: DataVizPalette {
        series: [
            Rgb(3, 59, 166),
            Rgb(0, 81, 70),
            Rgb(110, 70, 0),
            Rgb(143, 0, 23),
            Rgb(94, 33, 143),
            Rgb(0, 85, 18),
            Rgb(0, 82, 108),
            Rgb(131, 6, 95),
        ],
    },
    syntax: SyntaxPalette {
        keyword: Rgb(76, 0, 130),
        ty: Rgb(0, 67, 73),
        function: Rgb(0, 58, 114),
        string: Rgb(0, 72, 14),
        number: Rgb(97, 49, 0),
        comment: Rgb(62, 66, 75),
        attribute: Rgb(109, 0, 83),
        macro_name: Rgb(124, 0, 12),
    },
    typography: TypeScale::DEFAULT,
    spacing: Spacing::DEFAULT,
    radius: Radius::DEFAULT,
    shadows: ShadowScale::LIGHT,
    motion: MotionScale::DEFAULT,
};
