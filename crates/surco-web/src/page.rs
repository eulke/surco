//! Standalone HTML5 document wrapper, CSP head, `<title>` derivation, and
//! 3-column `.page` layout (`.toc`, `.doc`, `.decide`).

use surco_core::{Block, Doc};
use surco_tokens::Theme;

use super::blocks::{self, Reader};
use super::style;
use super::text::esc;
use super::{DEFAULT_TITLE, GLYPHS};

/// Renders the complete standalone HTML5 document with CSP meta tag, `--s-*`
/// CSS custom properties, stylesheet, body, and clipboard copy script.
pub(super) fn whole(doc: &Doc, custom_title: Option<&str>, custom_theme: Option<&Theme>) -> String {
    let title = title(doc, custom_title);
    let tokens = match custom_theme {
        Some(theme) => style::token_stylesheet(theme),
        None => style::adaptive_token_stylesheet(),
    };
    let css = include_str!("page.css");
    let body = body(doc);
    let script = include_str!("copy.js");
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'">
<title>{title}</title>
<style>
{tokens}
{css}
</style>
</head>
<body>
{body}
<script>
{script}
</script>
</body>
</html>
"#
    )
}

fn title(doc: &Doc, custom_title: Option<&str>) -> String {
    if let Some(custom) = custom_title.map(str::trim).filter(|t| !t.is_empty()) {
        return esc(custom);
    }
    let headline = doc.blocks().iter().find_map(|block| match block {
        Block::Headline(headline) => Some(headline),
        _ => None,
    });
    let name = doc.blocks().iter().find_map(|block| match block {
        Block::Title(title) => Some(title.name.text()),
        _ => None,
    });
    let said = match (headline, name) {
        (Some(headline), _) => {
            let sep = GLYPHS.spaced_sep();
            let parts: Vec<String> = [headline.subject.as_str(), headline.said.as_str()]
                .into_iter()
                .chain(headline.edge.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            if parts.is_empty() {
                DEFAULT_TITLE.to_string()
            } else {
                parts.join(sep.as_str())
            }
        }
        (None, Some(name)) if !name.trim().is_empty() => name,
        _ => DEFAULT_TITLE.to_string(),
    };
    esc(&said)
}

/// Renders the structural 3-column `.page` body (`<nav class="toc">`,
/// `<main class="doc">`, `<aside class="decide">`) without `<head>` or scripts.
pub(super) fn body(doc: &Doc) -> String {
    let decision = doc.decision_at();
    let mut main = Reader::new();
    let main_blocks = doc
        .blocks()
        .iter()
        .enumerate()
        .filter(|(at, _)| Some(*at) != decision)
        .map(|(_, block)| blocks::block(&mut main, block, 0))
        .filter(|drawn| !drawn.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let nav = contents(&main);
    let aside = decision
        .and_then(|at| doc.blocks().get(at))
        .map(|block| {
            let mut reader = Reader::after(&main);
            blocks::block(&mut reader, block, 0)
        })
        .filter(|drawn| !drawn.trim().is_empty());
    let mut classes = vec!["page"];
    if nav.is_none() {
        classes.push("no-toc");
    }
    if aside.is_none() {
        classes.push("no-decide");
    }
    let mut lines = vec![format!(r#"<div class="{}">"#, classes.join(" "))];
    lines.extend(nav);
    lines.push(r#"<main class="doc">"#.to_string());
    lines.push(main_blocks);
    lines.push("</main>".to_string());
    if let Some(aside) = aside {
        lines.push(r#"<aside class="decide" aria-label="what this waits on">"#.to_string());
        lines.push(aside);
        lines.push("</aside>".to_string());
    }
    lines.push("</div>".to_string());
    lines.join("\n")
}

fn contents(reader: &Reader) -> Option<String> {
    let links: Vec<String> = reader
        .toc
        .iter()
        .filter(|entry| entry.depth <= 1)
        .map(|entry| {
            let class = match entry.depth {
                0 => "",
                _ => r#" class="sub""#,
            };
            format!(
                r##"<a{class} href="#{}">{}</a>"##,
                esc(&entry.id),
                entry.title
            )
        })
        .collect();
    (links.len() >= 2).then(|| {
        format!(
            r#"<nav class="toc" aria-label="on this page"><h2>on this page</h2>{}</nav>"#,
            links.concat()
        )
    })
}
