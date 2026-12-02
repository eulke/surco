//! Verbatim multi-line messages and annotated path lists.

use std::path::PathBuf;

/// Lines said whole as written, without wrapping or re-joining.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Said(pub Vec<String>);

impl Said {
    /// Creates a verbatim line block.
    #[must_use]
    pub fn new(lines: Vec<String>) -> Self {
        Self(lines)
    }
}

/// A file path paired with an optional explanation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PathNote {
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl PathNote {
    /// Creates a path entry with no reason note.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path, reason: None }
    }

    /// Attaches a `reason` note to this path.
    #[must_use]
    pub fn with_reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }
}

/// A heading and a list of annotated paths.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Paths {
    pub heading: String,
    pub paths: Vec<PathNote>,
}

impl Paths {
    /// Creates a path list under `heading`.
    #[must_use]
    pub fn new(heading: impl Into<String>, paths: Vec<PathNote>) -> Self {
        Self {
            heading: heading.into(),
            paths,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn said_and_paths_fold_to_ascii() {
        let said = Said::new(vec!["first — line".into(), "diseño".into()]);
        assert_eq!(said.in_ascii().0, ["first -- line", "diseno"]);

        let paths = Paths::new(
            "Files — checked",
            vec![PathNote::new(PathBuf::from("src/diseño.rs")).with_reason("new — module")],
        );
        let ascii = paths.in_ascii();
        assert_eq!(ascii.heading, "Files -- checked");
        assert_eq!(ascii.paths[0].path, PathBuf::from("src/diseno.rs"));
        assert_eq!(ascii.paths[0].reason.as_deref(), Some("new -- module"));
    }
}
