//! Diagnostics, marked lists, concerns, problems (with CJK fault width,
//! `code`, `so`, `fix`, `help`, `Place::note`, `Place::wash`), and refusals.

use surco_core::components::{Concern, Fix, Marked, Place, Problem, Refusal, Severity};
use surco_core::glyphs::Mark;
use surco_core::width::cell_width;

use super::text::{esc, mark, words};
use super::{FIX, GLYPHS, HELP, REFUSED, SO};

pub(super) fn marked(marked: &Marked) -> String {
    if marked.items.is_empty() {
        return String::new();
    }
    let items: String = marked
        .items
        .iter()
        .map(|item| {
            format!(
                "<li>{} <span>{}</span></li>",
                mark(marked.mark),
                words(item)
            )
        })
        .collect();
    format!(r#"<ul class="marked">{items}</ul>"#)
}

pub(super) fn concern(concern: &Concern) -> String {
    format!(
        r#"<div class="concern"><p class="said">{} {}</p>{}</div>"#,
        mark(Mark::Caution),
        words(&concern.fact),
        hung(Some(concern.so.as_str()), Some(&concern.fix)),
    )
}

pub(super) fn hung(so: Option<&str>, fix: Option<&Fix>) -> String {
    let so_part = so
        .filter(|s| !s.trim().is_empty())
        .map(|meaning| format!("<dt>{}</dt><dd>{}</dd>", esc(SO), words(meaning)));
    let fix_part = fix.map(|fix| {
        format!(
            "<dt>{}</dt><dd>{}{}</dd>",
            esc(FIX),
            words(&fix.said),
            paste(&fix.paste)
        )
    });
    match (so_part, fix_part) {
        (None, None) => String::new(),
        (so_part, fix_part) => format!(
            r#"<dl class="hung">{}{}</dl>"#,
            so_part.unwrap_or_default(),
            fix_part.unwrap_or_default()
        ),
    }
}

fn paste(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let body: Vec<String> = lines.iter().map(|line| esc(line)).collect();
    format!("<pre>{}</pre>", body.join("\n"))
}

pub(super) fn problem(problem: &Problem) -> String {
    let class = match problem.severity {
        Severity::Error => "failed",
        Severity::Warning => "caution",
    };
    let code_tag = problem
        .code
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(|c| format!(" <code>{}</code>", esc(c)))
        .unwrap_or_default();
    let said = if problem.said.trim().is_empty() {
        String::new()
    } else {
        format!(" {}", words(&problem.said))
    };
    let place = problem
        .at
        .as_ref()
        .map(|place| at(place, class))
        .unwrap_or_default();
    let hanger = hung(problem.so.as_deref(), problem.fix.as_ref());
    format!(
        r#"<div class="problem"><p><span class="{class}">{}</span>{code_tag}{said}</p>{place}{hanger}{}</div>"#,
        problem.severity.word(),
        help(&problem.help),
    )
}

fn at(place: &Place, fault_class: &str) -> String {
    let named = format!(r#"<p class="at"><code>{}</code></p>"#, esc(&place.named()));
    match place.fault() {
        Some(fault) => format!("{named}{}", fault_pre(place, fault, fault_class)),
        None => named,
    }
}

fn fault_pre(place: &Place, (source, before, len): (String, String, usize), class: &str) -> String {
    let gutter = GLYPHS.gutter();
    let pad = place.pad();
    let under = " ".repeat(cell_width(&before));
    let faulted: String = source
        .get(before.len()..)
        .unwrap_or_default()
        .chars()
        .take(len)
        .collect();
    let fault_cells = cell_width(&faulted).max(1);
    let marks = GLYPHS.fault().to_string().repeat(fault_cells);
    let note_suffix = place
        .note
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| {
            format!(
                r#" <span class="muted">{}</span>"#,
                words(&surco_core::text::one_line(n))
            )
        })
        .unwrap_or_default();
    let pre_open = if place.wash {
        r#"<pre class="wash">"#
    } else {
        "<pre>"
    };
    format!(
        "{pre_open}{} {gutter} {}\n{pad} {gutter} {under}<span class=\"{class}\">{marks}</span>{note_suffix}</pre>",
        place.line,
        esc(&source),
    )
}

fn help(items: &[String]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let said: Vec<String> = items.iter().map(|item| words(item)).collect();
    format!(
        r#"<p class="help">{} {}</p>"#,
        esc(HELP),
        said.join(GLYPHS.spaced_sep().as_str())
    )
}

pub(super) fn refusal(refusal: &Refusal) -> String {
    let detail = match &refusal.detail {
        Some(detail) => format!(r#"<p class="detail">{}</p>"#, words(detail)),
        None => String::new(),
    };
    format!(
        r#"<div class="refusal"><p><span class="failed">{}</span> {}</p>{detail}</div>"#,
        esc(REFUSED),
        words(&refusal.said),
    )
}
