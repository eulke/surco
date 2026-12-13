//! Golden snapshot assertions across Surco's terminal environments (at exact
//! unclamped `u16` widths), GitHub-Flavored Markdown, chat splits, and static
//! HTML5 + inline SVG.

use std::path::{Path, PathBuf};

use surco_catalog::Specimen;
use surco_cli::Terminal;
use surco_core::Document;
use surco_term::{ColorDepth, GlyphSet};
use surco_tokens::{Ground, Theme};

/// Default environment variable enabling golden blessing when set to `"1"`.
pub const DEFAULT_BLESS_ENV: &str = "SURCO_BLESS";

const VISIBLE_ESCAPE: char = '\u{241B}';

/// Terminal profile for rendering a golden snapshot at an exact unclamped width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Environment {
    pub name: &'static str,
    pub width: u16,
    pub ground: Ground,
    pub color_depth: ColorDepth,
    pub glyphs: GlyphSet,
    pub hyperlinks: bool,
}

/// Canonical unclamped terminal environments rendered for every catalog specimen.
pub const ALL_ENVIRONMENTS: [Environment; 3] = [
    Environment {
        name: "ansi-100",
        width: 100,
        ground: Ground::Dark,
        color_depth: ColorDepth::Truecolor,
        glyphs: GlyphSet::Unicode,
        hyperlinks: true,
    },
    Environment {
        name: "ascii-80",
        width: 80,
        ground: Ground::Dark,
        color_depth: ColorDepth::Plain,
        glyphs: GlyphSet::Ascii,
        hyperlinks: false,
    },
    Environment {
        name: "narrow-45",
        width: 45,
        ground: Ground::Dark,
        color_depth: ColorDepth::Plain,
        glyphs: GlyphSet::Unicode,
        hyperlinks: false,
    },
];

/// Renders `doc` in `env` with every ASCII ESC byte converted to `␛` so ANSI
/// color and OSC 8 sequences read cleanly in git diffs.
#[must_use]
pub fn render_terminal_env(doc: &Document, env: Environment) -> String {
    render_terminal_env_with_theme(doc, env, Theme::for_ground(env.ground))
}

/// Renders `doc` in `env` using an explicit `theme`.
#[must_use]
pub fn render_terminal_env_with_theme(doc: &Document, env: Environment, theme: Theme) -> String {
    let term = Terminal::new(
        env.width,
        theme,
        env.color_depth,
        env.glyphs,
        env.hyperlinks,
    );
    escape_visible(&term.draw(doc))
}

/// Converts raw ASCII ESC bytes (`0x1B`) to visible `␛` markers.
#[must_use]
pub fn escape_visible(raw: &str) -> String {
    raw.replace(char::from(0x1b), &VISIBLE_ESCAPE.to_string())
}

/// Configured golden directory + bless environment variable (consumers bind
/// their own variable such as `MYAPP_BLESS`).
#[derive(Debug, Clone)]
pub struct GoldenSuite {
    root: PathBuf,
    bless_env: String,
}

impl GoldenSuite {
    /// Creates a [`GoldenSuite`] rooted at `root` using [`DEFAULT_BLESS_ENV`].
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            bless_env: DEFAULT_BLESS_ENV.to_string(),
        }
    }

    /// Binds a custom environment variable for blessing goldens.
    #[must_use]
    pub fn with_bless_env(mut self, var: impl Into<String>) -> Self {
        self.bless_env = var.into();
        self
    }

    /// Returns `true` if the bless environment variable is set to `"1"`.
    #[must_use]
    pub fn is_blessing(&self) -> bool {
        std::env::var(&self.bless_env).is_ok_and(|v| v == "1")
    }

    /// Asserts that `actual` matches the golden file at `root/rel_path` (or
    /// writes it when blessing is enabled).
    pub fn assert(&self, rel_path: impl AsRef<Path>, actual: &str) -> Result<(), String> {
        assert_golden_with_env(&self.root.join(rel_path), actual, &self.bless_env)
    }

    /// Verifies every cross-surface golden output for a single [`Specimen`].
    pub fn check_specimen(&self, specimen: &Specimen) -> Result<Vec<PathBuf>, String> {
        let mut written = Vec::new();
        let base = specimen.id;
        let doc = (specimen.build)();

        for env in ALL_ENVIRONMENTS {
            let rel = PathBuf::from(format!("{base}.{}.txt", env.name));
            let actual = render_terminal_env(&doc, env);
            self.assert(&rel, &actual)?;
            written.push(rel);
        }

        let md_rel = PathBuf::from(format!("{base}.md"));
        self.assert(&md_rel, &surco_markdown::page(&doc))?;
        written.push(md_rel);

        let chat_rel = PathBuf::from(format!("{base}.chat.md"));
        let chat_msgs = surco_markdown::chat(&doc, surco_markdown::Limits::SLACK);
        let chat_text = chat_msgs
            .iter()
            .map(|m| m.markdown.as_str())
            .collect::<Vec<_>>()
            .join("\n\n---\n\n");
        self.assert(&chat_rel, &chat_text)?;
        written.push(chat_rel);

        let html_rel = PathBuf::from(format!("{base}.html"));
        let html = surco_html::Page::new(&doc).title(specimen.title).render();
        self.assert(&html_rel, &html)?;
        written.push(html_rel);

        Ok(written)
    }
}

/// Compares `actual` against the file at `path`, writing `actual` when `bless_env=1`.
pub fn assert_golden_with_env(path: &Path, actual: &str, bless_env: &str) -> Result<(), String> {
    let bless = std::env::var(bless_env).is_ok_and(|v| v == "1");
    if bless {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
        std::fs::write(path, actual).map_err(|e| format!("write {}: {e}", path.display()))?;
        return Ok(());
    }
    let expected = std::fs::read_to_string(path).map_err(|e| {
        format!(
            "missing golden {} ({e}); run with {bless_env}=1 to bless",
            path.display()
        )
    })?;
    if expected != actual {
        let diff_line = expected
            .lines()
            .zip(actual.lines())
            .enumerate()
            .find(|(_, (a, b))| a != b)
            .map(|(i, (a, b))| {
                format!(
                    "first diff at line {}:\n  expected: {a:?}\n  actual:   {b:?}",
                    i + 1
                )
            })
            .unwrap_or_else(|| {
                format!(
                    "line count mismatch: expected {} vs actual {}",
                    expected.lines().count(),
                    actual.lines().count()
                )
            });
        return Err(format!(
            "golden mismatch at {} ({diff_line})",
            path.display()
        ));
    }
    Ok(())
}
