//! Production CSS custom-property token sheet and logical-property stylesheet
//! derived from [`surco_tokens::v2::Theme`].
//!
//! - [`theme_css_properties`] and [`theme_color_scheme`] are always compiled
//!   (including on `wasm32`) so live hosts apply custom themes and
//!   `HostEffect::SetAppearance` purely through CSSOM `setProperty(...)` with
//!   zero `<style>` tag injection.
//! - [`stylesheet`] and [`adaptive_stylesheet`] are compiled on all native
//!   targets (even under `--no-default-features`) and on `wasm32` only when the
//!   `embedded-css` feature is enabled, keeping browser `.wasm` bundles lean
//!   when `./surco.css` is linked externally.

#[cfg(any(not(target_arch = "wasm32"), feature = "embedded-css"))]
use std::fmt::Write as _;

use surco_tokens::v2::{
    CubicBezier, ElevationShadow, Ground, Rgb, Rgba, Space, Theme, ToneTriplet, TypeRole,
    TypeWeight,
};

/// Body base size in `rem` (`0.875rem` = `14px` at the standard `16px` browser
/// root), scaling cleanly with user browser font preferences.
const BODY_BASE_REM: f32 = 0.875;

/// Atomic spacing grid unit in `rem` (`0.125rem` = `2px` at `16px` root).
const SPACE_UNIT_REM: f32 = 0.125;

/// Atomic radius unit in `rem` (`0.0625rem` = `1px` at `16px` root).
const RADIUS_UNIT_REM: f32 = 0.0625;

/// Returns the CSS `color-scheme` keyword (`"dark"` or `"light"`) for `theme`.
#[must_use]
pub const fn theme_color_scheme(theme: &Theme) -> &'static str {
    match theme.ground {
        Ground::Dark => "dark",
        Ground::Light => "light",
    }
}

/// Returns all `--s-*` CSS custom-property `(name, value)` pairs for `theme`.
///
/// Shared verbatim between static/bundled CSS emission and live WASM CSSOM
/// `documentElement.style.setProperty(...)` updates.
#[must_use]
pub fn theme_css_properties(theme: &Theme) -> Vec<(&'static str, String)> {
    let mut props = Vec::with_capacity(110);

    // Surfaces
    push_rgb(&mut props, "--s-surface-canvas", theme.surfaces.canvas);
    push_rgb(&mut props, "--s-surface-base", theme.surfaces.base);
    push_rgb(&mut props, "--s-surface-subtle", theme.surfaces.subtle);
    push_rgb(&mut props, "--s-surface-raised", theme.surfaces.raised);
    push_rgb(&mut props, "--s-surface-overlay", theme.surfaces.overlay);
    push_rgba(&mut props, "--s-surface-scrim", theme.surfaces.scrim);

    // Ink
    push_rgb(&mut props, "--s-ink-primary", theme.ink.primary);
    push_rgb(&mut props, "--s-ink-body", theme.ink.body);
    push_rgb(&mut props, "--s-ink-muted", theme.ink.muted);
    push_rgb(&mut props, "--s-ink-disabled", theme.ink.disabled);
    push_rgb(&mut props, "--s-ink-inverse", theme.ink.inverse);

    // Borders
    push_rgb(&mut props, "--s-border-subtle", theme.borders.subtle);
    push_rgb(&mut props, "--s-border-default", theme.borders.default);
    push_rgb(&mut props, "--s-border-strong", theme.borders.strong);
    push_rgb(&mut props, "--s-border-focus", theme.borders.focus);

    // Controls
    push_rgb(&mut props, "--s-ctrl-highlight", theme.controls.highlight);
    push_rgb(&mut props, "--s-ctrl-active", theme.controls.active);
    push_rgb(&mut props, "--s-ctrl-selected", theme.controls.selected);
    push_rgb(
        &mut props,
        "--s-ctrl-selected-border",
        theme.controls.selected_border,
    );
    push_rgb(
        &mut props,
        "--s-ctrl-disabled-bg",
        theme.controls.disabled_bg,
    );
    push_rgb(&mut props, "--s-ctrl-primary-bg", theme.controls.primary_bg);
    push_rgb(
        &mut props,
        "--s-ctrl-primary-highlight",
        theme.controls.primary_highlight,
    );
    push_rgb(
        &mut props,
        "--s-ctrl-primary-active",
        theme.controls.primary_active,
    );
    push_rgb(
        &mut props,
        "--s-ctrl-primary-ink",
        theme.controls.primary_ink,
    );

    // Semantic tones
    push_triplet(&mut props, "accent", theme.tones.accent);
    push_triplet(&mut props, "success", theme.tones.success);
    push_triplet(&mut props, "warning", theme.tones.warning);
    push_triplet(&mut props, "danger", theme.tones.danger);
    push_triplet(&mut props, "info", theme.tones.info);

    // Diff palette
    push_rgb(&mut props, "--s-diff-add-fg", theme.diff.added_fg);
    push_rgb(&mut props, "--s-diff-add-bg", theme.diff.added_bg);
    push_rgb(&mut props, "--s-diff-add-em", theme.diff.added_emphasis);
    push_rgb(&mut props, "--s-diff-rem-fg", theme.diff.removed_fg);
    push_rgb(&mut props, "--s-diff-rem-bg", theme.diff.removed_bg);
    push_rgb(&mut props, "--s-diff-rem-em", theme.diff.removed_emphasis);

    // Data visualization series (8 categorical OKLCH colors)
    const VIZ_NAMES: [&str; 8] = [
        "--s-viz-0",
        "--s-viz-1",
        "--s-viz-2",
        "--s-viz-3",
        "--s-viz-4",
        "--s-viz-5",
        "--s-viz-6",
        "--s-viz-7",
    ];
    for (name, rgb) in VIZ_NAMES.into_iter().zip(theme.dataviz.series) {
        push_rgb(&mut props, name, rgb);
    }

    // Syntax palette (8 distinct roles)
    push_rgb(&mut props, "--s-syn-keyword", theme.syntax.keyword);
    push_rgb(&mut props, "--s-syn-type", theme.syntax.ty);
    push_rgb(&mut props, "--s-syn-function", theme.syntax.function);
    push_rgb(&mut props, "--s-syn-string", theme.syntax.string);
    push_rgb(&mut props, "--s-syn-number", theme.syntax.number);
    push_rgb(&mut props, "--s-syn-comment", theme.syntax.comment);
    push_rgb(&mut props, "--s-syn-attribute", theme.syntax.attribute);
    push_rgb(&mut props, "--s-syn-macro", theme.syntax.macro_name);

    // Font families
    props.push((
        "--s-font-sans",
        String::from(
            "ui-sans-serif,system-ui,-apple-system,BlinkMacSystemFont,\"Segoe UI\",Roboto,Helvetica,Arial,sans-serif",
        ),
    ));
    props.push((
        "--s-font-mono",
        String::from(
            "ui-monospace,SFMono-Regular,\"SF Mono\",Menlo,Consolas,\"Liberation Mono\",monospace",
        ),
    ));

    // Typography roles (calibrated to 0.875rem = 14px studio body base)
    const TYPE_VARS: [(TypeRole, &str, &str, &str, &str); 7] = [
        (
            TypeRole::Title1,
            "--s-type-title1-size",
            "--s-type-title1-weight",
            "--s-type-title1-lh",
            "--s-type-title1-track",
        ),
        (
            TypeRole::Title2,
            "--s-type-title2-size",
            "--s-type-title2-weight",
            "--s-type-title2-lh",
            "--s-type-title2-track",
        ),
        (
            TypeRole::Title3,
            "--s-type-title3-size",
            "--s-type-title3-weight",
            "--s-type-title3-lh",
            "--s-type-title3-track",
        ),
        (
            TypeRole::Body,
            "--s-type-body-size",
            "--s-type-body-weight",
            "--s-type-body-lh",
            "--s-type-body-track",
        ),
        (
            TypeRole::Label,
            "--s-type-label-size",
            "--s-type-label-weight",
            "--s-type-label-lh",
            "--s-type-label-track",
        ),
        (
            TypeRole::Caption,
            "--s-type-caption-size",
            "--s-type-caption-weight",
            "--s-type-caption-lh",
            "--s-type-caption-track",
        ),
        (
            TypeRole::Code,
            "--s-type-code-size",
            "--s-type-code-weight",
            "--s-type-code-lh",
            "--s-type-code-track",
        ),
    ];
    for (role, size_var, weight_var, lh_var, track_var) in TYPE_VARS {
        let st = theme.typography.style(role);
        push_rem(&mut props, size_var, st.size_from(BODY_BASE_REM));
        props.push((weight_var, css_weight(st.weight).to_string()));
        props.push((lh_var, format!("{:.3}", st.line_height())));
        props.push((track_var, format!("{:.4}em", st.tracking_em())));
    }

    // Spacing (2px / 0.125rem atomic grid)
    const SPACE_VARS: [(Space, &str); 8] = [
        (Space::None, "--s-space-none"),
        (Space::Xxs, "--s-space-xxs"),
        (Space::Xs, "--s-space-xs"),
        (Space::Sm, "--s-space-sm"),
        (Space::Md, "--s-space-md"),
        (Space::Lg, "--s-space-lg"),
        (Space::Xl, "--s-space-xl"),
        (Space::Xxl, "--s-space-xxl"),
    ];
    for (step, var) in SPACE_VARS {
        push_rem(&mut props, var, theme.spacing.resolve(step, SPACE_UNIT_REM));
    }

    // Radius (1px / 0.0625rem atomic grid, full -> 9999px)
    push_rem(
        &mut props,
        "--s-radius-none",
        f32::from(theme.radius.none) * RADIUS_UNIT_REM,
    );
    push_rem(
        &mut props,
        "--s-radius-xs",
        f32::from(theme.radius.xs) * RADIUS_UNIT_REM,
    );
    push_rem(
        &mut props,
        "--s-radius-sm",
        f32::from(theme.radius.sm) * RADIUS_UNIT_REM,
    );
    push_rem(
        &mut props,
        "--s-radius-md",
        f32::from(theme.radius.md) * RADIUS_UNIT_REM,
    );
    push_rem(
        &mut props,
        "--s-radius-lg",
        f32::from(theme.radius.lg) * RADIUS_UNIT_REM,
    );
    props.push(("--s-radius-full", format!("{}px", theme.radius.full)));

    // Elevation shadows (2-layer ambient + key)
    props.push(("--s-shadow-sm", format_shadow(theme.shadows.sm)));
    props.push(("--s-shadow-md", format_shadow(theme.shadows.md)));
    props.push(("--s-shadow-lg", format_shadow(theme.shadows.lg)));

    // Motion durations and cubic-Bézier easings
    push_ms(&mut props, "--s-motion-instant", theme.motion.instant_ms);
    push_ms(&mut props, "--s-motion-fast", theme.motion.fast_ms);
    push_ms(&mut props, "--s-motion-normal", theme.motion.normal_ms);
    push_ms(&mut props, "--s-motion-slow", theme.motion.slow_ms);
    props.push((
        "--s-ease-standard",
        format_cubic_bezier(theme.motion.standard),
    ));
    props.push(("--s-ease-enter", format_cubic_bezier(theme.motion.enter)));
    props.push(("--s-ease-exit", format_cubic_bezier(theme.motion.exit)));

    props
}

/// Renders the complete stylesheet (CSS custom properties + logical-property
/// component rules) pinned to a single explicit [`Theme`].
#[cfg(any(not(target_arch = "wasm32"), feature = "embedded-css"))]
#[must_use]
pub fn stylesheet(theme: &Theme) -> String {
    format!(
        ":root{{color-scheme:{};--s-density-factor:1;{}}}\n{}\n{BASE_CSS_V2}",
        theme_color_scheme(theme),
        theme_vars(theme),
        DENSITY_RULES,
    )
}

/// Renders the complete adaptive stylesheet honoring `prefers-color-scheme`,
/// `prefers-contrast: more`, explicit `data-theme="dark|light"`,
/// `data-contrast="high"`, and `data-density="compact|default|comfortable"`.
#[cfg(any(not(target_arch = "wasm32"), feature = "embedded-css"))]
#[must_use]
pub fn adaptive_stylesheet() -> String {
    format!(
        ":root{{color-scheme:light;--s-density-factor:1;{light}}}\n\
         @media (prefers-color-scheme:dark){{:root:not([data-theme=\"light\"]){{color-scheme:dark;{dark}}}}}\n\
         @media (prefers-contrast:more){{:root:not([data-contrast=\"standard\"]){{color-scheme:light;{hc_light}}}}}\n\
         @media (prefers-color-scheme:dark) and (prefers-contrast:more){{:root:not([data-theme=\"light\"]):not([data-contrast=\"standard\"]){{color-scheme:dark;{hc_dark}}}}}\n\
         :root[data-theme=\"light\"]{{color-scheme:light;{light}}}\n\
         :root[data-theme=\"dark\"]{{color-scheme:dark;{dark}}}\n\
         :root[data-theme=\"light\"][data-contrast=\"high\"]{{color-scheme:light;{hc_light}}}\n\
         :root[data-theme=\"dark\"][data-contrast=\"high\"]{{color-scheme:dark;{hc_dark}}}\n\
         {DENSITY_RULES}\n\
         {BASE_CSS_V2}",
        light = theme_vars(&Theme::light()),
        dark = theme_vars(&Theme::dark()),
        hc_light = theme_vars(&Theme::high_contrast_light()),
        hc_dark = theme_vars(&Theme::high_contrast_dark()),
    )
}

#[cfg(any(not(target_arch = "wasm32"), feature = "embedded-css"))]
fn theme_vars(theme: &Theme) -> String {
    let mut out = String::with_capacity(2800);
    for (name, val) in theme_css_properties(theme) {
        let _ = write!(out, "{name}:{val};");
    }
    out
}

fn push_triplet(out: &mut Vec<(&'static str, String)>, name: &str, t: ToneTriplet) {
    let (solid, fg, bg, border) = match name {
        "accent" => (
            "--s-tone-accent-solid",
            "--s-tone-accent-fg",
            "--s-tone-accent-bg",
            "--s-tone-accent-border",
        ),
        "success" => (
            "--s-tone-success-solid",
            "--s-tone-success-fg",
            "--s-tone-success-bg",
            "--s-tone-success-border",
        ),
        "warning" => (
            "--s-tone-warning-solid",
            "--s-tone-warning-fg",
            "--s-tone-warning-bg",
            "--s-tone-warning-border",
        ),
        "danger" => (
            "--s-tone-danger-solid",
            "--s-tone-danger-fg",
            "--s-tone-danger-bg",
            "--s-tone-danger-border",
        ),
        _ => (
            "--s-tone-info-solid",
            "--s-tone-info-fg",
            "--s-tone-info-bg",
            "--s-tone-info-border",
        ),
    };
    push_rgb(out, solid, t.solid);
    push_rgb(out, fg, t.fg);
    push_rgb(out, bg, t.bg);
    push_rgb(out, border, t.border);
}

fn push_rgb(out: &mut Vec<(&'static str, String)>, name: &'static str, rgb: Rgb) {
    out.push((name, format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)));
}

fn push_rgba(out: &mut Vec<(&'static str, String)>, name: &'static str, rgba: Rgba) {
    out.push((
        name,
        format!(
            "rgba({},{},{},{:.3})",
            rgba.0,
            rgba.1,
            rgba.2,
            rgba.alpha_f32()
        ),
    ));
}

fn push_rem(out: &mut Vec<(&'static str, String)>, name: &'static str, value: f32) {
    out.push((name, format!("{value:.4}rem")));
}

fn push_ms(out: &mut Vec<(&'static str, String)>, name: &'static str, value: u16) {
    out.push((name, format!("{value}ms")));
}

const fn css_weight(w: TypeWeight) -> u16 {
    match w {
        TypeWeight::Regular => 400,
        TypeWeight::Medium => 500,
        TypeWeight::Semibold => 600,
        TypeWeight::Bold => 700,
    }
}

fn format_shadow(shadow: ElevationShadow) -> String {
    let [a, b] = shadow.layers;
    format!(
        "0 {}px {}px {}px rgba({},{},{},{:.3}),0 {}px {}px {}px rgba({},{},{},{:.3})",
        a.offset_y,
        a.blur,
        a.spread,
        a.color.0,
        a.color.1,
        a.color.2,
        a.color.alpha_f32(),
        b.offset_y,
        b.blur,
        b.spread,
        b.color.0,
        b.color.1,
        b.color.2,
        b.color.alpha_f32(),
    )
}

fn format_cubic_bezier(curve: CubicBezier) -> String {
    let [x1, y1, x2, y2] = curve.as_f32s();
    format!("cubic-bezier({x1:.3},{y1:.3},{x2:.3},{y2:.3})")
}

#[cfg(any(not(target_arch = "wasm32"), feature = "embedded-css"))]
const DENSITY_RULES: &str = "\
:root[data-density=\"compact\"]{--s-density-factor:0.75;}\n\
:root[data-density=\"default\"]{--s-density-factor:1;}\n\
:root[data-density=\"comfortable\"]{--s-density-factor:1.25;}";

#[cfg(any(not(target_arch = "wasm32"), feature = "embedded-css"))]
const BASE_CSS_V2: &str = r#"*,*::before,*::after{box-sizing:border-box}
html{font-size:100%;background:var(--s-surface-canvas);color:var(--s-ink-body);font-family:var(--s-font-sans);line-height:var(--s-type-body-lh);-webkit-font-smoothing:antialiased;-moz-osx-font-smoothing:grayscale;text-rendering:optimizeLegibility}
body{margin:0;padding:0;font-size:var(--s-type-body-size);font-weight:var(--s-type-body-weight);letter-spacing:var(--s-type-body-track);background:var(--s-surface-canvas);color:var(--s-ink-body)}
body:has(.s-app){overflow:hidden}
code,pre,.s-type-code,.s-code,.s-inline-code{font-family:var(--s-font-mono);font-size:var(--s-type-code-size);line-height:var(--s-type-code-lh);letter-spacing:var(--s-type-code-track)}
:focus-visible{outline:2px solid var(--s-border-focus);outline-offset:2px}
a,.s-link{color:var(--s-tone-accent-fg);text-decoration:underline;text-underline-offset:0.18em;text-decoration-thickness:1px;transition:color var(--s-motion-fast) var(--s-ease-standard)}
a:hover,.s-link:hover{color:var(--s-ink-primary)}
.sr-only{position:absolute;width:1px;height:1px;padding:0;margin:-1px;overflow:hidden;clip-path:inset(50%);white-space:nowrap;border:0}
.s-empty{display:none}
.s-memo{display:contents}
.s-num{font-variant-numeric:tabular-nums}
.s-skip-link{position:fixed;inset-block-start:var(--s-space-sm);inset-inline-start:var(--s-space-sm);z-index:100;padding-block:var(--s-space-xs);padding-inline:var(--s-space-md);background:var(--s-ctrl-primary-bg);color:var(--s-ctrl-primary-ink);border-radius:var(--s-radius-sm);text-decoration:none;font-weight:600;transform:translateY(-200%);transition:transform var(--s-motion-fast) var(--s-ease-enter)}
.s-skip-link:focus{transform:translateY(0)}

/* Static document wrapper */
.s-doc-page{display:grid;grid-template-columns:minmax(11rem,14rem) minmax(0,1fr);gap:var(--s-space-xl);max-width:82rem;margin-inline:auto;padding-block:var(--s-space-xl);padding-inline:var(--s-space-lg)}
.s-doc-page.s-doc-no-toc{grid-template-columns:minmax(0,56rem);justify-content:center}
.s-doc-main{min-inline-size:0;display:flex;flex-direction:column;gap:var(--s-space-md)}
@media (max-width:56rem){.s-doc-page{grid-template-columns:minmax(0,1fr)}}
.s-toc{position:sticky;inset-block-start:var(--s-space-lg);align-self:start;display:flex;flex-direction:column;gap:var(--s-space-xxs);font-size:var(--s-type-caption-size);padding-inline-end:var(--s-space-md);border-inline-end:1px solid var(--s-border-subtle)}
.s-toc-title{margin-block:0 var(--s-space-xs);font-size:var(--s-type-caption-size);font-weight:600;color:var(--s-ink-muted);text-transform:uppercase;letter-spacing:0.05em}
.s-toc-link{color:var(--s-ink-muted);text-decoration:none;padding-block:var(--s-space-xxs);padding-inline:var(--s-space-xs);border-radius:var(--s-radius-xs);transition:color var(--s-motion-fast) var(--s-ease-standard),background-color var(--s-motion-fast) var(--s-ease-standard)}
.s-toc-link:hover{color:var(--s-ink-primary);background:var(--s-ctrl-highlight)}
.s-toc-link.s-toc-sub{padding-inline-start:var(--s-space-md)}

/* Full-bleed application Shell */
.s-app{display:flex;flex-direction:column;min-block-size:100dvh;block-size:100dvh;inline-size:100%;overflow:hidden;background:var(--s-surface-canvas);color:var(--s-ink-body)}
.s-chrome{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:var(--s-space-sm) var(--s-space-md);padding-block:calc(var(--s-space-sm) * var(--s-density-factor));padding-inline:var(--s-space-md);background:var(--s-surface-base);border-block-end:1px solid var(--s-border-subtle);z-index:20;flex-shrink:0}
.s-breadcrumbs ol{display:flex;align-items:center;flex-wrap:wrap;gap:var(--s-space-xs);list-style:none;margin:0;padding:0;font-size:var(--s-type-label-size)}
.s-breadcrumbs li{display:inline-flex;align-items:center;gap:var(--s-space-xs)}
.s-breadcrumb-sep{color:var(--s-ink-muted);user-select:none}
.s-breadcrumb-btn{background:transparent;border:none;padding-block:var(--s-space-xxs);padding-inline:var(--s-space-xs);border-radius:var(--s-radius-xs);color:var(--s-ink-muted);font:inherit;cursor:pointer;transition:color var(--s-motion-fast) var(--s-ease-standard),background-color var(--s-motion-fast) var(--s-ease-standard)}
.s-breadcrumb-btn:hover{color:var(--s-ink-primary);background:var(--s-ctrl-highlight)}
.s-breadcrumb-current{color:var(--s-ink-primary);font-weight:600;padding-block:var(--s-space-xxs);padding-inline:var(--s-space-xs)}
.s-workspace-wrap{display:flex;flex-direction:column;flex:1 1 0%;min-block-size:0;min-inline-size:0;container-type:inline-size;container-name:surco-workspace}
.s-workspace{display:grid;flex:1 1 0%;min-block-size:0;min-inline-size:0;background:var(--s-surface-canvas)}
.s-workspace.s-panes-1{grid-template-columns:minmax(0,1fr)}
.s-workspace.s-panes-2l{grid-template-columns:var(--s-pane-left-w,17rem) minmax(0,1fr)}
.s-workspace.s-panes-2r{grid-template-columns:minmax(0,1fr) var(--s-pane-right-w,17rem)}
.s-workspace.s-panes-3{grid-template-columns:var(--s-pane-left-w,17rem) minmax(0,1fr) var(--s-pane-right-w,17rem)}
.s-workspace.s-left-narrow{--s-pane-left-w:14rem}
.s-workspace.s-left-std{--s-pane-left-w:17rem}
.s-workspace.s-left-wide{--s-pane-left-w:22rem}
.s-workspace.s-right-narrow{--s-pane-right-w:14rem}
.s-workspace.s-right-std{--s-pane-right-w:17rem}
.s-workspace.s-right-wide{--s-pane-right-w:22rem}
@container surco-workspace (max-width:64rem){.s-workspace.s-panes-3{grid-template-columns:var(--s-pane-left-w,15rem) minmax(0,1fr)}.s-workspace.s-panes-3 .s-pane-right{grid-column:1 / -1;border-inline-start:none;border-block-start:1px solid var(--s-border-subtle);max-block-size:40dvh}}
@container surco-workspace (max-width:44rem){.s-workspace.s-panes-2l,.s-workspace.s-panes-2r,.s-workspace.s-panes-3{grid-template-columns:minmax(0,1fr);grid-auto-rows:minmax(0,auto);overflow-y:auto}.s-pane-left,.s-pane-right{border-inline:none;border-block-end:1px solid var(--s-border-subtle);max-block-size:35dvh}}
.s-pane{display:flex;flex-direction:column;min-block-size:0;min-inline-size:0;overflow:auto;padding-block:var(--s-space-md);padding-inline:var(--s-space-md)}
.s-pane-left{background:var(--s-surface-subtle);border-inline-end:1px solid var(--s-border-subtle)}
.s-pane-primary{background:var(--s-surface-base)}
.s-pane-right{background:var(--s-surface-subtle);border-inline-start:1px solid var(--s-border-subtle)}
.s-pane-title{margin-block:0 var(--s-space-sm);font-size:var(--s-type-caption-size);font-weight:600;color:var(--s-ink-muted);text-transform:uppercase;letter-spacing:0.05em}
.s-footer{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:var(--s-space-sm);padding-block:calc(var(--s-space-xs) * var(--s-density-factor));padding-inline:var(--s-space-md);background:var(--s-surface-base);border-block-start:1px solid var(--s-border-subtle);font-size:var(--s-type-caption-size);color:var(--s-ink-muted);flex-shrink:0}

/* Layout primitives */
.s-stack{display:flex;min-inline-size:0}
.s-axis-v{flex-direction:column}
.s-axis-h{flex-direction:row}
.s-wrap{flex-wrap:wrap}
.s-align-start{align-items:flex-start}
.s-align-center{align-items:center}
.s-align-end{align-items:flex-end}
.s-align-stretch{align-items:stretch}
.s-align-baseline{align-items:baseline}
.s-justify-start{justify-content:flex-start}
.s-justify-center{justify-content:center}
.s-justify-end{justify-content:flex-end}
.s-justify-between{justify-content:space-between}
.s-justify-around{justify-content:space-around}
.s-gap-none{gap:var(--s-space-none)}
.s-gap-xxs{gap:var(--s-space-xxs)}
.s-gap-xs{gap:var(--s-space-xs)}
.s-gap-sm{gap:var(--s-space-sm)}
.s-gap-md{gap:var(--s-space-md)}
.s-gap-lg{gap:var(--s-space-lg)}
.s-gap-xl{gap:var(--s-space-xl)}
.s-gap-xxl{gap:var(--s-space-xxl)}
.s-pad-none{padding:var(--s-space-none)}
.s-pad-xxs{padding:var(--s-space-xxs)}
.s-pad-xs{padding:var(--s-space-xs)}
.s-pad-sm{padding:var(--s-space-sm)}
.s-pad-md{padding:var(--s-space-md)}
.s-pad-lg{padding:var(--s-space-lg)}
.s-pad-xl{padding:var(--s-space-xl)}
.s-pad-xxl{padding:var(--s-space-xxl)}
.s-flex-fixed{flex:0 0 auto;min-inline-size:0}
.s-flex-grow{flex:var(--s-flex-grow,1) 1 0%;min-inline-size:0;min-block-size:0}
.s-spacer{flex:1 1 auto;min-inline-size:var(--s-space-xs);min-block-size:var(--s-space-xs)}
.s-grid{display:grid;min-inline-size:0}
.s-grid-fixed{grid-template-columns:repeat(var(--s-grid-cols,2),minmax(0,1fr))}
.s-grid-resp-sm{grid-template-columns:repeat(auto-fit,minmax(min(100%,11rem),1fr))}
.s-grid-resp-md{grid-template-columns:repeat(auto-fit,minmax(min(100%,16rem),1fr))}
.s-grid-resp-lg{grid-template-columns:repeat(auto-fit,minmax(min(100%,22rem),1fr))}
.s-grid-item{min-inline-size:0}

/* Split */
.s-split-wrap{display:flex;flex-direction:column;inline-size:100%;min-block-size:0;min-inline-size:0;container-type:inline-size;container-name:surco-split}
.s-split{display:grid;flex:1 1 auto;inline-size:100%;min-block-size:0;min-inline-size:0;gap:var(--s-space-sm)}
.s-split-h{grid-template-columns:minmax(0,var(--s-split-primary,50%)) minmax(0,1fr)}
.s-split-h.s-split-resizable{grid-template-columns:minmax(0,var(--s-split-primary,50%)) auto minmax(0,1fr);gap:0}
.s-split-v{grid-template-rows:minmax(0,var(--s-split-primary,50%)) minmax(0,1fr)}
.s-split-v.s-split-resizable{grid-template-rows:minmax(0,var(--s-split-primary,50%)) auto minmax(0,1fr);gap:0}
.s-split-pane{min-block-size:0;min-inline-size:0;overflow:auto}
.s-split-handle{position:relative;background:var(--s-border-subtle);transition:background-color var(--s-motion-fast) var(--s-ease-standard);user-select:none;touch-action:none}
.s-split-h>.s-split-handle{inline-size:1px;margin-inline:var(--s-space-xs);cursor:col-resize}
.s-split-h>.s-split-handle::after{content:"";position:absolute;inset-block:0;inset-inline:-6px}
.s-split-v>.s-split-handle{block-size:1px;margin-block:var(--s-space-xs);cursor:row-resize}
.s-split-v>.s-split-handle::after{content:"";position:absolute;inset-inline:0;inset-block:-6px}
.s-split-handle:hover,.s-split-handle:active,.s-split-handle:focus-visible{background:var(--s-border-focus)}
@container surco-split (max-width:40rem){.s-split.s-collapse-medium,.s-split.s-collapse-expanded{grid-template-columns:minmax(0,1fr);grid-template-rows:auto auto;gap:var(--s-space-sm)}.s-split.s-collapse-medium>.s-split-handle,.s-split.s-collapse-expanded>.s-split-handle{display:none}}
@container surco-split (max-width:64rem){.s-split.s-collapse-expanded{grid-template-columns:minmax(0,1fr);grid-template-rows:auto auto;gap:var(--s-space-sm)}.s-split.s-collapse-expanded>.s-split-handle{display:none}}

/* Frame & ScrollArea & Divider */
.s-frame{inline-size:100%;min-inline-size:0}
.s-measure-narrow{max-inline-size:32rem;margin-inline:auto}
.s-measure-reading{max-inline-size:48rem;margin-inline:auto}
.s-measure-wide{max-inline-size:72rem;margin-inline:auto}
.s-measure-full{max-inline-size:none}
.s-measure-vp-compact{max-inline-size:24.375rem;margin-inline:auto;border:1px solid var(--s-border-default);border-radius:var(--s-radius-md);overflow:hidden}
.s-measure-vp-medium{max-inline-size:48rem;margin-inline:auto;border:1px solid var(--s-border-default);border-radius:var(--s-radius-md);overflow:hidden}
.s-measure-vp-expanded{max-inline-size:80rem;margin-inline:auto;border:1px solid var(--s-border-default);border-radius:var(--s-radius-md);overflow:hidden}
.s-drop-target{border:1px dashed var(--s-border-default);border-radius:var(--s-radius-md);transition:border-color var(--s-motion-fast) var(--s-ease-standard),background-color var(--s-motion-fast) var(--s-ease-standard)}
.s-drop-target[data-drag-over="true"]{border-color:var(--s-border-focus);background:var(--s-ctrl-selected)}
.s-scroll-area{display:flex;flex-direction:column;min-block-size:0;min-inline-size:0;flex:1 1 auto;overflow:hidden}
.s-scroll-sticky-head{position:sticky;inset-block-start:0;z-index:5;background:var(--s-surface-base);border-block-end:1px solid var(--s-border-subtle);flex-shrink:0}
.s-scroll-body{flex:1 1 auto;min-block-size:0;overflow:auto;overflow-anchor:none}
.s-scroll-sticky-foot{position:sticky;inset-block-end:0;z-index:5;background:var(--s-surface-base);border-block-start:1px solid var(--s-border-subtle);flex-shrink:0}
.s-divider{border:none;margin:0;flex-shrink:0}
.s-divider-h{block-size:1px;inline-size:100%;background:var(--s-border-subtle);margin-block:var(--s-space-sm)}
.s-divider-v{inline-size:1px;align-self:stretch;background:var(--s-border-subtle);margin-inline:var(--s-space-xs)}
.s-divider-labeled{display:flex;align-items:center;gap:var(--s-space-sm);inline-size:100%;color:var(--s-ink-muted);font-size:var(--s-type-caption-size);margin-block:var(--s-space-sm)}
.s-divider-labeled::before,.s-divider-labeled::after{content:"";flex:1 1 auto;block-size:1px;background:var(--s-border-subtle)}

/* Typography, RichText, Heading & Icons */
.s-text{margin:0;min-inline-size:0}
.s-type-title1{font-size:var(--s-type-title1-size);font-weight:var(--s-type-title1-weight);line-height:var(--s-type-title1-lh);letter-spacing:var(--s-type-title1-track);color:var(--s-ink-primary);text-wrap:balance}
.s-type-title2{font-size:var(--s-type-title2-size);font-weight:var(--s-type-title2-weight);line-height:var(--s-type-title2-lh);letter-spacing:var(--s-type-title2-track);color:var(--s-ink-primary);text-wrap:balance}
.s-type-title3{font-size:var(--s-type-title3-size);font-weight:var(--s-type-title3-weight);line-height:var(--s-type-title3-lh);letter-spacing:var(--s-type-title3-track);color:var(--s-ink-primary);text-wrap:balance}
.s-type-body{font-size:var(--s-type-body-size);font-weight:var(--s-type-body-weight);line-height:var(--s-type-body-lh);letter-spacing:var(--s-type-body-track)}
.s-type-label{font-size:var(--s-type-label-size);font-weight:var(--s-type-label-weight);line-height:var(--s-type-label-lh);letter-spacing:var(--s-type-label-track);color:var(--s-ink-primary)}
.s-type-caption{font-size:var(--s-type-caption-size);font-weight:var(--s-type-caption-weight);line-height:var(--s-type-caption-lh);letter-spacing:var(--s-type-caption-track);color:var(--s-ink-muted)}
.s-wrap-wrap{overflow-wrap:anywhere}
.s-wrap-nowrap{white-space:nowrap}
.s-wrap-truncate{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.s-inline-code{background:var(--s-surface-subtle);border:1px solid var(--s-border-subtle);border-radius:var(--s-radius-xs);padding-block:0.05rem;padding-inline:0.3rem}
.s-heading{display:flex;align-items:flex-start;justify-content:space-between;gap:var(--s-space-md);min-inline-size:0}
.s-heading-main{display:flex;flex-direction:column;gap:var(--s-space-xxs);min-inline-size:0}
.s-heading-title{margin:0}
.s-heading-sub{color:var(--s-ink-muted);font-size:var(--s-type-caption-size)}
.s-heading-trail{flex-shrink:0;display:inline-flex;align-items:center;gap:var(--s-space-xs)}
.s-icon{display:inline-block;flex-shrink:0;vertical-align:middle}
.s-icon-sm{inline-size:0.875rem;block-size:0.875rem}
.s-icon-md{inline-size:1rem;block-size:1rem}
.s-icon-lg{inline-size:1.25rem;block-size:1.25rem}

/* Tones, fills, syntax & inline diffs */
.s-tone-default{color:var(--s-ink-body)}
.s-tone-strong{color:var(--s-ink-primary);font-weight:600}
.s-tone-muted{color:var(--s-ink-muted)}
.s-tone-accent{color:var(--s-tone-accent-fg)}
.s-tone-success{color:var(--s-tone-success-fg)}
.s-tone-warning{color:var(--s-tone-warning-fg)}
.s-tone-danger{color:var(--s-tone-danger-fg)}
.s-tone-info{color:var(--s-tone-info-fg)}
.s-bg-selected{background:var(--s-ctrl-selected);border-radius:var(--s-radius-xs);padding-inline:0.15rem}
.s-bg-subtle{background:var(--s-surface-subtle);border-radius:var(--s-radius-xs);padding-inline:0.15rem}
.s-bg-tone-default{background:var(--s-surface-subtle);border-radius:var(--s-radius-xs);padding-inline:0.15rem}
.s-bg-tone-strong{background:var(--s-surface-raised);border-radius:var(--s-radius-xs);padding-inline:0.15rem}
.s-bg-tone-muted{background:var(--s-surface-subtle);border-radius:var(--s-radius-xs);padding-inline:0.15rem}
.s-bg-tone-accent{background:var(--s-tone-accent-bg);border-radius:var(--s-radius-xs);padding-inline:0.15rem}
.s-bg-tone-success{background:var(--s-tone-success-bg);border-radius:var(--s-radius-xs);padding-inline:0.15rem}
.s-bg-tone-warning{background:var(--s-tone-warning-bg);border-radius:var(--s-radius-xs);padding-inline:0.15rem}
.s-bg-tone-danger{background:var(--s-tone-danger-bg);border-radius:var(--s-radius-xs);padding-inline:0.15rem}
.s-bg-tone-info{background:var(--s-tone-info-bg);border-radius:var(--s-radius-xs);padding-inline:0.15rem}
.s-bg-diff-add,.s-diff-run-add{background:var(--s-diff-add-em);color:var(--s-diff-add-fg);border-radius:var(--s-radius-xs)}
.s-bg-diff-rem,.s-diff-run-rem{background:var(--s-diff-rem-em);color:var(--s-diff-rem-fg);border-radius:var(--s-radius-xs)}
.s-syn-keyword{color:var(--s-syn-keyword)}
.s-syn-type{color:var(--s-syn-type)}
.s-syn-function{color:var(--s-syn-function)}
.s-syn-string{color:var(--s-syn-string)}
.s-syn-number{color:var(--s-syn-number)}
.s-syn-comment{color:var(--s-syn-comment);font-style:italic}
.s-syn-attribute{color:var(--s-syn-attribute)}
.s-syn-macro{color:var(--s-syn-macro)}

/* Tone boxes (Callouts, Badges, Notices) */
.s-tone-box-default{--s-box-solid:var(--s-ink-primary);--s-box-solid-ink:var(--s-surface-base);--s-box-fg:var(--s-ink-body);--s-box-bg:var(--s-surface-subtle);--s-box-border:var(--s-border-default)}
.s-tone-box-strong{--s-box-solid:var(--s-ink-primary);--s-box-solid-ink:var(--s-surface-base);--s-box-fg:var(--s-ink-primary);--s-box-bg:var(--s-surface-raised);--s-box-border:var(--s-border-strong)}
.s-tone-box-muted{--s-box-solid:var(--s-ink-muted);--s-box-solid-ink:var(--s-surface-base);--s-box-fg:var(--s-ink-muted);--s-box-bg:var(--s-surface-subtle);--s-box-border:var(--s-border-subtle)}
.s-tone-box-accent{--s-box-solid:var(--s-tone-accent-solid);--s-box-solid-ink:var(--s-ink-inverse);--s-box-fg:var(--s-tone-accent-fg);--s-box-bg:var(--s-tone-accent-bg);--s-box-border:var(--s-tone-accent-border)}
.s-tone-box-success{--s-box-solid:var(--s-tone-success-solid);--s-box-solid-ink:var(--s-ink-inverse);--s-box-fg:var(--s-tone-success-fg);--s-box-bg:var(--s-tone-success-bg);--s-box-border:var(--s-tone-success-border)}
.s-tone-box-warning{--s-box-solid:var(--s-tone-warning-solid);--s-box-solid-ink:var(--s-ink-inverse);--s-box-fg:var(--s-tone-warning-fg);--s-box-bg:var(--s-tone-warning-bg);--s-box-border:var(--s-tone-warning-border)}
.s-tone-box-danger{--s-box-solid:var(--s-tone-danger-solid);--s-box-solid-ink:var(--s-ink-inverse);--s-box-fg:var(--s-tone-danger-fg);--s-box-bg:var(--s-tone-danger-bg);--s-box-border:var(--s-tone-danger-border)}
.s-tone-box-info{--s-box-solid:var(--s-tone-info-solid);--s-box-solid-ink:var(--s-ink-inverse);--s-box-fg:var(--s-tone-info-fg);--s-box-bg:var(--s-tone-info-bg);--s-box-border:var(--s-tone-info-border)}
.s-tone-fill-default{background:var(--s-ink-muted)}
.s-tone-fill-strong{background:var(--s-ink-primary)}
.s-tone-fill-muted{background:var(--s-border-strong)}
.s-tone-fill-accent{background:var(--s-tone-accent-solid)}
.s-tone-fill-success{background:var(--s-tone-success-solid)}
.s-tone-fill-warning{background:var(--s-tone-warning-solid)}
.s-tone-fill-danger{background:var(--s-tone-danger-solid)}
.s-tone-fill-info{background:var(--s-tone-info-solid)}

/* Card */
.s-card{display:flex;flex-direction:column;border-radius:var(--s-radius-md);min-inline-size:0;transition:border-color var(--s-motion-fast) var(--s-ease-standard),background-color var(--s-motion-fast) var(--s-ease-standard),box-shadow var(--s-motion-fast) var(--s-ease-standard)}
.s-card-bordered{background:var(--s-surface-base);border:1px solid var(--s-border-default)}
.s-card-subtle{background:var(--s-surface-subtle);border:1px solid var(--s-border-subtle)}
.s-card-raised{background:var(--s-surface-raised);border:1px solid var(--s-border-default);box-shadow:var(--s-shadow-sm)}
.s-card-accent{background:var(--s-box-bg,var(--s-surface-subtle));border:1px solid var(--s-box-border,var(--s-border-default))}
.s-card-plain{background:transparent;border:none}
.s-card-interactive{cursor:pointer;user-select:none}
.s-card-interactive:hover:not(.s-disabled){background:var(--s-ctrl-highlight);border-color:var(--s-border-strong)}
.s-card-interactive:active:not(.s-disabled){background:var(--s-ctrl-active)}
.s-card.s-selected{background:var(--s-ctrl-selected);border-color:var(--s-ctrl-selected-border)}
.s-card-header{padding-block-end:var(--s-space-sm);margin-block-end:var(--s-space-sm);border-block-end:1px solid var(--s-border-subtle)}
.s-card-body{min-inline-size:0;flex:1 1 auto}
.s-card-footer{padding-block-start:var(--s-space-sm);margin-block-start:var(--s-space-sm);border-block-start:1px solid var(--s-border-subtle)}

/* Disclosure */
.s-disclosure{border:1px solid var(--s-border-default);border-radius:var(--s-radius-md);background:var(--s-surface-base);overflow:hidden}
.s-disclosure-summary{display:flex;align-items:center;gap:var(--s-space-xs);padding-block:calc(var(--s-space-sm) * var(--s-density-factor));padding-inline:var(--s-space-md);font-weight:500;color:var(--s-ink-primary);cursor:pointer;list-style:none;user-select:none;transition:background-color var(--s-motion-fast) var(--s-ease-standard)}
.s-disclosure-summary::-webkit-details-marker{display:none}
.s-disclosure-summary:hover{background:var(--s-ctrl-highlight)}
.s-disclosure-summary:active{background:var(--s-ctrl-active)}
.s-disclosure-chevron{transition:transform var(--s-motion-fast) var(--s-ease-standard);color:var(--s-ink-muted)}
.s-disclosure[open]>.s-disclosure-summary .s-disclosure-chevron{transform:rotate(90deg)}
.s-disclosure-body{padding-block:var(--s-space-sm) var(--s-space-md);padding-inline:var(--s-space-md);border-block-start:1px solid var(--s-border-subtle)}
.s-disclosure.s-disabled .s-disclosure-summary{color:var(--s-ink-disabled);background:var(--s-ctrl-disabled-bg);cursor:not-allowed}

/* Tabs */
.s-tabs{display:flex;flex-direction:column;gap:var(--s-space-md);min-inline-size:0}
.s-tablist{display:flex;align-items:center;gap:var(--s-space-xs);overflow-x:auto;scrollbar-width:thin}
.s-tabs-underline .s-tablist{border-block-end:1px solid var(--s-border-subtle);gap:var(--s-space-sm)}
.s-tabs-segmented .s-tablist{display:inline-flex;align-self:flex-start;padding:var(--s-space-xxs);background:var(--s-surface-subtle);border:1px solid var(--s-border-subtle);border-radius:var(--s-radius-md);gap:var(--s-space-xxs)}
.s-tab{position:relative;display:inline-flex;align-items:center;gap:var(--s-space-xs);padding-block:calc(var(--s-space-xs) * var(--s-density-factor));padding-inline:var(--s-space-sm);border:none;background:transparent;color:var(--s-ink-muted);font:inherit;font-size:var(--s-type-label-size);font-weight:500;cursor:pointer;user-select:none;white-space:nowrap;border-radius:var(--s-radius-sm);transition:color var(--s-motion-fast) var(--s-ease-standard),background-color var(--s-motion-fast) var(--s-ease-standard)}
.s-tab:hover:not(:disabled){color:var(--s-ink-primary);background:var(--s-ctrl-highlight)}
.s-tab:active:not(:disabled){background:var(--s-ctrl-active)}
.s-tab:disabled{color:var(--s-ink-disabled);cursor:not-allowed}
.s-tabs-underline .s-tab{border-radius:var(--s-radius-xs) var(--s-radius-xs) 0 0;padding-block-end:calc(var(--s-space-sm) * var(--s-density-factor))}
.s-tabs-underline .s-tab[aria-selected="true"]{color:var(--s-ink-primary);font-weight:600}
.s-tabs-underline .s-tab[aria-selected="true"]::after{content:"";position:absolute;inset-block-end:0;inset-inline:0;block-size:2px;background:var(--s-tone-accent-solid)}
.s-tabs-segmented .s-tab[aria-selected="true"]{background:var(--s-surface-base);color:var(--s-ink-primary);font-weight:600;box-shadow:var(--s-shadow-sm)}
.s-tabpanel{min-inline-size:0}

/* Callout */
.s-callout{display:flex;align-items:flex-start;gap:var(--s-space-sm);padding-block:var(--s-space-sm);padding-inline:var(--s-space-md);background:var(--s-box-bg);border:1px solid var(--s-box-border);border-inline-start:3px solid var(--s-box-solid);border-radius:var(--s-radius-md);color:var(--s-ink-body)}
.s-callout-icon{color:var(--s-box-fg);margin-block-start:0.125rem;flex-shrink:0}
.s-callout-content{display:flex;flex-direction:column;gap:var(--s-space-xs);flex:1 1 auto;min-inline-size:0}
.s-callout-title{color:var(--s-ink-primary);font-weight:600}
.s-callout-body{min-inline-size:0}
.s-callout-actions{display:flex;flex-wrap:wrap;gap:var(--s-space-xs);margin-block-start:var(--s-space-xxs)}
.s-callout-dismiss{background:transparent;border:none;color:var(--s-ink-muted);padding:var(--s-space-xxs);border-radius:var(--s-radius-xs);cursor:pointer;display:inline-flex;align-items:center;justify-content:center;flex-shrink:0}
.s-callout-dismiss:hover{color:var(--s-ink-primary);background:var(--s-ctrl-highlight)}

/* Button */
.s-btn{display:inline-flex;align-items:center;justify-content:center;gap:var(--s-space-xs);border:1px solid transparent;border-radius:var(--s-radius-sm);font-family:var(--s-font-sans);font-weight:500;line-height:1.25;cursor:pointer;user-select:none;white-space:nowrap;text-decoration:none;transition:background-color var(--s-motion-fast) var(--s-ease-standard),border-color var(--s-motion-fast) var(--s-ease-standard),color var(--s-motion-fast) var(--s-ease-standard),box-shadow var(--s-motion-fast) var(--s-ease-standard)}
.s-btn-sm{font-size:var(--s-type-caption-size);padding-block:calc(var(--s-space-xs) * var(--s-density-factor));padding-inline:var(--s-space-sm);min-block-size:1.75rem}
.s-btn-md{font-size:var(--s-type-label-size);padding-block:calc(var(--s-space-xs) * 1.25 * var(--s-density-factor));padding-inline:var(--s-space-md);min-block-size:2.125rem}
.s-btn-lg{font-size:var(--s-type-body-size);padding-block:calc(var(--s-space-sm) * var(--s-density-factor));padding-inline:var(--s-space-lg);min-block-size:2.5rem}
.s-btn-solid{background:var(--s-btn-bg,var(--s-ctrl-primary-bg));color:var(--s-btn-ink,var(--s-ctrl-primary-ink));border-color:var(--s-btn-bg,var(--s-ctrl-primary-bg));box-shadow:var(--s-shadow-sm)}
.s-btn-solid:hover:not(:disabled):not([aria-disabled="true"]){background:var(--s-btn-hover,var(--s-ctrl-primary-highlight));border-color:var(--s-btn-hover,var(--s-ctrl-primary-highlight));filter:brightness(1.06)}
.s-btn-solid:active:not(:disabled):not([aria-disabled="true"]){background:var(--s-btn-active,var(--s-ctrl-primary-active));filter:brightness(0.94)}
.s-btn-soft{background:var(--s-box-bg,var(--s-surface-subtle));color:var(--s-box-fg,var(--s-ink-primary));border-color:transparent}
.s-btn-soft:hover:not(:disabled):not([aria-disabled="true"]){background:var(--s-ctrl-highlight);border-color:var(--s-box-border,var(--s-border-default))}
.s-btn-soft:active:not(:disabled):not([aria-disabled="true"]){background:var(--s-ctrl-active)}
.s-btn-outline{background:var(--s-surface-base);color:var(--s-box-fg,var(--s-ink-primary));border-color:var(--s-box-border,var(--s-border-default))}
.s-btn-outline:hover:not(:disabled):not([aria-disabled="true"]){background:var(--s-ctrl-highlight);border-color:var(--s-border-strong)}
.s-btn-outline:active:not(:disabled):not([aria-disabled="true"]){background:var(--s-ctrl-active)}
.s-btn-ghost{background:transparent;color:var(--s-box-fg,var(--s-ink-body));border-color:transparent}
.s-btn-ghost:hover:not(:disabled):not([aria-disabled="true"]){background:var(--s-ctrl-highlight);color:var(--s-ink-primary)}
.s-btn-ghost:active:not(:disabled):not([aria-disabled="true"]){background:var(--s-ctrl-active)}
.s-btn-tone-default{--s-btn-bg:var(--s-ctrl-primary-bg);--s-btn-hover:var(--s-ctrl-primary-highlight);--s-btn-active:var(--s-ctrl-primary-active);--s-btn-ink:var(--s-ctrl-primary-ink)}
.s-btn-tone-strong{--s-btn-bg:var(--s-ink-primary);--s-btn-hover:var(--s-ink-primary);--s-btn-active:var(--s-ink-body);--s-btn-ink:var(--s-surface-base)}
.s-btn-tone-muted{--s-btn-bg:var(--s-surface-raised);--s-btn-hover:var(--s-ctrl-highlight);--s-btn-active:var(--s-ctrl-active);--s-btn-ink:var(--s-ink-body)}
.s-btn-tone-accent{--s-btn-bg:var(--s-ctrl-primary-bg);--s-btn-hover:var(--s-ctrl-primary-highlight);--s-btn-active:var(--s-ctrl-primary-active);--s-btn-ink:var(--s-ctrl-primary-ink)}
.s-btn-tone-success{--s-btn-bg:var(--s-tone-success-solid);--s-btn-hover:var(--s-tone-success-solid);--s-btn-active:var(--s-tone-success-solid);--s-btn-ink:var(--s-ink-inverse)}
.s-btn-tone-warning{--s-btn-bg:var(--s-tone-warning-solid);--s-btn-hover:var(--s-tone-warning-solid);--s-btn-active:var(--s-tone-warning-solid);--s-btn-ink:var(--s-ink-inverse)}
.s-btn-tone-danger{--s-btn-bg:var(--s-tone-danger-solid);--s-btn-hover:var(--s-tone-danger-solid);--s-btn-active:var(--s-tone-danger-solid);--s-btn-ink:var(--s-ink-inverse)}
.s-btn-tone-info{--s-btn-bg:var(--s-tone-info-solid);--s-btn-hover:var(--s-tone-info-solid);--s-btn-active:var(--s-tone-info-solid);--s-btn-ink:var(--s-ink-inverse)}
.s-btn:disabled,.s-btn[aria-disabled="true"]{background:var(--s-ctrl-disabled-bg);color:var(--s-ink-disabled);border-color:var(--s-border-subtle);cursor:not-allowed;box-shadow:none}
.s-btn-loading{cursor:progress}
.s-btn-hint{color:var(--s-ink-muted);font-size:var(--s-type-caption-size);margin-inline-start:var(--s-space-xxs)}
.s-copy-label{display:inline}
.s-kbd{display:inline-flex;align-items:center;justify-content:center;padding-block:0.0625rem;padding-inline:0.3125rem;border:1px solid var(--s-border-default);border-radius:var(--s-radius-xs);background:var(--s-surface-subtle);color:var(--s-ink-muted);font-family:var(--s-font-mono);font-size:var(--s-type-caption-size);font-variant-numeric:tabular-nums;line-height:1.25;user-select:none}

/* TextInput */
.s-input-wrap{position:relative;display:flex;align-items:center;inline-size:100%;min-inline-size:0}
.s-input{inline-size:100%;min-inline-size:0;font-family:var(--s-font-sans);font-size:var(--s-type-body-size);line-height:var(--s-type-body-lh);color:var(--s-ink-primary);background:var(--s-surface-base);border:1px solid var(--s-border-default);border-radius:var(--s-radius-sm);padding-block:calc(var(--s-space-xs) * 1.25 * var(--s-density-factor));padding-inline:var(--s-space-sm);transition:border-color var(--s-motion-fast) var(--s-ease-standard),box-shadow var(--s-motion-fast) var(--s-ease-standard),background-color var(--s-motion-fast) var(--s-ease-standard)}
.s-input::placeholder{color:var(--s-ink-muted);opacity:1}
.s-input:hover:not(:disabled){border-color:var(--s-border-strong)}
.s-input:focus-visible{border-color:var(--s-border-focus);outline:2px solid var(--s-border-focus);outline-offset:1px}
.s-input[aria-invalid="true"],.s-input-invalid .s-input{border-color:var(--s-tone-danger-border)}
.s-input:disabled{background:var(--s-ctrl-disabled-bg);color:var(--s-ink-disabled);border-color:var(--s-border-subtle);cursor:not-allowed}
.s-input-multiline{min-block-size:5.5rem;resize:vertical}
.s-input-wrap:has(.s-input-clear) .s-input{padding-inline-end:2rem}
.s-input-clear{position:absolute;inset-inline-end:var(--s-space-xs);background:transparent;border:none;color:var(--s-ink-muted);padding:var(--s-space-xxs);border-radius:var(--s-radius-xs);cursor:pointer;display:inline-flex;align-items:center}
.s-input-clear:hover{color:var(--s-ink-primary);background:var(--s-ctrl-highlight)}

/* Select */
.s-select-native{inline-size:100%;min-inline-size:0;font:inherit;color:var(--s-ink-primary);background:var(--s-surface-base);border:1px solid var(--s-border-default);border-radius:var(--s-radius-sm);padding-block:calc(var(--s-space-xs) * 1.25 * var(--s-density-factor));padding-inline:var(--s-space-sm);cursor:pointer;transition:border-color var(--s-motion-fast) var(--s-ease-standard)}
.s-select-native:hover:not(:disabled){border-color:var(--s-border-strong)}
.s-select-native[aria-invalid="true"]{border-color:var(--s-tone-danger-border)}
.s-select-native:disabled{background:var(--s-ctrl-disabled-bg);color:var(--s-ink-disabled);cursor:not-allowed}
.s-select-inline{display:flex;flex-wrap:wrap;gap:var(--s-space-xs)}
.s-chip{display:inline-flex;align-items:center;gap:var(--s-space-xs);padding-block:calc(var(--s-space-xs) * var(--s-density-factor));padding-inline:var(--s-space-sm);border:1px solid var(--s-border-default);border-radius:var(--s-radius-full);background:var(--s-surface-base);color:var(--s-ink-body);font:inherit;font-size:var(--s-type-label-size);cursor:pointer;user-select:none;transition:background-color var(--s-motion-fast) var(--s-ease-standard),border-color var(--s-motion-fast) var(--s-ease-standard),color var(--s-motion-fast) var(--s-ease-standard)}
.s-chip:hover:not(:disabled){background:var(--s-ctrl-highlight);border-color:var(--s-border-strong);color:var(--s-ink-primary)}
.s-chip:active:not(:disabled){background:var(--s-ctrl-active)}
.s-chip[aria-checked="true"]{background:var(--s-ctrl-selected);border-color:var(--s-ctrl-selected-border);color:var(--s-ink-primary);font-weight:600}
.s-chip:disabled{background:var(--s-ctrl-disabled-bg);color:var(--s-ink-disabled);border-color:var(--s-border-subtle);cursor:not-allowed}
.s-select-searchable{display:flex;flex-direction:column;gap:var(--s-space-xs);min-inline-size:0}
.s-select-filter{inline-size:100%}
.s-select-list{display:flex;flex-direction:column;gap:var(--s-space-xxs);padding:var(--s-space-xs);border:1px solid var(--s-border-default);border-radius:var(--s-radius-md);background:var(--s-surface-base);max-block-size:16rem;overflow-y:auto}
.s-select-group-label{padding-block:var(--s-space-xs) var(--s-space-xxs);padding-inline:var(--s-space-sm);font-size:var(--s-type-caption-size);font-weight:600;color:var(--s-ink-muted);text-transform:uppercase;letter-spacing:0.04em}
.s-select-option{display:flex;align-items:center;gap:var(--s-space-sm);inline-size:100%;text-align:start;padding-block:calc(var(--s-space-xs) * var(--s-density-factor));padding-inline:var(--s-space-sm);border:1px solid transparent;border-radius:var(--s-radius-sm);background:transparent;color:var(--s-ink-body);font:inherit;cursor:pointer;user-select:none;transition:background-color var(--s-motion-fast) var(--s-ease-standard)}
.s-select-option:hover:not(:disabled){background:var(--s-ctrl-highlight);color:var(--s-ink-primary)}
.s-select-option:active:not(:disabled){background:var(--s-ctrl-active)}
.s-select-option[aria-selected="true"]{background:var(--s-ctrl-selected);border-color:var(--s-ctrl-selected-border);color:var(--s-ink-primary);font-weight:500}
.s-select-option:disabled{color:var(--s-ink-disabled);cursor:not-allowed}
.s-select-option-body{display:flex;flex-direction:column;min-inline-size:0;flex:1 1 auto}
.s-select-option-desc{font-size:var(--s-type-caption-size);color:var(--s-ink-muted)}

/* Toggle (Switch & Checkbox) */
.s-toggle-wrap{display:flex;flex-direction:column;gap:var(--s-space-xxs)}
.s-toggle{display:inline-flex;align-items:center;gap:var(--s-space-sm);cursor:pointer;user-select:none;color:var(--s-ink-primary)}
.s-toggle-wrap.s-disabled .s-toggle{color:var(--s-ink-disabled);cursor:not-allowed}
.s-toggle-input{flex:0 0 auto;margin:0;cursor:pointer}
.s-toggle-switch{appearance:none;-webkit-appearance:none;position:relative;inline-size:2.25rem;block-size:1.25rem;border-radius:var(--s-radius-full);background:var(--s-surface-subtle);border:1px solid var(--s-border-strong);transition:background-color var(--s-motion-fast) var(--s-ease-standard),border-color var(--s-motion-fast) var(--s-ease-standard)}
.s-toggle-switch::after{content:"";position:absolute;inset-block-start:0.125rem;inset-inline-start:0.125rem;inline-size:0.875rem;block-size:0.875rem;border-radius:var(--s-radius-full);background:var(--s-ink-muted);transition:inset-inline-start var(--s-motion-fast) var(--s-ease-standard),background-color var(--s-motion-fast) var(--s-ease-standard)}
.s-toggle-switch:hover:not(:disabled){border-color:var(--s-border-focus)}
.s-toggle-switch:checked{background:var(--s-ctrl-primary-bg);border-color:var(--s-ctrl-primary-bg)}
.s-toggle-switch:checked::after{inset-inline-start:1.125rem;background:var(--s-ctrl-primary-ink)}
.s-toggle-switch:disabled{background:var(--s-ctrl-disabled-bg);border-color:var(--s-border-subtle);cursor:not-allowed}
.s-toggle-checkbox{inline-size:1rem;block-size:1rem;accent-color:var(--s-ctrl-primary-bg);border-radius:var(--s-radius-xs)}
.s-toggle-checkbox:disabled{cursor:not-allowed}
.s-toggle-invalid .s-toggle-switch,.s-toggle-invalid .s-toggle-checkbox{outline:1px solid var(--s-tone-danger-border)}
.s-toggle-desc{padding-inline-start:calc(2.25rem + var(--s-space-sm));font-size:var(--s-type-caption-size);color:var(--s-ink-muted)}

/* Menu */
.s-menu{display:flex;flex-direction:column;gap:var(--s-space-xxs);padding:var(--s-space-xs);min-inline-size:12rem;background:var(--s-surface-overlay);border:1px solid var(--s-border-default);border-radius:var(--s-radius-md);box-shadow:var(--s-shadow-md)}
.s-menu-item{display:flex;align-items:center;gap:var(--s-space-sm);inline-size:100%;text-align:start;padding-block:calc(var(--s-space-xs) * var(--s-density-factor));padding-inline:var(--s-space-sm);border:none;border-radius:var(--s-radius-sm);background:transparent;color:var(--s-ink-body);font:inherit;font-size:var(--s-type-label-size);cursor:pointer;user-select:none;transition:background-color var(--s-motion-fast) var(--s-ease-standard),color var(--s-motion-fast) var(--s-ease-standard)}
.s-menu-item:hover:not(:disabled){background:var(--s-ctrl-highlight);color:var(--s-ink-primary)}
.s-menu-item:active:not(:disabled){background:var(--s-ctrl-active)}
.s-menu-item:disabled{color:var(--s-ink-disabled);cursor:not-allowed}
.s-menu-item-label{flex:1 1 auto;min-inline-size:0}
.s-menu-sep{border:none;block-size:1px;background:var(--s-border-subtle);margin-block:var(--s-space-xs)}
.s-menu-group{display:flex;flex-direction:column;gap:var(--s-space-xxs)}
.s-menu-group-label{padding-block:var(--s-space-xs) var(--s-space-xxs);padding-inline:var(--s-space-sm);font-size:var(--s-type-caption-size);font-weight:600;color:var(--s-ink-muted)}

/* Badge */
.s-badge{display:inline-flex;align-items:center;gap:var(--s-space-xs);padding-block:0.125rem;padding-inline:0.5rem;border-radius:var(--s-radius-full);font-size:var(--s-type-caption-size);font-weight:500;line-height:1.35;font-variant-numeric:tabular-nums;white-space:nowrap;border:1px solid transparent}
.s-badge-solid{background:var(--s-box-solid);color:var(--s-box-solid-ink,var(--s-ink-inverse));border-color:var(--s-box-solid)}
.s-badge-soft{background:var(--s-box-bg);color:var(--s-box-fg);border-color:transparent}
.s-badge-outline{background:transparent;color:var(--s-box-fg);border-color:var(--s-box-border)}
.s-badge-dot{inline-size:0.4375rem;block-size:0.4375rem;border-radius:var(--s-radius-full);background:currentColor;flex-shrink:0}
.s-badge-remove{background:transparent;border:none;color:currentColor;padding:0;margin-inline-start:var(--s-space-xxs);cursor:pointer;display:inline-flex;align-items:center;border-radius:var(--s-radius-full)}
.s-badge-remove:hover{opacity:0.75}

/* DataTable */
.s-table-wrap{inline-size:100%;overflow-x:auto;border:1px solid var(--s-border-subtle);border-radius:var(--s-radius-md);background:var(--s-surface-base);overflow-anchor:none}
.s-table-sticky{max-block-size:100%;overflow-y:auto}
.s-table{inline-size:100%;border-collapse:collapse;font-size:var(--s-type-body-size)}
.s-table th,.s-table td{padding-block:calc(var(--s-space-xs) * 1.25 * var(--s-density-factor));padding-inline:var(--s-space-sm);border-block-end:1px solid var(--s-border-subtle);vertical-align:middle}
.s-table thead th{background:var(--s-surface-subtle);color:var(--s-ink-muted);font-size:var(--s-type-caption-size);font-weight:600;text-transform:uppercase;letter-spacing:0.04em;white-space:nowrap}
.s-table-sticky thead th{position:sticky;inset-block-start:0;z-index:4}
.s-table tbody tr:last-child td{border-block-end:none}
.s-table-row{transition:background-color var(--s-motion-fast) var(--s-ease-standard)}
.s-table-row:hover:not(.s-disabled){background:var(--s-ctrl-highlight)}
.s-table-row.s-selected{background:var(--s-ctrl-selected)}
.s-table-row.s-disabled{color:var(--s-ink-disabled)}
.s-table-spacer td{padding:0;border:none}
.s-align-l{text-align:start}
.s-align-c{text-align:center}
.s-align-r{text-align:end;font-variant-numeric:tabular-nums}
.s-sort-btn{display:inline-flex;align-items:center;gap:var(--s-space-xxs);background:transparent;border:none;color:inherit;font:inherit;text-transform:inherit;letter-spacing:inherit;cursor:pointer;padding:0;user-select:none}
.s-sort-btn:hover{color:var(--s-ink-primary)}

/* List & Tree */
.s-list{display:flex;flex-direction:column;gap:var(--s-space-xxs);min-inline-size:0;overflow-anchor:none}
.s-list-item{display:flex;align-items:center;padding-block:calc(var(--s-space-xs) * 1.25 * var(--s-density-factor));padding-inline:var(--s-space-sm);border-radius:var(--s-radius-sm);border:1px solid transparent;cursor:pointer;user-select:none;transition:background-color var(--s-motion-fast) var(--s-ease-standard),border-color var(--s-motion-fast) var(--s-ease-standard)}
.s-list-item:hover:not(.s-disabled){background:var(--s-ctrl-highlight)}
.s-list-item:active:not(.s-disabled){background:var(--s-ctrl-active)}
.s-list-item.s-selected{background:var(--s-ctrl-selected);border-color:var(--s-ctrl-selected-border)}
.s-list-item.s-disabled{color:var(--s-ink-disabled);cursor:not-allowed}
.s-virtual-spacer{flex:0 0 auto;pointer-events:none}
.s-tree{list-style:none;margin:0;padding:0;display:flex;flex-direction:column;gap:var(--s-space-xxs)}
.s-tree-group{list-style:none;margin:0;padding-inline-start:var(--s-space-lg);display:flex;flex-direction:column;gap:var(--s-space-xxs)}
.s-tree-node{display:flex;flex-direction:column}
.s-tree-row{display:flex;align-items:center;gap:var(--s-space-xs);padding-block:calc(var(--s-space-xs) * var(--s-density-factor));padding-inline:var(--s-space-sm);border-radius:var(--s-radius-sm);cursor:pointer;user-select:none;transition:background-color var(--s-motion-fast) var(--s-ease-standard)}
.s-tree-row:hover{background:var(--s-ctrl-highlight)}
.s-tree-row.s-selected{background:var(--s-ctrl-selected);color:var(--s-ink-primary);font-weight:500}
.s-tree-chevron{color:var(--s-ink-muted);display:inline-flex;align-items:center;inline-size:1rem;justify-content:center}

/* CodeBlock */
.s-code{margin:0;border:1px solid var(--s-border-default);border-radius:var(--s-radius-md);background:var(--s-surface-subtle);overflow:hidden}
.s-code-head{display:flex;align-items:center;justify-content:space-between;gap:var(--s-space-sm);padding-block:var(--s-space-xs);padding-inline:var(--s-space-sm);border-block-end:1px solid var(--s-border-subtle);background:var(--s-surface-base);font-family:var(--s-font-sans);font-size:var(--s-type-caption-size);color:var(--s-ink-muted)}
.s-code-meta{display:flex;align-items:center;gap:var(--s-space-xs);min-inline-size:0}
.s-code-title{color:var(--s-ink-primary);font-weight:500}
.s-code-lang{padding-block:0.0625rem;padding-inline:0.375rem;border-radius:var(--s-radius-xs);background:var(--s-surface-subtle);border:1px solid var(--s-border-subtle);font-family:var(--s-font-mono)}
.s-code-copy{flex-shrink:0}
.s-code-lines{list-style:none;margin:0;padding-block:var(--s-space-xs);padding-inline:0;overflow-x:auto;overflow-anchor:none}
.s-code-line{display:grid;grid-template-columns:max-content minmax(0,1fr);gap:var(--s-space-sm);padding-block:0.0625rem;padding-inline:var(--s-space-sm);white-space:pre}
.s-code-line-diff{grid-template-columns:max-content max-content minmax(0,1fr)}
.s-code-line[data-marked="true"]{border-inline-start:3px solid var(--s-border-focus)}
.s-code-role-added{background:var(--s-diff-add-bg)}
.s-code-role-removed{background:var(--s-diff-rem-bg)}
.s-code-role-folded{color:var(--s-ink-muted);background:var(--s-surface-base);font-style:italic}
.s-code-num{color:var(--s-ink-muted);user-select:none;text-align:end;min-inline-size:3ch;font-variant-numeric:tabular-nums}
.s-code-under{grid-column:1 / -1;padding-block:var(--s-space-xs);padding-inline:var(--s-space-md);white-space:normal;font-family:var(--s-font-sans)}

/* Progress, Segmented, Spinner & Skeleton */
.s-progress{display:flex;flex-direction:column;gap:var(--s-space-xs);inline-size:100%}
.s-progress-head{display:flex;align-items:center;justify-content:space-between;gap:var(--s-space-sm);font-size:var(--s-type-label-size)}
.s-progress-track{block-size:0.5rem;inline-size:100%;border-radius:var(--s-radius-full);background:var(--s-surface-subtle);border:1px solid var(--s-border-subtle);overflow:hidden}
.s-progress-fill{block-size:100%;border-radius:var(--s-radius-full);transition:inline-size var(--s-motion-normal) var(--s-ease-standard)}
.s-progress-indeterminate{inline-size:40%;animation:s-indeterminate 1.4s var(--s-ease-standard) infinite}
@keyframes s-indeterminate{0%{transform:translateX(-100%)}100%{transform:translateX(300%)}}
.s-segmented{display:flex;flex-direction:column;gap:var(--s-space-xs)}
.s-segmented-track{display:flex;block-size:0.625rem;inline-size:100%;border-radius:var(--s-radius-full);overflow:hidden;background:var(--s-surface-subtle);gap:1px}
.s-segmented-seg{block-size:100%;min-inline-size:0.25rem;border:none;padding:0;cursor:pointer;transition:opacity var(--s-motion-fast) var(--s-ease-standard)}
.s-segmented-seg:hover{opacity:0.85}
.s-segmented-seg.s-selected{outline:2px solid var(--s-border-focus);outline-offset:-2px}
.s-segmented-legend{display:flex;flex-wrap:wrap;gap:var(--s-space-sm);font-size:var(--s-type-caption-size);font-variant-numeric:tabular-nums;color:var(--s-ink-muted)}
.s-segmented-legend-item{display:inline-flex;align-items:center;gap:var(--s-space-xs);background:transparent;border:none;color:inherit;font:inherit;padding:0;cursor:pointer}
.s-segmented-legend-item.s-selected{color:var(--s-ink-primary);font-weight:600}
.s-segmented-swatch{inline-size:0.5rem;block-size:0.5rem;border-radius:var(--s-radius-full);flex-shrink:0}
.s-spinner-wrap{display:inline-flex;align-items:center;gap:var(--s-space-xs);color:var(--s-ink-muted);font-size:var(--s-type-label-size)}
.s-spinner{display:inline-block;border-radius:var(--s-radius-full);border:2px solid var(--s-border-default);border-block-start-color:var(--s-tone-accent-solid);animation:s-spin 0.8s linear infinite;flex-shrink:0}
.s-spinner-sm{inline-size:0.875rem;block-size:0.875rem}
.s-spinner-md{inline-size:1.125rem;block-size:1.125rem}
.s-spinner-lg{inline-size:1.5rem;block-size:1.5rem}
.s-spinner-inline{border-block-start-color:currentColor}
@keyframes s-spin{to{transform:rotate(360deg)}}
.s-skeleton{background:var(--s-surface-subtle);border-radius:var(--s-radius-sm);animation:s-pulse 1.5s var(--s-ease-standard) infinite}
.s-skeleton-line{block-size:0.875rem;inline-size:100%}
.s-skeleton-block{block-size:4rem;inline-size:100%}
.s-skeleton-circle{block-size:2.25rem;inline-size:2.25rem;border-radius:var(--s-radius-full)}
@keyframes s-pulse{0%,100%{opacity:1}50%{opacity:0.45}}

/* Charts & FlowCanvas */
.s-chart{margin:0;display:flex;flex-direction:column;gap:var(--s-space-sm);min-inline-size:0}
.s-chart-head{display:flex;flex-direction:column;gap:var(--s-space-xxs)}
.s-chart-title{font-size:var(--s-type-label-size);font-weight:600;color:var(--s-ink-primary)}
.s-chart-sub{font-size:var(--s-type-caption-size);color:var(--s-ink-muted)}
.s-svg{display:block;max-inline-size:100%;block-size:auto}
.s-chart-svg{inline-size:100%;font-variant-numeric:tabular-nums}
.s-chart-grid{stroke:var(--s-border-subtle);stroke-width:1;stroke-dasharray:2 3}
.s-chart-axis{stroke:var(--s-border-default);stroke-width:1}
.s-chart-label{fill:var(--s-ink-muted);font-size:11px;font-family:var(--s-font-sans)}
.s-chart-legend{display:flex;flex-wrap:wrap;gap:var(--s-space-sm);font-size:var(--s-type-caption-size);color:var(--s-ink-muted)}
.s-chart-legend-item{display:inline-flex;align-items:center;gap:var(--s-space-xs)}
.s-chart-empty{padding:var(--s-space-md);text-align:center;color:var(--s-ink-muted);background:var(--s-surface-subtle);border-radius:var(--s-radius-sm)}
.s-canvas-wrap{position:relative;overflow:hidden;border:1px solid var(--s-border-default);border-radius:var(--s-radius-md);background:var(--s-surface-subtle);touch-action:none;min-block-size:16rem}
.s-canvas-svg{inline-size:100%;block-size:100%;min-block-size:16rem;cursor:grab}
.s-canvas-svg:active{cursor:grabbing}
.s-canvas-node{cursor:pointer}
.s-canvas-node-rect{fill:var(--s-surface-base);stroke:var(--s-border-default);stroke-width:1.5;transition:stroke var(--s-motion-fast) var(--s-ease-standard)}
.s-canvas-node[data-selected="true"] .s-canvas-node-rect{fill:var(--s-ctrl-selected);stroke:var(--s-ctrl-selected-border);stroke-width:2}
.s-canvas-node[data-fault="true"] .s-canvas-node-rect{stroke:var(--s-tone-danger-border);stroke-width:2}
.s-canvas-node-label{fill:var(--s-ink-primary);font-size:12px;font-weight:600;font-family:var(--s-font-sans);pointer-events:none}
.s-canvas-node-note{fill:var(--s-ink-muted);font-size:10.5px;font-family:var(--s-font-sans);pointer-events:none}
.s-canvas-edge{fill:none;stroke:var(--s-border-strong);stroke-width:1.75}
.s-canvas-edge[data-selected="true"]{stroke:var(--s-ctrl-selected-border);stroke-width:2.25}
.s-canvas-edge[data-fault="true"]{stroke:var(--s-tone-danger-solid);stroke-width:2.25}
.s-canvas-edge-hit{fill:none;stroke:transparent;stroke-width:14;cursor:pointer}
.s-canvas-port{fill:var(--s-surface-base);stroke:var(--s-border-focus);stroke-width:1.5;cursor:crosshair}
.s-canvas-rubber{fill:none;stroke:var(--s-border-focus);stroke-width:2;stroke-dasharray:4 4;pointer-events:none}
.s-canvas-controls{position:absolute;inset-block-end:var(--s-space-sm);inset-inline-end:var(--s-space-sm);display:flex;align-items:center;gap:var(--s-space-xxs);padding:var(--s-space-xxs);background:var(--s-surface-overlay);border:1px solid var(--s-border-default);border-radius:var(--s-radius-md);box-shadow:var(--s-shadow-md)}

/* Layers: Dialog, Confirm, Sheet, Anchored & Notices */
.s-dialog{background:var(--s-surface-overlay);color:var(--s-ink-body);border:1px solid var(--s-border-default);border-radius:var(--s-radius-lg);padding:0;box-shadow:var(--s-shadow-lg);max-block-size:88dvh;overflow:hidden;display:flex;flex-direction:column}
.s-dialog:not([open]){display:none}
.s-dialog::backdrop{background:var(--s-surface-scrim);backdrop-filter:blur(2px)}
.s-dialog-confirm{max-inline-size:26rem}
.s-layer-sm{inline-size:min(92vw,24rem)}
.s-layer-md{inline-size:min(92vw,36rem)}
.s-layer-lg{inline-size:min(94vw,52rem)}
.s-layer-full{inline-size:min(96vw,78rem);block-size:90dvh}
.s-sheet{margin:0;block-size:100dvh;max-block-size:100dvh;border-radius:0}
.s-sheet-right{margin-inline-start:auto;border-inline-end:none;border-block:none}
.s-sheet-left{margin-inline-end:auto;border-inline-start:none;border-block:none}
.s-sheet-bottom{margin-block-start:auto;inline-size:100vw;max-inline-size:100vw;block-size:min(70dvh,32rem);border-inline:none;border-block-end:none;border-start-start-radius:var(--s-radius-lg);border-start-end-radius:var(--s-radius-lg)}
@media (max-width:44rem){.s-sheet-left,.s-sheet-right{margin-block-start:auto;margin-inline:0;inline-size:100vw;max-inline-size:100vw;block-size:min(82dvh,36rem);border-inline:none;border-block-end:none;border-start-start-radius:var(--s-radius-lg);border-start-end-radius:var(--s-radius-lg)}}
.s-layer-header{display:flex;align-items:center;justify-content:space-between;gap:var(--s-space-sm);padding-block:var(--s-space-md);padding-inline:var(--s-space-lg);border-block-end:1px solid var(--s-border-subtle);flex-shrink:0}
.s-layer-title{min-inline-size:0;font-size:var(--s-type-title3-size);font-weight:var(--s-type-title3-weight);color:var(--s-ink-primary)}
.s-layer-close{background:transparent;border:none;color:var(--s-ink-muted);padding:var(--s-space-xs);border-radius:var(--s-radius-sm);cursor:pointer;display:inline-flex;align-items:center;justify-content:center}
.s-layer-close:hover{color:var(--s-ink-primary);background:var(--s-ctrl-highlight)}
.s-layer-body{padding-block:var(--s-space-md);padding-inline:var(--s-space-lg);overflow-y:auto;flex:1 1 auto;min-block-size:0}
.s-layer-footer{display:flex;align-items:center;justify-content:flex-end;gap:var(--s-space-sm);padding-block:var(--s-space-sm) var(--s-space-md);padding-inline:var(--s-space-lg);border-block-start:1px solid var(--s-border-subtle);flex-shrink:0}
.s-anchored{position:fixed;z-index:50;background:var(--s-surface-overlay);color:var(--s-ink-body);border:1px solid var(--s-border-default);border-radius:var(--s-radius-md);box-shadow:var(--s-shadow-md);max-inline-size:min(24rem,calc(100vw - 1rem));max-block-size:calc(100dvh - 1rem);overflow-y:auto;display:flex;flex-direction:column}
.s-notices{position:fixed;inset-block-end:var(--s-space-lg);inset-inline-end:var(--s-space-lg);inset-block-start:auto;inset-inline-start:auto;z-index:60;display:flex;flex-direction:column;gap:var(--s-space-sm);max-inline-size:min(24rem,calc(100vw - 2rem));margin:0;padding:0;border:none;background:transparent;overflow:visible;pointer-events:none}
.s-notices:popover-open{display:flex}
.s-notice{pointer-events:auto;display:flex;align-items:flex-start;gap:var(--s-space-sm);padding-block:var(--s-space-sm);padding-inline:var(--s-space-md);background:var(--s-surface-overlay);border:1px solid var(--s-box-border,var(--s-border-default));border-inline-start:3px solid var(--s-box-solid,var(--s-tone-accent-solid));border-radius:var(--s-radius-md);box-shadow:var(--s-shadow-md);color:var(--s-ink-body)}
.s-notice-content{display:flex;flex-direction:column;gap:var(--s-space-xxs);flex:1 1 auto;min-inline-size:0}
.s-notice-title{color:var(--s-ink-primary);font-weight:600;font-size:var(--s-type-label-size)}
.s-notice-body{color:var(--s-ink-muted);font-size:var(--s-type-caption-size)}
.s-notice-actions{display:flex;align-items:center;gap:var(--s-space-xs);flex-shrink:0}
.s-disabled{opacity:0.65}

@media (prefers-reduced-motion:reduce){*,*::before,*::after{animation-duration:0.001ms !important;animation-iteration-count:1 !important;transition-duration:0.001ms !important;scroll-behavior:auto !important}}
@media (forced-colors:active){:focus-visible{outline:2px solid Highlight}.s-card,.s-btn,.s-disclosure,.s-code,.s-badge,.s-dialog,.s-anchored,.s-chip,.s-menu,.s-notice,.s-input,.s-select-native,.s-select-list{border-color:CanvasText;background:Canvas;color:CanvasText}.s-selected,.s-chip[aria-checked="true"],.s-select-option[aria-selected="true"]{background:Highlight;color:HighlightText;border-color:Highlight}.s-toggle-switch{forced-color-adjust:none;background:Canvas;border-color:CanvasText}.s-toggle-switch::after{background:CanvasText}.s-toggle-switch:checked{background:Highlight;border-color:Highlight}.s-toggle-switch:checked::after{background:HighlightText}}
"#;
