//! Primitive color, layer, ground, and resolved style data types.
//!
//! These types represent colors and styles as pure values without emitting
//! terminal escape sequences or markup.

use core::fmt;

/// A color in 24-bit sRGB: red, green, and blue channels from `0` to `255`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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

/// One of the ANSI-16 semantic palette slots rendered in the terminal's own theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Ansi {
    Red,
    Green,
    Yellow,
    Magenta,
    Cyan,
}

/// A color as resolved for a rendering layer: an ANSI-16 slot or a 24-bit RGB triple.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Color {
    Ansi(Ansi),
    Rgb(u8, u8, u8),
}

impl Color {
    /// Wraps an [`Rgb`] triple in [`Color::Rgb`].
    #[must_use]
    pub const fn from_rgb(Rgb(red, green, blue): Rgb) -> Self {
        Self::Rgb(red, green, blue)
    }

    /// Extracts the [`Rgb`] triple when this color is [`Color::Rgb`].
    #[must_use]
    pub const fn as_rgb(self) -> Option<Rgb> {
        match self {
            Self::Ansi(_) => None,
            Self::Rgb(red, green, blue) => Some(Rgb(red, green, blue)),
        }
    }
}

impl From<Rgb> for Color {
    fn from(rgb: Rgb) -> Self {
        Self::from_rgb(rgb)
    }
}

/// Whether a surface draws on a dark or a light background ground.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Ground {
    /// Dark ground (`#15131a`), the default when a surface does not specify one.
    #[default]
    Dark,
    /// Light ground (`#fbfaf6`).
    Light,
}

/// The color capability layer a surface renders into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Layer {
    /// Sixteen-color ANSI palette; omits background fills.
    Ansi16,
    /// 24-bit truecolor tuned to a [`Ground`].
    Truecolor(Ground),
}

/// Resolved visual attributes for a single span of text in a [`Layer`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Style {
    /// Render text in bold weight.
    pub bold: bool,
    /// Render text dimly (used by ANSI-16 where 24-bit muted/faint colors are absent).
    pub dim: bool,
    /// Foreground color, or `None` to inherit the surface default ink.
    pub fg: Option<Color>,
    /// Background fill color, or `None` to leave the underlying ground showing.
    pub bg: Option<Color>,
}
