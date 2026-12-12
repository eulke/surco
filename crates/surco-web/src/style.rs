//! CSS custom-property token sheet and base stylesheet derived from
//! [`surco_tokens::Theme`].
//!
//! Uses `rem` for typography and spacing so browser zoom and user font size
//! scale every layout cleanly, paints a visible `:focus-visible` ring in the
//! `focus` token color, honors `@media (forced-colors: active)`, and removes
//! motion under `@media (prefers-reduced-motion: reduce)`.

use std::fmt::Write;

use surco_tokens::{Ground, Rgb, Theme};

/// Renders the complete stylesheet (CSS variables + component rules) for a
/// single explicit [`Theme`].
#[must_use]
pub fn stylesheet(theme: &Theme) -> String {
    format!("{}\n{}", token_vars_block(theme), BASE_CSS)
}

/// Renders an adaptive stylesheet honoring `prefers-color-scheme` with Surco's
/// built-in light and dark themes.
#[must_use]
pub fn adaptive_stylesheet() -> String {
    format!(
        ":root{{color-scheme:light;{}}}\n@media (prefers-color-scheme:dark){{:root{{color-scheme:dark;{}}}}}\n{BASE_CSS}",
        theme_vars(&Theme::light()),
        theme_vars(&Theme::dark()),
    )
}

fn token_vars_block(theme: &Theme) -> String {
    format!(
        ":root{{color-scheme:{};{}}}",
        theme_color_scheme(theme),
        theme_vars(theme)
    )
}

pub(crate) const fn theme_color_scheme(theme: &Theme) -> &'static str {
    match theme.ground {
        Ground::Light => "light",
        Ground::Dark => "dark",
    }
}

/// Returns all `--s-*` CSS custom property `(name, value)` pairs for `theme`.
///
/// Shared between stylesheet emission and live CSSOM `setProperty(...)` theme
/// application so custom themes never inject CSP-blocked `<style>` tags.
pub(crate) fn theme_css_properties(theme: &Theme) -> Vec<(&'static str, String)> {
    let mut props = Vec::with_capacity(50);

    // Page tokens
    push_rgb(&mut props, "--s-ground", theme.page.ground);
    push_rgb(&mut props, "--s-panel", theme.page.panel);
    push_rgb(&mut props, "--s-ink", theme.page.ink);
    push_rgb(&mut props, "--s-rule", theme.page.rule);
    push_rgb(&mut props, "--s-wash", theme.page.wash);
    push_rgb(&mut props, "--s-focus", theme.page.focus);

    // Semantic foreground tones
    push_rgb(&mut props, "--s-strong", theme.tones.strong);
    push_rgb(&mut props, "--s-muted", theme.tones.muted);
    push_rgb(&mut props, "--s-faint", theme.tones.faint);
    push_rgb(&mut props, "--s-done", theme.tones.done);
    push_rgb(&mut props, "--s-failed", theme.tones.failed);
    push_rgb(&mut props, "--s-running", theme.tones.running);
    push_rgb(&mut props, "--s-needs", theme.tones.needs_you);
    push_rgb(&mut props, "--s-caution", theme.tones.caution);
    push_rgb(&mut props, "--s-add-fg", theme.tones.added);
    push_rgb(&mut props, "--s-rem-fg", theme.tones.removed);

    // Background fills
    push_rgb(&mut props, "--s-tint", theme.fills.tint);
    push_rgb(&mut props, "--s-sel", theme.fills.selection);
    push_rgb(&mut props, "--s-code", theme.fills.code);
    push_rgb(&mut props, "--s-add-bg", theme.fills.added);
    push_rgb(&mut props, "--s-rem-bg", theme.fills.removed);
    push_rgb(&mut props, "--s-pill-ink", theme.fills.pill_ink);

    // Syntax colors
    push_rgb(&mut props, "--s-kw", theme.syntax.keyword);
    push_rgb(&mut props, "--s-ty", theme.syntax.ty);
    push_rgb(&mut props, "--s-fn", theme.syntax.function);
    push_rgb(&mut props, "--s-str", theme.syntax.text);
    push_rgb(&mut props, "--s-num", theme.syntax.number);
    push_rgb(&mut props, "--s-cmt", theme.syntax.comment);
    push_rgb(&mut props, "--s-at", theme.syntax.attribute);
    push_rgb(&mut props, "--s-ma", theme.syntax.macro_name);

    // Unitless spacing & radius resolved against a 0.25rem host base unit (4px @ 16px root)
    let space_base = 0.25f32;
    push_rem(
        &mut props,
        "--s-space-xs",
        f32::from(theme.spacing.xs) * space_base,
    );
    push_rem(
        &mut props,
        "--s-space-sm",
        f32::from(theme.spacing.sm) * space_base,
    );
    push_rem(
        &mut props,
        "--s-space-md",
        f32::from(theme.spacing.md) * space_base,
    );
    push_rem(
        &mut props,
        "--s-space-lg",
        f32::from(theme.spacing.lg) * space_base,
    );
    push_rem(
        &mut props,
        "--s-space-xl",
        f32::from(theme.spacing.xl) * space_base,
    );
    push_rem(
        &mut props,
        "--s-space-xxl",
        f32::from(theme.spacing.xxl) * space_base,
    );

    let radius_base = space_base / 2.0;
    push_rem(
        &mut props,
        "--s-radius-none",
        f32::from(theme.radius.none) * radius_base,
    );
    push_rem(
        &mut props,
        "--s-radius-xs",
        f32::from(theme.radius.xs) * radius_base,
    );
    push_rem(
        &mut props,
        "--s-radius-sm",
        f32::from(theme.radius.sm) * radius_base,
    );
    push_rem(
        &mut props,
        "--s-radius-md",
        f32::from(theme.radius.md) * radius_base,
    );
    push_rem(
        &mut props,
        "--s-radius-lg",
        f32::from(theme.radius.lg) * radius_base,
    );
    push_rem(
        &mut props,
        "--s-radius-full",
        f32::from(theme.radius.full.min(999)) * radius_base,
    );

    // Typography ratios in rem
    push_rem(
        &mut props,
        "--s-type-title1",
        f32::from(theme.typography.title1.ratio_milli) / 1000.0,
    );
    push_rem(
        &mut props,
        "--s-type-title2",
        f32::from(theme.typography.title2.ratio_milli) / 1000.0,
    );
    push_rem(
        &mut props,
        "--s-type-title3",
        f32::from(theme.typography.title3.ratio_milli) / 1000.0,
    );
    push_rem(
        &mut props,
        "--s-type-body",
        f32::from(theme.typography.body.ratio_milli) / 1000.0,
    );
    push_rem(
        &mut props,
        "--s-type-label",
        f32::from(theme.typography.label.ratio_milli) / 1000.0,
    );
    push_rem(
        &mut props,
        "--s-type-caption",
        f32::from(theme.typography.caption.ratio_milli) / 1000.0,
    );
    push_rem(
        &mut props,
        "--s-type-code",
        f32::from(theme.typography.code.ratio_milli) / 1000.0,
    );

    // Motion durations
    push_ms(&mut props, "--s-motion-instant", theme.motion.instant_ms);
    push_ms(&mut props, "--s-motion-fast", theme.motion.fast_ms);
    push_ms(&mut props, "--s-motion-normal", theme.motion.normal_ms);
    push_ms(&mut props, "--s-motion-slow", theme.motion.slow_ms);

    props
}

fn theme_vars(theme: &Theme) -> String {
    let mut out = String::new();
    for (name, val) in theme_css_properties(theme) {
        let _ = write!(out, "{name}:{val};");
    }
    out
}

fn push_rgb(out: &mut Vec<(&'static str, String)>, name: &'static str, rgb: Rgb) {
    out.push((name, format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)));
}

fn push_rem(out: &mut Vec<(&'static str, String)>, name: &'static str, value: f32) {
    out.push((name, format!("{value:.3}rem")));
}

fn push_ms(out: &mut Vec<(&'static str, String)>, name: &'static str, value: u16) {
    out.push((name, format!("{value}ms")));
}

const BASE_CSS: &str = r#"*,*::before,*::after{box-sizing:border-box}
html{font-size:100%;background:var(--s-ground);color:var(--s-ink);font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;line-height:1.5}
body{margin:0;padding:var(--s-space-lg);font-size:var(--s-type-body)}
code,pre,.s-code,.s-art,.s-type-code{font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:var(--s-type-code)}
:focus-visible{outline:2px solid var(--s-focus);outline-offset:2px}
a{color:var(--s-running);text-underline-offset:0.15em}
.sr-only{position:absolute;width:1px;height:1px;padding:0;margin:-1px;overflow:hidden;clip:rect(0,0,0,0);white-space:nowrap;border:0}
.s-page{display:grid;grid-template-columns:minmax(11rem,14rem) minmax(0,1fr) minmax(14rem,20rem);gap:var(--s-space-xl);max-width:86rem;margin:0 auto}
.s-page.no-toc{grid-template-columns:minmax(0,1fr) minmax(14rem,20rem)}
.s-page.no-aside{grid-template-columns:minmax(11rem,14rem) minmax(0,1fr)}
.s-page.no-toc.no-aside{grid-template-columns:minmax(0,56rem);justify-content:center}
@media (max-width:56rem){.s-page,.s-page.no-toc,.s-page.no-aside{grid-template-columns:minmax(0,1fr)}}
.s-toc{position:sticky;top:var(--s-space-lg);align-self:start;font-size:var(--s-type-caption);display:flex;flex-direction:column;gap:var(--s-space-xs)}
.s-toc h2{margin:0 0 var(--s-space-xs);font-size:var(--s-type-label);color:var(--s-muted);text-transform:uppercase;letter-spacing:0.04em}
.s-toc a{color:var(--s-muted);text-decoration:none;padding:0.125rem 0}
.s-toc a:hover{color:var(--s-strong)}
.s-toc a.sub{padding-left:var(--s-space-md)}
.s-stack{display:flex}
.s-axis-v{flex-direction:column}
.s-axis-h{flex-direction:row;align-items:center}
.s-wrap{flex-wrap:wrap}
.s-gap-xs{gap:var(--s-space-xs)}
.s-gap-sm{gap:var(--s-space-sm)}
.s-gap-md{gap:var(--s-space-md)}
.s-gap-lg{gap:var(--s-space-lg)}
.s-gap-xl{gap:var(--s-space-xl)}
.s-gap-xxl{gap:var(--s-space-xxl)}
.s-type-title1{font-size:var(--s-type-title1);font-weight:650;margin:0}
.s-type-title2{font-size:var(--s-type-title2);font-weight:600;margin:0}
.s-type-title3{font-size:var(--s-type-title3);font-weight:600;margin:0}
.s-type-body{font-size:var(--s-type-body);margin:0}
.s-type-label{font-size:var(--s-type-label);font-weight:600;margin:0}
.s-type-caption{font-size:var(--s-type-caption);color:var(--s-muted);margin:0}
.s-tone-plain{color:var(--s-ink)}
.s-tone-strong{color:var(--s-strong);font-weight:600}
.s-tone-muted{color:var(--s-muted)}
.s-tone-faint{color:var(--s-faint)}
.s-tone-done{color:var(--s-done)}
.s-tone-failed{color:var(--s-failed)}
.s-tone-running{color:var(--s-running)}
.s-tone-needs{color:var(--s-needs)}
.s-tone-caution{color:var(--s-caution)}
.s-tone-added{color:var(--s-add-fg)}
.s-tone-removed{color:var(--s-rem-fg)}
.s-tone-command{color:var(--s-strong);font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
.s-syn-keyword{color:var(--s-kw)}
.s-syn-type{color:var(--s-ty)}
.s-syn-function{color:var(--s-fn)}
.s-syn-text{color:var(--s-str)}
.s-syn-number{color:var(--s-num)}
.s-syn-comment{color:var(--s-cmt)}
.s-syn-attribute{color:var(--s-at)}
.s-syn-macro{color:var(--s-ma)}
.s-fill-tint{background:var(--s-tint)}
.s-fill-selection{background:var(--s-sel)}
.s-fill-code{background:var(--s-code)}
.s-fill-added{background:var(--s-add-bg)}
.s-fill-removed{background:var(--s-rem-bg)}
.s-panel{background:var(--s-panel);border:1px solid var(--s-rule);border-radius:var(--s-radius-md);padding:var(--s-space-md)}
.s-panel.s-frame-tinted{background:var(--s-tint)}
.s-panel.s-frame-plain{background:transparent;border:none;padding:0}
.s-rule{border:none;border-top:1px solid var(--s-rule);margin:var(--s-space-md) 0;width:100%}
.s-table{width:100%;border-collapse:collapse;font-size:var(--s-type-body)}
.s-table th,.s-table td{padding:var(--s-space-xs) var(--s-space-sm);border-bottom:1px solid var(--s-rule);text-align:left;vertical-align:top}
.s-table th{color:var(--s-muted);font-weight:600;font-size:var(--s-type-caption)}
.s-table .s-align-r{text-align:right;font-variant-numeric:tabular-nums}
.s-facts{display:grid;grid-template-columns:max-content minmax(0,1fr);gap:var(--s-space-xs) var(--s-space-md);margin:0}
.s-facts dt{color:var(--s-muted);font-size:var(--s-type-caption)}
.s-facts dd{margin:0}
.s-split{display:grid;grid-template-columns:minmax(0,var(--s-split-ratio,50%)) minmax(0,1fr);gap:var(--s-space-md)}
.s-split.s-split-resizable{grid-template-columns:minmax(0,var(--s-split-ratio,50%)) auto minmax(0,1fr)}
@media (max-width:48rem){.s-split,.s-split.s-split-resizable{grid-template-columns:minmax(0,1fr)}.s-split-handle{display:none}}
.s-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,var(--s-grid-min,18ch)),1fr));gap:var(--s-space-md)}
.s-fold{border:1px solid var(--s-rule);border-radius:var(--s-radius-sm);padding:var(--s-space-sm) var(--s-space-md);background:var(--s-panel)}
.s-fold summary{cursor:pointer;font-weight:600}
.s-btn{display:inline-flex;align-items:center;gap:var(--s-space-xs);padding:var(--s-space-xs) var(--s-space-sm);border:1px solid var(--s-rule);border-radius:var(--s-radius-sm);background:var(--s-panel);color:var(--s-ink);font:inherit;cursor:pointer}
.s-btn kbd{font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:var(--s-type-caption);color:var(--s-strong);padding:0 0.25rem;border:1px solid var(--s-rule);border-radius:var(--s-radius-xs)}
.s-btn.s-primary{border-color:var(--s-needs);background:var(--s-tint)}
.s-pick{padding:var(--s-space-xs) var(--s-space-sm);border-radius:var(--s-radius-xs)}
.s-pick[aria-selected="true"]{background:var(--s-sel)}
.s-field,.s-select{display:flex;flex-direction:column;gap:var(--s-space-xs)}
.s-select-chips{display:flex;flex-wrap:wrap;gap:var(--s-space-xs)}
.s-chip{display:inline-flex;align-items:center;padding:var(--s-space-xs) var(--s-space-sm);border:1px solid var(--s-rule);border-radius:var(--s-radius-full);background:var(--s-panel);color:var(--s-ink);font:inherit;cursor:pointer;transition:background-color var(--s-motion-fast),border-color var(--s-motion-fast)}
.s-chip:hover{border-color:var(--s-needs)}
.s-chip[aria-checked="true"]{background:var(--s-sel);border-color:var(--s-needs);color:var(--s-strong);font-weight:600}
.s-toggle{display:inline-flex;flex-direction:row;flex-wrap:wrap;align-items:center;gap:var(--s-space-sm);cursor:pointer}
.s-toggle label{cursor:pointer}
.s-toggle input[type="checkbox"][role="switch"]{appearance:none;-webkit-appearance:none;position:relative;flex:0 0 auto;width:2.25rem;height:1.25rem;margin:0;border-radius:var(--s-radius-full);background:var(--s-wash);border:1px solid var(--s-rule);cursor:pointer;transition:background-color var(--s-motion-fast),border-color var(--s-motion-fast)}
.s-toggle input[type="checkbox"][role="switch"]::after{content:"";position:absolute;top:0.125rem;left:0.125rem;width:0.875rem;height:0.875rem;border-radius:var(--s-radius-full);background:var(--s-muted);transition:transform var(--s-motion-fast),background-color var(--s-motion-fast)}
.s-toggle input[type="checkbox"][role="switch"]:checked{background:var(--s-done);border-color:var(--s-done)}
.s-toggle input[type="checkbox"][role="switch"]:checked::after{transform:translateX(1rem);background:var(--s-pill-ink)}
.s-field input,.s-field textarea,.s-select select{font:inherit;color:var(--s-ink);background:var(--s-panel);border:1px solid var(--s-rule);border-radius:var(--s-radius-sm);padding:var(--s-space-xs) var(--s-space-sm)}
.s-copy{display:flex;align-items:center;justify-content:space-between;gap:var(--s-space-sm);background:var(--s-code);border:1px solid var(--s-rule);border-radius:var(--s-radius-sm);padding:var(--s-space-xs) var(--s-space-sm)}
.s-code{margin:0;border:1px solid var(--s-rule);border-radius:var(--s-radius-sm);background:var(--s-code);overflow:hidden}
.s-code figcaption{padding:var(--s-space-xs) var(--s-space-sm);border-bottom:1px solid var(--s-rule);color:var(--s-muted);font-size:var(--s-type-caption)}
.s-code-lines{list-style:none;margin:0;padding:var(--s-space-xs) 0;overflow-x:auto}
.s-code-line{display:grid;grid-template-columns:max-content minmax(0,1fr);gap:var(--s-space-sm);padding:0 var(--s-space-sm);white-space:pre}
.s-code-line[data-marked="true"]{border-left:3px solid var(--s-needs)}
.s-code-num{color:var(--s-muted);user-select:none;text-align:right;min-width:3ch}
.s-code-under{grid-column:1 / -1;padding:var(--s-space-xs) var(--s-space-md);white-space:normal}
.s-pill{display:inline-block;padding:0.1rem 0.45rem;border-radius:var(--s-radius-full);font-size:var(--s-type-caption);font-weight:600;border:1px solid var(--s-rule);background:var(--s-wash)}
.s-status{display:inline-flex;align-items:center;gap:0.35rem}
.s-bar,.s-strip-track{display:flex;height:0.65rem;border-radius:var(--s-radius-xs);overflow:hidden;background:var(--s-wash);gap:1px}
.s-bar-seg{min-width:0.25rem;border:none;padding:0;cursor:pointer}
.s-summary-strip,.s-chart{margin:0;display:flex;flex-direction:column;gap:var(--s-space-sm)}
.s-svg{display:block;max-width:100%;height:auto}
.s-art{margin:0;overflow-x:auto;line-height:1.15}
.s-stream,.s-list,.s-scroll{display:flex;flex-direction:column;gap:var(--s-space-xs)}
.s-stream,.s-scroll{overflow-y:auto;max-height:70vh}
.s-stream,.s-list,.s-scroll,.s-code-lines{overflow-anchor:none}
.s-scroll>*,.s-stream>*{flex:0 0 auto}
.s-tree{list-style:none;margin:0;padding-left:var(--s-space-md)}
.s-app{display:grid;grid-template-rows:auto minmax(0,1fr) auto;min-height:100vh;gap:var(--s-space-md)}
.s-chrome{position:sticky;top:0;z-index:20;display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:var(--s-space-md);padding:var(--s-space-sm) var(--s-space-md);background:var(--s-panel);border-bottom:1px solid var(--s-rule)}
.s-workspace{display:grid;grid-template-columns:minmax(15rem,20rem) minmax(0,1fr);gap:var(--s-space-lg);align-items:start}
.s-workspace.s-no-side{grid-template-columns:minmax(0,1fr)}
.s-workspace.s-side-right{grid-template-columns:minmax(0,1fr) minmax(15rem,20rem)}
@media (max-width:56rem){.s-workspace,.s-workspace.s-side-right{grid-template-columns:minmax(0,1fr)}}
.s-footer{display:flex;flex-wrap:wrap;gap:var(--s-space-sm);padding-top:var(--s-space-sm);border-top:1px solid var(--s-rule)}
.s-dialog{background:var(--s-panel);color:var(--s-ink);border:1px solid var(--s-rule);border-radius:var(--s-radius-md);padding:var(--s-space-lg);max-width:42rem;width:min(92vw,42rem);max-height:85vh;overflow-y:auto}
.s-dialog::backdrop{background:rgba(0,0,0,0.45)}
.s-drawer{margin:0 0 0 auto;height:100vh;max-height:100vh;width:min(28rem,100vw);max-width:100vw;border-radius:0;border-right:none}
@media (max-width:48rem){.s-drawer{width:100vw;max-width:100vw;margin:0;border:none;overflow-y:auto}body.s-drawer-open{overflow:hidden}}
.s-popover{position:fixed;z-index:40;background:var(--s-panel);color:var(--s-ink);border:1px solid var(--s-rule);border-radius:var(--s-radius-md);padding:var(--s-space-md);max-width:min(24rem,calc(100vw - 1rem));max-height:calc(100vh - 1rem);overflow-y:auto;box-shadow:0 0.5rem 1.5rem rgba(0,0,0,0.25)}
.s-notify{position:fixed;right:var(--s-space-lg);bottom:var(--s-space-lg);z-index:35;background:var(--s-panel);border:1px solid var(--s-needs);border-radius:var(--s-radius-md);padding:var(--s-space-sm) var(--s-space-md);display:flex;align-items:center;gap:var(--s-space-sm)}
.s-split-handle{width:0.35rem;cursor:col-resize;background:var(--s-rule);border-radius:var(--s-radius-xs)}
.s-canvas-wrap{position:relative;overflow:hidden;border:1px solid var(--s-rule);border-radius:var(--s-radius-sm);background:var(--s-panel);touch-action:none}
.s-canvas-port{cursor:crosshair;fill:var(--s-focus)}
.s-canvas-rubber{stroke:var(--s-focus);stroke-width:2;stroke-dasharray:4 4;fill:none;pointer-events:none}
@media (prefers-reduced-motion:reduce){*,*::before,*::after{animation-duration:0.001ms !important;transition-duration:0.001ms !important;scroll-behavior:auto !important}}
@media (forced-colors:active){:focus-visible{outline:2px solid Highlight}.s-panel,.s-btn,.s-fold,.s-code,.s-copy,.s-pill,.s-dialog,.s-popover,.s-chip{border-color:CanvasText;background:Canvas;color:CanvasText}.s-pick[aria-selected="true"],.s-chip[aria-checked="true"]{background:Highlight;color:HighlightText;border-color:Highlight}.s-toggle input[type="checkbox"][role="switch"]{forced-color-adjust:none;background:Canvas;border-color:CanvasText}.s-toggle input[type="checkbox"][role="switch"]::after{background:CanvasText}.s-toggle input[type="checkbox"][role="switch"]:checked{background:Highlight;border-color:Highlight}.s-toggle input[type="checkbox"][role="switch"]:checked::after{background:HighlightText}}
"#;
