//! Color policy, layer selection, ground detection, and hyperlink support.

use surco_core::{Ground, Layer, Paint};

use crate::env::{EnvNames, detect_links};

/// Default environment variable that names a stream's color layer outright:
/// `plain`, `16`, or `24`.
pub const LOOK_VAR: &str = "SURCO_LOOK";

/// Default environment variable that forces (`1`) or refuses (`0`) OSC 8
/// terminal hyperlinks.
pub const HYPERLINKS_VAR: &str = "SURCO_HYPERLINKS";

/// When `--color` paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum ColorWhen {
    /// On a terminal that draws color, unless the environment says not to.
    #[default]
    Auto,
    /// Always, a pipe included.
    Always,
    /// Never.
    Never,
}

/// Everything that decides whether a stream gets color, read once from the
/// process environment and `--color` flag.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorPolicy {
    pub when: ColorWhen,
    /// `NO_COLOR`, set and not empty.
    pub no_color: bool,
    /// `CLICOLOR_FORCE`, set to anything but `0` or empty.
    pub force: bool,
    /// `CLICOLOR=0`.
    pub off: bool,
    /// `TERM=dumb`.
    pub dumb: bool,
    /// Whether a path is an OSC 8 hyperlink.
    pub links: Links,
    /// The layer named by [`LOOK_VAR`] (or custom [`EnvNames::look`]).
    pub look: Option<LookChoice>,
    /// Whether the terminal draws 24-bit colors (`COLORTERM=truecolor|24bit`).
    pub truecolor: bool,
    /// The ground the terminal draws on, from `COLORFGBG`.
    pub ground: Ground,
}

/// Whether a stream that gets color gets OSC 8 hyperlinks too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Links {
    /// Hyperlink override set to `1`: wherever there is color.
    Forced,
    /// Hyperlink override set to `0`.
    Refused,
    /// The terminal announced it opens links: on a terminal with color.
    Announced,
    /// Nothing said they open.
    #[default]
    Unknown,
}

/// The layer named by [`LOOK_VAR`] (or custom [`EnvNames::look`]) outright.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookChoice {
    /// `plain`: no color, unless `--color always` asks for it.
    Plain,
    /// `16`: the sixteen colors of the terminal's theme.
    Ansi16,
    /// `24`: 24-bit colors, tuned to the ground.
    Truecolor,
}

impl ColorPolicy {
    /// Builds a [`ColorPolicy`] from the current process environment using
    /// [`EnvNames::SURCO`].
    #[must_use]
    pub fn from_env(when: ColorWhen) -> Self {
        Self::from_env_with(when, &EnvNames::SURCO)
    }

    /// Builds a [`ColorPolicy`] from the current process environment using
    /// custom `names`.
    #[must_use]
    pub fn from_env_with(when: ColorWhen, names: &EnvNames) -> Self {
        Self::from_lookup(when, names, |key| std::env::var(key).ok())
    }

    /// Alias for [`ColorPolicy::from_env_with`] for ergonomic caller binding.
    #[must_use]
    pub fn with_env_names(when: ColorWhen, names: &EnvNames) -> Self {
        Self::from_env_with(when, names)
    }

    /// Builds a [`ColorPolicy`] from a pure lookup function.
    #[must_use]
    pub fn from_lookup<F>(when: ColorWhen, names: &EnvNames, mut lookup: F) -> Self
    where
        F: FnMut(&str) -> Option<String>,
    {
        let mut set_var = |name: &str| lookup(name).filter(|value| !value.is_empty());
        Self {
            when,
            no_color: set_var("NO_COLOR").is_some(),
            force: set_var("CLICOLOR_FORCE").is_some_and(|value| value != "0"),
            off: set_var("CLICOLOR").is_some_and(|value| value == "0"),
            dumb: set_var("TERM").is_some_and(|value| value == "dumb"),
            links: detect_links(&mut set_var, names.hyperlinks),
            look: look_of(set_var(names.look).as_deref()),
            truecolor: set_var("COLORTERM")
                .as_deref()
                .is_some_and(|value| matches!(value, "truecolor" | "24bit")),
            ground: ground_of(set_var("COLORFGBG").as_deref()),
        }
    }

    /// The paint a stream gets, `terminal` saying whether it is a TTY.
    #[must_use]
    pub fn paint(&self, terminal: bool) -> Paint {
        match self.color(terminal) {
            false => Paint::Plain,
            true => Paint::Color {
                layer: self.layer(),
                links: matches!(
                    (self.links, terminal),
                    (Links::Forced, _) | (Links::Announced, true)
                ),
            },
        }
    }

    /// Whether a stream gets color, `terminal` saying whether it is a TTY.
    #[must_use]
    pub fn color(&self, terminal: bool) -> bool {
        match self.when {
            ColorWhen::Always => return true,
            ColorWhen::Never => return false,
            ColorWhen::Auto => {}
        }
        if self.look == Some(LookChoice::Plain) {
            return false;
        }
        if self.no_color {
            return false;
        }
        if self.force {
            return true;
        }
        !(self.off || !terminal || self.dumb)
    }

    /// The layer a stream with color draws in.
    #[must_use]
    pub fn layer(&self) -> Layer {
        match self.look {
            Some(LookChoice::Ansi16) => Layer::Ansi16,
            Some(LookChoice::Truecolor) => Layer::Truecolor(self.ground),
            Some(LookChoice::Plain) | None => match self.truecolor {
                true => Layer::Truecolor(self.ground),
                false => Layer::Ansi16,
            },
        }
    }
}

/// The layer `value` names for [`LOOK_VAR`]: `plain`, `16`, or `24`, with case
/// and surrounding whitespace ignored.
#[must_use]
pub fn look_of(value: Option<&str>) -> Option<LookChoice> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "plain" => Some(LookChoice::Plain),
        "16" => Some(LookChoice::Ansi16),
        "24" => Some(LookChoice::Truecolor),
        _ => None,
    }
}

/// The ground `COLORFGBG` names: its last `;`-delimited field is the background
/// color number (`7` or `9..=15` light; anything else or unset dark).
#[must_use]
pub fn ground_of(colorfgbg: Option<&str>) -> Ground {
    let background = colorfgbg
        .and_then(|value| value.rsplit(';').next())
        .and_then(|field| field.trim().parse::<u8>().ok());
    match background {
        Some(7 | 9..=15) => Ground::Light,
        _ => Ground::Dark,
    }
}
