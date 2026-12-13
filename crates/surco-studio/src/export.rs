//! Zero-WASM static HTML5 + inline SVG site exporter (`surco export <dir>`).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use surco_catalog::{Section, Specimen, catalog};
use surco_core::doc::{Block, Document};
use surco_core::text::RichText;
use surco_html::{Page, document_css, escape_html, static_page_csp_meta};
use surco_tokens::export::{
    CssExportOptions, export_default_css_bundle, export_default_dtcg_json, export_default_ts_tokens,
};

/// Summary returned by [`export_static`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSummary {
    pub out_dir: PathBuf,
    pub pages_written: usize,
}

/// Exports the entire Surco design system and document specimen catalog as a
/// self-contained, relative-path static HTML5 + inline SVG site under `out_dir`.
pub fn export_static(out_dir: &Path) -> io::Result<ExportSummary> {
    fs::create_dir_all(out_dir)?;

    let combined_css = format!(
        "{}\n\n{}\n",
        export_default_css_bundle(&CssExportOptions::default()),
        document_css()
    );
    fs::write(out_dir.join("surco.css"), combined_css.as_bytes())?;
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

    for specimen in specimens {
        let rel = format!("{}.html", specimen.id.replace('/', "-"));
        let dest = out_dir.join(&rel);
        let doc = (specimen.build)();
        let html = Page::new(&doc)
            .title(specimen.title)
            .with_external_stylesheet("./surco.css")
            .render();
        fs::write(&dest, html.as_bytes())?;
        pages_written += 1;
        by_section
            .entry(specimen.section)
            .or_default()
            .push((specimen, rel));
    }

    let index_html = render_index(&by_section, pages_written);
    fs::write(out_dir.join("index.html"), index_html.as_bytes())?;
    pages_written += 1;

    Ok(ExportSummary {
        out_dir: out_dir.to_path_buf(),
        pages_written,
    })
}

fn render_index(
    by_section: &BTreeMap<Section, Vec<(Specimen, String)>>,
    specimen_count: usize,
) -> String {
    let mut sections = String::new();
    for (section, entries) in by_section {
        sections.push_str(&format!(
            "<section class=\"s-section\"><h2>{}</h2><ul class=\"s-list\">",
            escape_html(section.label())
        ));
        for (specimen, rel) in entries {
            sections.push_str(&format!(
                "<li><a href=\"{}\"><strong>{}</strong></a> — <span class=\"s-tone-muted\">{}</span></li>",
                escape_html(rel),
                escape_html(specimen.title),
                escape_html(specimen.summary),
            ));
        }
        sections.push_str("</ul></section>");
    }

    let csp = static_page_csp_meta(None);
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\">\n<title>Surco Design System</title>\n<link rel=\"stylesheet\" href=\"./surco.css\">\n</head>\n<body>\n<main class=\"s-doc\">\n<header class=\"s-doc-header\"><h1>Surco Design System</h1><p class=\"s-doc-subtitle\">{specimen_count} specimens across {} sections</p><p><a href=\"./surco.tokens.json\">surco.tokens.json</a> &middot; <a href=\"./surco.ts\">surco.ts</a> &middot; <a href=\"./surco.css\">surco.css</a></p></header>\n{sections}\n</main>\n</body>\n</html>\n",
        by_section.len()
    )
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
