//! Golden snapshot assertions across Surco's 5 terminal environments,
//! Markdown (forge and chat), boxes outline, static HTML, regions, prompts, and
//! full-screen application frames.

use std::path::{Path, PathBuf};

use surco_catalog::{RunningStoryApp, RunningStoryPerformer, Story, StoryKind};
use surco_cli::Terminal;
use surco_core::components::screen::BESIDE_FROM;
use surco_core::glyphs::ESCAPE;
use surco_core::{
    Boxes, Cells, Doc, Glyphs, Letters, Mailbox, Motion, Posture, Press, Sight, Tick, Timestamp,
    Turns, View, Width, Within,
};
use surco_tokens::{Ground, Layer, Theme};
use surco_tty::{Paint, strip_sgr};

/// Default environment variable enabling golden blessing when set to `"1"`.
pub const DEFAULT_BLESS_ENV: &str = "SURCO_BLESS";

/// Terminal profile for rendering a golden snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Environment {
    pub name: &'static str,
    pub unicode: bool,
    pub paint: Paint,
    pub width: usize,
}

/// Core 3-environment terminal matrix.
pub const ENVIRONMENTS: [Environment; 3] = [
    Environment {
        name: "unicode-color-100",
        unicode: true,
        paint: Paint::Color {
            layer: Layer::Ansi16,
            links: false,
        },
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

/// 24-bit truecolor terminal environments on dark and light grounds.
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

/// Full 5-environment terminal matrix.
pub const ALL_ENVIRONMENTS: [Environment; 5] = [
    ENVIRONMENTS[0],
    ENVIRONMENTS[1],
    ENVIRONMENTS[2],
    RICH[0],
    RICH[1],
];

impl Environment {
    #[must_use]
    pub const fn glyphs(&self) -> Glyphs {
        if self.unicode {
            Glyphs::Unicode
        } else {
            Glyphs::Ascii
        }
    }

    #[must_use]
    pub fn cells(&self) -> Cells {
        Cells {
            glyphs: self.glyphs(),
            width: Width::of(Some(self.width), None),
            motion: Motion::Still,
            letters: if self.unicode {
                Letters::AsWritten
            } else {
                Letters::Ascii
            },
        }
    }
}

/// Renders `doc` in `env` with every ASCII ESC byte converted to `␛` so ANSI
/// color sequences read cleanly in git diffs.
#[must_use]
pub fn render_cells_env(doc: &Doc, env: Environment) -> String {
    let term = Terminal::new(env.cells(), env.paint);
    escape_visible(&term.draw(doc))
}

/// Renders `doc` in `env` using a custom `theme`.
#[must_use]
pub fn render_cells_env_with_theme(doc: &Doc, env: Environment, theme: Theme) -> String {
    let term = Terminal::new(env.cells(), env.paint).with_theme(theme);
    escape_visible(&term.draw(doc))
}

/// Converts raw ASCII ESC bytes (`\x1b`) to visible `␛` markers.
#[must_use]
pub fn escape_visible(raw: &str) -> String {
    raw.replace('\x1b', &ESCAPE.to_string())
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

    /// Verifies every golden output for a single [`Story`].
    pub fn check_story(&self, story: &Story) -> Result<Vec<PathBuf>, String> {
        let mut written = Vec::new();
        let base = story.id;
        match story.kind {
            StoryKind::Document(build) => {
                let doc = build();
                for env in ALL_ENVIRONMENTS {
                    let rel = PathBuf::from(format!("{base}.{}.txt", env.name));
                    let actual = render_cells_env(&doc, env);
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

                let boxes_rel = PathBuf::from(format!("{base}.boxes.txt"));
                let outline = doc.boxes(&Boxes::default()).outline();
                self.assert(&boxes_rel, &outline)?;
                written.push(boxes_rel);

                let html_rel = PathBuf::from(format!("{base}.html"));
                let html = surco_web::Page::new(story.title).draw(&doc);
                self.assert(&html_rel, &html)?;
                written.push(html_rel);
            }
            StoryKind::Region { build, heights } => {
                let doc = build();
                let to = Cells::unicode(80);
                for &h in heights {
                    let rel = PathBuf::from(format!("{base}.h{h}.txt"));
                    let actual = if let Some((idx, layer)) = doc.region_layer() {
                        let (above, under) = doc.split_around(idx);
                        let within = Within {
                            above: &above,
                            under: &under,
                            shorter: &[],
                            rows: h,
                            sight: Sight::FollowingPointer,
                            close: false,
                        };
                        let paned = layer.lay(&to, &within);
                        paned
                            .lines
                            .iter()
                            .map(|l| l.text())
                            .collect::<Vec<_>>()
                            .join("\n")
                    } else {
                        doc.cells(&to)
                            .into_iter()
                            .take(h)
                            .map(|l| l.text())
                            .collect::<Vec<_>>()
                            .join("\n")
                    };
                    self.assert(&rel, &actual)?;
                    written.push(rel);
                }
            }
            StoryKind::Prompt { build, script } => {
                let mut prompt = build();
                let mut answer = None;
                for input in script() {
                    if let Press::Answer(ans) = prompt.take(input) {
                        answer = Some(ans);
                        break;
                    }
                }
                let final_doc = prompt.doc();
                for env in ALL_ENVIRONMENTS {
                    let rel = PathBuf::from(format!("{base}.{}.txt", env.name));
                    let mut rendered = render_cells_env(&final_doc, env);
                    if let Some(ans) = &answer {
                        rendered.push_str(&format!("--- answer: {ans}\n"));
                    }
                    self.assert(&rel, &rendered)?;
                    written.push(rel);
                }
            }
            StoryKind::Application { build, script } => {
                for &(cols, rows) in &[(100usize, 30usize), (60usize, 20usize)] {
                    let (app, performer) = build();
                    let mut turns = Turns::new(
                        RunningStoryApp(app),
                        RunningStoryPerformer(performer),
                        Mailbox::default(),
                    );
                    let _ = turns.start(
                        Posture::Terminal,
                        Tick {
                            elapsed: std::time::Duration::ZERO,
                            now: Timestamp::from_millis(0),
                        },
                    );
                    for input in script() {
                        let _ = turns.turn(input);
                        let _ = turns.drain_news();
                    }
                    let view = View {
                        glyphs: Glyphs::Unicode,
                        motion: Motion::Still,
                        posture: Posture::Terminal,
                        beside: cols >= BESIDE_FROM,
                    };
                    let screen = turns.view(&view);
                    let sc = screen.cells(&Cells::unicode(cols), rows);
                    let frame = sc
                        .lines
                        .iter()
                        .map(|l| strip_sgr(&l.text()))
                        .collect::<Vec<_>>()
                        .join("\n");
                    let rel = PathBuf::from(format!("{base}.{cols}x{rows}.txt"));
                    self.assert(&rel, &frame)?;
                    written.push(rel);
                }
            }
        }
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
