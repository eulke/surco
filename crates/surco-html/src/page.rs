//! Semantic HTML5 document & full-page renderer built directly on
//! [`surco_core::doc::Document`] and [`surco_tokens::export`].

use core::fmt::Write;

use surco_core::doc::{
    Badge, BadgeVariant, Block, CodeLine, ColumnAlign, Document, KeyValueRow, ListItem,
    ProgressKind, TableColumn, TableRow,
};
use surco_core::icon::IconKind;
use surco_core::link::{Link, Target};
use surco_core::text::{
    CodeLineRole, DiffMark, HeadingLevel, RichText, TextFill, TextRun, WrapMode,
};
use surco_tokens::export::{CssExportOptions, export_default_css_bundle, theme_to_css_vars};
use surco_tokens::{Syntax, Theme, Tone, TypeRole};

use crate::csp::static_page_csp_meta;
use crate::escape::{
    sanitize_inline_script, write_escaped_attr, write_escaped_dq_attr, write_escaped_html,
};
use crate::icon::write_icon_svg;
use crate::meter::{write_bars, write_meter, write_meter_css};
use crate::svg::{render_chart_svg, render_graph_svg};

/// Complete standalone static HTML5 page builder wrapping a [`Document`].
#[derive(Debug, Clone)]
pub struct Page<'a> {
    doc: &'a Document,
    title: Option<String>,
    theme: Option<Theme>,
    external_stylesheet: Option<String>,
    inline_script: Option<String>,
}

impl<'a> Page<'a> {
    /// Creates a new page builder for `doc`.
    #[must_use]
    pub const fn new(doc: &'a Document) -> Self {
        Self {
            doc,
            title: None,
            theme: None,
            external_stylesheet: None,
            inline_script: None,
        }
    }

    /// Overrides the HTML `<title>` element (defaults to `doc.title` or `"Surco Document"`).
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Pins the page's initial [`Theme`] (`light`, `dark`, `high-contrast-light`,
    /// `high-contrast-dark`, or a custom theme emitted as a `:root[data-theme="custom"]`
    /// override). When omitted, the page adapts to OS `prefers-color-scheme`
    /// and `prefers-contrast`.
    #[must_use]
    pub const fn theme(mut self, theme: Theme) -> Self {
        self.theme = Some(theme);
        self
    }

    /// Links a same-origin relative external stylesheet
    /// (`<link rel="stylesheet" href="...">`) instead of embedding
    /// [`document_css`] inline.
    ///
    /// Unsafe or external stylesheet URLs (e.g. `https://...`, `javascript:`,
    /// `data:`, `file://`, protocol-relative `//`, or `..` traversal) are
    /// rejected safely by falling back to embedded CSS so the page obeys
    /// `style-src 'self' 'unsafe-inline'`.
    #[must_use]
    pub fn with_external_stylesheet(mut self, href: impl Into<String>) -> Self {
        let raw = href.into();
        if let Some(parsed) = Link::parse(&raw)
            && let Target::Relative(rel) = parsed.target()
        {
            self.external_stylesheet = Some(rel.to_string());
        } else {
            self.external_stylesheet = None;
        }
        self
    }

    /// Attaches a progressive-enhancement inline `<script>` body.
    ///
    /// Premature `</script` breakouts are neutralized deterministically before
    /// SHA-256 CSP hashing so the emitted `<meta>` `'sha256-...'` source token
    /// matches the script bytes 1:1.
    #[must_use]
    pub fn with_inline_script(mut self, script: impl Into<String>) -> Self {
        let sanitized = sanitize_inline_script(&script.into());
        if sanitized.is_empty() {
            self.inline_script = None;
        } else {
            self.inline_script = Some(sanitized);
        }
        self
    }

    /// Renders a complete, self-contained HTML5 document string.
    #[must_use]
    pub fn render(&self) -> String {
        let title_text = self
            .title
            .as_deref()
            .or(self.doc.title.as_deref())
            .unwrap_or("Surco Document");

        let csp = static_page_csp_meta(self.inline_script.as_deref());
        let (theme_attrs, custom_theme) = match self.theme {
            None => ("", None),
            Some(t) if t == Theme::light() => {
                (r#" data-theme="light" data-contrast="standard""#, None)
            }
            Some(t) if t == Theme::dark() => {
                (r#" data-theme="dark" data-contrast="standard""#, None)
            }
            Some(t) if t == Theme::high_contrast_light() => {
                (r#" data-theme="light" data-contrast="high""#, None)
            }
            Some(t) if t == Theme::high_contrast_dark() => {
                (r#" data-theme="dark" data-contrast="high""#, None)
            }
            Some(custom) => (
                r#" data-theme="custom" data-contrast="standard""#,
                Some(custom),
            ),
        };

        let mut out = String::with_capacity(8192);
        out.push_str("<!DOCTYPE html>\n<html lang=\"en\"");
        out.push_str(theme_attrs);
        out.push_str(">\n<head>\n<meta charset=\"utf-8\">\n");
        out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
        out.push_str("<meta http-equiv=\"Content-Security-Policy\" content=\"");
        write_escaped_dq_attr(&mut out, &csp);
        out.push_str("\">\n<title>");
        write_escaped_html(&mut out, title_text);
        out.push_str("</title>\n");

        if let Some(href) = &self.external_stylesheet {
            out.push_str("<link rel=\"stylesheet\" href=\"");
            write_escaped_attr(&mut out, href);
            out.push_str("\">\n");
            if let Some(custom) = custom_theme {
                out.push_str("<style>\n:root[data-theme=\"custom\"] {\n");
                out.push_str(&theme_to_css_vars(&custom, "s"));
                out.push_str("}\n</style>\n");
            }
        } else {
            out.push_str("<style>\n");
            out.push_str(&document_css());
            if let Some(custom) = custom_theme {
                out.push_str("\n:root[data-theme=\"custom\"] {\n");
                out.push_str(&theme_to_css_vars(&custom, "s"));
                out.push_str("}\n");
            }
            out.push_str("</style>\n");
        }

        out.push_str("</head>\n<body>\n<main class=\"s-doc\">\n");
        out.push_str(&render_document_fragment(self.doc));
        out.push_str("</main>\n");
        if let Some(script) = &self.inline_script {
            out.push_str("<script>");
            out.push_str(script);
            out.push_str("</script>\n");
        }
        out.push_str("</body>\n</html>\n");
        out
    }
}

/// Returns the complete token-driven CSS stylesheet (`surco-tokens` custom
/// properties + semantic HTML5/SVG document layout rules) suitable for
/// standalone `<style>` embedding or writing to a shared `surco.css` file.
#[must_use]
pub fn document_css() -> String {
    let mut css = export_default_css_bundle(&CssExportOptions::default());
    css.push('\n');
    css.push_str(DOCUMENT_COMPONENT_CSS);
    write_meter_css(&mut css);
    css
}

/// Renders `doc` as a semantic HTML5 fragment (without `<html>`/`<head>`/`<body>`
/// chrome) with monotonic, globally unique per-SVG `<defs>` IDs.
#[must_use]
pub fn render_document_fragment(doc: &Document) -> String {
    let mut out = String::with_capacity(2048);
    let mut svg_idx = 0usize;

    let has_doc_title = doc.title.as_deref().is_some_and(|t| !t.is_empty());
    let has_doc_subtitle = doc.subtitle.as_ref().is_some_and(|s| !s.is_empty());
    let has_meta = !doc.metadata.is_empty();

    if has_doc_title || has_doc_subtitle || has_meta {
        out.push_str("<header class=\"s-doc-header\">\n");
        if let Some(title) = doc.title.as_deref().filter(|t| !t.is_empty()) {
            out.push_str("<h1 class=\"s-doc-title\">");
            write_escaped_html(&mut out, title);
            out.push_str("</h1>\n");
        }
        if let Some(sub) = doc.subtitle.as_ref().filter(|s| !s.is_empty()) {
            out.push_str("<p class=\"s-doc-subtitle\">");
            write_rich_text(&mut out, sub);
            out.push_str("</p>\n");
        }
        if has_meta {
            write_key_value(&mut out, &doc.metadata, true);
        }
        out.push_str("</header>\n");
    }

    let initial_heading = if has_doc_title {
        HeadingLevel::H2
    } else {
        HeadingLevel::H1
    };
    for block in &doc.blocks {
        write_block(&mut out, block, initial_heading, &mut svg_idx);
    }

    out
}

fn write_block(
    out: &mut String,
    block: &Block,
    default_heading: HeadingLevel,
    svg_idx: &mut usize,
) {
    match block {
        Block::Empty => {}
        Block::Section {
            level,
            title,
            subtitle,
            children,
        } => {
            let lvl = level.unwrap_or(default_heading);
            let tag = heading_tag(lvl);
            out.push_str("<section class=\"s-section\">\n<header class=\"s-section-head\">\n");
            let _ = write!(out, "<{tag} class=\"s-heading s-{tag}\">");
            write_rich_text(out, title);
            let _ = writeln!(out, "</{tag}>");
            if let Some(sub) = subtitle.as_ref().filter(|s| !s.is_empty()) {
                out.push_str("<p class=\"s-section-subtitle\">");
                write_rich_text(out, sub);
                out.push_str("</p>\n");
            }
            out.push_str("</header>\n");
            let next_heading = lvl.deeper();
            for child in children {
                write_block(out, child, next_heading, svg_idx);
            }
            out.push_str("</section>\n");
        }
        Block::Paragraph {
            role,
            wrap,
            content,
        } => {
            let role_cls = type_role_class(*role);
            let wrap_cls = wrap_mode_class(*wrap);
            let _ = write!(out, "<p class=\"s-p {role_cls} {wrap_cls}\">");
            write_rich_text(out, content);
            out.push_str("</p>\n");
        }
        Block::List { ordered, items } => {
            let tag = if *ordered { "ol" } else { "ul" };
            let _ = writeln!(out, "<{tag} class=\"s-list\">");
            for item in items {
                write_list_item(out, item, default_heading, svg_idx);
            }
            let _ = writeln!(out, "</{tag}>");
        }
        Block::KeyValue { rows } => {
            write_key_value(out, rows, false);
        }
        Block::Table {
            caption,
            columns,
            rows,
            empty,
        } => {
            write_table(out, caption.as_deref(), columns, rows, empty.as_deref());
        }
        Block::CodeBlock {
            title,
            caption,
            language,
            lines,
        } => {
            write_code_block(
                out,
                title.as_deref(),
                caption.as_deref(),
                language.as_deref(),
                lines,
            );
        }
        Block::Callout {
            tone,
            icon,
            title,
            body,
        } => {
            let tone_cls = tone_class(*tone);
            let _ = writeln!(out, "<aside class=\"s-callout {tone_cls}\">");
            if icon.is_some() || title.as_ref().is_some_and(|t| !t.is_empty()) {
                out.push_str("<div class=\"s-callout-head\">");
                if let Some(ic) = *icon {
                    write_icon_svg(out, ic, "s-callout-icon");
                }
                if let Some(t) = title.as_ref().filter(|t| !t.is_empty()) {
                    out.push_str("<span class=\"s-callout-title\">");
                    write_rich_text(out, t);
                    out.push_str("</span>");
                }
                out.push_str("</div>\n");
            }
            if !body.is_empty() {
                out.push_str("<div class=\"s-callout-body\">\n");
                for b in body {
                    write_block(out, b, default_heading, svg_idx);
                }
                out.push_str("</div>\n");
            }
            out.push_str("</aside>\n");
        }
        Block::BadgeRow { badges } => {
            out.push_str("<div class=\"s-badge-row\">");
            for badge in badges {
                write_badge(out, badge);
            }
            out.push_str("</div>\n");
        }
        Block::Progress { kind } => {
            write_progress(out, kind);
        }
        Block::Meter(meter) => write_meter(out, meter),
        Block::Bars(bars) => write_bars(out, bars),
        Block::Divider { label } => {
            if let Some(lbl) = label.as_deref().filter(|l| !l.is_empty()) {
                out.push_str("<div class=\"s-divider-labeled\" role=\"separator\"><span>");
                write_escaped_html(out, lbl);
                out.push_str("</span></div>\n");
            } else {
                out.push_str("<hr class=\"s-divider\">\n");
            }
        }
        Block::Disclosure {
            summary,
            open,
            body,
        } => {
            if *open {
                out.push_str("<details class=\"s-disclosure\" open>\n<summary class=\"s-disclosure-summary\">");
            } else {
                out.push_str(
                    "<details class=\"s-disclosure\">\n<summary class=\"s-disclosure-summary\">",
                );
            }
            write_rich_text(out, summary);
            out.push_str("</summary>\n<div class=\"s-disclosure-body\">\n");
            for b in body {
                write_block(out, b, default_heading, svg_idx);
            }
            out.push_str("</div>\n</details>\n");
        }
        Block::Chart(spec) => {
            let idx = *svg_idx;
            *svg_idx += 1;
            out.push_str("<figure class=\"s-chart\">\n");
            if spec.title.as_deref().is_some_and(|t| !t.is_empty())
                || spec.subtitle.as_deref().is_some_and(|s| !s.is_empty())
            {
                out.push_str("<figcaption class=\"s-figure-head\">");
                if let Some(title) = spec.title.as_deref().filter(|t| !t.is_empty()) {
                    out.push_str("<span class=\"s-figure-title\">");
                    write_escaped_html(out, title);
                    out.push_str("</span>");
                }
                if let Some(sub) = spec.subtitle.as_deref().filter(|s| !s.is_empty()) {
                    out.push_str("<span class=\"s-figure-subtitle\">");
                    write_escaped_html(out, sub);
                    out.push_str("</span>");
                }
                out.push_str("</figcaption>\n");
            }
            out.push_str(&render_chart_svg(spec, idx));
            out.push('\n');
            // Accessible tabular fallback for every Chart
            out.push_str("<details class=\"s-chart-table\">\n<summary>View data table</summary>\n");
            let table_block = spec.to_table();
            write_block(out, &table_block, default_heading, svg_idx);
            out.push_str("</details>\n</figure>\n");
        }
        Block::Graph(spec) => {
            let idx = *svg_idx;
            *svg_idx += 1;
            out.push_str("<figure class=\"s-graph\">\n");
            if let Some(title) = spec.title.as_deref().filter(|t| !t.is_empty()) {
                out.push_str("<figcaption class=\"s-figure-head\"><span class=\"s-figure-title\">");
                write_escaped_html(out, title);
                out.push_str("</span></figcaption>\n");
            }
            out.push_str(&render_graph_svg(spec, idx));
            out.push_str("\n</figure>\n");
        }
        Block::AtDepth { child, .. } => {
            write_block(out, child, default_heading, svg_idx);
        }
    }
}

fn write_list_item(
    out: &mut String,
    item: &ListItem,
    default_heading: HeadingLevel,
    svg_idx: &mut usize,
) {
    let tone_cls = tone_class(item.tone);
    let custom_cls = if item.checked.is_some() || item.marker.is_some() {
        " s-list-item-custom"
    } else {
        ""
    };
    let _ = write!(out, "<li class=\"s-list-item {tone_cls}{custom_cls}\">");
    if let Some(checked) = item.checked {
        if checked {
            out.push_str(r#"<span class="s-task s-task-done" role="img" aria-label="Completed">"#);
            write_icon_svg(out, IconKind::Check, "s-task-icon");
            out.push_str("</span>");
        } else {
            out.push_str(
                r#"<span class="s-task s-task-open" role="img" aria-label="Not completed"></span>"#,
            );
        }
    } else if let Some(marker) = item.marker {
        write_icon_svg(out, marker, "s-list-marker");
    }
    out.push_str("<span class=\"s-list-content\">");
    write_rich_text(out, &item.content);
    out.push_str("</span>");
    for child in &item.children {
        write_block(out, child, default_heading, svg_idx);
    }
    out.push_str("</li>\n");
}

fn write_key_value(out: &mut String, rows: &[KeyValueRow], is_meta: bool) {
    if rows.is_empty() {
        return;
    }
    let cls = if is_meta { "s-kv s-kv-meta" } else { "s-kv" };
    let _ = writeln!(out, "<dl class=\"{cls}\">");
    for row in rows {
        let tone_cls = tone_class(row.tone);
        let _ = write!(out, "<div class=\"s-kv-row {tone_cls}\"><dt>");
        write_escaped_html(out, &row.key);
        out.push_str("</dt><dd>");
        write_rich_text(out, &row.value);
        if let Some(hint) = row.hint.as_deref().filter(|h| !h.is_empty()) {
            out.push_str(" <span class=\"s-kv-hint\">");
            write_escaped_html(out, hint);
            out.push_str("</span>");
        }
        out.push_str("</dd></div>\n");
    }
    out.push_str("</dl>\n");
}

fn write_table(
    out: &mut String,
    caption: Option<&str>,
    columns: &[TableColumn],
    rows: &[TableRow],
    empty: Option<&str>,
) {
    out.push_str("<div class=\"s-table-wrap\">\n<table class=\"s-table\">\n");
    if let Some(cap) = caption.filter(|c| !c.is_empty()) {
        out.push_str("<caption>");
        write_escaped_html(out, cap);
        out.push_str("</caption>\n");
    }
    if !columns.is_empty() {
        out.push_str("<thead>\n<tr>");
        for col in columns {
            let align_cls = align_class(col.align);
            let _ = write!(out, "<th scope=\"col\" class=\"{align_cls}\">");
            write_escaped_html(out, &col.title);
            out.push_str("</th>");
        }
        out.push_str("</tr>\n</thead>\n");
    }
    out.push_str("<tbody>\n");
    if rows.is_empty() {
        let span = columns.len().max(1);
        let msg = empty.unwrap_or("No entries");
        let _ = write!(out, "<tr class=\"s-table-empty\"><td colspan=\"{span}\">");
        write_escaped_html(out, msg);
        out.push_str("</td></tr>\n");
    } else {
        for row in rows {
            if let Some(tone) = row.tone {
                let _ = write!(out, "<tr class=\"{}\">", tone_class(tone));
            } else {
                out.push_str("<tr>");
            }
            let cell_count = columns.len().max(row.cells.len());
            for idx in 0..cell_count {
                let align_cls = columns
                    .get(idx)
                    .map_or("s-align-left", |c| align_class(c.align));
                let _ = write!(out, "<td class=\"{align_cls}\">");
                if let Some(cell) = row.cells.get(idx) {
                    write_rich_text(out, cell);
                }
                out.push_str("</td>");
            }
            out.push_str("</tr>\n");
        }
    }
    out.push_str("</tbody>\n</table>\n</div>\n");
}

fn write_code_block(
    out: &mut String,
    title: Option<&str>,
    caption: Option<&str>,
    language: Option<&str>,
    lines: &[CodeLine],
) {
    let has_dual_gutter = lines.iter().any(|l| l.base.is_some() || l.head.is_some());
    let has_single_gutter = !has_dual_gutter && lines.iter().any(|l| l.number.is_some());
    let has_diff_roles = lines
        .iter()
        .any(|l| !matches!(l.role, CodeLineRole::Context));

    out.push_str("<figure class=\"s-code\">\n");
    if title.is_some_and(|t| !t.is_empty()) || language.is_some_and(|l| !l.is_empty()) {
        out.push_str("<div class=\"s-code-head\">");
        if let Some(t) = title.filter(|t| !t.is_empty()) {
            out.push_str("<span class=\"s-code-title\">");
            write_escaped_html(out, t);
            out.push_str("</span>");
        }
        if let Some(lang) = language.filter(|l| !l.is_empty()) {
            out.push_str("<span class=\"s-code-lang\">");
            write_escaped_html(out, lang);
            out.push_str("</span>");
        }
        out.push_str("</div>\n");
    }

    out.push_str("<pre class=\"s-code-pre\"><code");
    if let Some(lang) = language.filter(|l| !l.is_empty()) {
        out.push_str(" data-lang=\"");
        write_escaped_attr(out, lang);
        out.push('"');
    }
    out.push('>');

    for line in lines {
        let role_cls = match line.role {
            CodeLineRole::Context => "s-code-ctx",
            CodeLineRole::Added => "s-code-add",
            CodeLineRole::Removed => "s-code-rem",
            CodeLineRole::Folded => "s-code-fold",
        };
        let marked_cls = if line.marked { " s-code-marked" } else { "" };
        let _ = write!(out, "<span class=\"s-code-line {role_cls}{marked_cls}\">");
        if has_dual_gutter {
            out.push_str("<span class=\"s-code-gutter s-code-gutter-base\" aria-hidden=\"true\">");
            if let Some(n) = line.base {
                let _ = write!(out, "{n}");
            }
            out.push_str(
                "</span><span class=\"s-code-gutter s-code-gutter-head\" aria-hidden=\"true\">",
            );
            if let Some(n) = line.head {
                let _ = write!(out, "{n}");
            }
            out.push_str("</span>");
        } else if has_single_gutter {
            out.push_str("<span class=\"s-code-gutter\" aria-hidden=\"true\">");
            if let Some(n) = line.number {
                let _ = write!(out, "{n}");
            }
            out.push_str("</span>");
        }
        if has_diff_roles {
            let sign = match line.role {
                CodeLineRole::Added => "+",
                CodeLineRole::Removed => "-",
                CodeLineRole::Folded => "~",
                CodeLineRole::Context => " ",
            };
            let _ = write!(
                out,
                "<span class=\"s-code-sign\" aria-hidden=\"true\">{sign}</span>"
            );
        }
        out.push_str("<span class=\"s-code-text\">");
        write_rich_text(out, &line.line);
        out.push_str("</span></span>\n");
        if let Some(note) = line.note.as_ref().filter(|n| !n.is_empty()) {
            out.push_str("<span class=\"s-code-note\">");
            write_rich_text(out, note);
            out.push_str("</span>\n");
        }
    }

    out.push_str("</code></pre>\n");
    if let Some(cap) = caption.filter(|c| !c.is_empty()) {
        out.push_str("<figcaption class=\"s-code-caption\">");
        write_escaped_html(out, cap);
        out.push_str("</figcaption>\n");
    }
    out.push_str("</figure>\n");
}

fn write_badge(out: &mut String, badge: &Badge) {
    let var_cls = match badge.variant {
        BadgeVariant::Soft => "s-badge-soft",
        BadgeVariant::Solid => "s-badge-solid",
        BadgeVariant::Outline => "s-badge-outline",
    };
    let tone_cls = tone_class(badge.tone);
    let _ = write!(out, "<span class=\"s-badge {var_cls} {tone_cls}\">");
    if let Some(icon) = badge.icon {
        write_icon_svg(out, icon, "s-badge-icon");
    }
    write_escaped_html(out, &badge.label);
    out.push_str("</span>");
}

fn write_progress(out: &mut String, kind: &ProgressKind) {
    match kind {
        ProgressKind::Bar { value, label, tone } => {
            let tone_cls = tone_class(*tone);
            let pct = value
                .filter(|v| v.is_finite())
                .map(|v| (v.clamp(0.0, 1.0) * 100.0).round() as u32);
            out.push_str("<div class=\"s-progress\">\n<div class=\"s-progress-head\">");
            out.push_str("<span class=\"s-progress-label\">");
            write_escaped_html(out, label);
            out.push_str("</span>");
            if let Some(p) = pct {
                let _ = write!(out, "<span class=\"s-progress-value\">{p}%</span>");
            } else {
                out.push_str("<span class=\"s-progress-value\">In progress</span>");
            }
            out.push_str("</div>\n<div class=\"s-progress-track\" role=\"progressbar\" aria-valuemin=\"0\" aria-valuemax=\"100\"");
            if let Some(p) = pct {
                let _ = write!(out, " aria-valuenow=\"{p}\"");
            }
            if !label.is_empty() {
                out.push_str(" aria-label=\"");
                write_escaped_attr(out, label);
                out.push('"');
            }
            out.push('>');
            if let Some(p) = pct {
                let _ = write!(
                    out,
                    "<div class=\"s-progress-fill {tone_cls}\" style=\"width: {p}%\"></div>"
                );
            } else {
                let _ = write!(
                    out,
                    "<div class=\"s-progress-fill s-progress-indeterminate {tone_cls}\"></div>"
                );
            }
            out.push_str("</div>\n</div>\n");
        }
        ProgressKind::Segmented {
            label,
            denominator,
            segments,
            show_legend,
        } => {
            let sum: u64 = segments
                .iter()
                .fold(0u64, |acc, s| acc.saturating_add(s.count));
            let denom = (*denominator).max(sum).max(1);
            out.push_str("<div class=\"s-progress s-progress-segmented\">\n");
            if !label.is_empty() {
                out.push_str("<div class=\"s-progress-head\"><span class=\"s-progress-label\">");
                write_escaped_html(out, label);
                let _ = writeln!(
                    out,
                    "</span><span class=\"s-progress-value\">{sum}/{denom}</span></div>"
                );
            }
            out.push_str("<div class=\"s-progress-track\" role=\"group\"");
            if !label.is_empty() {
                out.push_str(" aria-label=\"");
                write_escaped_attr(out, label);
                out.push('"');
            }
            out.push('>');
            for seg in segments {
                let pct = (seg.count as f64 / denom as f64 * 100.0).clamp(0.0, 100.0);
                let tone_cls = tone_class(seg.tone);
                let _ = write!(
                    out,
                    "<div class=\"s-progress-seg {tone_cls}\" style=\"width: {pct:.2}%\" title=\""
                );
                write_escaped_attr(out, &format!("{}: {}", seg.label, seg.count));
                out.push_str("\"></div>");
            }
            out.push_str("</div>\n");
            if *show_legend && !segments.is_empty() {
                out.push_str("<ul class=\"s-progress-legend\">");
                for seg in segments {
                    let tone_cls = tone_class(seg.tone);
                    let _ = write!(
                        out,
                        "<li class=\"s-legend-item {tone_cls}\"><span class=\"s-legend-swatch\" aria-hidden=\"true\"></span>"
                    );
                    write_escaped_html(out, &seg.label);
                    let _ = write!(
                        out,
                        " <span class=\"s-legend-count\">{}</span></li>",
                        seg.count
                    );
                }
                out.push_str("</ul>\n");
            }
            out.push_str("</div>\n");
        }
    }
}

pub(crate) fn write_rich_text(out: &mut String, rt: &RichText) {
    for run in &rt.runs {
        write_text_run(out, run);
    }
}

fn write_text_run(out: &mut String, run: &TextRun) {
    // Strict Target::File degradation: NEVER emit <a href="file://...">!
    if let Some(link) = &run.link
        && let Target::File(path) = link.target()
    {
        out.push_str("<code class=\"s-file-ref\">");
        if run.text.is_empty() {
            write_escaped_html(out, &path.to_string_lossy());
        } else {
            write_escaped_html(out, &run.text);
        }
        out.push_str("</code>");
        return;
    }

    let mut classes = Vec::new();
    if run.tone != Tone::Default {
        classes.push(tone_class(run.tone));
    }
    if let Some(bg) = run.bg {
        classes.push(fill_class(bg));
    }
    if let Some(syn) = run.syntax {
        classes.push(syntax_class(syn));
    }

    let wrap_span = !classes.is_empty();
    if let Some(link) = &run.link {
        match link.target() {
            Target::Web(url) => {
                out.push_str("<a class=\"s-link\" href=\"");
                write_escaped_attr(out, url);
                out.push_str("\" rel=\"noopener noreferrer\">");
            }
            Target::Within(anchor) => {
                out.push_str("<a class=\"s-link\" href=\"#");
                write_escaped_attr(out, anchor);
                out.push_str("\">");
            }
            Target::Mail(url) | Target::Relative(url) => {
                out.push_str("<a class=\"s-link\" href=\"");
                write_escaped_attr(out, url);
                out.push_str("\">");
            }
            Target::File(_) => {}
        }
    }
    if wrap_span {
        out.push_str("<span class=\"");
        for (i, c) in classes.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(c);
        }
        out.push_str("\">");
    }
    match run.diff_mark {
        Some(DiffMark::Added) => out.push_str("<ins class=\"s-diff-add\">"),
        Some(DiffMark::Removed) => out.push_str("<del class=\"s-diff-rem\">"),
        None => {}
    }
    if run.strong {
        out.push_str("<strong>");
    }
    if run.emphasis {
        out.push_str("<em>");
    }
    if run.strikethrough {
        out.push_str("<s>");
    }
    if run.code {
        out.push_str("<code class=\"s-inline-code\">");
    }

    write_escaped_html(out, &run.text);

    if run.code {
        out.push_str("</code>");
    }
    if run.strikethrough {
        out.push_str("</s>");
    }
    if run.emphasis {
        out.push_str("</em>");
    }
    if run.strong {
        out.push_str("</strong>");
    }
    match run.diff_mark {
        Some(DiffMark::Added) => out.push_str("</ins>"),
        Some(DiffMark::Removed) => out.push_str("</del>"),
        None => {}
    }
    if wrap_span {
        out.push_str("</span>");
    }
    if let Some(link) = &run.link
        && !matches!(link.target(), Target::File(_))
    {
        out.push_str("</a>");
    }
}

const fn heading_tag(level: HeadingLevel) -> &'static str {
    match level {
        HeadingLevel::H1 => "h1",
        HeadingLevel::H2 => "h2",
        HeadingLevel::H3 => "h3",
        HeadingLevel::H4 => "h4",
        HeadingLevel::H5 => "h5",
        HeadingLevel::H6 => "h6",
    }
}

const fn type_role_class(role: TypeRole) -> &'static str {
    match role {
        TypeRole::Title1 => "s-role-title1",
        TypeRole::Title2 => "s-role-title2",
        TypeRole::Title3 => "s-role-title3",
        TypeRole::Body => "s-role-body",
        TypeRole::Label => "s-role-label",
        TypeRole::Caption => "s-role-caption",
        TypeRole::Code => "s-role-code",
    }
}

const fn wrap_mode_class(wrap: WrapMode) -> &'static str {
    match wrap {
        WrapMode::Wrap => "s-wrap-normal",
        WrapMode::NoWrap => "s-wrap-nowrap",
        WrapMode::Truncate => "s-wrap-truncate",
    }
}

const fn align_class(align: ColumnAlign) -> &'static str {
    match align {
        ColumnAlign::Left => "s-align-left",
        ColumnAlign::Center => "s-align-center",
        ColumnAlign::Right => "s-align-right",
    }
}

pub(crate) const fn tone_class(tone: Tone) -> &'static str {
    match tone {
        Tone::Default => "s-tone-default",
        Tone::Strong => "s-tone-strong",
        Tone::Muted => "s-tone-muted",
        Tone::Accent => "s-tone-accent",
        Tone::Success => "s-tone-success",
        Tone::Warning => "s-tone-warning",
        Tone::Danger => "s-tone-danger",
        Tone::Info => "s-tone-info",
    }
}

const fn fill_class(fill: TextFill) -> &'static str {
    match fill {
        TextFill::Selected => "s-bg-selected",
        TextFill::Subtle => "s-bg-subtle",
        TextFill::Tone(Tone::Accent) => "s-bg-accent",
        TextFill::Tone(Tone::Success) => "s-bg-success",
        TextFill::Tone(Tone::Warning) => "s-bg-warning",
        TextFill::Tone(Tone::Danger) => "s-bg-danger",
        TextFill::Tone(Tone::Info) => "s-bg-info",
        TextFill::Tone(Tone::Default | Tone::Strong | Tone::Muted) => "s-bg-subtle",
        TextFill::DiffAdded => "s-bg-diff-add",
        TextFill::DiffRemoved => "s-bg-diff-rem",
    }
}

const fn syntax_class(syntax: Syntax) -> &'static str {
    match syntax {
        Syntax::Keyword => "s-syn-keyword",
        Syntax::Type => "s-syn-type",
        Syntax::Function => "s-syn-function",
        Syntax::String => "s-syn-string",
        Syntax::Number => "s-syn-number",
        Syntax::Comment => "s-syn-comment",
        Syntax::Attribute => "s-syn-attribute",
        Syntax::Macro => "s-syn-macro",
    }
}

const DOCUMENT_COMPONENT_CSS: &str = r#"*, *::before, *::after {
  box-sizing: border-box;
}

html {
  background: var(--s-surface-canvas);
  color: var(--s-ink-body);
  font-family: var(--s-font-sans);
  font-size: 16px;
  line-height: var(--s-leading-body);
  -webkit-font-smoothing: antialiased;
}

body {
  margin: 0;
  padding: var(--s-space-xl) var(--s-space-lg);
  background: var(--s-surface-canvas);
  color: var(--s-ink-body);
}

:focus-visible {
  outline: 2px solid var(--s-border-focus);
  outline-offset: 2px;
}

.s-doc {
  max-width: 60rem;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: var(--s-space-lg);
}

.s-doc-header {
  display: flex;
  flex-direction: column;
  gap: var(--s-space-sm);
  padding-bottom: var(--s-space-md);
  border-bottom: 1px solid var(--s-border-subtle);
}

.s-doc-title {
  margin: 0;
  color: var(--s-ink-primary);
  font-size: var(--s-text-title1);
  line-height: var(--s-leading-title1);
  letter-spacing: var(--s-tracking-title1);
  font-weight: var(--s-weight-title1);
}

.s-doc-subtitle,
.s-section-subtitle {
  margin: 0;
  color: var(--s-ink-muted);
  font-size: var(--s-text-body);
}

.s-section {
  display: flex;
  flex-direction: column;
  gap: var(--s-space-md);
}

.s-section-head {
  display: flex;
  flex-direction: column;
  gap: var(--s-space-xxs);
}

.s-heading {
  margin: 0;
  color: var(--s-ink-primary);
}

.s-h1 { font-size: var(--s-text-title1); line-height: var(--s-leading-title1); font-weight: var(--s-weight-title1); }
.s-h2 { font-size: var(--s-text-title2); line-height: var(--s-leading-title2); font-weight: var(--s-weight-title2); }
.s-h3, .s-h4, .s-h5, .s-h6 { font-size: var(--s-text-title3); line-height: var(--s-leading-title3); font-weight: var(--s-weight-title3); }

.s-p { margin: 0; }
.s-role-title1 { font-size: var(--s-text-title1); line-height: var(--s-leading-title1); font-weight: var(--s-weight-title1); color: var(--s-ink-primary); }
.s-role-title2 { font-size: var(--s-text-title2); line-height: var(--s-leading-title2); font-weight: var(--s-weight-title2); color: var(--s-ink-primary); }
.s-role-title3 { font-size: var(--s-text-title3); line-height: var(--s-leading-title3); font-weight: var(--s-weight-title3); color: var(--s-ink-primary); }
.s-role-body { font-size: var(--s-text-body); line-height: var(--s-leading-body); font-weight: var(--s-weight-body); }
.s-role-label { font-size: var(--s-text-label); line-height: var(--s-leading-label); font-weight: var(--s-weight-label); }
.s-role-caption { font-size: var(--s-text-caption); line-height: var(--s-leading-caption); color: var(--s-ink-muted); }
.s-role-code { font-family: var(--s-font-mono); font-size: var(--s-text-code); line-height: var(--s-leading-code); }

.s-wrap-nowrap { white-space: nowrap; overflow-x: auto; }
.s-wrap-truncate { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

.s-icon {
  display: inline-block;
  width: 1em;
  height: 1em;
  vertical-align: -0.15em;
  flex-shrink: 0;
}

.s-link {
  color: var(--s-tone-accent-fg);
  text-decoration: underline;
  text-underline-offset: 0.16em;
}

.s-inline-code,
.s-file-ref {
  font-family: var(--s-font-mono);
  font-size: 0.92em;
  background: var(--s-surface-subtle);
  border: 1px solid var(--s-border-subtle);
  border-radius: var(--s-radius-sm);
  padding: 0.08em 0.35em;
}

.s-list {
  margin: 0;
  padding-left: 1.4rem;
  display: flex;
  flex-direction: column;
  gap: var(--s-space-xs);
}

.s-list-item-custom {
  list-style: none;
  margin-left: -1.4rem;
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--s-space-xs);
}

.s-task {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 1rem;
  height: 1rem;
  border-radius: var(--s-radius-sm);
  border: 1.5px solid var(--s-border-strong);
  vertical-align: -0.18em;
}

.s-task-done {
  background: var(--s-tone-success-solid);
  border-color: var(--s-tone-success-solid);
  color: var(--s-ink-inverse);
}

.s-kv {
  margin: 0;
  display: grid;
  grid-template-columns: minmax(8rem, auto) 1fr;
  gap: var(--s-space-xs) var(--s-space-lg);
}

.s-kv-row {
  display: contents;
}

.s-kv dt {
  color: var(--s-ink-muted);
  font-weight: var(--s-weight-label);
}

.s-kv dd {
  margin: 0;
}

.s-kv-hint {
  color: var(--s-ink-muted);
  font-size: var(--s-text-caption);
}

.s-table-wrap {
  width: 100%;
  overflow-x: auto;
  border: 1px solid var(--s-border-subtle);
  border-radius: var(--s-radius-md);
  background: var(--s-surface-base);
}

.s-table {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--s-text-body);
  font-variant-numeric: tabular-nums;
}

.s-table caption {
  caption-side: top;
  text-align: left;
  padding: var(--s-space-sm) var(--s-space-md);
  color: var(--s-ink-muted);
  font-size: var(--s-text-caption);
  border-bottom: 1px solid var(--s-border-subtle);
}

.s-table th,
.s-table td {
  padding: var(--s-space-sm) var(--s-space-md);
  border-bottom: 1px solid var(--s-border-subtle);
}

.s-table th {
  color: var(--s-ink-muted);
  font-weight: var(--s-weight-label);
  background: var(--s-surface-subtle);
}

.s-table tbody tr:last-child td {
  border-bottom: none;
}

.s-table-empty td {
  color: var(--s-ink-muted);
  font-style: italic;
  text-align: center;
}

.s-align-left { text-align: left; }
.s-align-center { text-align: center; }
.s-align-right { text-align: right; }

.s-code {
  margin: 0;
  border: 1px solid var(--s-border-subtle);
  border-radius: var(--s-radius-md);
  background: var(--s-surface-base);
  overflow: hidden;
}

.s-code-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: var(--s-space-sm);
  padding: var(--s-space-xs) var(--s-space-md);
  background: var(--s-surface-subtle);
  border-bottom: 1px solid var(--s-border-subtle);
  font-size: var(--s-text-caption);
}

.s-code-title { color: var(--s-ink-primary); font-weight: var(--s-weight-label); }
.s-code-lang { color: var(--s-ink-muted); font-family: var(--s-font-mono); }

.s-code-pre {
  margin: 0;
  padding: var(--s-space-sm) 0;
  overflow-x: auto;
  font-family: var(--s-font-mono);
  font-size: var(--s-text-code);
  line-height: var(--s-leading-code);
}

.s-code-pre .s-inline-code,
.s-code-pre .s-file-ref {
  background: transparent;
  border: none;
  border-radius: 0;
  padding: 0;
  font-size: inherit;
}

.s-code-pre .s-bg-selected,
.s-code-pre .s-bg-subtle,
.s-code-pre .s-bg-accent,
.s-code-pre .s-bg-success,
.s-code-pre .s-bg-warning,
.s-code-pre .s-bg-danger,
.s-code-pre .s-bg-info {
  padding: 0;
  border-radius: 0;
}

.s-code-line {
  display: flex;
  padding: 0 var(--s-space-md);
  white-space: pre;
}

.s-code-gutter {
  display: inline-block;
  min-width: 2.6rem;
  padding-right: var(--s-space-sm);
  text-align: right;
  color: var(--s-ink-muted);
  user-select: none;
  font-variant-numeric: tabular-nums;
}

.s-code-sign {
  display: inline-block;
  width: 1.2rem;
  user-select: none;
}

.s-code-add { background: var(--s-diff-added-bg); color: var(--s-diff-added-fg); }
.s-code-rem { background: var(--s-diff-removed-bg); color: var(--s-diff-removed-fg); }
.s-code-fold { color: var(--s-ink-muted); font-style: italic; }
.s-code-marked { background: var(--s-ctrl-selected); }

.s-code-note {
  display: block;
  padding: var(--s-space-xs) var(--s-space-md);
  background: var(--s-surface-subtle);
  border-top: 1px solid var(--s-border-subtle);
  border-bottom: 1px solid var(--s-border-subtle);
  color: var(--s-ink-muted);
  font-family: var(--s-font-sans);
  font-size: var(--s-text-caption);
}

.s-code-caption {
  padding: var(--s-space-xs) var(--s-space-md);
  border-top: 1px solid var(--s-border-subtle);
  color: var(--s-ink-muted);
  font-size: var(--s-text-caption);
}

.s-callout {
  padding: var(--s-space-md);
  border: 1px solid var(--s-border-default);
  border-left-width: 3px;
  border-radius: var(--s-radius-md);
  background: var(--s-surface-subtle);
  display: flex;
  flex-direction: column;
  gap: var(--s-space-xs);
}

.s-callout-head {
  display: flex;
  align-items: center;
  gap: var(--s-space-xs);
  font-weight: var(--s-weight-label);
}

.s-callout.s-tone-accent { background: var(--s-tone-accent-bg); border-color: var(--s-tone-accent-border); color: var(--s-tone-accent-fg); }
.s-callout.s-tone-success { background: var(--s-tone-success-bg); border-color: var(--s-tone-success-border); color: var(--s-tone-success-fg); }
.s-callout.s-tone-warning { background: var(--s-tone-warning-bg); border-color: var(--s-tone-warning-border); color: var(--s-tone-warning-fg); }
.s-callout.s-tone-danger { background: var(--s-tone-danger-bg); border-color: var(--s-tone-danger-border); color: var(--s-tone-danger-fg); }
.s-callout.s-tone-info { background: var(--s-tone-info-bg); border-color: var(--s-tone-info-border); color: var(--s-tone-info-fg); }

.s-badge-row {
  display: flex;
  flex-wrap: wrap;
  gap: var(--s-space-xs);
}

.s-badge {
  display: inline-flex;
  align-items: center;
  gap: 0.3em;
  padding: 0.15rem 0.55rem;
  border-radius: var(--s-radius-full);
  font-size: var(--s-text-caption);
  font-weight: var(--s-weight-label);
  border: 1px solid var(--s-border-default);
}

.s-badge-soft { background: var(--s-surface-subtle); color: var(--s-ink-primary); }
.s-badge-soft.s-tone-accent { background: var(--s-tone-accent-bg); border-color: var(--s-tone-accent-border); color: var(--s-tone-accent-fg); }
.s-badge-soft.s-tone-success { background: var(--s-tone-success-bg); border-color: var(--s-tone-success-border); color: var(--s-tone-success-fg); }
.s-badge-soft.s-tone-warning { background: var(--s-tone-warning-bg); border-color: var(--s-tone-warning-border); color: var(--s-tone-warning-fg); }
.s-badge-soft.s-tone-danger { background: var(--s-tone-danger-bg); border-color: var(--s-tone-danger-border); color: var(--s-tone-danger-fg); }
.s-badge-soft.s-tone-info { background: var(--s-tone-info-bg); border-color: var(--s-tone-info-border); color: var(--s-tone-info-fg); }

.s-badge-solid { background: var(--s-ink-primary); border-color: transparent; color: var(--s-ink-inverse); }
.s-badge-solid.s-tone-accent { background: var(--s-tone-accent-solid); }
.s-badge-solid.s-tone-success { background: var(--s-tone-success-solid); }
.s-badge-solid.s-tone-warning { background: var(--s-tone-warning-solid); }
.s-badge-solid.s-tone-danger { background: var(--s-tone-danger-solid); }
.s-badge-solid.s-tone-info { background: var(--s-tone-info-solid); }

.s-badge-outline { background: transparent; }

.s-progress {
  display: flex;
  flex-direction: column;
  gap: var(--s-space-xs);
}

.s-progress-head {
  display: flex;
  justify-content: space-between;
  font-size: var(--s-text-caption);
  font-variant-numeric: tabular-nums;
}

.s-progress-label { color: var(--s-ink-primary); font-weight: var(--s-weight-label); }
.s-progress-value { color: var(--s-ink-muted); font-family: var(--s-font-mono); }

.s-progress-track {
  display: flex;
  height: 0.55rem;
  border-radius: var(--s-radius-full);
  background: var(--s-surface-subtle);
  border: 1px solid var(--s-border-subtle);
  overflow: hidden;
}

.s-progress-fill,
.s-progress-seg {
  height: 100%;
  background: var(--s-tone-accent-solid);
}

.s-progress-fill.s-tone-success, .s-progress-seg.s-tone-success { background: var(--s-tone-success-solid); }
.s-progress-fill.s-tone-warning, .s-progress-seg.s-tone-warning { background: var(--s-tone-warning-solid); }
.s-progress-fill.s-tone-danger, .s-progress-seg.s-tone-danger { background: var(--s-tone-danger-solid); }
.s-progress-fill.s-tone-info, .s-progress-seg.s-tone-info { background: var(--s-tone-info-solid); }
.s-progress-fill.s-tone-muted, .s-progress-seg.s-tone-muted { background: var(--s-ink-muted); }

.s-progress-indeterminate {
  width: 38%;
}

.s-progress-legend {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-wrap: wrap;
  gap: var(--s-space-md);
  font-size: var(--s-text-caption);
}

.s-legend-item { display: inline-flex; align-items: center; gap: 0.35rem; }
.s-legend-swatch { width: 0.6rem; height: 0.6rem; border-radius: 2px; background: currentColor; }
.s-legend-count { color: var(--s-ink-muted); font-variant-numeric: tabular-nums; }

.s-divider {
  border: none;
  border-top: 1px solid var(--s-border-subtle);
  margin: var(--s-space-sm) 0;
}

.s-divider-labeled {
  display: flex;
  align-items: center;
  gap: var(--s-space-sm);
  color: var(--s-ink-muted);
  font-size: var(--s-text-caption);
}

.s-divider-labeled::before,
.s-divider-labeled::after {
  content: "";
  flex: 1;
  border-top: 1px solid var(--s-border-subtle);
}

.s-disclosure,
.s-chart-table {
  border: 1px solid var(--s-border-subtle);
  border-radius: var(--s-radius-md);
  background: var(--s-surface-base);
}

.s-disclosure > summary,
.s-chart-table > summary {
  cursor: pointer;
  padding: var(--s-space-sm) var(--s-space-md);
  font-weight: var(--s-weight-label);
  color: var(--s-ink-primary);
}

.s-disclosure-body {
  padding: 0 var(--s-space-md) var(--s-space-md);
  display: flex;
  flex-direction: column;
  gap: var(--s-space-sm);
}

.s-chart,
.s-graph {
  margin: 0;
  padding: var(--s-space-md);
  border: 1px solid var(--s-border-subtle);
  border-radius: var(--s-radius-md);
  background: var(--s-surface-base);
  display: flex;
  flex-direction: column;
  gap: var(--s-space-sm);
}

.s-figure-head {
  display: flex;
  flex-direction: column;
  gap: 0.15rem;
}

.s-figure-title { font-weight: var(--s-weight-label); color: var(--s-ink-primary); }
.s-figure-subtitle { font-size: var(--s-text-caption); color: var(--s-ink-muted); }

.s-svg {
  width: 100%;
  height: auto;
  display: block;
}

.s-svg-num {
  font-variant-numeric: tabular-nums;
}

.s-tone-strong { color: var(--s-ink-primary); font-weight: 600; }
.s-tone-muted { color: var(--s-ink-muted); }
.s-tone-accent { color: var(--s-tone-accent-fg); }
.s-tone-success { color: var(--s-tone-success-fg); }
.s-tone-warning { color: var(--s-tone-warning-fg); }
.s-tone-danger { color: var(--s-tone-danger-fg); }
.s-tone-info { color: var(--s-tone-info-fg); }

.s-bg-selected { background: var(--s-ctrl-selected); border-radius: var(--s-radius-sm); padding: 0 0.2em; }
.s-bg-subtle { background: var(--s-surface-subtle); border-radius: var(--s-radius-sm); padding: 0 0.2em; }
.s-bg-accent { background: var(--s-tone-accent-bg); border-radius: var(--s-radius-sm); padding: 0 0.2em; }
.s-bg-success { background: var(--s-tone-success-bg); border-radius: var(--s-radius-sm); padding: 0 0.2em; }
.s-bg-warning { background: var(--s-tone-warning-bg); border-radius: var(--s-radius-sm); padding: 0 0.2em; }
.s-bg-danger { background: var(--s-tone-danger-bg); border-radius: var(--s-radius-sm); padding: 0 0.2em; }
.s-bg-info { background: var(--s-tone-info-bg); border-radius: var(--s-radius-sm); padding: 0 0.2em; }
.s-bg-diff-add, .s-diff-add { background: var(--s-diff-added-emphasis); color: var(--s-diff-added-fg); text-decoration: none; }
.s-bg-diff-rem, .s-diff-rem { background: var(--s-diff-removed-emphasis); color: var(--s-diff-removed-fg); }

.s-syn-keyword { color: var(--s-syntax-keyword); }
.s-syn-type { color: var(--s-syntax-type); }
.s-syn-function { color: var(--s-syntax-function); }
.s-syn-string { color: var(--s-syntax-string); }
.s-syn-number { color: var(--s-syntax-number); }
.s-syn-comment { color: var(--s-syntax-comment); font-style: italic; }
.s-syn-attribute { color: var(--s-syntax-attribute); }
.s-syn-macro { color: var(--s-syntax-macro); }

@media (forced-colors: active) {
  .s-callout, .s-badge, .s-table-wrap, .s-code, .s-chart, .s-graph {
    border-color: CanvasText;
  }
}

@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after {
    animation-duration: 0.01ms !important;
    transition-duration: 0.01ms !important;
  }
}
"#;
