//! Zero-WASM static HTML5 + inline SVG Design System & Document Showcase
//! exporter (`surco export <dir>`).
//!
//! Generates a completely self-contained, relative-path static site that works
//! identically when hosted at `/` or at a subpath such as `/surco/`:
//! - `index.html`: landing overview, live theme switcher, downloadable tokens,
//!   and specimen directory.
//! - `tokens.html`: live OKLCH color swatches, 7 typography roles, geometric
//!   scales, 8-role syntax, 8-series dataviz, and WCAG 9-invariant audit table.
//! - `documents.html`, `charts.html`, `graphs.html`: curated section pages with
//!   side-by-side HTML5+SVG, colored Terminal ANSI preview (`to_preview_block()`),
//!   Plain ASCII, and GitHub-Flavored Markdown views.
//! - `<specimen-slug>.html`: dedicated multi-surface comparison page for every
//!   specimen in `surco-catalog`.
//! - `surco.css`, `surco.tokens.json`, `surco.ts`: downloadable token artifacts.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use surco_catalog::{Section, Specimen, catalog};
use surco_core::doc::{Block, Document};
use surco_core::text::{HeadingLevel, RichText};
use surco_html::{document_css, escape_html, render_document_fragment, static_page_csp_meta};
use surco_term::{ColorDepth, GlyphSet, TermOptions, render_document, render_plain};
use surco_tokens::Theme;
use surco_tokens::export::{export_default_dtcg_json, export_default_ts_tokens};

const THEME_SWITCHER_JS: &str = r#"(function(){
var root=document.documentElement;
var btns=document.querySelectorAll("[data-preset]");
function apply(theme,contrast){
  root.setAttribute("data-theme",theme);
  root.setAttribute("data-contrast",contrast);
  for(var i=0;i<btns.length;i++){
    var b=btns[i];
    var on=b.getAttribute("data-set-theme")===theme&&b.getAttribute("data-set-contrast")===contrast;
    b.setAttribute("aria-pressed",on?"true":"false");
  }
}
try{
  var saved=localStorage.getItem("surco-preset");
  if(saved){
    var parts=saved.split(":");
    if(parts.length===2&&(parts[0]==="dark"||parts[0]==="light")&&(parts[1]==="standard"||parts[1]==="high")){apply(parts[0],parts[1]);}
  }
}catch(_e){}
for(var i=0;i<btns.length;i++){
  btns[i].addEventListener("click",function(ev){
    var b=ev.currentTarget;
    var t=b.getAttribute("data-set-theme");
    var c=b.getAttribute("data-set-contrast");
    if(t&&c){
      apply(t,c);
      try{localStorage.setItem("surco-preset",t+":"+c);}catch(_e){}
    }
  });
}
})();"#;

const SHOWCASE_EXTRA_CSS: &str = r#"
/* Surco Static Showcase Layout */
.s-site-shell {
  max-width: 74rem;
  margin: 0 auto;
  padding: var(--s-space-lg) var(--s-space-md) var(--s-space-xxl);
}
.s-site-shell .s-doc {
  max-width: none;
}
.s-site-nav {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--s-space-md);
  padding: var(--s-space-sm) var(--s-space-md);
  margin-bottom: var(--s-space-lg);
  background: var(--s-surface-subtle);
  border: 1px solid var(--s-border-subtle);
  border-radius: var(--s-radius-md);
}
.s-site-nav-links {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--s-space-sm);
}
.s-site-brand {
  font-weight: var(--s-weight-title2);
  color: var(--s-ink-primary);
  text-decoration: none;
  margin-right: var(--s-space-sm);
}
.s-site-nav-links a {
  color: var(--s-ink-body);
  text-decoration: none;
  padding: var(--s-space-xxs) var(--s-space-xs);
  border-radius: var(--s-radius-sm);
  font-size: var(--s-text-label);
  font-weight: var(--s-weight-label);
}
.s-site-nav-links a:hover,
.s-site-nav-links a[aria-current="page"] {
  background: var(--s-ctrl-selected);
  color: var(--s-ink-primary);
}
.s-theme-bar {
  display: flex;
  flex-wrap: wrap;
  gap: var(--s-space-xxs);
}
.s-theme-btn {
  appearance: none;
  border: 1px solid var(--s-border-default);
  background: var(--s-surface-base);
  color: var(--s-ink-body);
  border-radius: var(--s-radius-sm);
  padding: 0.25rem 0.55rem;
  font-family: var(--s-font-sans);
  font-size: var(--s-text-caption);
  font-weight: var(--s-weight-label);
  cursor: pointer;
}
.s-theme-btn[aria-pressed="true"] {
  background: var(--s-ctrl-primary-bg);
  color: var(--s-ctrl-primary-ink);
  border-color: var(--s-border-focus);
}
.s-theme-btn:focus-visible {
  outline: 2px solid var(--s-border-focus);
  outline-offset: 2px;
}
.s-hero {
  padding: var(--s-space-lg);
  background: var(--s-surface-subtle);
  border: 1px solid var(--s-border-subtle);
  border-radius: var(--s-radius-lg);
  margin-bottom: var(--s-space-lg);
}
.s-hero h1 {
  margin: 0 0 var(--s-space-xs);
  font-size: var(--s-text-title1);
  color: var(--s-ink-primary);
}
.s-hero p {
  margin: 0 0 var(--s-space-sm);
  color: var(--s-ink-muted);
}
.s-artifact-links {
  display: flex;
  flex-wrap: wrap;
  gap: var(--s-space-sm);
  margin-top: var(--s-space-sm);
}
.s-artifact-pill {
  display: inline-block;
  padding: 0.25rem 0.6rem;
  border-radius: var(--s-radius-full);
  border: 1px solid var(--s-border-default);
  background: var(--s-surface-base);
  color: var(--s-ink-primary);
  font-family: var(--s-font-mono);
  font-size: var(--s-text-caption);
  text-decoration: none;
}
.s-swatch-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(12.5rem, 1fr));
  gap: var(--s-space-sm);
  margin: var(--s-space-sm) 0 var(--s-space-lg);
}
.s-swatch-card {
  border: 1px solid var(--s-border-subtle);
  border-radius: var(--s-radius-md);
  background: var(--s-surface-base);
  overflow: hidden;
}
.s-swatch-chip {
  height: 2.75rem;
  border-bottom: 1px solid var(--s-border-subtle);
}
.s-swatch-meta {
  padding: var(--s-space-xs) var(--s-space-sm);
  font-family: var(--s-font-mono);
  font-size: var(--s-text-caption);
  color: var(--s-ink-body);
}
.s-swatch-label {
  display: block;
  font-family: var(--s-font-sans);
  font-weight: var(--s-weight-label);
  color: var(--s-ink-primary);
}
.s-scale-row {
  display: flex;
  align-items: center;
  gap: var(--s-space-md);
  padding: var(--s-space-xs) 0;
  border-bottom: 1px solid var(--s-border-subtle);
}
.s-scale-bar {
  height: 0.75rem;
  background: var(--s-tone-accent-solid);
  border-radius: var(--s-radius-xs);
}
.s-radius-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(11rem, 1fr));
  gap: var(--s-space-sm);
  margin: var(--s-space-sm) 0 var(--s-space-lg);
}
.s-radius-sample {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--s-space-xs);
  min-height: 4.5rem;
  padding: var(--s-space-sm);
  background: var(--s-surface-raised);
  border: 1px solid var(--s-border-default);
  font-family: var(--s-font-mono);
  font-size: var(--s-text-caption);
  color: var(--s-ink-primary);
}
.s-surface-grid {
  display: grid;
  grid-template-columns: 1fr;
  gap: var(--s-space-md);
  margin: var(--s-space-md) 0 var(--s-space-xl);
}
.s-surface-card {
  border: 1px solid var(--s-border-subtle);
  border-radius: var(--s-radius-md);
  background: var(--s-surface-base);
  padding: var(--s-space-md);
  overflow-x: auto;
}
.s-surface-card > h3 {
  margin: 0 0 var(--s-space-sm);
  font-size: var(--s-text-label);
  text-transform: uppercase;
  letter-spacing: 0.04em;
  color: var(--s-ink-muted);
}
.s-raw-pre {
  margin: 0;
  padding: var(--s-space-sm);
  background: var(--s-surface-canvas);
  border: 1px solid var(--s-border-subtle);
  border-radius: var(--s-radius-sm);
  font-family: var(--s-font-mono);
  font-size: var(--s-text-code);
  line-height: 1.45;
  overflow-x: auto;
  white-space: pre;
}
.s-card-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(19rem, 1fr));
  gap: var(--s-space-md);
  margin-bottom: var(--s-space-lg);
}
.s-specimen-card {
  border: 1px solid var(--s-border-subtle);
  border-radius: var(--s-radius-md);
  background: var(--s-surface-base);
  padding: var(--s-space-md);
  display: flex;
  flex-direction: column;
  gap: var(--s-space-xs);
}
.s-specimen-card a {
  color: var(--s-tone-accent-fg);
  font-weight: var(--s-weight-title3);
  text-decoration: none;
}
.s-specimen-card a:hover {
  text-decoration: underline;
}
.s-specimen-id {
  font-family: var(--s-font-mono);
  font-size: var(--s-text-caption);
  color: var(--s-ink-muted);
}
"#;

/// Summary returned by [`export_static`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSummary {
    pub out_dir: PathBuf,
    pub pages_written: usize,
}

/// Returns the flat relative HTML filename for a specimen identifier.
#[must_use]
pub fn specimen_page_name(id: &str) -> String {
    format!("{}.html", id.replace('/', "-"))
}

/// Exports the complete Surco Design System & Document Showcase as a
/// zero-WASM, relative-path static HTML5 + inline SVG site under `out_dir`.
pub fn export_static(out_dir: &Path) -> io::Result<ExportSummary> {
    fs::create_dir_all(out_dir)?;

    // `document_css()` already bundles the complete default CSS custom-property tokens.
    let css = format!("{}\n{}", document_css(), SHOWCASE_EXTRA_CSS);
    fs::write(out_dir.join("surco.css"), css.as_bytes())?;
    fs::write(
        out_dir.join("surco.tokens.json"),
        export_default_dtcg_json().as_bytes(),
    )?;
    fs::write(
        out_dir.join("surco.ts"),
        export_default_ts_tokens().as_bytes(),
    )?;

    let specimens = catalog();
    let mut by_section: BTreeMap<Section, Vec<(Specimen, String)>> = BTreeMap::new();
    let mut pages_written = 0usize;

    // Build each specimen Document once and reuse across per-specimen and section pages.
    let built: Vec<(Specimen, Document)> = specimens
        .iter()
        .copied()
        .map(|s| (s, (s.build)()))
        .collect();

    // 1. Dedicated multi-surface comparison page for every specimen.
    for (specimen, doc) in &built {
        let rel = specimen_page_name(specimen.id);
        let html = render_specimen_page(specimen, doc);
        fs::write(out_dir.join(&rel), html.as_bytes())?;
        pages_written += 1;
        by_section
            .entry(specimen.section)
            .or_default()
            .push((*specimen, rel));
    }

    // 2. Curated section showcase pages (`tokens.html`, `documents.html`, `charts.html`, `graphs.html`).
    let tokens_specimens: Vec<(Specimen, &Document)> = built
        .iter()
        .filter(|(s, _)| s.section == Section::Tokens)
        .map(|(s, d)| (*s, d))
        .collect();
    fs::write(
        out_dir.join("tokens.html"),
        render_tokens_page(&tokens_specimens).as_bytes(),
    )?;
    pages_written += 1;

    let doc_specimens: Vec<(Specimen, &Document)> = built
        .iter()
        .filter(|(s, _)| matches!(s.section, Section::Documents | Section::CodeAndDiff))
        .map(|(s, d)| (*s, d))
        .collect();
    fs::write(
        out_dir.join("documents.html"),
        render_section_page(
            "Portable Documents & Diffs",
            "Structured receipts, responsive tables, parsed Markdown, and dual-gutter diffs across HTML5, ANSI terminal preview, Plain ASCII, and GFM.",
            "./documents.html",
            &doc_specimens,
        )
        .as_bytes(),
    )?;
    pages_written += 1;

    let chart_specimens: Vec<(Specimen, &Document)> = built
        .iter()
        .filter(|(s, _)| s.section == Section::Charts)
        .map(|(s, d)| (*s, d))
        .collect();
    fs::write(
        out_dir.join("charts.html"),
        render_section_page(
            "Static Data Visualizations",
            "Zero-WASM scoped inline SVG charts alongside Unicode/ASCII terminal bars and accessible Markdown tables.",
            "./charts.html",
            &chart_specimens,
        )
        .as_bytes(),
    )?;
    pages_written += 1;

    let graph_specimens: Vec<(Specimen, &Document)> = built
        .iter()
        .filter(|(s, _)| s.section == Section::Graphs)
        .map(|(s, d)| (*s, d))
        .collect();
    fs::write(
        out_dir.join("graphs.html"),
        render_section_page(
            "Layered Directed Graphs",
            "Deterministic Sugiyama DAG layout rendered as inline SVG, terminal box-drawing, and Mermaid Markdown.",
            "./graphs.html",
            &graph_specimens,
        )
        .as_bytes(),
    )?;
    pages_written += 1;

    // 3. Landing page (`index.html`).
    let index_html = render_index(&by_section, specimens.len());
    fs::write(out_dir.join("index.html"), index_html.as_bytes())?;
    pages_written += 1;

    Ok(ExportSummary {
        out_dir: out_dir.to_path_buf(),
        pages_written,
    })
}

fn render_shell(title: &str, active_href: &str, body_html: &str) -> String {
    let csp = static_page_csp_meta(Some(THEME_SWITCHER_JS));
    let nav_items = [
        ("./index.html", "Overview"),
        ("./tokens.html", "Tokens"),
        ("./documents.html", "Documents"),
        ("./charts.html", "Charts"),
        ("./graphs.html", "Graphs"),
    ];
    let mut nav_links = String::new();
    for (href, label) in nav_items {
        let current = if href == active_href {
            " aria-current=\"page\""
        } else {
            ""
        };
        let _ = write!(
            nav_links,
            "<a href=\"{href}\"{current}>{}</a>",
            escape_html(label)
        );
    }

    format!(
        "<!DOCTYPE html>\n<html lang=\"en\" data-theme=\"dark\" data-contrast=\"standard\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\">\n<title>{}</title>\n<link rel=\"stylesheet\" href=\"./surco.css\">\n</head>\n<body>\n<div class=\"s-site-shell\">\n<nav class=\"s-site-nav\" aria-label=\"Primary\">\n<div class=\"s-site-nav-links\"><a class=\"s-site-brand\" href=\"./index.html\">Surco</a>{nav_links}</div>\n<div class=\"s-theme-bar\" role=\"group\" aria-label=\"Theme preset\">\n<button type=\"button\" class=\"s-theme-btn\" data-preset=\"dark\" data-set-theme=\"dark\" data-set-contrast=\"standard\" aria-pressed=\"true\">Dark</button>\n<button type=\"button\" class=\"s-theme-btn\" data-preset=\"light\" data-set-theme=\"light\" data-set-contrast=\"standard\" aria-pressed=\"false\">Light</button>\n<button type=\"button\" class=\"s-theme-btn\" data-preset=\"hc-dark\" data-set-theme=\"dark\" data-set-contrast=\"high\" aria-pressed=\"false\">HC Dark</button>\n<button type=\"button\" class=\"s-theme-btn\" data-preset=\"hc-light\" data-set-theme=\"light\" data-set-contrast=\"high\" aria-pressed=\"false\">HC Light</button>\n</div>\n</nav>\n<main class=\"s-doc\">\n{body_html}\n</main>\n</div>\n<script>{THEME_SWITCHER_JS}</script>\n</body>\n</html>\n",
        escape_html(title)
    )
}

fn render_index(
    by_section: &BTreeMap<Section, Vec<(Specimen, String)>>,
    specimen_count: usize,
) -> String {
    let mut body = String::new();
    let _ = writeln!(
        body,
        "<header class=\"s-hero\"><h1>Surco Design System</h1><p>Zero-dependency perceptual OKLCH tokens, a 15-variant portable document IR, and deterministic renderers for ANSI/ASCII terminals, GitHub-Flavored Markdown, and static HTML5 + inline SVG.</p><p>{specimen_count} verified specimens across {} sections &middot; zero WebAssembly &middot; zero external assets.</p><div class=\"s-artifact-links\"><a class=\"s-artifact-pill\" href=\"./tokens.html\">Browse Tokens</a><a class=\"s-artifact-pill\" href=\"./documents.html\">Browse Documents</a><a class=\"s-artifact-pill\" href=\"./charts.html\">Browse Charts</a><a class=\"s-artifact-pill\" href=\"./graphs.html\">Browse Graphs</a><a class=\"s-artifact-pill\" href=\"./surco.css\">surco.css</a><a class=\"s-artifact-pill\" href=\"./surco.tokens.json\">surco.tokens.json</a><a class=\"s-artifact-pill\" href=\"./surco.ts\">surco.ts</a></div></header>",
        by_section.len()
    );

    for (section, entries) in by_section {
        let _ = write!(
            body,
            "<section class=\"s-section\"><h2>{}</h2><div class=\"s-card-grid\">",
            escape_html(section.label())
        );
        for (specimen, rel) in entries {
            let _ = write!(
                body,
                "<article class=\"s-specimen-card\"><a href=\"./{}\">{}</a><span class=\"s-specimen-id\">{}</span><p>{}</p></article>",
                escape_html(rel),
                escape_html(specimen.title),
                escape_html(specimen.id),
                escape_html(specimen.summary),
            );
        }
        body.push_str("</div></section>\n");
    }

    render_shell("Surco Design System", "./index.html", &body)
}

fn render_swatch_group(heading: &str, items: &[(&str, &str)]) -> String {
    let mut out = format!(
        "<section class=\"s-section\"><h2>{}</h2><div class=\"s-swatch-grid\">",
        escape_html(heading)
    );
    for &(label, var) in items {
        let _ = write!(
            out,
            "<div class=\"s-swatch-card\"><div class=\"s-swatch-chip\" style=\"background: var({var})\"></div><div class=\"s-swatch-meta\"><span class=\"s-swatch-label\">{}</span><code>{var}</code></div></div>",
            escape_html(label)
        );
    }
    out.push_str("</div></section>\n");
    out
}

fn render_tokens_page(specimens: &[(Specimen, &Document)]) -> String {
    let mut body = String::from(
        "<header class=\"s-hero\"><h1>Perceptual OKLCH Design Tokens</h1><p>Switch Dark, Light, High-Contrast Dark, and High-Contrast Light in the header to inspect live WCAG-verified CSS custom properties.</p><div class=\"s-artifact-links\"><a class=\"s-artifact-pill\" href=\"./surco.css\">surco.css</a><a class=\"s-artifact-pill\" href=\"./surco.tokens.json\">surco.tokens.json</a><a class=\"s-artifact-pill\" href=\"./surco.ts\">surco.ts</a></div></header>\n",
    );

    body.push_str(&render_swatch_group(
        "Surfaces & Borders",
        &[
            ("Canvas", "--s-surface-canvas"),
            ("Base", "--s-surface-base"),
            ("Subtle", "--s-surface-subtle"),
            ("Raised", "--s-surface-raised"),
            ("Overlay", "--s-surface-overlay"),
            ("Border Subtle", "--s-border-subtle"),
            ("Border Default", "--s-border-default"),
            ("Border Strong", "--s-border-strong"),
            ("Focus Ring", "--s-border-focus"),
        ],
    ));
    body.push_str(&render_swatch_group(
        "Ink & Semantic Tones",
        &[
            ("Ink Primary", "--s-ink-primary"),
            ("Ink Body", "--s-ink-body"),
            ("Ink Muted", "--s-ink-muted"),
            ("Accent Solid", "--s-tone-accent-solid"),
            ("Accent Fg", "--s-tone-accent-fg"),
            ("Info Solid", "--s-tone-info-solid"),
            ("Success Solid", "--s-tone-success-solid"),
            ("Warning Solid", "--s-tone-warning-solid"),
            ("Danger Solid", "--s-tone-danger-solid"),
        ],
    ));
    body.push_str(&render_swatch_group(
        "Eight-Role Syntax & Eight-Series Dataviz",
        &[
            ("Syntax Keyword", "--s-syntax-keyword"),
            ("Syntax Type", "--s-syntax-type"),
            ("Syntax Function", "--s-syntax-function"),
            ("Syntax String", "--s-syntax-string"),
            ("Syntax Number", "--s-syntax-number"),
            ("Syntax Comment", "--s-syntax-comment"),
            ("Syntax Attribute", "--s-syntax-attribute"),
            ("Syntax Macro", "--s-syntax-macro"),
            ("Dataviz 0", "--s-dataviz-0"),
            ("Dataviz 1", "--s-dataviz-1"),
            ("Dataviz 2", "--s-dataviz-2"),
            ("Dataviz 3", "--s-dataviz-3"),
            ("Dataviz 4", "--s-dataviz-4"),
            ("Dataviz 5", "--s-dataviz-5"),
            ("Dataviz 6", "--s-dataviz-6"),
            ("Dataviz 7", "--s-dataviz-7"),
        ],
    ));

    body.push_str("<section class=\"s-section\"><h2>Spacing Scale Visual</h2>");
    for (name, var) in [
        ("xxs", "--s-space-xxs"),
        ("xs", "--s-space-xs"),
        ("sm", "--s-space-sm"),
        ("md", "--s-space-md"),
        ("lg", "--s-space-lg"),
        ("xl", "--s-space-xl"),
        ("xxl", "--s-space-xxl"),
    ] {
        let _ = write!(
            body,
            "<div class=\"s-scale-row\"><code>{var}</code><div class=\"s-scale-bar\" style=\"width: calc(var({var}) * 8)\" aria-label=\"spacing {name}\"></div></div>"
        );
    }
    body.push_str("</section>\n");

    body.push_str("<section class=\"s-section\"><h2>Radius &amp; Elevation Samples</h2><div class=\"s-radius-grid\">");
    for (label, var) in [
        ("none", "--s-radius-none"),
        ("xs", "--s-radius-xs"),
        ("sm", "--s-radius-sm"),
        ("md", "--s-radius-md"),
        ("lg", "--s-radius-lg"),
        ("full", "--s-radius-full"),
    ] {
        let _ = write!(
            body,
            "<div class=\"s-radius-sample\" style=\"border-radius: var({var})\"><span>radius.{label}</span><code>{var}</code></div>"
        );
    }
    for (label, var) in [
        ("sm", "--s-shadow-sm"),
        ("md", "--s-shadow-md"),
        ("lg", "--s-shadow-lg"),
    ] {
        let _ = write!(
            body,
            "<div class=\"s-radius-sample\" style=\"border-radius: var(--s-radius-md); box-shadow: var({var})\"><span>shadow.{label}</span><code>{var}</code></div>"
        );
    }
    body.push_str("</div></section>\n");

    let combined = combine_specimens(specimens);
    body.push_str(&render_document_fragment(&combined));

    render_shell("Tokens — Surco Design System", "./tokens.html", &body)
}

fn render_section_page(
    heading: &str,
    subtitle: &str,
    active_href: &str,
    specimens: &[(Specimen, &Document)],
) -> String {
    let mut body = format!(
        "<header class=\"s-hero\"><h1>{}</h1><p>{}</p></header>\n",
        escape_html(heading),
        escape_html(subtitle),
    );

    // Combine all HTML+SVG specimens into one Document so `render_document_fragment`
    // assigns globally unique `s-svg-{idx}-` prefixes across the entire page.
    let combined = combine_specimens(specimens);
    body.push_str("<section class=\"s-surface-card\"><h3>HTML5 + Inline SVG</h3>");
    body.push_str(&render_document_fragment(&combined));
    body.push_str("</section>\n");

    for (specimen, doc) in specimens {
        let rel = specimen_page_name(specimen.id);
        let _ = write!(
            body,
            "<section class=\"s-section\"><h2><a href=\"./{}\">{}</a></h2>",
            escape_html(&rel),
            escape_html(specimen.title),
        );
        body.push_str(&render_terminal_and_markdown_panels(doc));
        body.push_str("</section>\n");
    }

    render_shell(
        &format!("{heading} — Surco Design System"),
        active_href,
        &body,
    )
}

fn render_specimen_page(specimen: &Specimen, doc: &Document) -> String {
    let active = match specimen.section {
        Section::Tokens => "./tokens.html",
        Section::Documents | Section::CodeAndDiff => "./documents.html",
        Section::Charts => "./charts.html",
        Section::Graphs => "./graphs.html",
    };

    let mut body = format!(
        "<header class=\"s-hero\"><h1>{}</h1><p>{}</p><div class=\"s-artifact-links\"><span class=\"s-artifact-pill\">{}</span><a class=\"s-artifact-pill\" href=\"{active}\">Back to {}</a></div></header>\n",
        escape_html(specimen.title),
        escape_html(specimen.summary),
        escape_html(specimen.id),
        escape_html(specimen.section.label()),
    );

    // Keep a single `<h1>` per HTML document: `.s-hero` already provides the
    // page title, so omit the duplicate `<h1 class="s-doc-title">` from the
    // embedded fragment while preserving subtitle, metadata, and every block.
    let mut fragment_doc = doc.clone();
    fragment_doc.title = None;
    body.push_str("<section class=\"s-surface-card\"><h3>HTML5 + Inline SVG</h3>");
    body.push_str(&render_document_fragment(&fragment_doc));
    body.push_str("</section>\n");
    body.push_str(&render_terminal_and_markdown_panels(doc));

    render_shell(
        &format!("{} — Surco Design System", specimen.title),
        active,
        &body,
    )
}

fn render_terminal_and_markdown_panels(doc: &Document) -> String {
    let theme = Theme::dark();

    // Colored Terminal ANSI preview via `CellGrid::to_preview_block()` (zero raw escape round-tripping).
    let unicode_grid = render_document(
        doc,
        &TermOptions::new(96, &theme)
            .color_depth(ColorDepth::Truecolor)
            .glyphs(GlyphSet::Unicode),
    );
    let preview_doc = Document::new().with(unicode_grid.to_preview_block());
    let ansi_preview_html = render_document_fragment(&preview_doc);

    // Plain ASCII fallback preview.
    let ascii_grid = render_document(
        doc,
        &TermOptions::new(80, &theme)
            .color_depth(ColorDepth::Plain)
            .glyphs(GlyphSet::Ascii),
    );
    let ascii_text = render_plain(&ascii_grid);

    // GitHub-Flavored Markdown source preview.
    let md_text = surco_markdown::page(doc);

    format!(
        "<div class=\"s-surface-grid\">\n<section class=\"s-surface-card\"><h3>Terminal Preview (Unicode + Semantic Tones)</h3>{ansi_preview_html}</section>\n<details class=\"s-disclosure\"><summary class=\"s-disclosure-summary\">Plain ASCII (80 cols)</summary><div class=\"s-disclosure-body\"><pre class=\"s-raw-pre\">{}</pre></div></details>\n<details class=\"s-disclosure\"><summary class=\"s-disclosure-summary\">GitHub-Flavored Markdown</summary><div class=\"s-disclosure-body\"><pre class=\"s-raw-pre\">{}</pre></div></details>\n</div>\n",
        escape_html(&ascii_text),
        escape_html(&md_text),
    )
}

fn shift_headings_deeper(blocks: &[Block]) -> Vec<Block> {
    blocks
        .iter()
        .map(|block| match block {
            Block::Section {
                level,
                title,
                subtitle,
                children,
            } => Block::Section {
                level: level.map(HeadingLevel::deeper),
                title: title.clone(),
                subtitle: subtitle.clone(),
                children: shift_headings_deeper(children),
            },
            Block::Disclosure {
                summary,
                open,
                body,
            } => Block::Disclosure {
                summary: summary.clone(),
                open: *open,
                body: shift_headings_deeper(body),
            },
            Block::Callout {
                tone,
                icon,
                title,
                body,
            } => Block::Callout {
                tone: *tone,
                icon: *icon,
                title: title.clone(),
                body: shift_headings_deeper(body),
            },
            Block::List { ordered, items } => Block::List {
                ordered: *ordered,
                items: items
                    .iter()
                    .map(|item| {
                        let mut cloned = item.clone();
                        cloned.children = shift_headings_deeper(&item.children);
                        cloned
                    })
                    .collect(),
            },
            Block::AtDepth { depth, child } => Block::AtDepth {
                depth: *depth,
                child: Box::new(
                    shift_headings_deeper(std::slice::from_ref(child.as_ref()))
                        .into_iter()
                        .next()
                        .unwrap_or(Block::Empty),
                ),
            },
            other => other.clone(),
        })
        .collect()
}

fn combine_specimens(specimens: &[(Specimen, &Document)]) -> Document {
    let mut combined = Document::new();
    for (specimen, doc) in specimens {
        let mut children = Vec::new();
        if !doc.metadata.is_empty() {
            children.push(Block::KeyValue {
                rows: doc.metadata.clone(),
            });
        }
        children.extend(shift_headings_deeper(&doc.blocks));
        combined = combined.with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain(
                doc.title
                    .clone()
                    .unwrap_or_else(|| specimen.title.to_string()),
            ),
            subtitle: doc.subtitle.clone(),
            children,
        });
    }
    combined
}

/// Builds a compact portable summary document for `surco export`.
#[must_use]
pub fn export_summary_doc(summary: &ExportSummary) -> Document {
    Document::new()
        .title("Static Export Complete")
        .with(Block::paragraph(RichText::plain(format!(
            "Exported {} static HTML pages to {}",
            summary.pages_written,
            summary.out_dir.display()
        ))))
}
