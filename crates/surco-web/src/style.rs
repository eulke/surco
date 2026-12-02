//! Dynamic `--s-*` CSS custom-property token sheet derived from [`surco_tokens::Theme`].

use std::fmt::Write;

use surco_tokens::{Ground, Rgb, Theme};

/// Renders the adaptive `--s-*` CSS custom-property token sheet for both
/// light (`#fbfaf6`, default `:root`) and dark (`#15131a`, `@media (prefers-color-scheme:dark)`)
/// built-in themes.
#[must_use]
pub fn adaptive_token_stylesheet() -> String {
    format!(
        ":root{{color-scheme:light;{}}}\n@media (prefers-color-scheme:dark){{:root{{color-scheme:dark;{}}}}}",
        theme_vars(&Theme::light()),
        theme_vars(&Theme::dark()),
    )
}

/// Renders a `:root` CSS custom-property token sheet for `theme`.
#[must_use]
pub fn token_stylesheet(theme: &Theme) -> String {
    let scheme = match theme.ground {
        Ground::Light => "light",
        Ground::Dark => "dark",
    };
    format!(":root{{color-scheme:{scheme};{}}}", theme_vars(theme))
}

fn theme_vars(theme: &Theme) -> String {
    let mut out = String::new();

    // Page surface tokens
    push_rgb(&mut out, "ground", theme.page.ground);
    push_rgb(&mut out, "panel", theme.page.panel);
    push_rgb(&mut out, "ink", theme.page.ink);
    push_rgb(&mut out, "rule", theme.page.rule);
    push_rgb(&mut out, "wash", theme.page.wash);

    // Semantic foreground tone tokens
    push_rgb(&mut out, "strong", theme.tones.strong);
    push_rgb(&mut out, "muted", theme.tones.muted);
    push_rgb(&mut out, "faint", theme.tones.faint);
    push_rgb(&mut out, "done", theme.tones.done);
    push_rgb(&mut out, "failed", theme.tones.failed);
    push_rgb(&mut out, "running", theme.tones.running);
    push_rgb(&mut out, "needs", theme.tones.needs_you);
    push_rgb(&mut out, "caution", theme.tones.caution);
    push_rgb(&mut out, "add-fg", theme.tones.added);
    push_rgb(&mut out, "rem-fg", theme.tones.removed);

    // Background fill & pill ink tokens
    push_rgb(&mut out, "tint", theme.fills.tint);
    push_rgb(&mut out, "sel", theme.fills.selection);
    push_rgb(&mut out, "code", theme.fills.code);
    push_rgb(&mut out, "add-bg", theme.fills.added);
    push_rgb(&mut out, "rem-bg", theme.fills.removed);
    push_rgb(&mut out, "pill-ink", theme.fills.pill_ink);

    // Syntax tokens (aligned with Surco mockups)
    push_rgb(&mut out, "kw", theme.syntax.keyword);
    push_rgb(&mut out, "ty", theme.syntax.ty);
    push_rgb(&mut out, "fn", theme.syntax.function);
    push_rgb(&mut out, "str", theme.syntax.text);
    push_rgb(&mut out, "num", theme.syntax.number);
    push_rgb(&mut out, "cmt", theme.syntax.comment);
    push_rgb(&mut out, "at", theme.syntax.attribute);
    push_rgb(&mut out, "ma", theme.syntax.macro_name);

    // Spacing tokens
    push_px(&mut out, "space-xs", theme.spacing.xs_px);
    push_px(&mut out, "space-sm", theme.spacing.sm_px);
    push_px(&mut out, "space-md", theme.spacing.md_px);
    push_px(&mut out, "space-lg", theme.spacing.lg_px);
    push_px(&mut out, "space-xl", theme.spacing.xl_px);
    push_px(&mut out, "space-xxl", theme.spacing.xxl_px);

    // Radius tokens
    push_px(&mut out, "radius-none", theme.radius.none_px);
    push_px(&mut out, "radius-xs", theme.radius.xs_px);
    push_px(&mut out, "radius-sm", theme.radius.sm_px);
    push_px(&mut out, "radius-md", theme.radius.md_px);
    push_px(&mut out, "radius-lg", theme.radius.lg_px);
    push_px(&mut out, "radius-full", theme.radius.full_px);

    // Motion tokens
    push_ms(&mut out, "motion-instant", theme.motion.instant_ms);
    push_ms(&mut out, "motion-fast", theme.motion.fast_ms);
    push_ms(&mut out, "motion-normal", theme.motion.normal_ms);
    push_ms(&mut out, "motion-slow", theme.motion.slow_ms);

    out
}

fn push_rgb(out: &mut String, name: &str, rgb: Rgb) {
    let _ = write!(out, "--s-{name}:#{:02x}{:02x}{:02x};", rgb.0, rgb.1, rgb.2);
}

fn push_px(out: &mut String, name: &str, value: u16) {
    let _ = write!(out, "--s-{name}:{value}px;");
}

fn push_ms(out: &mut String, name: &str, value: u16) {
    let _ = write!(out, "--s-{name}:{value}ms;");
}
