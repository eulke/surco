//! Unified rendering engine across terminal, Markdown, and HTML surfaces.

use surco_cli::{Terminal, strip_sgr};
use surco_core::glyphs::InAscii;
use surco_core::width::cell_width;
use surco_core::{Doc, Line, Surface};
use surco_markdown::Markdown;
use surco_tokens::{Theme, assert_wcag_floors};
use surco_web::Html;

use crate::ansi_html::{escape_html, lines_to_html};
use crate::model::{ComposerConfig, PreviewKind, RenderOutput, SurfaceKind, clamp_width};
use crate::presets::{build_doc, build_rust_snippet};

/// Formats the live column ruler for `width` display cells (e.g. `────────────── 72c`).
#[must_use]
pub fn format_ruler(width: u16, ascii: bool) -> String {
    let w = clamp_width(width) as usize;
    let label = format!(" {w}c");
    let rule_len = w.saturating_sub(label.len()).max(8);
    let ch = if ascii { '-' } else { '─' };
    format!("{}{}", ch.to_string().repeat(rule_len), label)
}

/// Renders a [`ComposerConfig`] into HTML, plain text, overflow metrics, and Rust code.
#[must_use]
pub fn render_composer(
    config: &ComposerConfig,
    extra_text: Option<&str>,
    extra_link: Option<&str>,
) -> RenderOutput {
    let doc = build_doc(config, extra_text, extra_link);
    render_doc_for_surface(&doc, config)
}

/// Renders an arbitrary [`Doc`] using `config`'s surface, depth, and width.
#[must_use]
pub fn render_doc_for_surface(doc: &Doc, config: &ComposerConfig) -> RenderOutput {
    let width = clamp_width(config.width);
    let width_usize = usize::from(width);
    let scoped = doc.at_depth(config.depth);
    let scoped = if config.surface.is_ascii() {
        scoped.in_ascii()
    } else {
        scoped
    };

    let theme = config.surface.theme();
    let look = config.surface.look(width);
    let ruler = format_ruler(width, config.surface.is_ascii());
    let meta = format!(
        "{} · {} · {} cols",
        config.surface.label(),
        crate::model::depth_id(config.depth),
        width
    );
    let rust_code = build_rust_snippet(config);

    let wcag_dark_ok = assert_wcag_floors(&Theme::dark()).is_ok();
    let wcag_light_ok = assert_wcag_floors(&Theme::light()).is_ok();

    match config.surface {
        SurfaceKind::Markdown => {
            let md = Markdown::new().draw(&scoped);
            let line_count = md.lines().count();
            let max_line_width = md.lines().map(cell_width).max().unwrap_or(0);
            let overflow_count = md.lines().filter(|l| cell_width(l) > width_usize).count();
            let preview_html = if md.trim().is_empty() {
                "<span class=\"s-muted\">(empty Doc — toggle blocks on the left)</span>".to_string()
            } else {
                escape_html(&md)
            };
            RenderOutput {
                meta,
                ruler,
                preview_kind: PreviewKind::Markdown,
                preview_html,
                plain_text: md,
                overflow_count,
                max_line_width,
                line_count,
                rust_code,
                wcag_dark_ok,
                wcag_light_ok,
            }
        }
        SurfaceKind::Html => {
            let body_html = Html::new().with_theme(Theme::dark()).body(&scoped);
            let preview_html = if body_html.trim().is_empty() {
                "<div class=\"s-muted\">(empty Doc — toggle blocks on the left)</div>".to_string()
            } else {
                body_html.clone()
            };
            let plain_text = body_html.clone();
            RenderOutput {
                meta,
                ruler,
                preview_kind: PreviewKind::Html,
                preview_html,
                plain_text,
                overflow_count: 0,
                max_line_width: width_usize,
                line_count: body_html.lines().count(),
                rust_code,
                wcag_dark_ok,
                wcag_light_ok,
            }
        }
        _ => {
            let term = Terminal::on(look).with_theme(theme);
            let lines: Vec<Line> = term.lines(&scoped);
            let drawn = term.draw(&scoped);
            let plain_text = strip_sgr(&drawn);
            let max_line_width = lines
                .iter()
                .map(|l| cell_width(&l.text()))
                .max()
                .unwrap_or(0);
            let overflow_count = lines
                .iter()
                .filter(|l| cell_width(&l.text()) > width_usize)
                .count();
            let preview_html = if lines.is_empty() {
                "<span class=\"s-muted\">(empty Doc — toggle blocks on the left)</span>".to_string()
            } else {
                lines_to_html(&lines, look.paint, &theme)
            };
            RenderOutput {
                meta,
                ruler,
                preview_kind: PreviewKind::Terminal,
                preview_html,
                plain_text,
                overflow_count,
                max_line_width,
                line_count: lines.len(),
                rust_code,
                wcag_dark_ok,
                wcag_light_ok,
            }
        }
    }
}
