//! Terminal capability and environment variable detection.
//!
//! Pure lookup logic ([`TerminalCaps::from_lookup`]) is decoupled from process
//! environment state so every capability branch is deterministically testable.

use std::io::IsTerminal;

use surco_term::{ColorDepth, GlyphSet};
use surco_tokens::Ground;

use crate::device::terminal_size;

/// Default environment variable overriding color depth (`plain`, `16`, `256`, `24`).
pub const LOOK_VAR: &str = "SURCO_LOOK";
/// Default environment variable forcing (`1`) or disabling (`0`) OSC 8 hyperlinks.
pub const HYPERLINKS_VAR: &str = "SURCO_HYPERLINKS";
/// Default environment variable forcing glyph mode (`unicode` or `ascii`).
pub const GLYPHS_VAR: &str = "SURCO_GLYPHS";
/// Default environment variable overriding motion (`moves` or `still`).
pub const MOTION_VAR: &str = "SURCO_MOTION";

/// Consumer-configurable environment variable names consulted during terminal
/// capability detection.
///
/// Standard global conventions (`NO_COLOR`, `CLICOLOR`, `CLICOLOR_FORCE`,
/// `COLORTERM`, `COLORFGBG`, `TERM`, `TERM_PROGRAM`, `COLUMNS`) are always
/// checked automatically alongside these four override variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EnvNames {
    /// Variable overriding color depth (`plain`, `16`, `256`, or `24`/`truecolor`).
    pub look: &'static str,
    /// Variable overriding OSC 8 hyperlinks (`1` or `0`).
    pub hyperlinks: &'static str,
    /// Variable overriding glyph mode (`unicode` or `ascii`).
    pub glyphs: &'static str,
    /// Variable overriding motion preference (`moves` or `still`).
    pub motion: &'static str,
}

impl EnvNames {
    /// Default Surco environment variable names (`SURCO_LOOK`,
    /// `SURCO_HYPERLINKS`, `SURCO_GLYPHS`, `SURCO_MOTION`).
    pub const SURCO: Self = Self {
        look: LOOK_VAR,
        hyperlinks: HYPERLINKS_VAR,
        glyphs: GLYPHS_VAR,
        motion: MOTION_VAR,
    };

    /// Constructs an [`EnvNames`] binding custom consumer override names.
    #[must_use]
    pub const fn new(
        look: &'static str,
        hyperlinks: &'static str,
        glyphs: &'static str,
        motion: &'static str,
    ) -> Self {
        Self {
            look,
            hyperlinks,
            glyphs,
            motion,
        }
    }
}

impl Default for EnvNames {
    fn default() -> Self {
        Self::SURCO
    }
}

/// Detected OSC 8 hyperlink capability state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HyperlinkPolicy {
    /// Explicit override `=1`: emit OSC 8 whenever color is active.
    Forced,
    /// Explicit override `=0`: never emit OSC 8.
    Refused,
    /// Known capable terminal emulator detected: emit OSC 8 on interactive TTYs.
    Announced,
    /// Unknown terminal: keep hyperlinks off by default.
    #[default]
    Unknown,
}

/// Snapshot of detected terminal capabilities without sending escape queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TerminalCaps {
    /// Whether standard output is an interactive TTY.
    pub is_tty: bool,
    /// Whether standard error is an interactive TTY.
    pub stderr_tty: bool,
    /// Exact unclamped column count (`terminal_size()` -> `COLUMNS` -> `80`).
    pub cols: u16,
    /// Exact unclamped row count (`terminal_size()` -> `LINES` -> `24`).
    pub rows: u16,
    /// Effective color depth for stdout under `Auto` policy.
    pub color_depth: ColorDepth,
    /// Preferred color depth when color is explicitly forced (e.g. `--color always`).
    pub forced_color_depth: ColorDepth,
    /// Detected dark/light ground polarity from `COLORFGBG`.
    pub ground: Ground,
    /// Whether OSC 8 hyperlinks are enabled for stdout under `Auto` policy.
    pub hyperlinks: bool,
    /// Underlying hyperlink policy state.
    pub hyperlink_policy: HyperlinkPolicy,
    /// Resolved Unicode vs ASCII glyph set.
    pub glyphs: GlyphSet,
    /// Whether reduced/still motion was requested.
    pub reduced_motion: bool,
    /// Whether `TERM=dumb` was observed.
    pub is_dumb: bool,
    color_suppressed: bool,
    color_forced: bool,
    color_off: bool,
}

impl TerminalCaps {
    /// Detects capabilities from the live process environment using [`EnvNames::SURCO`].
    #[must_use]
    pub fn detect() -> Self {
        Self::detect_with(&EnvNames::SURCO)
    }

    /// Detects capabilities from the live process environment using custom `names`.
    #[must_use]
    pub fn detect_with(names: &EnvNames) -> Self {
        let is_tty = std::io::stdout().is_terminal();
        let stderr_tty = std::io::stderr().is_terminal();
        let measured = if is_tty || stderr_tty {
            terminal_size().ok()
        } else {
            None
        };
        Self::from_lookup(
            |k| std::env::var(k).ok(),
            names,
            is_tty,
            stderr_tty,
            measured,
        )
    }

    /// Computes [`TerminalCaps`] deterministically from a pure lookup closure.
    #[must_use]
    pub fn from_lookup<F>(
        mut lookup: F,
        names: &EnvNames,
        is_tty: bool,
        stderr_tty: bool,
        measured_size: Option<(u16, u16)>,
    ) -> Self
    where
        F: FnMut(&str) -> Option<String>,
    {
        let mut get = |k: &str| lookup(k).filter(|v| !v.is_empty());

        let term = get("TERM");
        let is_dumb = term
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("dumb"));
        let no_color = get("NO_COLOR").is_some();
        let clicolor_force = get("CLICOLOR_FORCE").is_some_and(|v| v.trim() != "0");
        let clicolor_off = get("CLICOLOR").is_some_and(|v| v.trim() == "0");
        let look = parse_look(get(names.look).as_deref());
        let colorterm = get("COLORTERM");
        let ground = ground_of(get("COLORFGBG").as_deref());

        let native_depth = detect_native_depth(colorterm.as_deref(), term.as_deref());
        let forced_color_depth = match look {
            Some(LookChoice::Ansi16) => ColorDepth::Ansi16,
            Some(LookChoice::Ansi256) => ColorDepth::Ansi256,
            Some(LookChoice::Truecolor) => ColorDepth::Truecolor,
            Some(LookChoice::Plain) | None => native_depth,
        };

        let color_suppressed = look == Some(LookChoice::Plain) || no_color;
        let auto_colored = if color_suppressed {
            false
        } else if clicolor_force {
            true
        } else {
            is_tty && !clicolor_off && !is_dumb
        };

        let color_depth = if auto_colored {
            forced_color_depth
        } else {
            ColorDepth::Plain
        };

        let hyperlink_policy = detect_hyperlinks(&mut get, names.hyperlinks);
        let hyperlinks = color_depth != ColorDepth::Plain
            && matches!(
                (hyperlink_policy, is_tty),
                (HyperlinkPolicy::Forced, _) | (HyperlinkPolicy::Announced, true)
            );

        let cols = measured_size
            .map(|(c, _)| c)
            .filter(|&c| c > 0)
            .or_else(|| {
                get("COLUMNS")
                    .and_then(|v| v.trim().parse::<u16>().ok())
                    .filter(|&c| c > 0)
            })
            .unwrap_or(80);
        let rows = measured_size
            .map(|(_, r)| r)
            .filter(|&r| r > 0)
            .or_else(|| {
                get("LINES")
                    .and_then(|v| v.trim().parse::<u16>().ok())
                    .filter(|&r| r > 0)
            })
            .unwrap_or(24);

        let glyphs = detect_glyphs(
            get(names.glyphs).as_deref(),
            term.as_deref(),
            ["LC_ALL", "LC_CTYPE", "LANG"]
                .into_iter()
                .find_map(&mut get)
                .as_deref(),
        );

        let reduced_motion = get(names.motion).as_deref().is_some_and(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "still" | "none" | "reduce" | "reduced" | "0" | "false"
            )
        });

        Self {
            is_tty,
            stderr_tty,
            cols,
            rows,
            color_depth,
            forced_color_depth,
            ground,
            hyperlinks,
            hyperlink_policy,
            glyphs,
            reduced_motion,
            is_dumb,
            color_suppressed,
            color_forced: clicolor_force,
            color_off: clicolor_off,
        }
    }

    /// Computes the effective auto-policy [`ColorDepth`] for any target stream
    /// (`stream_is_tty` indicates whether that specific stream is a TTY),
    /// preserving `NO_COLOR`, `SURCO_LOOK=plain`, `CLICOLOR=0`, `CLICOLOR_FORCE`,
    /// and `TERM=dumb` faithfully even when stdout is piped and stderr is a TTY.
    #[must_use]
    pub const fn color_depth_for(&self, stream_is_tty: bool) -> ColorDepth {
        if self.color_suppressed {
            return ColorDepth::Plain;
        }
        if self.color_forced || (stream_is_tty && !self.color_off && !self.is_dumb) {
            self.forced_color_depth
        } else {
            ColorDepth::Plain
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LookChoice {
    Plain,
    Ansi16,
    Ansi256,
    Truecolor,
}

fn parse_look(raw: Option<&str>) -> Option<LookChoice> {
    match raw?.trim().to_ascii_lowercase().as_str() {
        "plain" | "none" | "0" => Some(LookChoice::Plain),
        "16" | "ansi16" => Some(LookChoice::Ansi16),
        "256" | "ansi256" => Some(LookChoice::Ansi256),
        "24" | "truecolor" | "24bit" => Some(LookChoice::Truecolor),
        _ => None,
    }
}

fn detect_native_depth(colorterm: Option<&str>, term: Option<&str>) -> ColorDepth {
    if let Some(ct) = colorterm {
        let lower = ct.trim().to_ascii_lowercase();
        if lower == "truecolor" || lower == "24bit" {
            return ColorDepth::Truecolor;
        }
    }
    if let Some(t) = term {
        let lower = t.to_ascii_lowercase();
        if lower.contains("direct") || lower.contains("truecolor") {
            return ColorDepth::Truecolor;
        }
        if lower.contains("256color") {
            return ColorDepth::Ansi256;
        }
    }
    ColorDepth::Ansi16
}

/// Resolves terminal background polarity from `COLORFGBG` (last `;`-delimited field:
/// `7` or `9..=15` indicates light ground; anything else or unset defaults to dark).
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

fn detect_hyperlinks(
    get: &mut impl FnMut(&str) -> Option<String>,
    hyperlinks_var: &str,
) -> HyperlinkPolicy {
    match get(hyperlinks_var).as_deref().map(str::trim) {
        Some("1") => return HyperlinkPolicy::Forced,
        Some("0") => return HyperlinkPolicy::Refused,
        _ => {}
    }
    let term_program = get("TERM_PROGRAM");
    let term = get("TERM");
    let vte = get("VTE_VERSION").and_then(|v| v.parse::<u32>().ok());
    let announced = term_program.as_deref().is_some_and(|p| {
        let lower = p.to_ascii_lowercase();
        matches!(
            lower.as_str(),
            "ghostty"
                | "alacritty"
                | "wezterm"
                | "kitty"
                | "iterm.app"
                | "foot"
                | "konsole"
                | "warpterminal"
                | "warp"
                | "vscode"
        )
    }) || term.as_deref().is_some_and(|t| {
        let lower = t.to_ascii_lowercase();
        lower.contains("ghostty")
            || lower.contains("alacritty")
            || lower.contains("wezterm")
            || lower.contains("kitty")
            || lower.starts_with("foot")
    }) || vte.is_some_and(|v| v >= 5000)
        || get("KITTY_WINDOW_ID").is_some()
        || get("WEZTERM_EXECUTABLE").is_some()
        || get("GHOSTTY_RESOURCES_DIR").is_some()
        || get("KONSOLE_VERSION").is_some()
        || get("WT_SESSION").is_some();

    if announced {
        HyperlinkPolicy::Announced
    } else {
        HyperlinkPolicy::Unknown
    }
}

fn detect_glyphs(explicit: Option<&str>, term: Option<&str>, locale: Option<&str>) -> GlyphSet {
    if let Some(raw) = explicit {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ascii" => return GlyphSet::Ascii,
            "unicode" => return GlyphSet::Unicode,
            _ => {}
        }
    }
    if term.is_some_and(|t| matches!(t.trim().to_ascii_lowercase().as_str(), "dumb" | "linux")) {
        return GlyphSet::Ascii;
    }
    if let Some(loc) = locale {
        let upper = loc.to_ascii_uppercase();
        if upper == "C" || upper == "POSIX" {
            return GlyphSet::Ascii;
        }
        if upper.contains("UTF-8") || upper.contains("UTF8") {
            return GlyphSet::Unicode;
        }
    }
    GlyphSet::Unicode
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn lookup_from<'a>(pairs: &[(&'a str, &'a str)]) -> impl FnMut(&str) -> Option<String> + 'a {
        let map: BTreeMap<&str, &str> = pairs.iter().copied().collect();
        move |k: &str| map.get(k).map(|v| (*v).to_string())
    }

    #[test]
    fn detects_unclamped_width_no_color_hyperlink_allowlist_and_custom_env_names() {
        let caps = TerminalCaps::from_lookup(
            lookup_from(&[
                ("COLORTERM", "truecolor"),
                ("TERM_PROGRAM", "ghostty"),
                ("COLORFGBG", "0;15"),
            ]),
            &EnvNames::SURCO,
            true,
            true,
            Some((168, 42)),
        );
        assert_eq!(caps.cols, 168);
        assert_eq!(caps.rows, 42);
        assert_eq!(caps.color_depth, ColorDepth::Truecolor);
        assert_eq!(caps.ground, Ground::Light);
        assert!(caps.hyperlinks);
        assert_eq!(caps.glyphs, GlyphSet::Unicode);

        // NO_COLOR disables auto color and hyperlinks even on a truecolor TTY.
        let no_col = TerminalCaps::from_lookup(
            lookup_from(&[
                ("NO_COLOR", "1"),
                ("COLORTERM", "truecolor"),
                ("TERM_PROGRAM", "WezTerm"),
            ]),
            &EnvNames::SURCO,
            true,
            true,
            Some((45, 20)),
        );
        assert_eq!(no_col.cols, 45);
        assert_eq!(no_col.color_depth, ColorDepth::Plain);
        assert!(!no_col.hyperlinks);

        // Custom EnvNames override look, hyperlinks, glyphs, and motion cleanly.
        let names = EnvNames::new("APP_LOOK", "APP_LINKS", "APP_GLYPHS", "APP_MOTION");
        let custom = TerminalCaps::from_lookup(
            lookup_from(&[
                ("APP_LOOK", "256"),
                ("APP_LINKS", "1"),
                ("APP_GLYPHS", "ascii"),
                ("APP_MOTION", "still"),
            ]),
            &names,
            true,
            false,
            None,
        );
        assert_eq!(custom.color_depth, ColorDepth::Ansi256);
        assert!(custom.hyperlinks);
        assert_eq!(custom.glyphs, GlyphSet::Ascii);
        assert!(custom.reduced_motion);
    }

    #[test]
    fn color_depth_for_handles_piped_stdout_with_tty_stderr_and_clicolor_force() {
        // Stdout piped, stderr is a TTY -> stderr keeps truecolor while stdout is Plain.
        let piped_out = TerminalCaps::from_lookup(
            lookup_from(&[("COLORTERM", "truecolor")]),
            &EnvNames::SURCO,
            false,
            true,
            Some((100, 30)),
        );
        assert_eq!(piped_out.color_depth_for(false), ColorDepth::Plain);
        assert_eq!(piped_out.color_depth_for(true), ColorDepth::Truecolor);

        // NO_COLOR suppresses both stdout and stderr.
        let no_color = TerminalCaps::from_lookup(
            lookup_from(&[("COLORTERM", "truecolor"), ("NO_COLOR", "1")]),
            &EnvNames::SURCO,
            false,
            true,
            Some((100, 30)),
        );
        assert_eq!(no_color.color_depth_for(true), ColorDepth::Plain);

        // CLICOLOR_FORCE enables color on piped streams unless NO_COLOR is set.
        let forced = TerminalCaps::from_lookup(
            lookup_from(&[("COLORTERM", "truecolor"), ("CLICOLOR_FORCE", "1")]),
            &EnvNames::SURCO,
            true,
            false,
            Some((100, 30)),
        );
        assert_eq!(forced.color_depth_for(false), ColorDepth::Truecolor);
        assert_eq!(forced.color_depth_for(true), ColorDepth::Truecolor);
    }

    #[test]
    fn hyperlink_allowlist_covers_modern_terminals() {
        for prog in [
            "ghostty",
            "Alacritty",
            "WezTerm",
            "kitty",
            "iTerm.app",
            "foot",
            "Konsole",
            "WarpTerminal",
            "vscode",
        ] {
            let caps = TerminalCaps::from_lookup(
                lookup_from(&[("TERM_PROGRAM", prog)]),
                &EnvNames::SURCO,
                true,
                true,
                Some((80, 24)),
            );
            assert!(caps.hyperlinks, "expected hyperlinks enabled for {prog}");
        }
    }
}
