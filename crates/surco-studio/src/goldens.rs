//! Safe golden fixture discovery, path-traversal guard, and live expected-vs-current diffing.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use surco_cli::Terminal;
use surco_core::components::{
    Code, FindingList, FindingRow, Fix, Place, Problem, SameAtAShell, Segment, SegmentBar,
    Severity, StatusMark, Wordmark,
};
use surco_core::element::{
    badge, bar, divider, grid, hstack, panel, panel_stack, pill, spacer, spacer_flex, sparkline,
    split, text, text_toned, tree, vdivider, vstack,
};
use surco_core::glyphs::ESCAPE;
use surco_core::{
    Align, Component, Doc, Element, Glyphs, Ground, Layer, Line, Look, Mark, Motion, Paint,
    PanelStyle, RenderContext, SplitRatio, Surface, Tone, TreeNode, Width,
};
use surco_markdown::Markdown;
use surco_web::Html;

use crate::ansi_html::ansi_to_html;

/// Status of a discovered golden file when compared against current rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoldenStatus {
    Match,
    Diff,
    PreviewOnly,
}

impl GoldenStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Match => "match",
            Self::Diff => "diff",
            Self::PreviewOnly => "preview_only",
        }
    }
}

/// Summary metadata for a golden fixture shown in sidebar lists and API index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoldenSummary {
    pub id: String,
    pub category: String,
    pub case_name: String,
    pub variant: String,
    pub status: GoldenStatus,
    pub byte_len: usize,
}

/// A single unified diff line between expected and current golden output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    /// `"ctx"`, `"del"`, or `"add"`.
    pub kind: String,
    pub line_no: usize,
    pub text: String,
}

/// Full golden detail returned by `/api/golden?id=...` and embedded in `--export`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoldenDetail {
    pub id: String,
    pub category: String,
    pub case_name: String,
    pub variant: String,
    pub status: GoldenStatus,
    pub expected_raw: String,
    pub actual_raw: Option<String>,
    pub expected_html: String,
    pub actual_html: Option<String>,
    pub diff_lines: Vec<DiffLine>,
    pub first_diff_line: Option<usize>,
    pub byte_delta: isize,
}

#[derive(Debug, Clone)]
struct GoldenRecord {
    summary: GoldenSummary,
    path: PathBuf,
    expected_raw: String,
    actual_raw: Option<String>,
    first_diff_line: Option<usize>,
}

/// Pre-indexed collection of validated golden files.
///
/// Lookups by `id` are strictly resolved against an in-memory [`BTreeMap`]
/// populated during startup discovery; raw request IDs never reach the
/// filesystem.
#[derive(Debug, Clone, Default)]
pub struct GoldenIndex {
    pub root_display: Option<String>,
    pub status_note: String,
    records: BTreeMap<String, GoldenRecord>,
}

impl GoldenIndex {
    /// Discovers golden fixtures under `explicit_dir`, or auto-detects
    /// `crates/surco-test/goldens` when `explicit_dir` is `None`.
    #[must_use]
    pub fn discover(explicit_dir: Option<&Path>) -> Self {
        let Some(candidate) = resolve_goldens_dir(explicit_dir) else {
            return Self {
                root_display: explicit_dir.map(|p| p.display().to_string()),
                status_note:
                    "No golden directory found (pass --goldens-dir <path> to enable diffing)."
                        .to_string(),
                records: BTreeMap::new(),
            };
        };

        let Ok(canon_root) = fs::canonicalize(&candidate) else {
            return Self {
                root_display: Some(candidate.display().to_string()),
                status_note: format!(
                    "Golden directory `{}` is not readable.",
                    candidate.display()
                ),
                records: BTreeMap::new(),
            };
        };

        let mut records = BTreeMap::new();
        let Ok(categories) = fs::read_dir(&canon_root) else {
            return Self {
                root_display: Some(canon_root.display().to_string()),
                status_note: "Unable to read golden directory.".to_string(),
                records,
            };
        };

        for cat_entry in categories.flatten() {
            let cat_name_os = cat_entry.file_name();
            let Some(cat_name) = cat_name_os.to_str() else {
                continue;
            };
            if !is_safe_segment(cat_name) {
                continue;
            }
            let Ok(cat_canon) = fs::canonicalize(cat_entry.path()) else {
                continue;
            };
            if !cat_canon.starts_with(&canon_root) || !cat_canon.is_dir() {
                continue;
            }

            let Ok(files) = fs::read_dir(&cat_canon) else {
                continue;
            };
            for file_entry in files.flatten() {
                let file_name_os = file_entry.file_name();
                let Some(file_name) = file_name_os.to_str() else {
                    continue;
                };
                if !is_safe_segment(file_name) {
                    continue;
                }
                let Ok(file_canon) = fs::canonicalize(file_entry.path()) else {
                    continue;
                };
                if !file_canon.starts_with(&cat_canon) || !file_canon.is_file() {
                    continue;
                }
                let Ok(expected_raw) = fs::read_to_string(&file_canon) else {
                    continue;
                };

                let id = format!("{cat_name}/{file_name}");
                let (case_name, variant) = split_case_and_variant(file_name);
                let actual_raw = render_mapped_golden(cat_name, &case_name, &variant);
                let (status, first_diff_line) = match &actual_raw {
                    None => (GoldenStatus::PreviewOnly, None),
                    Some(actual) => match first_difference(&expected_raw, actual) {
                        None => (GoldenStatus::Match, None),
                        Some(line) => (GoldenStatus::Diff, Some(line + 1)),
                    },
                };

                let summary = GoldenSummary {
                    id: id.clone(),
                    category: cat_name.to_string(),
                    case_name,
                    variant,
                    status,
                    byte_len: expected_raw.len(),
                };
                records.insert(
                    id,
                    GoldenRecord {
                        summary,
                        path: file_canon,
                        expected_raw,
                        actual_raw,
                        first_diff_line,
                    },
                );
            }
        }

        let match_count = records
            .values()
            .filter(|r| r.summary.status == GoldenStatus::Match)
            .count();
        let diff_count = records
            .values()
            .filter(|r| r.summary.status == GoldenStatus::Diff)
            .count();
        let preview_count = records
            .values()
            .filter(|r| r.summary.status == GoldenStatus::PreviewOnly)
            .count();

        let status_note = format!(
            "{} fixtures ({} match, {} diff, {} preview-only)",
            records.len(),
            match_count,
            diff_count,
            preview_count
        );

        Self {
            root_display: Some(canon_root.display().to_string()),
            status_note,
            records,
        }
    }

    /// Returns ordered summaries of all discovered golden files.
    #[must_use]
    pub fn summaries(&self) -> Vec<GoldenSummary> {
        self.records.values().map(|r| r.summary.clone()).collect()
    }

    /// Returns full details for `id` if `id` passes strict validation and exists in the index.
    #[must_use]
    pub fn detail(&self, id: &str) -> Option<GoldenDetail> {
        if !is_valid_golden_id(id) {
            return None;
        }
        let rec = self.records.get(id)?;
        let expected_html = render_preview_html(&rec.summary.variant, &rec.expected_raw);
        let actual_html = rec
            .actual_raw
            .as_deref()
            .map(|raw| render_preview_html(&rec.summary.variant, raw));
        let diff_lines = match &rec.actual_raw {
            Some(actual) => compute_diff_lines(&rec.expected_raw, actual),
            None => Vec::new(),
        };
        let byte_delta = rec
            .actual_raw
            .as_ref()
            .map_or(0, |a| a.len() as isize - rec.expected_raw.len() as isize);

        Some(GoldenDetail {
            id: rec.summary.id.clone(),
            category: rec.summary.category.clone(),
            case_name: rec.summary.case_name.clone(),
            variant: rec.summary.variant.clone(),
            status: rec.summary.status,
            expected_raw: rec.expected_raw.clone(),
            actual_raw: rec.actual_raw.clone(),
            expected_html,
            actual_html,
            diff_lines,
            first_diff_line: rec.first_diff_line,
            byte_delta,
        })
    }

    /// Returns the canonical path for an indexed record (for diagnostics/export).
    #[must_use]
    pub fn path_of(&self, id: &str) -> Option<&Path> {
        if !is_valid_golden_id(id) {
            return None;
        }
        self.records.get(id).map(|r| r.path.as_path())
    }

    /// Returns all golden details (used by `--export`).
    #[must_use]
    pub fn all_details(&self) -> Vec<GoldenDetail> {
        self.records
            .keys()
            .filter_map(|id| self.detail(id))
            .collect()
    }
}

/// Validates a golden fixture ID strictly (`<category>/<filename>`, zero traversal).
#[must_use]
pub fn is_valid_golden_id(id: &str) -> bool {
    if id.is_empty() || id.contains('\\') || id.contains('\0') || id.contains("..") {
        return false;
    }
    let lower = id.to_ascii_lowercase();
    if lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || lower.contains("%00")
    {
        return false;
    }
    let mut parts = id.split('/');
    let Some(cat) = parts.next() else {
        return false;
    };
    let Some(file) = parts.next() else {
        return false;
    };
    if parts.next().is_some() {
        return false;
    }
    is_safe_segment(cat) && is_safe_segment(file)
}

fn is_safe_segment(seg: &str) -> bool {
    !seg.is_empty()
        && !seg.starts_with('.')
        && !seg.contains("..")
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn resolve_goldens_dir(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = explicit {
        return dir.is_dir().then(|| dir.to_path_buf());
    }
    let candidates = [
        PathBuf::from("crates/surco-test/goldens"),
        PathBuf::from("../crates/surco-test/goldens"),
        PathBuf::from("../surco-test/goldens"),
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../surco-test/goldens"),
    ];
    candidates.into_iter().find(|p| p.is_dir())
}

fn split_case_and_variant(file_name: &str) -> (String, String) {
    if let Some(stem) = file_name.strip_suffix(".txt")
        && let Some((case, env_name)) = stem.rsplit_once('.')
    {
        return (case.to_string(), env_name.to_string());
    }
    if let Some(case) = file_name.strip_suffix(".md") {
        return (case.to_string(), "md".to_string());
    }
    if let Some(case) = file_name.strip_suffix(".html") {
        return (case.to_string(), "html".to_string());
    }
    (file_name.to_string(), "raw".to_string())
}

fn render_preview_html(variant: &str, raw: &str) -> String {
    match variant {
        "md" | "html" | "raw" => format!(
            "<pre class=\"diff-raw\">{}</pre>",
            crate::ansi_html::escape_html(raw)
        ),
        _ => ansi_to_html(raw),
    }
}

fn visible(text: &str) -> String {
    text.replace('\x1b', &ESCAPE.to_string())
}

fn first_difference(expected: &str, actual: &str) -> Option<usize> {
    if expected == actual {
        return None;
    }
    let wanted: Vec<&str> = expected.split('\n').collect();
    let got: Vec<&str> = actual.split('\n').collect();
    (0..wanted.len().max(got.len())).find(|at| wanted.get(*at) != got.get(*at))
}

fn compute_diff_lines(expected: &str, actual: &str) -> Vec<DiffLine> {
    let wanted: Vec<&str> = expected.split('\n').collect();
    let got: Vec<&str> = actual.split('\n').collect();
    let max_len = wanted.len().max(got.len());
    let mut out = Vec::new();
    for idx in 0..max_len {
        let e = wanted.get(idx).copied();
        let a = got.get(idx).copied();
        match (e, a) {
            (Some(ev), Some(av)) if ev == av => {
                out.push(DiffLine {
                    kind: "ctx".to_string(),
                    line_no: idx + 1,
                    text: ev.to_string(),
                });
            }
            (Some(ev), Some(av)) => {
                out.push(DiffLine {
                    kind: "del".to_string(),
                    line_no: idx + 1,
                    text: ev.to_string(),
                });
                out.push(DiffLine {
                    kind: "add".to_string(),
                    line_no: idx + 1,
                    text: av.to_string(),
                });
            }
            (Some(ev), None) => {
                out.push(DiffLine {
                    kind: "del".to_string(),
                    line_no: idx + 1,
                    text: ev.to_string(),
                });
            }
            (None, Some(av)) => {
                out.push(DiffLine {
                    kind: "add".to_string(),
                    line_no: idx + 1,
                    text: av.to_string(),
                });
            }
            (None, None) => {}
        }
    }
    out
}

fn look_for_variant(variant: &str) -> Option<Look> {
    match variant {
        "unicode-color-100" => Some(Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::ANSI16,
            width: Width::of(Some(100), None),
            motion: Motion::Moves,
        }),
        "ascii-80" => Some(Look {
            glyphs: Glyphs::Ascii,
            paint: Paint::Plain,
            width: Width::of(Some(80), None),
            motion: Motion::Moves,
        }),
        "unicode-60" => Some(Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::Plain,
            width: Width::of(Some(60), None),
            motion: Motion::Moves,
        }),
        "truecolor-dark-100" => Some(Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::Color {
                layer: Layer::Truecolor(Ground::Dark),
                links: false,
            },
            width: Width::of(Some(100), None),
            motion: Motion::Moves,
        }),
        "truecolor-light-100" => Some(Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::Color {
                layer: Layer::Truecolor(Ground::Light),
                links: false,
            },
            width: Width::of(Some(100), None),
            motion: Motion::Moves,
        }),
        "unicode-120" => Some(Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::Plain,
            width: Width::exact(120),
            motion: Motion::Still,
        }),
        _ => None,
    }
}

fn render_doc_for_variant(doc: &Doc, variant: &str) -> Option<String> {
    match variant {
        "md" => Some(Markdown::new().draw(doc)),
        "html" => Some(Html::new().body(doc)),
        _ => {
            let look = look_for_variant(variant)?;
            Some(visible(&Terminal::on(look).draw(doc)))
        }
    }
}

/// Maps well-known standard `Doc`-based golden fixtures to live renderers.
/// Specialized low-level harness fixtures return `None` (`PreviewOnly`).
fn render_mapped_golden(category: &str, case_name: &str, variant: &str) -> Option<String> {
    match (category, case_name, variant) {
        ("elements", "standalone", "html") => {
            let doc = golden_elements_doc();
            Some(Html::new().with_title("Elements").draw(&doc))
        }
        ("elements", "primitives", _) => render_doc_for_variant(&golden_elements_doc(), variant),
        ("wordmark", "surco-banner", _) => {
            let doc = Doc::new().with(
                Wordmark::centered(["█▀▀ █ █ █▀█ █▀▀ █▀█", "▄▄█ █▄█ █▀▄ █▄▄ █▄█"], "surco")
                    .version("0.1.0")
                    .tagline("cross-surface design system"),
            );
            render_doc_for_variant(&doc, variant)
        }
        ("wordmark", "kndo-compact", _) => {
            let doc = Doc::new().with(
                Wordmark::new(["█▄▀ █▄ █ █▀▄ █▀█", "█ █ █ ▀█ █▄▀ █▄█"], "kndo").version("0.1.0"),
            );
            render_doc_for_variant(&doc, variant)
        }
        ("problem", "evolved", _) => render_doc_for_variant(&golden_problem_evolved_doc(), variant),
        ("code", "css", _) => render_doc_for_variant(&Doc::new().with(golden_code_css()), variant),
        ("code", "html", _) => {
            render_doc_for_variant(&Doc::new().with(golden_code_html()), variant)
        }
        ("segment_bar", "all", _) => render_doc_for_variant(&golden_segment_bar_doc(), variant),
        ("same_at_a_shell", "closing", _) => {
            let doc = Doc::new().with(SameAtAShell(vec!["acme release close REL-1".to_string()]));
            render_doc_for_variant(&doc, variant)
        }
        ("same_at_a_shell", "installing", _) => {
            let doc = Doc::new().with(SameAtAShell(vec![
                "acme plugin add https://github.com/acme/plugins//packs/starter@v0.1.0".to_string(),
                "acme init".to_string(),
            ]));
            render_doc_for_variant(&doc, variant)
        }
        ("finding_list", "posted", _) => {
            let doc = Doc::new().with(golden_finding_list_posted());
            render_doc_for_variant(&doc, variant)
        }
        ("finding_list", "answered", _) => {
            let mut list = golden_finding_list_posted().pointing_at(1);
            list.rows[0] = list.rows[0].clone().answered(
                "fixed: Global plugin paths now use the shared user_state_root resolver, which honors ACME_HOME.",
            );
            list.rows[3] = list.rows[3].clone().answered(
                "fixed: PluginTarget and its path functions are now defined in crates/cli/src/plugin.rs.",
            );
            render_doc_for_variant(&Doc::new().with(list), variant)
        }
        ("markdown", "problem-evolved", "md") => {
            Some(Markdown::new().draw(&golden_problem_evolved_doc()))
        }
        ("html", "problem-evolved", "html") => {
            Some(Html::new().body(&golden_problem_evolved_doc()))
        }
        _ => None,
    }
}

struct GoldenSummaryCard {
    title: String,
    subtitle: String,
    ok_count: usize,
    warn_count: usize,
}

impl Component for GoldenSummaryCard {
    fn render(&self, _cx: &RenderContext) -> Element {
        panel(vstack([
            hstack([
                badge(Tone::Done, format!("{} passed", self.ok_count)).mark(Mark::Done),
                spacer(2),
                badge(Tone::Caution, format!("{} warnings", self.warn_count)).mark(Mark::Caution),
                spacer_flex(),
                pill(Tone::Strong, "ready"),
            ]),
            divider(),
            bar(
                self.ok_count as f64,
                (self.ok_count + self.warn_count).max(1) as f64,
            )
            .label("check ratio")
            .cells(16),
        ]))
        .title(&self.title)
        .subtitle(&self.subtitle)
    }
}

fn golden_elements_doc() -> Doc {
    let summary_inner = GoldenSummaryCard {
        title: "Build Summary".to_string(),
        subtitle: "workspace gate".to_string(),
        ok_count: 12,
        warn_count: 2,
    };
    let cx = RenderContext::new(Look::plain());
    let fine_bar = bar(3.0, 4.0).toned(Tone::Done).label("75%").cells(12);
    let seg_bar = Element::bar_segmented([
        Segment::new(StatusMark::new(Mark::Done, "pass"), 3),
        Segment::new(StatusMark::new(Mark::Failed, "fail"), 1),
    ])
    .gapped(true)
    .label("3/4");
    let ratio_bar = Element::bar_ratio(0.5).label("half").cells(10);
    let spark = sparkline([1.0, 3.0, 2.0, 5.0, 4.0, 6.0])
        .toned(Tone::Running)
        .label("latency")
        .cells(6);
    let deps = tree([
        TreeNode::new("surco-core")
            .badge(Tone::Done, "pure")
            .child(
                TreeNode::line(Line::new().push(Tone::Strong, "element"))
                    .annotation(Line::new().push(Tone::Muted, "14 nodes")),
            )
            .child(TreeNode::new("doc").badge(Tone::Muted, "46 blocks")),
        TreeNode::new("surco-web").badge(Tone::Muted, "html"),
    ]);
    let panels = grid(
        2,
        [
            panel(text("Rounded panel body")).title("Rounded"),
            panel_stack([text("Square panel body")])
                .bordered()
                .title("Square"),
            panel(text("Tinted panel body"))
                .style(PanelStyle::tinted())
                .title("Tinted"),
            panel(text_toned(Tone::NeedsYou, "Accent panel body"))
                .style(PanelStyle::accent(Tone::NeedsYou))
                .title("Accent"),
        ],
    )
    .row_gap(1)
    .col_gap(2);
    let split_pane = split(
        panel(text("Left pane")).bordered(),
        panel(text("Right pane")).rounded(),
    )
    .ratio(SplitRatio::percent(40))
    .gap(1)
    .rule(true);

    let all_14 = vstack([
        Element::Empty,
        text("Element tree header").align(Align::Start),
        surco_core::element::line(Line::new().push(Tone::Muted, "aligned centered text"))
            .align(Align::Center),
        divider().label("primitives").toned(Tone::Muted),
        hstack([
            badge(Tone::Done, "ok").mark(Mark::Done),
            spacer(1),
            pill(Tone::NeedsYou, "action"),
            spacer(1),
            vdivider().toned(Tone::Faint),
            spacer_flex(),
            fine_bar,
        ]),
        seg_bar,
        ratio_bar,
        spark,
        deps,
        panels,
        split_pane,
        summary_inner.render(&cx),
    ])
    .gap(1);

    let summary_outer = GoldenSummaryCard {
        title: "Component Direct".to_string(),
        subtitle: "rendered via Doc::with_component".to_string(),
        ok_count: 8,
        warn_count: 1,
    };
    Doc::new()
        .with_element(all_14)
        .with_component(&summary_outer, &cx)
}

fn golden_problem_evolved_doc() -> Doc {
    let cycle = Problem::tagged(Severity::Error, "cycle", "import cycle across 3 modules")
        .at(Place::new("src/tax.rs", 14, 9)
            .with_source("use crate::b::x;", 10)
            .with_note("closes cycle")
            .washed())
        .so("prevents dead-code elimination")
        .fix(
            Fix::said("extract shared trait into `src/core.rs`").with_paste(
                ["pub trait Shared {", "    fn id(&self) -> u64;", "}"]
                    .into_iter()
                    .map(str::to_string),
            ),
        )
        .help([
            "run `app trace src/tax.rs`".to_string(),
            "see docs/cycles.md".to_string(),
        ]);
    let unused = Problem::tagged(Severity::Warning, "unused", "unused helper `legacy`")
        .so("increases binary size without callers")
        .fix_said("remove `legacy` or export it from `src/lib.rs`");
    Doc::new().with(cycle).with(unused)
}

fn golden_code_css() -> Code {
    Code::whole(
        "styles/theme.css",
        Some("surface tokens".to_string()),
        "/* dark ground */\n.card {\n  background: #15131a;\n  padding: 12px;\n}\n",
    )
    .start_line(10)
    .against(Some(
        "/* dark ground */\n.card {\n  background: #000000;\n  padding: 8px;\n}\n",
    ))
}

fn golden_code_html() -> Code {
    Code::whole(
        "templates/card.html",
        Some("status badge".to_string()),
        "<!-- header -->\n<section class=\"panel\" data-tone=\"done\">\n  <span>ok</span>\n</section>\n",
    )
    .start_line(42)
}

fn golden_segment_bar_doc() -> Doc {
    let steps = SegmentBar::new([
        StatusMark::new(Mark::Done, "parse"),
        StatusMark::new(Mark::Done, "graph"),
        StatusMark::new(Mark::Running, "analyze"),
        StatusMark::new(Mark::Caution, "warn"),
        StatusMark::new(Mark::Absent, "emit"),
    ])
    .label("3/5 steps");
    let weighted = SegmentBar::weighted([
        Segment::new(StatusMark::new(Mark::Done, "resolved"), 924),
        Segment::new(StatusMark::new(Mark::Failed, "open"), 76),
    ])
    .label("92.4% resolved");
    let ratio = SegmentBar::ratio(0.75).label("75%");
    let empty = SegmentBar::default();
    Doc::new()
        .with(steps)
        .with(weighted)
        .with(ratio)
        .with(empty)
}

fn golden_finding_list_posted() -> FindingList {
    FindingList::new(vec![
        FindingRow::new(
            Mark::Caution,
            "major",
            "Global plugin paths ignore the configured ACME_HOME",
        ),
        FindingRow::new(
            Mark::Caution,
            "major",
            "Global plugin commands ignore the configured ACME_HOME state root",
        ),
        FindingRow::new(
            Mark::Absent,
            "minor",
            "Plugin audit cannot inspect globally installed plugins",
        ),
        FindingRow::new(
            Mark::Failed,
            "blocking",
            "Plugin target API shapes are defined outside the declared file",
        ),
    ])
    .pointing_at(0)
}
