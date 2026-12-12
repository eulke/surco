//! Static HTML catalog site exporter (`surco export <dir>`).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use surco_catalog::{Family, StoryKind, catalog};
use surco_core::components::{Code, Heading, Prose};
use surco_core::{Doc, Glyphs, Input, Motion, Posture, View};
use surco_web::csp::static_page_csp_meta;
use surco_web::{Page, adaptive_stylesheet, esc};

/// Summary returned by [`export_static`].
#[derive(Debug, Clone)]
pub struct ExportSummary {
    pub out_dir: PathBuf,
    pub pages_written: usize,
}

/// Exports the entire Surco catalog as self-contained static HTML pages under
/// `out_dir`, plus `index.html`, `style.css`, and (when present) the browser
/// bundle under `app/` stamped with `data-routing="hash"`.
pub fn export_static(out_dir: &Path) -> io::Result<ExportSummary> {
    let discovered = find_web_bundle_dir();
    export_static_with_bundle(out_dir, discovered.as_deref())
}

/// Exports the Surco catalog to `out_dir`, optionally embedding the browser
/// bundle from `bundle_dir` under `app/` with hash routing enabled.
pub fn export_static_with_bundle(
    out_dir: &Path,
    bundle_dir: Option<&Path>,
) -> io::Result<ExportSummary> {
    fs::create_dir_all(out_dir)?;
    fs::write(out_dir.join("style.css"), adaptive_stylesheet())?;

    let stories = catalog();
    let mut by_family: BTreeMap<Family, Vec<(&str, &str, String)>> = BTreeMap::new();
    let mut pages_written = 0usize;

    for story in &stories {
        let rel = format!("stories/{}.html", story.id);
        let dest = out_dir.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }

        let html = match story.kind {
            StoryKind::Document(build) => {
                let doc = build().with(Heading::new("Source")).with(Code::whole(
                    story.id,
                    None,
                    story.source,
                ));
                Page::new(story.title).draw(&doc)
            }
            StoryKind::Region { build, .. } => {
                let doc = build().with(Heading::new("Source")).with(Code::whole(
                    story.id,
                    None,
                    story.source,
                ));
                Page::new(story.title).draw(&doc)
            }
            StoryKind::Prompt { build, .. } => {
                let doc = build().doc().with(Heading::new("Source")).with(Code::whole(
                    story.id,
                    None,
                    story.source,
                ));
                Page::new(story.title).draw(&doc)
            }
            StoryKind::Application { build, .. } => {
                let (mut app, _) = build();
                let _ = app.update(Input::Posture(Posture::Web));
                let screen = app.view(&View {
                    glyphs: Glyphs::Unicode,
                    motion: Motion::Still,
                    posture: Posture::Web,
                    beside: true,
                });
                Page::new(story.title).draw_screen(&screen)
            }
        };

        fs::write(&dest, html)?;
        pages_written += 1;
        by_family
            .entry(story.family)
            .or_default()
            .push((story.id, story.title, rel));
    }

    let mut has_web_app = false;
    if let Some(bundle_dir) = bundle_dir
        && bundle_dir.join("index.html").is_file()
        && bundle_dir.join("pkg").is_dir()
    {
        copy_web_bundle(bundle_dir, out_dir)?;
        has_web_app = true;
    }

    let index_html = render_index(&by_family, pages_written, has_web_app);
    fs::write(out_dir.join("index.html"), index_html)?;
    pages_written += 1;

    Ok(ExportSummary {
        out_dir: out_dir.to_path_buf(),
        pages_written,
    })
}

fn find_web_bundle_dir() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("SURCO_WEB_BUNDLE_DIR") {
        let p = PathBuf::from(custom);
        if p.join("index.html").is_file() && p.join("pkg").is_dir() {
            return Some(p);
        }
    }
    let default = PathBuf::from("target/surco-web");
    if default.join("index.html").is_file() && default.join("pkg").is_dir() {
        return Some(default);
    }
    None
}

fn copy_web_bundle(src: &Path, dest: &Path) -> io::Result<()> {
    let app_dir = dest.join("app");
    copy_dir_recursive(src, &app_dir)?;
    let index_path = app_dir.join("index.html");
    if index_path.is_file() {
        let html = fs::read_to_string(&index_path)?;
        let stamped = stamp_hash_routing(&html);
        fs::write(&index_path, stamped)?;
    }
    Ok(())
}

fn stamp_hash_routing(html: &str) -> String {
    if html.contains(r#"data-routing="history""#) {
        html.replace(r#"data-routing="history""#, r#"data-routing="hash""#)
    } else if html.contains(r#"id="surco-root""#) && !html.contains("data-routing=") {
        html.replace(
            r#"id="surco-root""#,
            r#"id="surco-root" data-routing="hash""#,
        )
    } else {
        html.to_string()
    }
}

fn copy_dir_recursive(src: &Path, dest: &Path) -> io::Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dest.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

fn render_index(
    by_family: &BTreeMap<Family, Vec<(&str, &str, String)>>,
    story_count: usize,
    has_web_app: bool,
) -> String {
    let mut sections = String::new();
    for (family, entries) in by_family {
        sections.push_str(&format!(
            "<section class=\"s-panel\"><h2>{}</h2><ul>",
            esc(family.label())
        ));
        for (id, title, rel) in entries {
            sections.push_str(&format!(
                "<li><a href=\"{}\"><strong>{}</strong></a> <span class=\"s-tone-muted\">{}</span></li>",
                esc(rel),
                esc(title),
                esc(id)
            ));
        }
        sections.push_str("</ul></section>");
    }

    let app_banner = if has_web_app {
        "<p><a class=\"s-btn s-primary\" href=\"app/index.html\">Open Interactive Browser Studio</a></p>"
    } else {
        ""
    };
    let css = adaptive_stylesheet();
    let csp = static_page_csp_meta(None);
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\">\n<title>Surco Catalog</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n<main class=\"s-doc s-stack s-axis-v s-gap-lg\" style=\"max-width:60rem;margin:0 auto\">\n<header><h1 class=\"s-type-title1\">Surco Catalog</h1><p class=\"s-type-caption\">{story_count} stories across {} families</p>{app_banner}</header>\n{sections}\n</main>\n</body>\n</html>\n",
        by_family.len()
    )
}

/// Builds a compact terminal summary document for `surco export`.
#[must_use]
pub fn export_summary_doc(summary: &ExportSummary) -> Doc {
    Doc::new().with(Prose::new(format!(
        "Exported {} static HTML files to {}",
        summary.pages_written,
        summary.out_dir.display()
    )))
}
