//! WCAG 9-invariant audit runner over Surco's built-in OKLCH theme presets.

use surco_tokens::{Theme, assert_wcag_aa_floors, contrast, oklch_lightness_delta};

/// Prints measured contrast ratios and runs all nine WCAG AA / OKLCH invariants
/// across every built-in theme preset.
pub fn run_palette_audit() -> Result<(), String> {
    let presets = [
        ("dark", Theme::dark()),
        ("light", Theme::light()),
        ("high-contrast-dark", Theme::high_contrast_dark()),
        ("high-contrast-light", Theme::high_contrast_light()),
    ];
    let mut errors = Vec::new();
    for (name, theme) in presets {
        let primary = contrast(theme.ink.primary, theme.surfaces.base);
        let body = contrast(theme.ink.body, theme.surfaces.base);
        let muted = contrast(theme.ink.muted, theme.surfaces.base);
        let focus = contrast(theme.borders.focus, theme.surfaces.base);
        let viz = theme
            .dataviz
            .series
            .iter()
            .map(|&c| contrast(c, theme.surfaces.base))
            .fold(f64::INFINITY, f64::min);
        let sel_dl = oklch_lightness_delta(theme.controls.selected, theme.surfaces.base);
        println!(
            "{name:<20} primary={primary:.2}:1 body={body:.2}:1 muted={muted:.2}:1 focus={focus:.2}:1 viz_min={viz:.2}:1 sel_dL={sel_dl:.4}"
        );
        if let Err(err) = assert_wcag_aa_floors(&theme) {
            errors.push(format!("{name}: {err}"));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtin_themes_pass_palette_audit() {
        assert_eq!(run_palette_audit(), Ok(()));
    }
}
