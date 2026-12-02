//! Per-file change summary with optional overflow totals and trailing notes.

use crate::figures::files_moving;
use crate::glyphs::Glyphs;
use crate::text::counted;

/// Column titles for a tabular diffstat rendering.
pub const COLUMNS: [&str; 3] = ["file", "added", "removed"];

/// One file in a diffstat summary.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FileRow {
    pub path: String,
    pub added: u64,
    pub removed: u64,
    /// Optional trailing note rendered after the bars (for example,
    /// `"removed verifyLegacyToken, LegacyClaims"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl FileRow {
    /// Creates a diffstat row for `path` with `added` and `removed` line counts.
    #[must_use]
    pub fn new(path: impl Into<String>, added: u64, removed: u64) -> Self {
        Self {
            path: path.into(),
            added,
            removed,
            note: None,
        }
    }

    /// Attaches an explanatory trailing `note` to this file row.
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// Summary of additional changed files omitted from the explicit rows.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct MoreFiles {
    pub files: u32,
    pub added: u64,
    pub removed: u64,
}

impl MoreFiles {
    /// Creates an overflow summary for `files` additional files.
    #[must_use]
    pub fn new(files: u32, added: u64, removed: u64) -> Self {
        Self {
            files,
            added,
            removed,
        }
    }

    /// Formats the overflow summary, e.g. `"5 more files, +123 −16"`.
    #[must_use]
    pub fn said(&self, glyphs: Glyphs) -> String {
        let files = counted(self.files as usize, "more file");
        files_moving(files, self.added, self.removed, glyphs)
    }
}

/// File-by-file change summary and optional overflow count.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Diffstat {
    pub files: Vec<FileRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more: Option<MoreFiles>,
}

impl Diffstat {
    /// An empty diffstat.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends one file row.
    #[must_use]
    pub fn file(mut self, row: FileRow) -> Self {
        self.files.push(row);
        self
    }

    /// Sets the overflow summary for omitted files.
    #[must_use]
    pub fn more(mut self, more: MoreFiles) -> Self {
        self.more = Some(more);
        self
    }

    /// Maximum total lines changed across all listed files, used to scale bars.
    #[must_use]
    pub fn scale(&self) -> u64 {
        self.files
            .iter()
            .map(|file| file.added.saturating_add(file.removed))
            .max()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn diffstat_scale_more_files_and_notes_work() {
        let stat = Diffstat::new()
            .file(FileRow::new("src/auth.rs", 12, 4).with_note("removed LegacyClaims"))
            .file(FileRow::new("src/diseño.rs", 3, 2))
            .more(MoreFiles::new(5, 123, 16));

        assert_eq!(stat.scale(), 16);
        assert_eq!(Diffstat::new().scale(), 0);
        let Some(ref more) = stat.more else {
            assert!(stat.more.is_some());
            return;
        };
        assert_eq!(more.said(Glyphs::Unicode), "5 more files, +123 −16");
        assert_eq!(more.said(Glyphs::Ascii), "5 more files, +123 -16");

        let ascii = stat.in_ascii();
        assert_eq!(ascii.files[1].path, "src/diseno.rs");
        assert_eq!(ascii.files[0].note.as_deref(), Some("removed LegacyClaims"));
    }
}
