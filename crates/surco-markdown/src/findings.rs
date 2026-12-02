//! What a review found, written as Markdown: a finding an item, its answer an item under it.

use surco_core::components::FindingList;

use super::text::item;
use super::{GLYPHS, plain_text};

/// A finding an item: the pointer where it stands on one, its mark, its severity's word and its
/// title, bold where the pointer stands, optional trailing note, then the answer of an answered
/// one an item under it, and optional overflow footer.
pub(super) fn findings(list: &FindingList) -> String {
    let mut parts: Vec<String> = list
        .rows
        .iter()
        .enumerate()
        .map(|(at, row)| {
            let title = plain_text(&surco_core::text::one_line(&row.title));
            let (pointer, title) = match list.pointed == Some(at) {
                true => (format!("{} ", GLYPHS.pointer()), format!("**{title}**")),
                false => (String::new(), title),
            };
            let mut finding = format!(
                "- {pointer}{} {}: {title}",
                GLYPHS.mark(row.mark()),
                plain_text(&row.severity)
            );
            if let Some(note) = row.note.as_ref().filter(|n| !n.text.trim().is_empty()) {
                finding.push_str(&GLYPHS.spaced_sep());
                if let Some(mark) = note.mark {
                    finding.push_str(&format!("{} ", GLYPHS.mark(mark)));
                }
                finding.push_str(&plain_text(&surco_core::text::one_line(&note.text)));
            }
            match &row.answer {
                Some(answer) => {
                    format!("{finding}\n{}", item("  - ", "    ", &plain_text(answer)))
                }
                None => finding,
            }
        })
        .collect();
    if let Some(more) = list.more.as_deref().filter(|m| !m.trim().is_empty()) {
        let line = format!("{} {}", GLYPHS.ellipsis(), plain_text(more));
        if parts.is_empty() {
            return line;
        }
        parts.push(String::new());
        parts.push(line);
        // Join rows with "\n", and place a blank line before `more`.
        let rows_len = parts.len() - 2;
        return format!(
            "{}\n\n{}",
            parts[..rows_len].join("\n"),
            parts[rows_len + 1]
        );
    }
    parts.join("\n")
}
