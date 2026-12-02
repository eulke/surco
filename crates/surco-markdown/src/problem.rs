//! A problem and a refusal, as Markdown: the word in bold before what it
//! says, and what the terminal draws under it as the lines a viewer wraps.

use surco_core::components::{Problem, Refusal};

use super::text::{code_span, item, normalize_newlines, plain_text};
use super::{GLYPHS, HELP, REFUSED, code};

/// The problem's word in bold, optional rule code tag, and what it says, then
/// where it is and its line with the part at fault marked under it, fenced as
/// text; optional impact (`so`) and remediation (`fix`), and what helps fix it
/// after an italic `help:`, the items a separator apart.
pub(super) fn problem(problem: &Problem) -> String {
    let mut out = format!("**{}**", problem.severity.word());
    if let Some(code_tag) = problem.code.as_deref().filter(|c| !c.trim().is_empty()) {
        out.push_str(&format!(" {}", code_span(code_tag.trim())));
    }
    if !problem.said.trim().is_empty() {
        out.push_str(&format!(" {}", plain_text(&problem.said)));
    }
    if let Some(place) = &problem.at {
        out.push_str(&format!("  \nat {}", code_span(&place.named())));
        if let Some((source, before, len)) = place.fault() {
            let number = place.line;
            let pad = place.pad();
            let gutter = GLYPHS.gutter();
            let faulted: String = source
                .get(before.len()..)
                .unwrap_or_default()
                .chars()
                .take(len)
                .collect();
            let fault_cells = surco_core::width::cell_width(&faulted).max(1);
            let marks = GLYPHS.fault().to_string().repeat(fault_cells);
            let under = " ".repeat(surco_core::width::cell_width(&before));
            let note_suffix = place
                .note
                .as_deref()
                .filter(|n| !n.trim().is_empty())
                .map(|n| format!(" {}", normalize_newlines(&surco_core::text::one_line(n))))
                .unwrap_or_default();
            let body = normalize_newlines(&format!(
                "{number} {gutter} {source}\n{pad} {gutter} {under}{marks}{note_suffix}"
            ));
            let fence = code::fence(&body);
            out.push_str(&format!("\n\n{fence}text\n{body}\n{fence}"));
        }
    }
    let mut hangers = Vec::new();
    if let Some(so) = &problem.so {
        hangers.push(item(&format!("- {}: ", super::SO), "  ", &plain_text(so)));
    }
    if let Some(fix) = &problem.fix {
        let mut fix_item = item(&format!("- {}: ", super::FIX), "  ", &plain_text(&fix.said));
        if !fix.paste.is_empty() {
            let paste = normalize_newlines(&fix.paste.join("\n"));
            let fence = code::fence(&paste);
            let indented = item("  ", "  ", &paste);
            fix_item.push_str(&format!("\n\n  {fence}\n{indented}\n  {fence}"));
        }
        hangers.push(fix_item);
    }
    if !hangers.is_empty() {
        out.push_str(&format!("\n\n{}", hangers.join("\n")));
    }
    if !problem.help.is_empty() {
        let help: Vec<String> = problem.help.iter().map(|entry| plain_text(entry)).collect();
        let help = help.join(&GLYPHS.spaced_sep());
        out.push_str(&format!("\n\n_{HELP}_ {help}"));
    }
    out
}

/// What a command would not do, in bold, and where it looked under it.
pub(super) fn refusal(refusal: &Refusal) -> String {
    let normalized = normalize_newlines(&refusal.said);
    let said = format!(
        "**{REFUSED}** {}",
        normalized
            .split('\n')
            .map(plain_text)
            .collect::<Vec<_>>()
            .join("  \n")
    );
    match &refusal.detail {
        Some(detail) => format!("{said}  \n_{}_", plain_text(detail)),
        None => said,
    }
}
