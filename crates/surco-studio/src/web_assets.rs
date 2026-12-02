//! HTML, `--s-*` CSS, and client-side JS assets for `surco studio --web` and `--export`.

use serde::{Deserialize, Serialize};
use surco_core::Depth;
use surco_tokens::{Theme, assert_wcag_floors};
use surco_web::token_stylesheet;

use crate::ansi_html::{escape_html, escape_script_json};
use crate::goldens::{GoldenDetail, GoldenIndex, GoldenSummary};
use crate::model::{BlockToggle, ComposerConfig, PresetKind, RenderOutput, SurfaceKind, depth_id};
use crate::render::render_composer;
use crate::storybook::{StorybookEntry, build_storybook};

/// Initial payload served by `GET /api/state` and embedded in `--export`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioStatePayload {
    pub initial_config: ComposerConfig,
    pub initial_render: RenderOutput,
    pub surfaces: Vec<SurfaceMeta>,
    pub depths: Vec<String>,
    pub presets: Vec<PresetMeta>,
    pub block_toggles: Vec<BlockMeta>,
    pub storybook: Vec<StorybookEntry>,
    pub goldens_root: Option<String>,
    pub goldens_note: String,
    pub goldens: Vec<GoldenSummary>,
    pub wcag_dark_ok: bool,
    pub wcag_light_ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceMeta {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetMeta {
    pub id: String,
    pub label: String,
    pub blocks: Vec<BlockToggle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockMeta {
    pub id: String,
    pub variant: BlockToggle,
    pub label: String,
    pub description: String,
}

/// Complete offline bundle embedded into `--export <dir>/index.html` and `data.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportPayload {
    pub state: StudioStatePayload,
    pub composer_matrix: std::collections::BTreeMap<String, RenderOutput>,
    pub goldens_detail: std::collections::BTreeMap<String, GoldenDetail>,
}

/// Builds [`StudioStatePayload`] from initial `config` and `goldens`.
#[must_use]
pub fn build_state_payload(config: &ComposerConfig, goldens: &GoldenIndex) -> StudioStatePayload {
    let initial_render = render_composer(config, None, None);
    let surfaces = SurfaceKind::ALL
        .iter()
        .map(|s| SurfaceMeta {
            id: s.id().to_string(),
            label: s.label().to_string(),
        })
        .collect();
    let depths = [Depth::Glance, Depth::Full, Depth::Dig]
        .iter()
        .map(|d| depth_id(*d).to_string())
        .collect();
    let presets = PresetKind::ALL
        .iter()
        .map(|p| PresetMeta {
            id: p.id().to_string(),
            label: p.label().to_string(),
            blocks: p.default_blocks().into_iter().collect(),
        })
        .collect();
    let block_toggles = BlockToggle::ALL
        .iter()
        .map(|b| BlockMeta {
            id: b.id().to_string(),
            variant: *b,
            label: b.label().to_string(),
            description: b.description().to_string(),
        })
        .collect();

    StudioStatePayload {
        initial_config: config.clone(),
        initial_render,
        surfaces,
        depths,
        presets,
        block_toggles,
        storybook: build_storybook(),
        goldens_root: goldens.root_display.clone(),
        goldens_note: goldens.status_note.clone(),
        goldens: goldens.summaries(),
        wcag_dark_ok: assert_wcag_floors(&Theme::dark()).is_ok(),
        wcag_light_ok: assert_wcag_floors(&Theme::light()).is_ok(),
    }
}

/// Builds the full offline [`ExportPayload`] covering all preset x surface x depth combinations.
#[must_use]
pub fn build_export_payload(config: &ComposerConfig, goldens: &GoldenIndex) -> ExportPayload {
    let state = build_state_payload(config, goldens);
    let mut composer_matrix = std::collections::BTreeMap::new();
    for preset in PresetKind::ALL {
        for surface in SurfaceKind::ALL {
            for depth in [Depth::Glance, Depth::Full, Depth::Dig] {
                let c = ComposerConfig::from_parts(preset, surface, depth, config.width);
                let key = format!("{}|{}|{}", preset.id(), surface.id(), depth_id(depth));
                composer_matrix.insert(key, render_composer(&c, None, None));
            }
        }
    }
    let mut goldens_detail = std::collections::BTreeMap::new();
    for detail in goldens.all_details() {
        goldens_detail.insert(detail.id.clone(), detail);
    }
    ExportPayload {
        state,
        composer_matrix,
        goldens_detail,
    }
}

/// Generates `studio.css` anchored on `surco-web`'s `--s-*` token stylesheet.
#[must_use]
pub fn studio_css() -> String {
    let dark_tokens = token_stylesheet(&Theme::dark());
    let light_tokens = token_stylesheet(&Theme::light()).replace(":root{", "body.studio-light{");
    let dark_term_tokens = token_stylesheet(&Theme::dark()).replace(":root{", ".term{");
    let light_term_tokens = token_stylesheet(&Theme::light()).replace(":root{", ".term.light{");
    let page_css = include_str!("../../surco-web/src/page.css");

    format!(
        "{dark_tokens}\n{light_tokens}\n{dark_term_tokens}\n{light_term_tokens}\n{STUDIO_BASE_CSS}\n{page_css}"
    )
}

/// Generates `studio.js` supporting both live `--web` fetch and offline `--export` mode.
#[must_use]
pub fn studio_js() -> &'static str {
    STUDIO_JS
}

/// Renders the `--web` HTML shell loading `/studio.css` and `/studio.js`.
#[must_use]
pub fn web_index_html(initial: &StudioStatePayload) -> String {
    let title = escape_html("Surco Studio — Visual Workbench & Live Composer");
    let wcag_badge = if initial.wcag_dark_ok && initial.wcag_light_ok {
        "✓ WCAG 4.3:1+ · 0 unsafe"
    } else {
        "WCAG check failed"
    };
    render_shell_html(&title, wcag_badge, None, false)
}

/// Renders the self-contained `--export` HTML document with inlined CSS, JS, and JSON data.
#[must_use]
pub fn export_index_html(payload: &ExportPayload, json_payload: &str) -> String {
    let title = escape_html("Surco Studio — Static Export");
    let wcag_badge = if payload.state.wcag_dark_ok && payload.state.wcag_light_ok {
        "✓ WCAG 4.3:1+ · offline bundle"
    } else {
        "WCAG check failed"
    };
    let safe_json = escape_script_json(json_payload);
    render_shell_html(&title, wcag_badge, Some(&safe_json), true)
}

fn render_shell_html(
    title: &str,
    wcag_badge: &str,
    embedded_json: Option<&str>,
    inline_assets: bool,
) -> String {
    let csp_meta = if inline_assets {
        "\n<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src 'self' data:\">"
    } else {
        ""
    };

    let style_block = if inline_assets {
        format!("<style>{}</style>", studio_css())
    } else {
        "<link rel=\"stylesheet\" href=\"/studio.css\">".to_string()
    };

    let data_script = match embedded_json {
        Some(json) => format!("<script>window.__SURCO_EXPORT__ = {json};</script>"),
        None => String::new(),
    };

    let app_script = if inline_assets {
        format!("<script>{STUDIO_JS}</script>")
    } else {
        "<script src=\"/studio.js\"></script>".to_string()
    };

    format!(
        r###"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">{csp_meta}
<title>{title}</title>
{style_block}
</head>
<body>
<div class="studio">
  <header class="topbar">
    <div class="brand">
      <span>surco studio</span>
      <span class="brand-pill">workbench + storybook + goldens</span>
    </div>
    <nav class="seg" id="mode-tabs" aria-label="Workspace mode">
      <button class="active" data-tab="composer">Live Composer</button>
      <button data-tab="storybook">Storybook</button>
      <button data-tab="goldens">Golden Diff</button>
    </nav>
    <div class="controls-row">
      <button class="preset-btn" id="theme-toggle" type="button">Theme: Dark</button>
    </div>
  </header>

  <section id="tab-composer" class="tab-panel active">
    <div class="subbar">
      <div class="seg" id="surface-seg" aria-label="Surface"></div>
      <div class="seg" id="depth-seg" aria-label="Depth"></div>
      <label class="width-ctrl">
        <span id="width-val">72c</span>
        <input type="range" id="width-slider" min="40" max="140" value="72">
      </label>
    </div>

    <div class="grid">
      <aside class="sidebar">
        <div class="side-label">Compose Blocks</div>
        <div class="block-list" id="block-list"></div>
        <div class="side-label">Presets</div>
        <div class="preset-row" id="preset-list"></div>
      </aside>

      <div class="stage">
        <div class="term" id="studio-term">
          <div class="term-head">
            <span id="term-meta">Terminal · dark-24b · glance · 72 cols</span>
            <span id="term-overflow">0 overflows · golden ready</span>
          </div>
          <div class="ruler" id="term-ruler"></div>
          <pre class="term-body" id="studio-out"></pre>
          <div class="web-preview hidden" id="studio-web-out"></div>
        </div>

        <div class="code-out">
          <div class="code-head">
            <span>Generated Rust (surco_core::Doc / Element builder)</span>
            <span class="wcag-ok" id="wcag-badge">{wcag_badge}</span>
          </div>
          <pre class="code-pre" id="rust-out"></pre>
        </div>
      </div>
    </div>
  </section>

  <section id="tab-storybook" class="tab-panel">
    <div class="grid">
      <aside class="sidebar">
        <div class="side-label">CLI Surface</div>
        <div class="seg" id="sb-env-seg">
          <button class="active" data-sbenv="dark">dark-24b</button>
          <button data-sbenv="light">light-24b</button>
          <button data-sbenv="ansi16">16c</button>
          <button data-sbenv="ascii">ascii</button>
        </div>
        <div class="side-label">Catalog</div>
        <div class="block-list" id="sb-nav"></div>
      </aside>
      <div class="stage" id="sb-stage"></div>
    </div>
  </section>

  <section id="tab-goldens" class="tab-panel">
    <div class="grid">
      <aside class="sidebar">
        <div class="side-label">Golden Status</div>
        <div class="seg" id="golden-filter">
          <button class="active" data-filter="all">All</button>
          <button data-filter="match">Match</button>
          <button data-filter="diff">Diff</button>
          <button data-filter="preview_only">Preview</button>
        </div>
        <input class="search-input" id="golden-search" type="search" placeholder="Filter fixtures...">
        <div class="golden-note" id="golden-note"></div>
        <div class="block-list golden-list" id="golden-list"></div>
      </aside>
      <div class="stage" id="golden-stage"></div>
    </div>
  </section>
</div>
{data_script}
{app_script}
</body>
</html>"###
    )
}

const STUDIO_BASE_CSS: &str = r###"
*, *::before, *::after { box-sizing: border-box; }
body {
  margin: 0;
  padding: 14px;
  font-family: ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
  background: var(--s-ground);
  color: var(--s-ink);
  line-height: 1.45;
}
.studio {
  max-width: 1360px;
  margin-inline: auto;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.topbar, .subbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 8px 12px;
  background: var(--s-panel);
  border: 1px solid var(--s-rule);
  border-radius: var(--s-radius-lg, 8px);
}
.brand {
  display: flex;
  align-items: center;
  gap: 8px;
  font-weight: 700;
  font-size: 14px;
  color: var(--s-strong);
}
.brand-pill {
  font-family: ui-monospace, "SF Mono", Menlo, monospace;
  font-size: 10.5px;
  font-weight: 600;
  padding: 2px 7px;
  border-radius: var(--s-radius-sm, 4px);
  background: var(--s-needs);
  color: var(--s-pill-ink);
}
.controls-row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
.seg {
  display: inline-flex;
  flex-wrap: wrap;
  border: 1px solid var(--s-rule);
  border-radius: var(--s-radius-md, 6px);
  overflow: hidden;
  background: var(--s-ground);
}
.seg button {
  appearance: none;
  border: 0;
  border-right: 1px solid var(--s-rule);
  background: transparent;
  color: var(--s-muted);
  font-family: ui-monospace, "SF Mono", Menlo, monospace;
  font-size: 11px;
  padding: 4px 8px;
  cursor: pointer;
}
.seg button:last-child { border-right: 0; }
.seg button.active {
  background: var(--s-needs);
  color: var(--s-pill-ink);
  font-weight: 700;
}
.width-ctrl {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-family: ui-monospace, "SF Mono", Menlo, monospace;
  font-size: 11px;
  color: var(--s-muted);
}
.width-ctrl input[type="range"] { width: 110px; accent-color: var(--s-needs); }
.tab-panel { display: none; flex-direction: column; gap: 10px; }
.tab-panel.active { display: flex; }
.grid {
  display: grid;
  grid-template-columns: 220px minmax(0, 1fr);
  gap: 10px;
  align-items: start;
}
@media (max-width: 720px) { .grid { grid-template-columns: 1fr; } }
.sidebar {
  background: var(--s-panel);
  border: 1px solid var(--s-rule);
  border-radius: var(--s-radius-lg, 8px);
  padding: 10px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.side-label {
  font-size: 10px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--s-muted);
  padding: 0 4px;
}
.block-list { display: flex; flex-direction: column; gap: 4px; }
.golden-list { max-height: 58vh; overflow-y: auto; }
.golden-note { font-size: 11px; color: var(--s-muted); padding: 0 2px; }
.search-input {
  width: 100%;
  padding: 5px 8px;
  border: 1px solid var(--s-rule);
  border-radius: var(--s-radius-sm, 4px);
  background: var(--s-ground);
  color: var(--s-ink);
  font-size: 11.5px;
}
.block-toggle {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 5px 8px;
  border: 1px solid var(--s-rule);
  border-radius: var(--s-radius-md, 6px);
  background: var(--s-ground);
  color: var(--s-ink);
  font-family: ui-monospace, "SF Mono", Menlo, monospace;
  font-size: 11px;
  cursor: pointer;
  text-align: left;
}
.block-toggle.on {
  border-color: var(--s-needs);
  background: var(--s-sel);
  font-weight: 600;
}
.block-toggle:disabled {
  opacity: 0.65;
  cursor: not-allowed;
}
.side-note {
  font-size: 10.5px;
  color: var(--s-muted);
  padding: 0 4px;
  line-height: 1.35;
}
.dot-on {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--s-faint);
  flex: 0 0 auto;
}
.block-toggle.on .dot-on { background: var(--s-done); }
.preset-row {
  display: flex;
  gap: 4px;
  flex-wrap: wrap;
  padding-top: 4px;
  border-top: 1px solid var(--s-rule);
}
.preset-btn {
  appearance: none;
  border: 1px solid var(--s-rule);
  background: var(--s-ground);
  color: var(--s-ink);
  font-size: 11px;
  padding: 4px 8px;
  border-radius: var(--s-radius-sm, 4px);
  cursor: pointer;
}
.preset-btn:hover, .preset-btn.active { border-color: var(--s-needs); background: var(--s-sel); }
.stage { display: flex; flex-direction: column; gap: 10px; min-width: 0; }
.term {
  border-radius: var(--s-radius-lg, 8px);
  border: 1px solid var(--s-rule);
  background: var(--s-ground);
  color: var(--s-ink);
  overflow: hidden;
}
.term.ascii {
  --s-ground: #18181b;
  --s-panel: #1f1f23;
  --s-ink: #d4d4d8;
  --s-rule: #323238;
  --s-strong: #e4e4e7;
  --s-muted: #a1a1aa;
  --s-faint: #71717a;
}
.term-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 12px;
  background: var(--s-panel);
  border-bottom: 1px solid var(--s-rule);
  font-family: ui-monospace, "SF Mono", Menlo, monospace;
  font-size: 11px;
  color: var(--s-muted);
}
.ruler {
  padding: 6px 14px 0;
  font-family: ui-monospace, "SF Mono", Menlo, monospace;
  font-size: 10.5px;
  color: var(--s-faint);
  user-select: none;
  white-space: pre;
  overflow-x: auto;
}
.term-body {
  margin: 0;
  padding: 8px 14px 14px;
  font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
  font-size: 11.5px;
  line-height: 1.48;
  overflow-x: auto;
  white-space: pre;
}
.web-preview {
  padding: 12px 16px;
  background: var(--s-ground);
  color: var(--s-ink);
  overflow-x: auto;
}
.hidden { display: none !important; }
.s-bold { font-weight: 700; }
.s-dim { opacity: 0.72; }
.s-a31 { color: var(--s-failed); }
.s-a32 { color: var(--s-done); }
.s-a33 { color: var(--s-caution); }
.s-a34 { color: var(--s-kw); }
.s-a35 { color: var(--s-needs); }
.s-a36 { color: var(--s-running); }
.s-line { display: block; }
.s-line-fill { margin: 0 -14px; padding: 0 14px; }
.s-link { color: inherit; text-decoration: underline; }
.code-out {
  background: var(--s-panel);
  border: 1px solid var(--s-rule);
  border-radius: var(--s-radius-lg, 8px);
  overflow: hidden;
}
.code-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 12px;
  border-bottom: 1px solid var(--s-rule);
  font-family: ui-monospace, "SF Mono", Menlo, monospace;
  font-size: 11px;
  color: var(--s-muted);
}
.wcag-ok { color: var(--s-done); font-weight: 600; }
.code-pre, .diff-raw {
  margin: 0;
  padding: 10px 12px;
  font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
  font-size: 11px;
  line-height: 1.48;
  overflow-x: auto;
  white-space: pre;
  color: var(--s-ink);
}
.sb-columns {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}
@media (max-width: 1040px) { .sb-columns { grid-template-columns: 1fr; } }
.surface-card {
  background: var(--s-panel);
  border: 1px solid var(--s-rule);
  border-radius: var(--s-radius-lg, 8px);
  overflow: hidden;
  min-width: 0;
}
.surface-card .term { border: 0; border-radius: 0; }
.diff-line {
  display: block;
  padding: 0 10px;
  font-family: ui-monospace, "SF Mono", Menlo, monospace;
  font-size: 11px;
  white-space: pre;
}
.diff-line.del { background: var(--s-rem-bg); color: var(--s-rem-fg); }
.diff-line.add { background: var(--s-add-bg); color: var(--s-add-fg); }
.diff-line.ctx { color: var(--s-muted); }
.badge-pill {
  display: inline-block;
  padding: 2px 6px;
  border-radius: 4px;
  font-size: 10px;
  font-weight: 700;
  font-family: ui-monospace, "SF Mono", Menlo, monospace;
}
.badge-pill.match { background: var(--s-add-bg); color: var(--s-add-fg); }
.badge-pill.diff { background: var(--s-rem-bg); color: var(--s-rem-fg); }
.badge-pill.preview_only { background: var(--s-tint); color: var(--s-needs); }
"###;

const STUDIO_JS: &str = r###"
(function() {
  const isExport = Boolean(window.__SURCO_EXPORT__);
  let payload = null;
  let state = {
    tab: "composer",
    preset: "kndo-fix",
    surface: "dark-24b",
    depth: "glance",
    width: 72,
    blocks: [],
    sbEnv: "dark",
    sbSelected: null,
    goldenFilter: "all",
    goldenSearch: "",
    goldenSelected: null,
    goldenView: "visual",
    chromeLight: false
  };

  function el(tag, cls, text) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function formatRuler(width, ascii) {
    const label = " " + width + "c";
    const len = Math.max(8, width - label.length);
    const ch = ascii ? "-" : "─";
    return ch.repeat(len) + label;
  }

  function applyThemeChrome() {
    document.body.classList.toggle("studio-light", state.chromeLight);
    document.getElementById("theme-toggle").textContent = state.chromeLight ? "Theme: Light" : "Theme: Dark";
  }

  function switchTab(tab) {
    state.tab = tab;
    document.querySelectorAll("#mode-tabs button").forEach(b => b.classList.toggle("active", b.dataset.tab === tab));
    document.querySelectorAll(".tab-panel").forEach(p => p.classList.toggle("active", p.id === "tab-" + tab));
  }

  function buildControls() {
    const surfSeg = document.getElementById("surface-seg");
    surfSeg.innerHTML = "";
    payload.surfaces.forEach(s => {
      const btn = el("button", s.id === state.surface ? "active" : "", s.id);
      btn.dataset.surf = s.id;
      btn.addEventListener("click", () => {
        state.surface = s.id;
        surfSeg.querySelectorAll("button").forEach(b => b.classList.toggle("active", b.dataset.surf === state.surface));
        updateComposer();
      });
      surfSeg.appendChild(btn);
    });

    const depthSeg = document.getElementById("depth-seg");
    depthSeg.innerHTML = "";
    payload.depths.forEach(d => {
      const btn = el("button", d === state.depth ? "active" : "", d);
      btn.dataset.depth = d;
      btn.addEventListener("click", () => {
        state.depth = d;
        depthSeg.querySelectorAll("button").forEach(b => b.classList.toggle("active", b.dataset.depth === state.depth));
        updateComposer();
      });
      depthSeg.appendChild(btn);
    });

    const blockList = document.getElementById("block-list");
    blockList.innerHTML = "";
    payload.block_toggles.forEach(b => {
      const btn = el("button", state.blocks.includes(b.variant) ? "block-toggle on" : "block-toggle");
      btn.dataset.blk = b.variant;
      if (isExport) {
        btn.disabled = true;
        btn.title = b.description + " (live block toggling requires --web)";
      } else {
        btn.title = b.description;
      }
      btn.appendChild(el("span", "", b.label));
      btn.appendChild(el("span", "dot-on"));
      if (!isExport) {
        btn.addEventListener("click", () => {
          const idx = state.blocks.indexOf(b.variant);
          if (idx >= 0) state.blocks.splice(idx, 1);
          else state.blocks.push(b.variant);
          btn.classList.toggle("on", state.blocks.includes(b.variant));
          updateComposer();
        });
      }
      blockList.appendChild(btn);
    });
    if (isExport) {
      blockList.appendChild(
        el("div", "side-note", "Offline bundle: live block toggling requires --web (preset, surface, depth, width work offline).")
      );
    }

    const presetList = document.getElementById("preset-list");
    presetList.innerHTML = "";
    payload.presets.forEach(p => {
      const btn = el("button", p.id === state.preset ? "preset-btn active" : "preset-btn", p.label);
      btn.dataset.preset = p.id;
      btn.addEventListener("click", () => {
        state.preset = p.id;
        state.blocks = p.blocks.slice();
        presetList.querySelectorAll("button").forEach(x => x.classList.toggle("active", x.dataset.preset === state.preset));
        blockList.querySelectorAll(".block-toggle").forEach(x => x.classList.toggle("on", state.blocks.includes(x.dataset.blk)));
        updateComposer();
      });
      presetList.appendChild(btn);
    });

    const slider = document.getElementById("width-slider");
    slider.value = String(state.width);
    document.getElementById("width-val").textContent = state.width + "c";
    slider.addEventListener("input", () => {
      state.width = Number(slider.value);
      document.getElementById("width-val").textContent = state.width + "c";
      updateComposer();
    });
  }

  function applyRenderOutput(out) {
    const term = document.getElementById("studio-term");
    term.classList.remove("light", "ascii");
    if (state.surface === "light-24b") term.classList.add("light");
    if (state.surface === "ascii") term.classList.add("ascii");

    document.getElementById("term-meta").textContent = out.meta;
    document.getElementById("term-overflow").textContent = out.overflow_count + " overflows · max " + out.max_line_width + "c";
    document.getElementById("term-ruler").textContent = out.ruler;
    document.getElementById("rust-out").textContent = out.rust_code;

    const preOut = document.getElementById("studio-out");
    const webOut = document.getElementById("studio-web-out");
    if (out.preview_kind === "html") {
      preOut.classList.add("hidden");
      webOut.classList.remove("hidden");
      webOut.innerHTML = out.preview_html;
    } else {
      webOut.classList.add("hidden");
      preOut.classList.remove("hidden");
      if (out.preview_kind === "markdown") {
        preOut.textContent = out.plain_text || "(empty Doc)";
      } else {
        preOut.innerHTML = out.preview_html;
      }
    }
  }

  async function updateComposer() {
    if (isExport) {
      const key = state.preset + "|" + state.surface + "|" + state.depth;
      const base = window.__SURCO_EXPORT__.composer_matrix[key] || payload.initial_render;
      const clone = Object.assign({}, base);
      clone.ruler = formatRuler(state.width, state.surface === "ascii");
      clone.meta = state.surface + " · " + state.depth + " · " + state.width + " cols (offline)";
      const lines = (clone.plain_text || "").split("\n");
      const ovf = lines.filter(l => l.length > state.width).length;
      clone.overflow_count = ovf;
      applyRenderOutput(clone);
      return;
    }
    try {
      const res = await fetch("/api/render", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          preset: state.preset,
          surface: state.surface,
          depth: state.depth,
          width: state.width,
          blocks: state.blocks
        })
      });
      if (res.ok) {
        const out = await res.json();
        applyRenderOutput(out);
      }
    } catch (_) {}
  }

  function renderStorybook() {
    const nav = document.getElementById("sb-nav");
    nav.innerHTML = "";
    if (!state.sbSelected && payload.storybook.length > 0) {
      state.sbSelected = payload.storybook[0].id;
    }
    let lastCat = "";
    payload.storybook.forEach(item => {
      if (item.category !== lastCat) {
        lastCat = item.category;
        nav.appendChild(el("div", "side-label", item.category));
      }
      const btn = el("button", item.id === state.sbSelected ? "block-toggle on" : "block-toggle");
      btn.appendChild(el("span", "", item.title));
      btn.appendChild(el("span", "dot-on"));
      btn.addEventListener("click", () => {
        state.sbSelected = item.id;
        renderStorybook();
      });
      nav.appendChild(btn);
    });

    const stage = document.getElementById("sb-stage");
    stage.innerHTML = "";
    const entry = payload.storybook.find(x => x.id === state.sbSelected) || payload.storybook[0];
    if (!entry) return;

    const head = el("div", "code-out");
    const headTop = el("div", "code-head");
    headTop.appendChild(el("span", "", entry.category + " / " + entry.title));
    headTop.appendChild(el("span", "", entry.summary));
    head.appendChild(headTop);
    stage.appendChild(head);

    const cols = el("div", "sb-columns");

    const cliCard = el("div", "surface-card");
    const cliHead = el("div", "code-head");
    cliHead.appendChild(el("span", "", "surco-cli (" + state.sbEnv + ")"));
    cliCard.appendChild(cliHead);
    const cliTerm = el("div", "term" + (state.sbEnv === "light" ? " light" : state.sbEnv === "ascii" ? " ascii" : ""));
    const cliBody = el("pre", "term-body");
    cliBody.innerHTML = state.sbEnv === "light" ? entry.cli_light_html
      : state.sbEnv === "ansi16" ? entry.cli_ansi16_html
      : state.sbEnv === "ascii" ? entry.cli_ascii_html
      : entry.cli_dark_html;
    cliTerm.appendChild(cliBody);
    cliCard.appendChild(cliTerm);
    cols.appendChild(cliCard);

    const webCard = el("div", "surface-card");
    const webHead = el("div", "code-head");
    webHead.appendChild(el("span", "", "surco-web (Html::body)"));
    webCard.appendChild(webHead);
    const webWrap = el("div", "web-preview");
    webWrap.innerHTML = entry.web_html;
    webCard.appendChild(webWrap);
    cols.appendChild(webCard);

    const mdCard = el("div", "surface-card");
    const mdHead = el("div", "code-head");
    mdHead.appendChild(el("span", "", "surco-markdown (Markdown::draw)"));
    mdCard.appendChild(mdHead);
    mdCard.appendChild(el("pre", "diff-raw", entry.markdown_text));
    cols.appendChild(mdCard);

    stage.appendChild(cols);

    const codeCard = el("div", "code-out");
    const cHead = el("div", "code-head");
    cHead.appendChild(el("span", "", "Rust Builder Snippet"));
    codeCard.appendChild(cHead);
    codeCard.appendChild(el("pre", "code-pre", entry.rust_snippet));
    stage.appendChild(codeCard);
  }

  function renderGoldenList() {
    document.getElementById("golden-note").textContent = payload.goldens_note;
    const list = document.getElementById("golden-list");
    list.innerHTML = "";
    const needle = state.goldenSearch.toLowerCase();
    const filtered = payload.goldens.filter(g => {
      if (state.goldenFilter !== "all" && g.status !== state.goldenFilter) return false;
      if (needle && !g.id.toLowerCase().includes(needle)) return false;
      return true;
    });
    if (filtered.length === 0) {
      list.appendChild(el("div", "golden-note", "No matching golden fixtures."));
      return;
    }
    if (!state.goldenSelected || !filtered.some(g => g.id === state.goldenSelected)) {
      state.goldenSelected = filtered[0].id;
    }
    filtered.forEach(g => {
      const btn = el("button", g.id === state.goldenSelected ? "block-toggle on" : "block-toggle");
      btn.appendChild(el("span", "", g.id));
      btn.appendChild(el("span", "badge-pill " + g.status, g.status === "preview_only" ? "preview" : g.status));
      btn.addEventListener("click", () => {
        state.goldenSelected = g.id;
        renderGoldenList();
      });
      list.appendChild(btn);
    });
    if (state.goldenSelected) {
      loadGoldenDetail(state.goldenSelected);
    }
  }

  async function loadGoldenDetail(id) {
    let detail = null;
    if (isExport) {
      detail = window.__SURCO_EXPORT__.goldens_detail[id] || null;
    } else {
      try {
        const res = await fetch("/api/golden?id=" + encodeURIComponent(id));
        if (res.ok) detail = await res.json();
      } catch (_) {}
    }
    const stage = document.getElementById("golden-stage");
    stage.innerHTML = "";
    if (!detail) {
      stage.appendChild(el("div", "code-out", "Select a golden fixture to inspect."));
      return;
    }

    const head = el("div", "code-out");
    const top = el("div", "code-head");
    top.appendChild(el("span", "", detail.id + " · delta " + detail.byte_delta + " bytes"));
    const viewSeg = el("div", "seg");
    ["visual", "diff", "raw"].forEach(mode => {
      const b = el("button", state.goldenView === mode ? "active" : "", mode);
      b.addEventListener("click", () => {
        state.goldenView = mode;
        loadGoldenDetail(id);
      });
      viewSeg.appendChild(b);
    });
    top.appendChild(viewSeg);
    head.appendChild(top);
    stage.appendChild(head);

    if (state.goldenView === "diff") {
      const box = el("div", "code-out");
      const dHead = el("div", "code-head");
      dHead.appendChild(el("span", "", detail.status === "preview_only" ? "Specialized fixture (PreviewOnly — expected file)" : "Expected vs Current Line Diff"));
      box.appendChild(dHead);
      const body = el("div", "term-body");
      if (detail.diff_lines.length === 0) {
        body.appendChild(el("pre", "diff-raw", detail.expected_raw));
      } else {
        detail.diff_lines.forEach(dl => {
          const prefix = dl.kind === "del" ? "- " : dl.kind === "add" ? "+ " : "  ";
          body.appendChild(el("span", "diff-line " + dl.kind, String(dl.line_no).padStart(4, " ") + " " + prefix + dl.text));
        });
      }
      box.appendChild(body);
      stage.appendChild(box);
    } else if (state.goldenView === "raw") {
      const box = el("div", "code-out");
      box.appendChild(el("pre", "diff-raw", detail.expected_raw));
      stage.appendChild(box);
    } else {
      const term = el("div", "term" + (detail.variant.includes("light") ? " light" : detail.variant.includes("ascii") ? " ascii" : ""));
      const tHead = el("div", "term-head");
      tHead.appendChild(el("span", "", "Expected · " + detail.variant));
      tHead.appendChild(el("span", "badge-pill " + detail.status, detail.status));
      term.appendChild(tHead);
      const tBody = el("pre", "term-body");
      tBody.innerHTML = detail.expected_html;
      term.appendChild(tBody);
      stage.appendChild(term);

      if (detail.actual_html) {
        const curTerm = el("div", "term" + (detail.variant.includes("light") ? " light" : detail.variant.includes("ascii") ? " ascii" : ""));
        const cHead = el("div", "term-head");
        cHead.appendChild(el("span", "", "Current Render · " + detail.variant));
        cHead.appendChild(el("span", "", detail.first_diff_line ? "first diff line " + detail.first_diff_line : "exact match"));
        curTerm.appendChild(cHead);
        const cBody = el("pre", "term-body");
        cBody.innerHTML = detail.actual_html;
        curTerm.appendChild(cBody);
        stage.appendChild(curTerm);
      }
    }
  }

  async function init() {
    document.querySelectorAll("#mode-tabs button").forEach(b => {
      b.addEventListener("click", () => switchTab(b.dataset.tab));
    });
    document.getElementById("theme-toggle").addEventListener("click", () => {
      state.chromeLight = !state.chromeLight;
      applyThemeChrome();
    });
    document.querySelectorAll("#sb-env-seg button").forEach(b => {
      b.addEventListener("click", () => {
        state.sbEnv = b.dataset.sbenv;
        document.querySelectorAll("#sb-env-seg button").forEach(x => x.classList.toggle("active", x.dataset.sbenv === state.sbEnv));
        renderStorybook();
      });
    });
    document.querySelectorAll("#golden-filter button").forEach(b => {
      b.addEventListener("click", () => {
        state.goldenFilter = b.dataset.filter;
        document.querySelectorAll("#golden-filter button").forEach(x => x.classList.toggle("active", x.dataset.filter === state.goldenFilter));
        renderGoldenList();
      });
    });
    document.getElementById("golden-search").addEventListener("input", e => {
      state.goldenSearch = e.target.value;
      renderGoldenList();
    });

    if (isExport) {
      payload = window.__SURCO_EXPORT__.state;
    } else {
      const res = await fetch("/api/state");
      payload = await res.json();
    }
    state.preset = payload.initial_config.preset;
    state.surface = payload.initial_config.surface;
    state.depth = String(payload.initial_config.depth).toLowerCase();
    state.width = payload.initial_config.width;
    state.blocks = payload.initial_config.blocks.slice();

    buildControls();
    applyRenderOutput(payload.initial_render);
    renderStorybook();
    renderGoldenList();
  }

  init();
})();
"###;
