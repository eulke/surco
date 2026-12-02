//! Golden snapshot testing across Surco's 5-environment terminal matrix,
//! Markdown, and HTML surfaces.
//!
//! Each golden file holds the exact output rendered for one case in one
//! [`Environment`] (or Markdown/HTML surface), with every ASCII ESC byte
//! rendered visibly as [`ESCAPE`] (`␛`) so color
//! changes read as text diffs.
//!
//! Setting `SURCO_BLESS=1` (or a custom environment variable bound via
//! [`GoldenSuite::with_bless_env`] / [`assert_golden_with_env`]) writes
//! rendered outputs instead of failing on mismatch.

use std::fmt;
use std::path::{Path, PathBuf};

use surco_core::glyphs::ESCAPE;
use surco_core::{Doc, Glyphs, Ground, Layer, Look, Motion, Paint, Surface, Width};
use surco_markdown::Markdown;
use surco_web::Html;

/// Default environment variable enabling golden blessing when set to `"1"`.
pub const DEFAULT_BLESS_ENV: &str = "SURCO_BLESS";

/// Terminal profile for rendering a golden snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Environment {
    /// Golden filename suffix: `<case>.<name>.txt`.
    pub name: &'static str,
    /// Whether the terminal renders Unicode glyphs (`true`) or ASCII (`false`).
    pub unicode: bool,
    /// Color / hyperlink paint policy.
    pub paint: Paint,
    /// Terminal width in display cells.
    pub width: usize,
}

/// Core 3-environment terminal matrix: wide Unicode with 16 colors, plain
/// 80-column ASCII, and narrow 60-column plain Unicode.
pub const ENVIRONMENTS: [Environment; 3] = [
    Environment {
        name: "unicode-color-100",
        unicode: true,
        paint: Paint::ANSI16,
        width: 100,
    },
    Environment {
        name: "ascii-80",
        unicode: false,
        paint: Paint::Plain,
        width: 80,
    },
    Environment {
        name: "unicode-60",
        unicode: true,
        paint: Paint::Plain,
        width: 60,
    },
];

/// 24-bit truecolor terminal environments on dark (`#15131a`) and light
/// (`#fbfaf6`) grounds.
pub const RICH: [Environment; 2] = [
    Environment {
        name: "truecolor-dark-100",
        unicode: true,
        paint: Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: false,
        },
        width: 100,
    },
    Environment {
        name: "truecolor-light-100",
        unicode: true,
        paint: Paint::Color {
            layer: Layer::Truecolor(Ground::Light),
            links: false,
        },
        width: 100,
    },
];

/// Full 5-environment terminal matrix combining [`ENVIRONMENTS`] and [`RICH`].
pub const ALL_ENVIRONMENTS: [Environment; 5] = [
    ENVIRONMENTS[0],
    ENVIRONMENTS[1],
    ENVIRONMENTS[2],
    RICH[0],
    RICH[1],
];

impl Environment {
    /// Returns the [`Glyphs`] set used by this environment.
    #[must_use]
    pub const fn glyphs(&self) -> Glyphs {
        if self.unicode {
            Glyphs::Unicode
        } else {
            Glyphs::Ascii
        }
    }

    /// Builds a [`Look`] matching this environment's glyphs, paint, and stream width.
    #[must_use]
    pub fn look(&self) -> Look {
        Look {
            glyphs: self.glyphs(),
            paint: self.paint,
            width: Width::of(Some(self.width), None),
            motion: Motion::Moves,
        }
    }

    /// Builds an exact-width [`Look`] for pane or fixed-column rendering.
    #[must_use]
    pub fn exact_look(&self, cells: usize) -> Look {
        Look {
            width: Width::exact(cells),
            ..self.look()
        }
    }

    /// Returns the golden file path `<dir>/<case>.<name>.txt`.
    #[must_use]
    pub fn golden(&self, dir: &Path, case: &str) -> PathBuf {
        dir.join(format!("{case}.{}.txt", self.name))
    }
}

/// Error returned when a golden file cannot be read/written, is missing, or
/// differs from the rendered output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoldenError {
    /// Filesystem IO failure while reading or writing a golden snapshot.
    Io { path: PathBuf, message: String },
    /// No golden file exists yet at `path`.
    Missing { path: PathBuf, bless_env: String },
    /// Rendered output differs from the golden file starting at 1-based `line`.
    Mismatch {
        path: PathBuf,
        line: usize,
        context: String,
        bless_env: String,
    },
}

impl fmt::Display for GoldenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Missing { path, bless_env } => write!(
                f,
                "no golden at {}; `{bless_env}=1` writes it from this run",
                path.display()
            ),
            Self::Mismatch {
                path,
                line,
                context,
                bless_env,
            } => write!(
                f,
                "{} differs from what was rendered at line {line}:\n{context}\n\
                 `{bless_env}=1` writes what was rendered, if the change is meant",
                path.display()
            ),
        }
    }
}

impl std::error::Error for GoldenError {}

/// Replaces every ASCII ESC byte (`\x1b`) with [`ESCAPE`] (`␛`) so ANSI
/// sequences remain readable and diffable in golden files.
#[must_use]
pub fn visible(text: &str) -> String {
    text.replace('\x1b', &ESCAPE.to_string())
}

/// Returns whether `env_var` is set to `"1"`.
#[must_use]
pub fn bless_enabled(env_var: &str) -> bool {
    std::env::var(env_var).is_ok_and(|value| value == "1")
}

/// Checks `actual` against the golden file at `path` using [`DEFAULT_BLESS_ENV`].
///
/// # Errors
/// Returns [`GoldenError`] on missing file, mismatch, or filesystem error.
pub fn check_golden(path: &Path, actual: &str) -> Result<(), GoldenError> {
    check_golden_with_env(DEFAULT_BLESS_ENV, path, actual)
}

/// Checks `actual` against the golden file at `path` using `bless_env`.
///
/// # Errors
/// Returns [`GoldenError`] on missing file, mismatch, or filesystem error.
pub fn check_golden_with_env(
    bless_env: &str,
    path: &Path,
    actual: &str,
) -> Result<(), GoldenError> {
    check_with_bless(path, actual, bless_enabled(bless_env), bless_env)
}

/// Asserts `actual` matches the golden file at `path`, blessing when
/// `SURCO_BLESS=1`.
#[track_caller]
#[allow(clippy::panic)]
pub fn assert_golden(path: &Path, actual: &str) {
    assert_golden_with_env(DEFAULT_BLESS_ENV, path, actual);
}

/// Asserts `actual` matches the golden file at `path`, blessing when
/// `<bless_env>=1`.
#[track_caller]
#[allow(clippy::panic)]
pub fn assert_golden_with_env(bless_env: &str, path: &Path, actual: &str) {
    if let Err(err) = check_golden_with_env(bless_env, path, actual) {
        panic!("{err}");
    }
}

/// Configured golden directory and bless environment variable, reusable across
/// Surco and downstream crates (such as Yunta's `YUNTA_BLESS`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldenSuite {
    root: PathBuf,
    bless_env: &'static str,
}

impl GoldenSuite {
    /// Creates a suite rooted at `root` using [`DEFAULT_BLESS_ENV`] (`SURCO_BLESS`).
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            bless_env: DEFAULT_BLESS_ENV,
        }
    }

    /// Overrides the environment variable inspected for blessing (e.g. `"YUNTA_BLESS"`).
    #[must_use]
    pub fn with_bless_env(mut self, env_var: &'static str) -> Self {
        self.bless_env = env_var;
        self
    }

    /// Returns a child suite rooted at `<root>/<rel>`, preserving `bless_env`.
    #[must_use]
    pub fn subdir(&self, rel: impl AsRef<Path>) -> Self {
        Self {
            root: self.root.join(rel),
            bless_env: self.bless_env,
        }
    }

    /// Resolves `<root>/<rel>`.
    #[must_use]
    pub fn path(&self, rel: impl AsRef<Path>) -> PathBuf {
        self.root.join(rel)
    }

    /// Checks `actual` against `<root>/<rel>`.
    ///
    /// # Errors
    /// Returns [`GoldenError`] on missing file, mismatch, or IO failure.
    pub fn check(&self, rel: impl AsRef<Path>, actual: &str) -> Result<(), GoldenError> {
        check_golden_with_env(self.bless_env, &self.path(rel), actual)
    }

    /// Asserts `actual` matches `<root>/<rel>`, blessing when `<bless_env>=1`.
    #[track_caller]
    #[allow(clippy::panic)]
    pub fn assert(&self, rel: impl AsRef<Path>, actual: &str) {
        assert_golden_with_env(self.bless_env, &self.path(rel), actual);
    }

    /// Asserts `actual` matches `<root>/<case>.<env.name>.txt`.
    #[track_caller]
    #[allow(clippy::panic)]
    pub fn assert_terminal(&self, env: &Environment, case: &str, actual: &str) {
        assert_golden_with_env(self.bless_env, &env.golden(&self.root, case), actual);
    }

    /// Asserts Markdown (`<case>.md`), HTML body (`<case>.html`), and each
    /// terminal environment in `envs` (`<case>.<env.name>.txt`) match their
    /// goldens under `self.root`.
    #[track_caller]
    #[allow(clippy::panic)]
    pub fn assert_doc_matrix(&self, case: &str, doc: &Doc, envs: &[Environment]) {
        self.assert(format!("{case}.md"), &Markdown::new().draw(doc));
        self.assert(format!("{case}.html"), &Html::new().body(doc));
        for env in envs {
            let drawn = surco_cli::Terminal::on(env.look()).draw(doc);
            self.assert_terminal(env, case, &drawn);
        }
    }
}

fn check_with_bless(
    path: &Path,
    actual: &str,
    bless: bool,
    bless_env: &str,
) -> Result<(), GoldenError> {
    let actual = visible(actual);
    if bless {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|err| GoldenError::Io {
                path: dir.to_path_buf(),
                message: err.to_string(),
            })?;
        }
        return std::fs::write(path, &actual).map_err(|err| GoldenError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        });
    }
    let expected = std::fs::read_to_string(path).map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound => GoldenError::Missing {
            path: path.to_path_buf(),
            bless_env: bless_env.to_string(),
        },
        _ => GoldenError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        },
    })?;
    match first_difference(&expected, &actual) {
        None => Ok(()),
        Some(at) => Err(GoldenError::Mismatch {
            path: path.to_path_buf(),
            line: at + 1,
            context: around(&expected, &actual, at),
            bless_env: bless_env.to_string(),
        }),
    }
}

fn first_difference(expected: &str, actual: &str) -> Option<usize> {
    if expected == actual {
        return None;
    }
    let wanted: Vec<&str> = expected.split('\n').collect();
    let got: Vec<&str> = actual.split('\n').collect();
    (0..wanted.len().max(got.len())).find(|at| wanted.get(*at) != got.get(*at))
}

fn around(expected: &str, actual: &str, at: usize) -> String {
    const CONTEXT: usize = 2;
    let wanted: Vec<&str> = expected.split('\n').collect();
    let got: Vec<&str> = actual.split('\n').collect();
    let mut out: Vec<String> = (at.saturating_sub(CONTEXT)..at)
        .filter_map(|line| wanted.get(line))
        .map(|line| format!("    {line}"))
        .collect();
    out.push(format!("  - {}", wanted.get(at).unwrap_or(&"(no line)")));
    out.push(format!("  + {}", got.get(at).unwrap_or(&"(no line)")));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mismatch_reports_first_differing_line_and_context() {
        let Ok(dir) = tempfile::tempdir() else {
            panic!("tempdir");
        };
        let path = dir.path().join("closing.ascii-80.txt");
        if let Err(err) = std::fs::write(&path, "run X: finished\n  progress  2/2\n  next  a\n") {
            panic!("{err}");
        }

        let err = check_with_bless(
            &path,
            "run X: finished\n  progress  2/2\n  next  b\n",
            false,
            DEFAULT_BLESS_ENV,
        );
        let Err(GoldenError::Mismatch { line, context, .. }) = err else {
            panic!("expected mismatch, got {err:?}");
        };
        assert_eq!(line, 3);
        let rendered = GoldenError::Mismatch {
            path: path.clone(),
            line,
            context: context.clone(),
            bless_env: DEFAULT_BLESS_ENV.to_string(),
        }
        .to_string();
        assert!(rendered.contains("at line 3"), "{rendered}");
        assert!(rendered.contains("SURCO_BLESS=1"), "{rendered}");
        assert!(context.contains("    run X: finished"), "{context}");
        assert!(context.contains("  -   next  a"), "{context}");
        assert!(context.contains("  +   next  b"), "{context}");
    }

    #[test]
    fn bless_writes_visible_escapes_and_custom_env_is_reported() {
        let Ok(dir) = tempfile::tempdir() else {
            panic!("tempdir");
        };
        let path = ENVIRONMENTS[0].golden(&dir.path().join("closing"), "finished");
        let rendered = "run X: \x1b[32m✓\x1b[0m finished\n";

        assert_eq!(
            check_with_bless(&path, rendered, true, "YUNTA_BLESS"),
            Ok(())
        );
        let Ok(written) = std::fs::read_to_string(&path) else {
            panic!("read blessed file");
        };
        assert_eq!(written, "run X: ␛[32m✓␛[0m finished\n");
        assert_eq!(
            check_with_bless(&path, rendered, false, "YUNTA_BLESS"),
            Ok(())
        );

        let missing = check_with_bless(&dir.path().join("none.txt"), "x", false, "YUNTA_BLESS");
        let Err(missing_err) = missing else {
            panic!("expected missing error");
        };
        assert!(missing_err.to_string().contains("YUNTA_BLESS=1"));
    }

    #[test]
    fn trailing_line_difference_is_detected() {
        assert_eq!(first_difference("a\nb", "a\nb\nc"), Some(2));
        assert_eq!(first_difference("a\nb", "a\nb"), None);
    }

    #[test]
    fn suite_subdir_and_custom_bless_env_work() {
        let Ok(dir) = tempfile::tempdir() else {
            panic!("tempdir");
        };
        let suite = GoldenSuite::new(dir.path()).with_bless_env("CUSTOM_BLESS");
        let sub = suite.subdir("panel");
        let err = sub.check("case.txt", "hello");
        let Err(missing) = err else {
            panic!("expected missing error");
        };
        assert!(missing.to_string().contains("CUSTOM_BLESS=1"));
        assert!(sub.path("case.txt").ends_with("panel/case.txt"));
    }
}
