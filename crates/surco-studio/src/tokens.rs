//! Design token export, byte-for-byte drift checking, and WCAG contrast auditing
//! backing the `surco tokens` subcommands.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use surco_tokens::v2::export::{
    CssExportOptions, export_default_css_bundle, export_default_dtcg_json, export_default_ts_tokens,
};
use surco_tokens::v2::{
    Theme, WcagViolation, assert_wcag_aa_floors, contrast, oklch_lightness_delta,
};

/// Output artifact selection for `surco tokens export --format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TokenFormat {
    /// Emit `surco.css` (CSS Custom Properties, with optional Tailwind v4 `@theme inline`).
    Css,
    /// Emit `surco.tokens.json` (W3C DTCG 2025.10 JSON).
    Json,
    /// Emit `surco.ts` (strict TypeScript 7 constants and types).
    Ts,
    /// Emit all three artifacts (`surco.css`, `surco.tokens.json`, `surco.ts`).
    All,
}

/// Summary of files written by [`write_token_files`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenExportOutcome {
    /// Paths written to disk in deterministic order.
    pub files_written: Vec<PathBuf>,
}

/// Kind of discrepancy detected by [`check_token_files`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriftKind {
    /// Target directory or file does not exist on disk.
    Missing,
    /// File exists on disk but differs byte-for-byte from generated output.
    Mismatch,
    /// Target file could not be read due to an OS I/O error.
    ReadError(String),
}

/// A single drifted or missing artifact found during `--check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenDrift {
    /// Full path of the expected output file.
    pub path: PathBuf,
    /// Reason the check failed for `path`.
    pub kind: DriftKind,
}

/// Measured contrast and WCAG validation summary for one preset theme.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetAuditRow {
    pub name: &'static str,
    pub primary_min: f64,
    pub body_min: f64,
    pub muted_min: f64,
    pub dataviz_min: f64,
    pub focus_min: f64,
    pub selection_dl_min: f64,
    pub violations: Vec<WcagViolation>,
}

/// Generates requested token export files in memory in deterministic order.
#[must_use]
pub fn generate_token_files(format: TokenFormat, tailwind: bool) -> Vec<(&'static str, String)> {
    let css_opts = CssExportOptions {
        include_tailwind_theme: tailwind,
        ..CssExportOptions::default()
    };
    let mut files = Vec::new();
    match format {
        TokenFormat::Css => {
            files.push(("surco.css", export_default_css_bundle(&css_opts)));
        }
        TokenFormat::Json => {
            files.push(("surco.tokens.json", export_default_dtcg_json()));
        }
        TokenFormat::Ts => {
            files.push(("surco.ts", export_default_ts_tokens()));
        }
        TokenFormat::All => {
            files.push(("surco.css", export_default_css_bundle(&css_opts)));
            files.push(("surco.tokens.json", export_default_dtcg_json()));
            files.push(("surco.ts", export_default_ts_tokens()));
        }
    }
    files
}

/// Writes the requested token export files into `out_dir`, creating it if needed.
///
/// # Errors
/// Returns an [`io::Error`] if `out_dir` cannot be created or any file cannot be written.
pub fn write_token_files(
    out_dir: &Path,
    format: TokenFormat,
    tailwind: bool,
) -> io::Result<TokenExportOutcome> {
    fs::create_dir_all(out_dir)?;
    let generated = generate_token_files(format, tailwind);
    let mut files_written = Vec::with_capacity(generated.len());
    for (filename, content) in generated {
        let path = out_dir.join(filename);
        fs::write(&path, content.as_bytes())?;
        files_written.push(path);
    }
    Ok(TokenExportOutcome { files_written })
}

/// Compares generated token artifacts byte-for-byte against `out_dir` without mutating disk.
///
/// Returns an empty `Vec` when every requested artifact exists and matches exactly.
#[must_use]
pub fn check_token_files(out_dir: &Path, format: TokenFormat, tailwind: bool) -> Vec<TokenDrift> {
    let generated = generate_token_files(format, tailwind);
    let mut drifts = Vec::new();
    for (filename, expected) in generated {
        let path = out_dir.join(filename);
        match fs::read(&path) {
            Ok(actual) => {
                if actual != expected.as_bytes() {
                    drifts.push(TokenDrift {
                        path,
                        kind: DriftKind::Mismatch,
                    });
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                drifts.push(TokenDrift {
                    path,
                    kind: DriftKind::Missing,
                });
            }
            Err(err) => {
                drifts.push(TokenDrift {
                    path,
                    kind: DriftKind::ReadError(err.to_string()),
                });
            }
        }
    }
    drifts
}

/// Audits all four built-in Surco themes against every WCAG contrast, OKLCH
/// separation, and distinctness invariant.
#[must_use]
pub fn audit_builtin_themes() -> Vec<PresetAuditRow> {
    audit_themes(&[
        ("dark", Theme::dark()),
        ("light", Theme::light()),
        ("high-contrast-dark", Theme::high_contrast_dark()),
        ("high-contrast-light", Theme::high_contrast_light()),
    ])
}

/// Audits an arbitrary slice of named themes against every WCAG invariant.
#[must_use]
pub fn audit_themes(presets: &[(&'static str, Theme)]) -> Vec<PresetAuditRow> {
    let mut rows = Vec::with_capacity(presets.len());
    for &(name, theme) in presets {
        let content_surfaces = [
            theme.surfaces.canvas,
            theme.surfaces.base,
            theme.surfaces.subtle,
            theme.surfaces.overlay,
        ];
        let primary_min = min_contrast(theme.ink.primary, &content_surfaces);
        let body_min = min_contrast(theme.ink.body, &content_surfaces);
        let muted_min = min_contrast(theme.ink.muted, &content_surfaces);
        let dataviz_min = theme
            .dataviz
            .series
            .iter()
            .map(|&c| contrast(c, theme.surfaces.base))
            .fold(f64::INFINITY, f64::min);
        let focus_surfaces = [
            theme.surfaces.canvas,
            theme.surfaces.base,
            theme.surfaces.subtle,
            theme.surfaces.raised,
            theme.surfaces.overlay,
            theme.tones.accent.bg,
        ];
        let focus_min = min_contrast(theme.borders.focus, &focus_surfaces);
        let selection_dl_min = f64::min(
            oklch_lightness_delta(theme.controls.selected, theme.surfaces.base),
            oklch_lightness_delta(theme.controls.selected, theme.surfaces.canvas),
        );
        let violations = match assert_wcag_aa_floors(&theme) {
            Ok(()) => Vec::new(),
            Err(err) => err.violations,
        };
        rows.push(PresetAuditRow {
            name,
            primary_min,
            body_min,
            muted_min,
            dataviz_min,
            focus_min,
            selection_dl_min,
            violations,
        });
    }
    rows
}

fn min_contrast(fg: surco_tokens::v2::Rgb, surfaces: &[surco_tokens::v2::Rgb]) -> f64 {
    surfaces
        .iter()
        .map(|&bg| contrast(fg, bg))
        .fold(f64::INFINITY, f64::min)
}
