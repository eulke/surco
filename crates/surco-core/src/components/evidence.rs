//! Quoted command output: its trailing lines and where the full output lives.

use std::path::{Path, PathBuf};

/// Maximum number of trailing lines quoted by default.
pub const QUOTED: usize = 6;

/// Where the complete output of a command is stored or inspected.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Whole {
    /// A file containing the full output, paired with a shortened display form.
    File { shown: String, path: PathBuf },
    /// A command the reader can run to inspect the full output.
    Command(String),
}

impl Whole {
    /// Creates a [`Whole::File`] displaying `path` relative to `cwd` or `home`.
    #[must_use]
    pub fn file(path: PathBuf, cwd: &Path, home: Option<&Path>) -> Self {
        Self::File {
            shown: crate::paths::shown(&path, cwd, home),
            path,
        }
    }
}

/// The tail of command output together with a pointer to the complete output.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Evidence {
    pub tail: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whole: Option<Whole>,
    /// Maximum trailing lines kept when constrained by pane height; `None`
    /// keeps up to [`QUOTED`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<usize>,
}

impl Evidence {
    /// Creates evidence from trailing output lines.
    #[must_use]
    pub fn new(tail: Vec<String>) -> Self {
        Self {
            tail,
            whole: None,
            kept: None,
        }
    }

    /// Sets where the whole output can be inspected.
    #[must_use]
    pub fn whole(mut self, whole: Whole) -> Self {
        self.whole = Some(whole);
        self
    }

    /// Limits the quoted tail to at most `kept` lines (capped at [`QUOTED`]).
    #[must_use]
    pub fn kept(mut self, kept: usize) -> Self {
        self.kept = Some(kept);
        self
    }

    /// The trailing slice of `tail` actually quoted.
    #[must_use]
    pub fn quoted(&self) -> &[String] {
        let most = self.kept.map_or(QUOTED, |kept| kept.min(QUOTED));
        let skipped = self.tail.len().saturating_sub(most);
        self.tail.get(skipped..).unwrap_or_default()
    }

    /// Whether a pane-height cap dropped lines above [`Self::quoted`].
    #[must_use]
    pub fn cut(&self) -> bool {
        self.kept.is_some() && self.above() > 0
    }

    /// How many lines of `tail` stand above [`Self::quoted`].
    #[must_use]
    pub fn above(&self) -> usize {
        self.tail.len().saturating_sub(self.quoted().len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn evidence_quotes_last_lines_and_preserves_whole_file_path_in_ascii() {
        let tail: Vec<String> = (1..=8).map(|i| format!("line {i} — detail")).collect();
        let evidence = Evidence::new(tail).kept(3).whole(Whole::file(
            PathBuf::from("/repo/diseño/log.txt"),
            Path::new("/repo"),
            None,
        ));

        assert_eq!(evidence.quoted().len(), 3);
        assert_eq!(evidence.above(), 5);
        assert!(evidence.cut());
        assert_eq!(evidence.quoted()[0], "line 6 — detail");

        let ascii = evidence.in_ascii();
        assert_eq!(ascii.tail[0], "line 1 -- detail");
        let Some(Whole::File { shown, path }) = ascii.whole else {
            assert!(matches!(ascii.whole, Some(Whole::File { .. })));
            return;
        };
        assert_eq!(shown, "diseno/log.txt");
        assert_eq!(path, PathBuf::from("/repo/diseño/log.txt"));
    }
}
