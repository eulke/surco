//! Perceptual OKLCH color math, alpha-bearing [`Rgba`], and gamut mapping.
//!
//! All conversions follow the standard Oklab / OKLCH transformation matrices
//! with zero external dependencies and never panic on out-of-range or non-finite
//! inputs.

use core::fmt;

/// A color in 24-bit sRGB: red, green, and blue channels from `0` to `255`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Constructs an [`Rgb`] value from red, green, and blue channels.
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self(red, green, blue)
    }

    /// Formats the color as lowercase `#rrggbb` ASCII bytes on the stack.
    #[must_use]
    pub const fn to_hex_bytes(self) -> [u8; 7] {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        [
            b'#',
            HEX[(self.0 >> 4) as usize],
            HEX[(self.0 & 0x0f) as usize],
            HEX[(self.1 >> 4) as usize],
            HEX[(self.1 & 0x0f) as usize],
            HEX[(self.2 >> 4) as usize],
            HEX[(self.2 & 0x0f) as usize],
        ]
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

impl From<(u8, u8, u8)> for Rgb {
    fn from((red, green, blue): (u8, u8, u8)) -> Self {
        Self(red, green, blue)
    }
}

impl From<Rgb> for (u8, u8, u8) {
    fn from(Rgb(red, green, blue): Rgb) -> Self {
        (red, green, blue)
    }
}

/// Whether a theme draws on a dark or a light polarity ground.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Ground {
    /// Dark polarity ground (default when a surface does not specify one).
    #[default]
    Dark,
    /// Light polarity ground.
    Light,
}

/// A 32-bit sRGB color with an 8-bit alpha channel (`0` = transparent, `255` = opaque).
///
/// Used for translucent scrims, soft washes, and elevation shadow layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    /// Constructs an [`Rgba`] value from red, green, blue, and alpha channels.
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self(red, green, blue, alpha)
    }

    /// Combines an opaque [`Rgb`] triple with an 8-bit alpha channel.
    #[must_use]
    pub const fn from_rgb(Rgb(red, green, blue): Rgb, alpha: u8) -> Self {
        Self(red, green, blue, alpha)
    }

    /// Drops the alpha channel and returns the underlying [`Rgb`] triple.
    #[must_use]
    pub const fn rgb(self) -> Rgb {
        Rgb(self.0, self.1, self.2)
    }

    /// Returns the normalized alpha opacity in `[0.0, 1.0]`.
    #[must_use]
    pub fn alpha_f32(self) -> f32 {
        f32::from(self.3) / 255.0
    }
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "#{:02x}{:02x}{:02x}{:02x}",
            self.0, self.1, self.2, self.3
        )
    }
}

impl From<(u8, u8, u8, u8)> for Rgba {
    fn from((red, green, blue, alpha): (u8, u8, u8, u8)) -> Self {
        Self(red, green, blue, alpha)
    }
}

impl From<Rgba> for (u8, u8, u8, u8) {
    fn from(Rgba(red, green, blue, alpha): Rgba) -> Self {
        (red, green, blue, alpha)
    }
}

/// Perceptually uniform cylindrical color coordinates in the OKLCH space.
///
/// - `l`: perceptual lightness in `[0.0, 1.0]` (`0.0` = black, `1.0` = white).
/// - `c`: chroma (`>= 0.0`, `0.0` = achromatic neutral gray).
/// - `h`: hue angle in degrees `[0.0, 360.0)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    pub l: f32,
    pub c: f32,
    pub h: f32,
}

impl Oklch {
    /// Constructs an [`Oklch`] coordinate with normalized lightness, chroma, and hue.
    #[must_use]
    pub fn new(l: f32, c: f32, h: f32) -> Self {
        Self {
            l: sanitize_lightness(l),
            c: sanitize_chroma(c),
            h: sanitize_hue(h),
        }
    }

    /// Converts an sRGB [`Rgb`] color into perceptual [`Oklch`] coordinates.
    #[must_use]
    pub fn from_srgb(Rgb(red, green, blue): Rgb) -> Self {
        let r = srgb_u8_to_linear(red);
        let g = srgb_u8_to_linear(green);
        let b = srgb_u8_to_linear(blue);

        let l = 0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
        let m = 0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b;
        let s = 0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b;

        let l_ = l.cbrt();
        let m_ = m.cbrt();
        let s_ = s.cbrt();

        let lab_l = 0.210_454_255_3 * l_ + 0.793_617_785_0 * m_ - 0.004_072_046_8 * s_;
        let lab_a = 1.977_998_495_1 * l_ - 2.428_592_205_0 * m_ + 0.450_593_709_9 * s_;
        let lab_b = 0.025_904_037_1 * l_ + 0.782_771_766_2 * m_ - 0.808_675_766_0 * s_;

        let chroma = lab_a.hypot(lab_b);
        let hue = if chroma < 1e-7 {
            0.0
        } else {
            lab_b.atan2(lab_a).to_degrees().rem_euclid(360.0)
        };

        Self {
            l: (lab_l as f32).clamp(0.0, 1.0),
            c: (chroma as f32).max(0.0),
            h: sanitize_hue(hue as f32),
        }
    }

    /// Returns `true` when this OKLCH coordinate lies within the sRGB gamut.
    #[must_use]
    pub fn in_srgb_gamut(self) -> bool {
        if !self.l.is_finite() || !self.c.is_finite() || !self.h.is_finite() {
            return false;
        }
        if !(0.0..=1.0).contains(&self.l) || self.c < 0.0 {
            return false;
        }
        let (r, g, b) = oklch_to_linear_srgb(
            f64::from(self.l),
            f64::from(self.c),
            f64::from(self.h.rem_euclid(360.0)),
        );
        linear_in_gamut(r, g, b)
    }

    /// Maps this OKLCH coordinate into 24-bit sRGB by binary-searching chroma `c`
    /// onto the sRGB gamut boundary while preserving perceptual lightness `l`
    /// and hue `h`.
    #[must_use]
    pub fn to_srgb_gamut_mapped(self) -> Rgb {
        let l = f64::from(sanitize_lightness(self.l));
        let c = f64::from(sanitize_chroma(self.c));
        let h = f64::from(sanitize_hue(self.h));

        if l <= 0.0 {
            return Rgb(0, 0, 0);
        }
        if l >= 1.0 {
            return Rgb(255, 255, 255);
        }

        let (r, g, b) = oklch_to_linear_srgb(l, c, h);
        if linear_in_gamut(r, g, b) {
            return Rgb(
                linear_to_srgb_u8(r),
                linear_to_srgb_u8(g),
                linear_to_srgb_u8(b),
            );
        }

        // At chroma = 0, r == g == b == l^3 in [0, 1] is always in gamut.
        // The entire sRGB cube has max OKLCH chroma ~0.323 (pure magenta), so
        // capping `hi` at 0.4 guarantees < 1.5e-9 chroma precision for all finite `c`.
        let mut lo = 0.0_f64;
        let mut hi = c.min(0.4);
        for _ in 0..28 {
            let mid = 0.5 * (lo + hi);
            let (mr, mg, mb) = oklch_to_linear_srgb(l, mid, h);
            if linear_in_gamut(mr, mg, mb) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let (mr, mg, mb) = oklch_to_linear_srgb(l, lo, h);
        Rgb(
            linear_to_srgb_u8(mr),
            linear_to_srgb_u8(mg),
            linear_to_srgb_u8(mb),
        )
    }

    /// Returns a copy with perceptual lightness replaced by `l`.
    #[must_use]
    pub fn with_lightness(self, l: f32) -> Self {
        Self {
            l: sanitize_lightness(l),
            c: sanitize_chroma(self.c),
            h: sanitize_hue(self.h),
        }
    }

    /// Returns a copy with chroma replaced by `c`.
    #[must_use]
    pub fn with_chroma(self, c: f32) -> Self {
        Self {
            l: sanitize_lightness(self.l),
            c: sanitize_chroma(c),
            h: sanitize_hue(self.h),
        }
    }

    /// Interpolates perceptually between `self` and `other` along the shortest
    /// hue arc for `t` clamped to `[0.0, 1.0]`.
    #[must_use]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
        let l1 = sanitize_lightness(self.l);
        let l2 = sanitize_lightness(other.l);
        let c1 = sanitize_chroma(self.c);
        let c2 = sanitize_chroma(other.c);
        let h1 = sanitize_hue(self.h);
        let h2 = sanitize_hue(other.h);

        let hue = if c1 < 1e-5 {
            h2
        } else if c2 < 1e-5 {
            h1
        } else {
            let mut delta = (h2 - h1).rem_euclid(360.0);
            if delta > 180.0 {
                delta -= 360.0;
            }
            sanitize_hue(h1 + delta * t)
        };

        Self {
            l: l1 + (l2 - l1) * t,
            c: c1 + (c2 - c1) * t,
            h: hue,
        }
    }
}

fn sanitize_lightness(l: f32) -> f32 {
    if l.is_nan() { 0.0 } else { l.clamp(0.0, 1.0) }
}

fn sanitize_chroma(c: f32) -> f32 {
    if c.is_finite() { c.max(0.0) } else { 0.0 }
}

fn sanitize_hue(h: f32) -> f32 {
    if h.is_finite() {
        let wrapped = h.rem_euclid(360.0);
        if wrapped >= 360.0 || wrapped == 0.0 {
            0.0
        } else {
            wrapped
        }
    } else {
        0.0
    }
}

fn srgb_u8_to_linear(channel: u8) -> f64 {
    let v = f64::from(channel) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_u8(linear: f64) -> u8 {
    let clamped = linear.clamp(0.0, 1.0);
    let srgb = if clamped <= 0.003_130_8 {
        12.92 * clamped
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (srgb * 255.0).round().clamp(0.0, 255.0) as u8
}

fn oklch_to_linear_srgb(l: f64, c: f64, h_deg: f64) -> (f64, f64, f64) {
    let h_rad = h_deg.to_radians();
    let lab_a = c * h_rad.cos();
    let lab_b = c * h_rad.sin();

    let l_ = l + 0.396_337_777_4 * lab_a + 0.215_803_757_3 * lab_b;
    let m_ = l - 0.105_561_345_8 * lab_a - 0.063_854_172_8 * lab_b;
    let s_ = l - 0.089_484_177_5 * lab_a - 1.291_485_548_0 * lab_b;

    let l3 = l_ * l_ * l_;
    let m3 = m_ * m_ * m_;
    let s3 = s_ * s_ * s_;

    let r = 4.076_741_662_1 * l3 - 3.307_711_591_3 * m3 + 0.230_969_929_2 * s3;
    let g = -1.268_438_004_6 * l3 + 2.609_757_401_1 * m3 - 0.341_319_396_5 * s3;
    let b = -0.004_196_086_3 * l3 - 0.703_418_614_7 * m3 + 1.707_614_701_0 * s3;
    (r, g, b)
}

fn linear_in_gamut(r: f64, g: f64, b: f64) -> bool {
    const EPS: f64 = 1e-6;
    (-EPS..=1.0 + EPS).contains(&r)
        && (-EPS..=1.0 + EPS).contains(&g)
        && (-EPS..=1.0 + EPS).contains(&b)
}
