//! Self-contained static bundle exporter for `surco studio --export <dir>`.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::goldens::GoldenIndex;
use crate::model::ComposerConfig;
use crate::web_assets::{build_export_payload, export_index_html};

/// Summary returned after writing a static export bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSummary {
    pub dir: PathBuf,
    pub index_path: PathBuf,
    pub data_path: PathBuf,
    pub golden_count: usize,
    pub storybook_count: usize,
}

/// Failure during `--export <dir>` generation.
#[derive(Debug)]
pub enum ExportError {
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "export I/O failure: {err}"),
            Self::Json(err) => write!(f, "export serialization failure: {err}"),
        }
    }
}

impl std::error::Error for ExportError {}

impl From<std::io::Error> for ExportError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for ExportError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

/// Writes a self-contained static HTML + JSON bundle to `dir`.
///
/// The emitted `index.html` runs offline over `file://` with zero network
/// requests, zero Node/npm artifacts, and script-safe embedded JSON.
///
/// # Errors
/// Returns [`ExportError`] if `dir` cannot be created/written or serialization fails.
pub fn write_bundle(
    dir: &Path,
    config: &ComposerConfig,
    goldens: &GoldenIndex,
) -> Result<ExportSummary, ExportError> {
    fs::create_dir_all(dir)?;
    let payload = build_export_payload(config, goldens);
    let compact_json = serde_json::to_string(&payload)?;
    let pretty_json = serde_json::to_string_pretty(&payload)?;
    let html = export_index_html(&payload, &compact_json);

    let index_path = dir.join("index.html");
    let data_path = dir.join("data.json");
    fs::write(&index_path, html)?;
    fs::write(&data_path, pretty_json)?;

    Ok(ExportSummary {
        dir: dir.to_path_buf(),
        index_path,
        data_path,
        golden_count: payload.state.goldens.len(),
        storybook_count: payload.state.storybook.len(),
    })
}
