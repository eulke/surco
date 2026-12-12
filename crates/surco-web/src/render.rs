//! Pure mapping from [`surco_core::Element`] and [`surco_core::ScreenBoxes`]
//! into semantic HTML5 and inline SVG.

use std::fmt::Write;

use surco_core::boxes::{
    Axis, BarSegment, BoxCodeLine, ChartDatum, ChartKind, CodeLineRole, ColumnAlign, Element,
    GroupRole, PanelFrame, PartId, PlacedDrawing, SelectStyle, TreeBranch,
};
use surco_core::components::screen::ScreenBoxes;
use surco_core::{Glyphs, Line, Mark, Span, Target};
use surco_tokens::{Fill, Space, Syntax, Tone, TypeRole};

/// One heading collected during rendering for an automatic table of contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    pub id: String,
    pub title: String,
    pub level: u8,
}

/// Output of rendering an [`Element`] tree to HTML, with any collected headings.
#[derive(Debug, Clone, Default)]
pub struct Rendered {
    pub html: String,
    pub toc: Vec<TocEntry>,
}

/// Renders an [`Element`] tree to HTML5 + inline SVG.
#[must_use]
pub fn render_element(element: &Element) -> Rendered {
    let mut ctx = Ctx::default();
    let html = ctx.element(element);
    Rendered { html, toc: ctx.toc }
}

/// Renders a whole [`ScreenBoxes`] snapshot into static semantic HTML.
#[must_use]
pub fn render_screen(screen: &ScreenBoxes) -> Rendered {
    let mut ctx = Ctx::default();
    let mut out = String::new();
    out.push_str(r#"<div class="s-screen">"#);
    if let Some(chrome) = &screen.chrome {
        out.push_str(r#"<header class="s-chrome">"#);
        out.push_str(&ctx.element(chrome));
        out.push_str("</header>");
    } else if !screen.trail.is_empty() {
        out.push_str(r#"<header class="s-trail" aria-label="breadcrumb">"#);
        for (i, seg) in screen.trail.iter().enumerate() {
            if i > 0 {
                out.push_str(r#" <span class="s-tone-faint" aria-hidden="true">›</span> "#);
            }
            let _ = write!(out, "<span>{}</span>", esc(seg));
        }
        out.push_str("</header>");
    }
    if let Some(about) = &screen.about {
        out.push_str(r#"<div class="s-about">"#);
        out.push_str(&ctx.element(about));
        out.push_str("</div>");
    }
    if screen.side.is_some() {
        out.push_str(r#"<div class="s-workspace s-side-right">"#);
    } else {
        out.push_str(r#"<div class="s-workspace s-no-side">"#);
    }
    out.push_str(r#"<main class="s-main">"#);
    out.push_str(&ctx.element(&screen.main));
    out.push_str("</main>");
    if let Some(side) = &screen.side {
        out.push_str(r#"<aside class="s-side">"#);
        out.push_str(&ctx.element(side));
        out.push_str("</aside>");
    }
    out.push_str("</div>");
    if let Some(meter) = &screen.meter {
        out.push_str(&ctx.element(meter));
    }
    if let Some(notice) = &screen.notice {
        out.push_str(&ctx.element(notice));
    }
    if let Some(legend) = &screen.legend {
        out.push_str(r#"<footer class="s-footer">"#);
        out.push_str(&ctx.element(legend));
        out.push_str("</footer>");
    }
    if let Some(overlay) = &screen.overlay {
        let _ = write!(
            out,
            r#"<dialog open class="s-overlay" aria-label="{}">"#,
            esc(&overlay.title)
        );
        out.push_str(&ctx.element(&overlay.body));
        if let Some(leg) = &overlay.legend {
            out.push_str(&ctx.element(leg));
        }
        out.push_str("</dialog>");
    }
    out.push_str("</div>");
    Rendered {
        html: out,
        toc: ctx.toc,
    }
}

/// Escapes HTML text content and double-quoted attribute values.
#[must_use]
pub fn esc(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[derive(Default)]
struct Ctx {
    toc: Vec<TocEntry>,
    heading_seq: usize,
}

impl Ctx {
    fn next_heading_id(&mut self, title: &str) -> String {
        self.heading_seq += 1;
        let slug: String = title
            .chars()
            .filter_map(|c| {
                if c.is_ascii_alphanumeric() {
                    Some(c.to_ascii_lowercase())
                } else if c.is_whitespace() || c == '-' || c == '_' {
                    Some('-')
                } else {
                    None
                }
            })
            .collect();
        let clean = slug.trim_matches('-');
        if clean.is_empty() {
            format!("s-{}", self.heading_seq)
        } else {
            format!("{clean}-{}", self.heading_seq)
        }
    }

    fn element(&mut self, el: &Element) -> String {
        match el {
            Element::Text { role, lines, .. } => self.render_text(*role, lines),
            Element::Stack {
                axis,
                gap,
                wrap,
                children,
                ..
            } => {
                let axis_cls = match axis {
                    Axis::Vertical => "s-axis-v",
                    Axis::Horizontal => "s-axis-h",
                };
                let wrap_cls = if *wrap { " s-wrap" } else { "" };
                let body: String = children.iter().map(|c| self.element(c)).collect();
                format!(
                    r#"<div class="s-stack {axis_cls} {}{wrap_cls}">{body}</div>"#,
                    space_class(*gap)
                )
            }
            Element::Table {
                columns,
                show_head,
                labelled_facts,
                rows,
                accessible_only,
            } => render_table(columns, *show_head, *labelled_facts, rows, *accessible_only),
            Element::Panel {
                title,
                frame,
                child,
                ..
            } => {
                let frame_cls = match frame {
                    PanelFrame::Bordered => "s-frame-bordered",
                    PanelFrame::Tinted => "s-frame-tinted",
                    PanelFrame::Accent(_) => "s-frame-accent",
                    PanelFrame::Plain => "s-frame-plain",
                };
                let inner = self.element(child);
                match title {
                    Some(t) if !t.is_empty() => format!(
                        r#"<section class="s-panel {frame_cls}" aria-label="{}"><h3 class="s-type-title3">{}</h3>{inner}</section>"#,
                        esc(t),
                        esc(t)
                    ),
                    _ => format!(r#"<div class="s-panel {frame_cls}">{inner}</div>"#),
                }
            }
            Element::Rule { label, .. } => match label {
                Some(t) if !t.is_empty() => format!(
                    r#"<div class="s-rule-labeled" role="separator" aria-label="{}"><span>{}</span><hr class="s-rule"></div>"#,
                    esc(t),
                    esc(t)
                ),
                _ => r#"<hr class="s-rule">"#.to_string(),
            },
            Element::Pill { label, tone } => format!(
                r#"<span class="s-pill {}">{}</span>"#,
                tone_class(*tone),
                esc(label)
            ),
            Element::Status { mark, label } => format!(
                r#"<span class="s-status {}"><span aria-hidden="true">{}</span><span>{}</span></span>"#,
                tone_class(mark.tone()),
                esc(&Glyphs::Unicode.mark(*mark).to_string()),
                esc(label)
            ),
            Element::Bar { label, segments } => render_bar(label, segments),
            Element::Spark {
                label,
                values,
                tone,
            } => render_spark(label, values, *tone),
            Element::SummaryStrip {
                part,
                label,
                denominator,
                segments,
                table,
            } => {
                let tbl = self.element(table);
                render_summary_strip(part, label, *denominator, segments, &tbl)
            }
            Element::Chart {
                part,
                label,
                kind,
                unit,
                denominator,
                data,
                table,
            } => {
                let tbl = self.element(table);
                render_chart(part, label, *kind, unit, *denominator, data, &tbl)
            }
            Element::Tree { branches } => render_tree(branches),
            Element::Code {
                part,
                title,
                caption,
                copy_text,
                language,
                lines,
                ..
            } => self.render_code(
                part,
                title.as_deref(),
                caption.as_deref(),
                copy_text.as_deref(),
                language.as_deref(),
                lines,
            ),
            Element::Drawing { drawing } => render_svg_drawing(None, drawing, None),
            Element::Art { label, rows } => format!(
                r#"<pre class="s-art" role="img" aria-label="{}">{}</pre>"#,
                esc(label),
                esc(&rows.join("\n"))
            ),
            Element::Group { role, label, child } => self.render_group(*role, label, child),
            Element::Fold {
                part,
                summary,
                open,
                body,
            } => {
                let open_attr = if *open { " open" } else { "" };
                let inner = self.element(body);
                format!(
                    r#"<details class="s-fold" data-part="{}"{open_attr}><summary>{}</summary>{inner}</details>"#,
                    esc(part.as_str()),
                    esc(summary)
                )
            }
            Element::Scroll {
                part, label, child, ..
            } => {
                let inner = self.element(child);
                format!(
                    r#"<div class="s-scroll" data-part="{}" tabindex="0" role="region" aria-label="{}">{inner}</div>"#,
                    esc(part.as_str()),
                    esc(label)
                )
            }
            Element::List {
                part, label, items, ..
            } => {
                let body: String = items.iter().map(|i| self.element(i)).collect();
                format!(
                    r#"<div class="s-list" data-part="{}" role="listbox" aria-label="{}">{body}</div>"#,
                    esc(part.as_str()),
                    esc(label)
                )
            }
            Element::Stream {
                part, label, rows, ..
            } => {
                let body: String = rows.iter().map(|r| self.element(r)).collect();
                format!(
                    r#"<div class="s-stream" data-part="{}" role="log" aria-live="polite" aria-label="{}">{body}</div>"#,
                    esc(part.as_str()),
                    esc(label)
                )
            }
            Element::Split {
                part,
                ratio_percent,
                collapse_at_ch,
                resizable,
                primary,
                secondary,
            } => {
                let p = self.element(primary);
                let s = self.element(secondary);
                format!(
                    r#"<div class="s-split" data-part="{}" data-resizable="{resizable}" style="--s-split-ratio:{ratio_percent}%;--s-split-collapse:{collapse_at_ch}ch"><div class="s-split-primary">{p}</div><div class="s-split-secondary">{s}</div></div>"#,
                    esc(part.as_str())
                )
            }
            Element::Grid {
                min_column_ch,
                gap,
                children,
            } => {
                let body: String = children.iter().map(|c| self.element(c)).collect();
                format!(
                    r#"<div class="s-grid {}" style="--s-grid-min:{min_column_ch}ch">{body}</div>"#,
                    space_class(*gap)
                )
            }
            Element::Button {
                part,
                label,
                stroke,
                primary,
            } => {
                let key = stroke.label(Glyphs::Unicode);
                let prim = if *primary { " s-primary" } else { "" };
                format!(
                    r#"<button type="button" class="s-btn{prim}" data-part="{}" aria-keyshortcuts="{}"><kbd>{}</kbd><span>{}</span></button>"#,
                    esc(part.as_str()),
                    esc(&key),
                    esc(&key),
                    esc(label)
                )
            }
            Element::Pick {
                part,
                label,
                selected,
                content,
            } => {
                let inner = self.element(content);
                format!(
                    r#"<div class="s-pick" data-part="{}" role="option" aria-selected="{selected}" aria-label="{}">{inner}</div>"#,
                    esc(part.as_str()),
                    esc(label)
                )
            }
            Element::Field {
                part,
                label,
                value,
                hint,
                multiline,
                ..
            } => {
                let control = if *multiline {
                    format!(
                        r#"<textarea data-part="{}" placeholder="{}">{}</textarea>"#,
                        esc(part.as_str()),
                        esc(hint),
                        esc(value)
                    )
                } else {
                    format!(
                        r#"<input type="text" data-part="{}" value="{}" placeholder="{}">"#,
                        esc(part.as_str()),
                        esc(value),
                        esc(hint)
                    )
                };
                format!(
                    r#"<label class="s-field"><span class="s-type-label">{}</span>{control}</label>"#,
                    esc(label)
                )
            }
            Element::Select {
                part,
                label,
                selected,
                options,
                style,
                hint,
                placeholder,
            } => {
                let has_selection =
                    !selected.is_empty() && options.iter().any(|o| o.value == *selected);
                match style {
                    SelectStyle::Chips => {
                        let mut chips = String::new();
                        for (idx, opt) in options.iter().enumerate() {
                            let is_sel = has_selection && opt.value == *selected;
                            let tab_index = if is_sel || (!has_selection && idx == 0) {
                                "0"
                            } else {
                                "-1"
                            };
                            let _ = write!(
                                chips,
                                r#"<button type="button" class="s-chip" role="radio" tabindex="{tab_index}" aria-checked="{is_sel}" data-select-chip="1" data-part="{}" data-value="{}">{}</button>"#,
                                esc(part.as_str()),
                                esc(&opt.value),
                                esc(&opt.label)
                            );
                        }
                        let placeholder_html = if !has_selection {
                            placeholder
                                .as_deref()
                                .filter(|p| !p.is_empty())
                                .map(|p| {
                                    format!(
                                        r#"<span class="s-type-caption s-select-placeholder">{}</span>"#,
                                        esc(p)
                                    )
                                })
                                .unwrap_or_default()
                        } else {
                            String::new()
                        };
                        let hint_html = hint
                            .as_deref()
                            .filter(|h| !h.is_empty())
                            .map(|h| format!(r#"<span class="s-type-caption">{}</span>"#, esc(h)))
                            .unwrap_or_default();
                        format!(
                            r#"<div class="s-select"><span class="s-type-label">{}</span><div class="s-select-chips" role="radiogroup" aria-label="{}" data-part="{}">{chips}</div>{placeholder_html}{hint_html}</div>"#,
                            esc(label),
                            esc(label),
                            esc(part.as_str())
                        )
                    }
                    SelectStyle::Dropdown => {
                        let mut opts = String::new();
                        if !has_selection {
                            let p = placeholder
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .unwrap_or("—");
                            let _ = write!(
                                opts,
                                r#"<option value="" disabled selected>{}</option>"#,
                                esc(p)
                            );
                        }
                        for opt in options {
                            let sel = if has_selection && opt.value == *selected {
                                " selected"
                            } else {
                                ""
                            };
                            let _ = write!(
                                opts,
                                r#"<option value="{}"{sel}>{}</option>"#,
                                esc(&opt.value),
                                esc(&opt.label)
                            );
                        }
                        let hint_html = hint
                            .as_deref()
                            .filter(|h| !h.is_empty())
                            .map(|h| format!(r#"<span class="s-type-caption">{}</span>"#, esc(h)))
                            .unwrap_or_default();
                        format!(
                            r#"<label class="s-select"><span class="s-type-label">{}</span><select data-part="{}">{opts}</select>{hint_html}</label>"#,
                            esc(label),
                            esc(part.as_str())
                        )
                    }
                }
            }
            Element::Toggle {
                part,
                label,
                hint,
                checked,
            } => {
                let chk = if *checked { " checked" } else { "" };
                let aria_checked = if *checked { "true" } else { "false" };
                let hint_html = hint
                    .as_deref()
                    .filter(|h| !h.is_empty())
                    .map(|h| format!(r#"<span class="s-type-caption">{}</span>"#, esc(h)))
                    .unwrap_or_default();
                format!(
                    r#"<label class="s-toggle"><input type="checkbox" role="switch" aria-checked="{aria_checked}" data-part="{}"{chk}><span>{}</span>{hint_html}</label>"#,
                    esc(part.as_str()),
                    esc(label)
                )
            }
            Element::Copy { part, command } => format!(
                r#"<div class="s-copy" data-part="{}"><code class="line">{}</code><button type="button" class="s-btn cmd" data-copy="{}" aria-label="copy {}"><span class="act">copy</span></button></div>"#,
                esc(part.as_str()),
                esc(command),
                esc(command),
                esc(command)
            ),
            Element::Canvas {
                part,
                drawing,
                connecting_from,
            } => render_svg_drawing(Some(part), drawing, connecting_from.as_deref()),
            Element::Memo {
                part,
                revision,
                child,
            } => {
                let inner = self.element(child);
                format!(
                    r#"<div class="s-memo" data-part="{}" data-rev="{revision}">{inner}</div>"#,
                    esc(part.as_str())
                )
            }
        }
    }

    fn render_text(&self, role: TypeRole, lines: &[Line]) -> String {
        if lines.is_empty() {
            return String::new();
        }
        let (tag, cls) = match role {
            TypeRole::Title1 => ("h1", "s-type-title1"),
            TypeRole::Title2 => ("h2", "s-type-title2"),
            TypeRole::Title3 => ("h3", "s-type-title3"),
            TypeRole::Body => ("p", "s-type-body"),
            TypeRole::Label => ("span", "s-type-label"),
            TypeRole::Caption => ("p", "s-type-caption"),
            TypeRole::Code => ("code", "s-type-code"),
        };
        let mut out = String::new();
        for line in lines {
            let fill_cls = line.fill().map(fill_class).unwrap_or("");
            let cls_all = if fill_cls.is_empty() {
                cls.to_string()
            } else {
                format!("{cls} {fill_cls}")
            };
            let _ = write!(
                out,
                r#"<{tag} class="{cls_all}">{}</{tag}>"#,
                render_line(line)
            );
        }
        out
    }

    fn render_group(&mut self, role: GroupRole, label: &str, child: &Element) -> String {
        if let GroupRole::Heading(level) = role {
            let id = self.next_heading_id(label);
            if !label.is_empty() {
                self.toc.push(TocEntry {
                    id: id.clone(),
                    title: label.to_string(),
                    level,
                });
            }
            let inner = self.element(child);
            return format!(r#"<div id="{}" class="s-heading">{inner}</div>"#, esc(&id));
        }
        let inner = self.element(child);
        let aria = if label.is_empty() {
            String::new()
        } else {
            format!(r#" aria-label="{}""#, esc(label))
        };
        match role {
            GroupRole::Navigation => format!(r#"<nav{aria}>{inner}</nav>"#),
            GroupRole::Region => format!(r#"<section{aria}>{inner}</section>"#),
            GroupRole::Note => format!(r#"<aside class="s-note"{aria}>{inner}</aside>"#),
            GroupRole::Figure => format!(r#"<figure{aria}>{inner}</figure>"#),
            GroupRole::Dialog => format!(r#"<dialog open{aria}>{inner}</dialog>"#),
            GroupRole::List => format!(r#"<div role="list"{aria}>{inner}</div>"#),
            GroupRole::Item => format!(r#"<div role="listitem"{aria}>{inner}</div>"#),
            GroupRole::Status => {
                format!(r#"<div role="status" aria-live="polite"{aria}>{inner}</div>"#)
            }
            GroupRole::Alert => {
                format!(r#"<div role="alert" aria-live="assertive"{aria}>{inner}</div>"#)
            }
            GroupRole::Heading(_) => inner,
        }
    }

    fn render_code(
        &mut self,
        part: &PartId,
        title: Option<&str>,
        caption: Option<&str>,
        copy_text: Option<&str>,
        language: Option<&str>,
        lines: &[BoxCodeLine],
    ) -> String {
        let mut out = String::new();
        let lang_attr = language
            .map(|l| format!(r#" data-lang="{}""#, esc(l)))
            .unwrap_or_default();
        let _ = write!(
            out,
            r#"<figure class="s-code" data-part="{}"{lang_attr}>"#,
            esc(part.as_str())
        );
        if title.is_some() || caption.is_some() || copy_text.is_some() {
            out.push_str("<figcaption>");
            if let Some(t) = title {
                let _ = write!(out, "<strong>{}</strong>", esc(t));
            }
            if let Some(c) = caption {
                if title.is_some() {
                    out.push_str(" · ");
                }
                let _ = write!(out, "<span>{}</span>", esc(c));
            }
            if let Some(copy) = copy_text {
                let _ = write!(
                    out,
                    r#" <button type="button" class="s-btn cmd" data-copy="{}" aria-label="copy code"><span class="act">copy</span></button>"#,
                    esc(copy)
                );
            }
            out.push_str("</figcaption>");
        }
        out.push_str(r#"<ol class="s-code-lines">"#);
        for row in lines {
            let role_cls = match row.role {
                CodeLineRole::Context => "",
                CodeLineRole::Added => " s-fill-added",
                CodeLineRole::Removed => " s-fill-removed",
                CodeLineRole::Folded => " s-tone-muted",
            };
            let part_attr = row
                .part
                .as_ref()
                .map(|p| format!(r#" data-part="{}""#, esc(p.as_str())))
                .unwrap_or_default();
            let base_attr = row
                .base
                .map(|n| format!(r#" data-base="{n}""#))
                .unwrap_or_default();
            let head_attr = row
                .head
                .map(|n| format!(r#" data-head="{n}""#))
                .unwrap_or_default();
            let mark_attr = if row.marked {
                r#" data-marked="true""#
            } else {
                ""
            };
            let num = row
                .number
                .or(row.head)
                .or(row.base)
                .map(|n| n.to_string())
                .unwrap_or_default();
            let _ = write!(
                out,
                r#"<li class="s-code-line{role_cls}"{part_attr}{base_attr}{head_attr}{mark_attr}><span class="s-code-num">{}</span><code>{}</code>"#,
                esc(&num),
                render_line(&row.line)
            );
            if let Some(under) = &row.under {
                out.push_str(r#"<div class="s-code-under">"#);
                out.push_str(&self.element(under));
                out.push_str("</div>");
            }
            out.push_str("</li>");
        }
        out.push_str("</ol></figure>");
        out
    }
}

fn render_line(line: &Line) -> String {
    let mut out = String::new();
    for span in line.spans() {
        out.push_str(&render_span(span));
    }
    out
}

fn render_span(span: &Span) -> String {
    let mut classes = Vec::new();
    let tc = tone_class(span.tone);
    if !tc.is_empty() {
        classes.push(tc);
    }
    if let Some(fill) = span.fill {
        classes.push(fill_class(fill));
    }
    let text = esc(&span.text);
    let inner = if let Some(link) = &span.link {
        match link.target() {
            Target::Web(url) => format!(
                r#"<a href="{}" rel="noopener noreferrer">{text}</a>"#,
                esc(url)
            ),
            Target::Mail(addr) => format!(r#"<a href="{}">{text}</a>"#, esc(addr)),
            Target::Within(anchor) => format!(r##"<a href="#{}">{text}</a>"##, esc(anchor)),
            Target::File(path) => format!(
                r#"<span class="s-file" data-path="{}">{text}</span>"#,
                esc(&path.display().to_string())
            ),
        }
    } else {
        text
    };
    if classes.is_empty() {
        inner
    } else {
        format!(r#"<span class="{}">{inner}</span>"#, classes.join(" "))
    }
}

fn render_table(
    columns: &[surco_core::boxes::TableColumn],
    show_head: bool,
    labelled_facts: bool,
    rows: &[Vec<Line>],
    accessible_only: bool,
) -> String {
    if labelled_facts && !accessible_only {
        let mut out = String::from(r#"<dl class="s-facts">"#);
        for row in rows {
            if let Some(k) = row.first() {
                let _ = write!(out, "<dt>{}</dt>", render_line(k));
            }
            if let Some(v) = row.get(1) {
                let _ = write!(out, "<dd>{}</dd>", render_line(v));
            }
        }
        out.push_str("</dl>");
        return out;
    }
    let cls = if accessible_only {
        "s-table sr-only"
    } else {
        "s-table"
    };
    let mut out = format!(r#"<table class="{cls}">"#);
    if show_head && !columns.is_empty() {
        out.push_str("<thead><tr>");
        for col in columns {
            let align = match col.align {
                ColumnAlign::Left => "",
                ColumnAlign::Right => r#" class="s-align-r""#,
            };
            let _ = write!(out, "<th{align}>{}</th>", esc(&col.title));
        }
        out.push_str("</tr></thead>");
    }
    out.push_str("<tbody>");
    for row in rows {
        out.push_str("<tr>");
        for (i, cell) in row.iter().enumerate() {
            let align = columns
                .get(i)
                .is_some_and(|c| c.align == ColumnAlign::Right);
            let cls_attr = if align { r#" class="s-align-r""# } else { "" };
            let _ = write!(out, "<td{cls_attr}>{}</td>", render_line(cell));
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table>");
    out
}

fn render_bar(label: &str, segments: &[BarSegment]) -> String {
    let total: u64 = segments.iter().map(|s| s.count).sum();
    let mut out = format!(
        r#"<div class="s-bar" role="img" aria-label="{}">"#,
        esc(label)
    );
    for seg in segments {
        let pct = if total > 0 {
            (seg.count as f64 / total as f64) * 100.0
        } else {
            0.0
        };
        let _ = write!(
            out,
            r#"<span class="s-bar-seg" style="width:{pct:.2}%;background:{}" title="{}: {}"></span>"#,
            tone_var(seg.tone),
            esc(&seg.label),
            seg.count
        );
    }
    out.push_str("</div>");
    out
}

fn render_spark(label: &str, values: &[f64], tone: Tone) -> String {
    if values.is_empty() {
        return String::new();
    }
    let w = 120.0f64;
    let h = 24.0f64;
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (max - min).max(1e-9);
    let step = if values.len() > 1 {
        w / (values.len() - 1) as f64
    } else {
        w
    };
    let mut pts = String::new();
    for (i, &v) in values.iter().enumerate() {
        let x = i as f64 * step;
        let y = h - 2.0 - ((v - min) / span) * (h - 4.0);
        if i > 0 {
            pts.push(' ');
        }
        let _ = write!(pts, "{x:.1},{y:.1}");
    }
    format!(
        r#"<svg class="s-spark" viewBox="0 0 120 24" width="120" height="24" role="img" aria-label="{}"><polyline fill="none" stroke="{}" stroke-width="1.5" points="{pts}"/></svg>"#,
        esc(label),
        tone_var(tone)
    )
}

fn render_summary_strip(
    part: &PartId,
    label: &str,
    denominator: u64,
    segments: &[BarSegment],
    table_html: &str,
) -> String {
    let denom = denominator.max(1);
    let mut out = format!(
        r#"<figure class="s-summary-strip" data-part="{}"><figcaption class="s-type-label">{}</figcaption><div class="s-strip-track">"#,
        esc(part.as_str()),
        esc(label)
    );
    for seg in segments {
        let pct = (seg.count as f64 / denom as f64) * 100.0;
        let part_attr = seg
            .part
            .as_ref()
            .map(|p| format!(r#" data-part="{}""#, esc(p.as_str())))
            .unwrap_or_default();
        let _ = write!(
            out,
            r#"<button type="button" class="s-bar-seg"{part_attr} style="width:{pct:.2}%;background:{}" aria-label="{}: {} of {}"></button>"#,
            tone_var(seg.tone),
            esc(&seg.label),
            seg.count,
            denominator
        );
    }
    out.push_str("</div>");
    out.push_str(table_html);
    out.push_str("</figure>");
    out
}

fn render_chart(
    part: &PartId,
    label: &str,
    kind: ChartKind,
    unit: &str,
    denominator: u64,
    data: &[ChartDatum],
    table_html: &str,
) -> String {
    let max_val = data
        .iter()
        .map(|d| d.value.abs())
        .fold(0.0f64, f64::max)
        .max(1e-9);
    let row_h = 24usize;
    let svg_h = (data.len().max(1) * row_h) + 8;
    let kind_name = match kind {
        ChartKind::HorizontalBars => "bars",
        ChartKind::Histogram => "histogram",
        ChartKind::SummarySeries => "series",
    };
    let mut svg = format!(
        r#"<svg class="s-svg" data-chart="{kind_name}" viewBox="0 0 360 {svg_h}" role="img" aria-label="{} ({}, n={denominator})">"#,
        esc(label),
        esc(unit)
    );
    for (i, d) in data.iter().enumerate() {
        let y = (i * row_h) + 4;
        let bar_w = ((d.value.max(0.0) / max_val) * 200.0).max(2.0);
        let part_attr = d
            .part
            .as_ref()
            .map(|p| format!(r#" data-part="{}""#, esc(p.as_str())))
            .unwrap_or_default();
        let _ = write!(
            svg,
            r#"<g{part_attr}><text x="2" y="{}" font-size="11" fill="var(--s-ink)">{}</text><rect x="110" y="{}" width="{bar_w:.1}" height="14" rx="2" fill="{}"/><text x="316" y="{}" font-size="11" fill="var(--s-muted)">{}</text></g>"#,
            y + 12,
            esc(&d.label),
            y + 2,
            tone_var(d.tone),
            y + 12,
            esc(&d.detail)
        );
    }
    svg.push_str("</svg>");
    format!(
        r#"<figure class="s-chart" data-part="{}"><figcaption class="s-type-label">{}</figcaption>{svg}{table_html}</figure>"#,
        esc(part.as_str()),
        esc(label)
    )
}

fn render_tree(branches: &[TreeBranch]) -> String {
    let mut out = String::from(r#"<ul class="s-tree" role="tree">"#);
    for b in branches {
        out.push_str(r#"<li role="treeitem">"#);
        out.push_str(&render_line(&b.label));
        if !b.children.is_empty() {
            out.push_str(&render_tree(&b.children));
        }
        out.push_str("</li>");
    }
    out.push_str("</ul>");
    out
}

fn render_svg_drawing(
    part: Option<&PartId>,
    drawing: &PlacedDrawing,
    connecting_from: Option<&str>,
) -> String {
    let scale = 10.0f32;
    let w = (drawing.width.max(10.0) * scale).ceil();
    let h = (drawing.height.max(6.0) * scale).ceil();
    let part_attr = part
        .map(|p| format!(r#" data-part="{}""#, esc(p.as_str())))
        .unwrap_or_default();
    let conn_attr = connecting_from
        .map(|id| format!(r#" data-connecting="{}""#, esc(id)))
        .unwrap_or_default();
    let mut svg = format!(
        r#"<svg class="s-svg s-drawing"{part_attr}{conn_attr} viewBox="0 0 {w:.0} {h:.0}" role="img" aria-label="{}">"#,
        esc(&drawing.summary)
    );
    svg.push_str(
        r#"<defs><marker id="s-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M 0 1 L 10 5 L 0 9 z" fill="var(--s-muted)"/></marker></defs>"#,
    );

    // Draw edges first so boxes sit cleanly above connectors.
    for edge in &drawing.edges {
        if edge.points.len() < 2 {
            continue;
        }
        let mut pts = String::new();
        for (i, &(px, py)) in edge.points.iter().enumerate() {
            if i > 0 {
                pts.push(' ');
            }
            let _ = write!(pts, "{:.1},{:.1}", px * scale, py * scale);
        }
        let stroke = if edge.fault.is_some() {
            "var(--s-failed)"
        } else if edge.selected {
            "var(--s-needs)"
        } else {
            "var(--s-muted)"
        };
        let dash = if edge.dotted {
            r#" stroke-dasharray="4 3""#
        } else {
            ""
        };
        let width = if edge.thick { "2.5" } else { "1.5" };
        let marker = if edge.arrow {
            r#" marker-end="url(#s-arrow)""#
        } else {
            ""
        };
        let edge_label = edge.label.as_deref().unwrap_or("");
        let _ = write!(
            svg,
            r#"<g tabindex="0" data-edge="{}" aria-label="{} to {} {}"><polyline fill="none" stroke="{stroke}" stroke-width="{width}"{dash}{marker} points="{pts}"/>"#,
            esc(&edge.id),
            esc(&edge.from),
            esc(&edge.to),
            esc(edge_label),
        );
        if let Some(lbl) = &edge.label
            && let Some((lx, ly, lw, lh)) = edge.label_at
        {
            let _ = write!(
                svg,
                r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="3" fill="var(--s-ground)"/><text x="{:.1}" y="{:.1}" font-size="11" fill="var(--s-muted)">{}</text>"#,
                lx * scale,
                ly * scale,
                lw * scale,
                lh * scale,
                (lx + 0.3) * scale,
                (ly + lh * 0.72) * scale,
                esc(lbl)
            );
        }
        svg.push_str("</g>");
    }

    // Draw boxes (groups first, then leaf nodes).
    for is_group in [true, false] {
        for b in drawing.boxes.iter().filter(|b| b.group == is_group) {
            let x = b.x * scale;
            let y = b.y * scale;
            let bw = b.width * scale;
            let bh = b.height * scale;
            let stroke = if b.fault.is_some() {
                "var(--s-failed)"
            } else if b.selected {
                "var(--s-needs)"
            } else {
                "var(--s-rule)"
            };
            let fill = if b.group {
                "var(--s-wash)"
            } else if b.selected {
                "var(--s-tint)"
            } else {
                "var(--s-panel)"
            };
            let rx = if b.rounded { "10" } else { "4" };
            let _ = write!(
                svg,
                r#"<g tabindex="0" data-node="{}" aria-label="{}">"#,
                esc(&b.id),
                esc(&b.label)
            );
            if b.diamond {
                let cx = x + bw / 2.0;
                let cy = y + bh / 2.0;
                let _ = write!(
                    svg,
                    r#"<polygon points="{cx:.1},{y:.1} {:.1},{cy:.1} {cx:.1},{:.1} {x:.1},{cy:.1}" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#,
                    x + bw,
                    y + bh
                );
            } else {
                let _ = write!(
                    svg,
                    r#"<rect x="{x:.1}" y="{y:.1}" width="{bw:.1}" height="{bh:.1}" rx="{rx}" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#
                );
            }
            let prefix = b
                .mark
                .map(|m| format!("{} ", Glyphs::Unicode.mark(m)))
                .unwrap_or_default();
            let text_y = if b.group {
                y + 16.0
            } else {
                y + bh * 0.5 + 4.0
            };
            let _ = write!(
                svg,
                r#"<text x="{:.1}" y="{text_y:.1}" font-size="12" fill="var(--s-ink)">{}{}</text>"#,
                x + 8.0,
                esc(&prefix),
                esc(&b.label)
            );
            if let Some(note) = &b.note {
                let _ = write!(
                    svg,
                    r#"<text x="{:.1}" y="{:.1}" font-size="10" fill="var(--s-muted)">{}</text>"#,
                    x + 8.0,
                    text_y + 14.0,
                    esc(note)
                );
            }
            svg.push_str("</g>");
        }
    }

    svg.push_str("</svg>");
    let mut extras = String::new();
    if let Some(from) = connecting_from {
        let _ = write!(
            extras,
            r#"<p class="s-type-caption s-tone-running" role="status">connecting {} →</p>"#,
            esc(from)
        );
    }
    for b in &drawing.boxes {
        if let Some(fault) = &b.fault {
            let _ = write!(
                extras,
                r#"<p class="s-type-caption s-tone-failed" role="alert">fault ({}): {}</p>"#,
                esc(&b.id),
                esc(fault)
            );
        }
    }
    for e in &drawing.edges {
        if let Some(fault) = &e.fault {
            let _ = write!(
                extras,
                r#"<p class="s-type-caption s-tone-failed" role="alert">fault ({}): {}</p>"#,
                esc(&e.id),
                esc(fault)
            );
        }
    }
    if extras.is_empty() {
        svg
    } else {
        format!(r#"<div class="s-canvas-wrap">{svg}{extras}</div>"#)
    }
}

const fn space_class(space: Space) -> &'static str {
    match space {
        Space::None => "",
        Space::Xs => "s-gap-xs",
        Space::Sm => "s-gap-sm",
        Space::Md => "s-gap-md",
        Space::Lg => "s-gap-lg",
        Space::Xl => "s-gap-xl",
        Space::Xxl => "s-gap-xxl",
    }
}

const fn fill_class(fill: Fill) -> &'static str {
    match fill {
        Fill::Tint => "s-fill-tint",
        Fill::Selection => "s-fill-selection",
        Fill::Code => "s-fill-code",
        Fill::Added => "s-fill-added",
        Fill::Removed => "s-fill-removed",
        Fill::Pill => "s-pill",
    }
}

const fn tone_class(tone: Tone) -> &'static str {
    match tone {
        Tone::Plain => "",
        Tone::Strong => "s-tone-strong",
        Tone::Muted => "s-tone-muted",
        Tone::Faint => "s-tone-faint",
        Tone::Done => "s-tone-done",
        Tone::Failed => "s-tone-failed",
        Tone::Running => "s-tone-running",
        Tone::NeedsYou => "s-tone-needs",
        Tone::Caution => "s-tone-caution",
        Tone::Added => "s-tone-added",
        Tone::Removed => "s-tone-removed",
        Tone::Command => "s-tone-command",
        Tone::Code(Syntax::Keyword) => "s-syn-keyword",
        Tone::Code(Syntax::Type) => "s-syn-type",
        Tone::Code(Syntax::Function) => "s-syn-function",
        Tone::Code(Syntax::Text) => "s-syn-text",
        Tone::Code(Syntax::Number) => "s-syn-number",
        Tone::Code(Syntax::Comment) => "s-syn-comment",
        Tone::Code(Syntax::Attribute) => "s-syn-attribute",
        Tone::Code(Syntax::Macro) => "s-syn-macro",
    }
}

const fn tone_var(tone: Tone) -> &'static str {
    match tone {
        Tone::Plain | Tone::Strong | Tone::Command => "var(--s-strong)",
        Tone::Muted => "var(--s-muted)",
        Tone::Faint => "var(--s-faint)",
        Tone::Done => "var(--s-done)",
        Tone::Failed => "var(--s-failed)",
        Tone::Running => "var(--s-running)",
        Tone::NeedsYou => "var(--s-needs)",
        Tone::Caution => "var(--s-caution)",
        Tone::Added => "var(--s-add-fg)",
        Tone::Removed => "var(--s-rem-fg)",
        Tone::Code(Syntax::Keyword) => "var(--s-kw)",
        Tone::Code(Syntax::Type) => "var(--s-ty)",
        Tone::Code(Syntax::Function) => "var(--s-fn)",
        Tone::Code(Syntax::Text) => "var(--s-str)",
        Tone::Code(Syntax::Number) => "var(--s-num)",
        Tone::Code(Syntax::Comment) => "var(--s-cmt)",
        Tone::Code(Syntax::Attribute) => "var(--s-at)",
        Tone::Code(Syntax::Macro) => "var(--s-ma)",
    }
}

/// Returns the static mark character for status tags.
#[allow(dead_code)]
const fn _mark_used(_: Mark) {}
