//! The policy that decides which glyph set an environment allows, plus [`FromStr`] parsing.

use core::fmt;
use core::str::FromStr;

use super::Glyphs;

/// The environment variable that decides the set outright: `unicode` or `ascii`.
pub const OVERRIDE_VAR: &str = "SURCO_GLYPHS";

/// The three values the glyph policy reads, lifted out of the process so
/// the policy itself is a pure function of its arguments.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct GlyphEnv {
    pub explicit: Option<String>,
    pub locale: Option<String>,
    pub term: Option<String>,
}

impl Glyphs {
    /// All canonical names accepted by [`FromStr`].
    pub const ALL: [(&'static str, Self); 2] = [("unicode", Self::Unicode), ("ascii", Self::Ascii)];

    /// The glyph set `env` allows.
    #[must_use]
    pub fn select(env: &GlyphEnv) -> Self {
        if let Some(choice) = env.explicit.as_deref().and_then(|s| s.parse().ok()) {
            return choice;
        }
        if !names_utf8(env.locale.as_deref()) {
            return Self::Ascii;
        }
        if env.term.as_deref() == Some("dumb") {
            return Self::Ascii;
        }
        Self::Unicode
    }
}

impl fmt::Display for Glyphs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unicode => f.write_str("unicode"),
            Self::Ascii => f.write_str("ascii"),
        }
    }
}

/// Error returned when parsing a [`Glyphs`] choice fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseGlyphsError(pub String);

impl fmt::Display for ParseGlyphsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown glyph choice `{}` (expected `unicode` or `ascii`)",
            self.0
        )
    }
}

impl std::error::Error for ParseGlyphsError {}

impl FromStr for Glyphs {
    type Err = ParseGlyphsError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "unicode" => Ok(Self::Unicode),
            "ascii" => Ok(Self::Ascii),
            _ => Err(ParseGlyphsError(value.to_string())),
        }
    }
}

fn names_utf8(locale: Option<&str>) -> bool {
    let Some(locale) = locale else {
        return false;
    };
    let locale = locale.to_ascii_lowercase();
    locale.contains("utf-8") || locale.contains("utf8")
}
