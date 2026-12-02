//! A file's code as Markdown: where it is and what it is there for, its
//! lines fenced in the language of its file, marked where it modifies the
//! code that stands where it goes, and what is said of it under the fence.
//! Where a description leaves code lines out, the lines and the fence go,
//! and the title and what is said of the code stay.

use std::ops::Range;

use surco_core::code::{Against, Language, MIN_FENCE, Part, highlighted, painted};
use surco_core::components::Code;
use surco_core::diagram::Diagram;
use surco_core::{Glyphs, Line, Syntax, Tone};

use super::text::normalize_newlines;
use super::{GLYPHS, Leaves, Page, code_span, plain_text};

/// Code as `page` says it: fenced with its lines, or, where the page leaves
/// code lines out, only its title and what is said under it.
pub(super) fn drawn(code: &Code, page: Page) -> String {
    match page.leaves >= Leaves::CodeLines {
        true => without_lines(code),
        false => fenced(code),
    }
}

/// Code under where it is and what it is there for, fenced in the language
/// of its file; then, in italics, what it is to the code that stands where
/// it goes and how long it is, and where the rest is read.
fn fenced(code: &Code) -> String {
    let mut out = title(code);
    if !code.lines.is_empty() {
        let lines: Vec<String> = diff_lines(code, GLYPHS)
            .iter()
            .map(|line| normalize_newlines(&line.text()))
            .collect();
        let lines = lines.join("\n");
        let fence = fence(&lines);
        out.push_str(&format!("\n\n{fence}{}\n{lines}\n{fence}", code.language()));
    }
    out.push_str(&footer(code));
    if let Some(rest) = &code.rest {
        out.push_str(&format!(
            "\n\n{} more: {}",
            surco_core::text::counted(code.whole.saturating_sub(code.lines.len()), "line"),
            code_span(rest)
        ));
    }
    out
}

/// Code with its lines left out: its title and what is said under it, which
/// still says how long the code is.
fn without_lines(code: &Code) -> String {
    format!("{}{}", title(code), footer(code))
}

/// Where `code` is, as the parts its title says it in: its file, then each
/// enclosing symbol after the `within` glyph.
fn code_title(code: &Code, glyphs: Glyphs) -> Vec<String> {
    std::iter::once(code.at.clone())
        .chain(
            code.within
                .iter()
                .map(|inner| format!("{} {inner}", glyphs.within())),
        )
        .collect()
}

/// Where the code is and what it is there for: its title in backticks, then
/// what it is for after a colon, when it is for anything.
fn title(code: &Code) -> String {
    let mut out = code_span(&code_title(code, GLYPHS).join(" "));
    if let Some(what) = &code.what {
        out.push_str(&format!(": {}", plain_text(what)));
    }
    out
}

/// What is said under the code's lines, in italics after a blank line: what
/// it is to the code that stands where it goes, how long it is, and optional
/// starting line number. Empty when nothing is said.
fn footer(code: &Code) -> String {
    let mut said = code.footer();
    if let Some(start) = code.start_line {
        said.push(format!("from line {start}"));
    }
    match said.is_empty() {
        true => String::new(),
        false => format!("\n\n_{}_", said.join(&GLYPHS.spaced_sep())),
    }
}

/// A diagram an author wrote, fenced as `mermaid`, which a viewer draws.
/// Returns empty when the source is blank.
pub(super) fn diagram(diagram: &Diagram) -> String {
    if diagram.source.trim().is_empty() {
        return String::new();
    }
    let normalized = normalize_newlines(&diagram.source);
    let fence = fence(&normalized);
    format!("{fence}mermaid\n{normalized}\n{fence}")
}

/// The fence around `text` as code: one backtick more than the longest
/// run that opens any of its lines, and three at least, so a fence the
/// text holds — a Markdown file's own — never closes the one around it.
pub(super) fn fence(text: &str) -> String {
    let longest = text
        .lines()
        .map(|line| line.trim_start().chars().take_while(|c| *c == '`').count())
        .max()
        .unwrap_or_default();
    "`".repeat((longest + 1).max(MIN_FENCE))
}

/// Renders each line of `code` with word-diff additions/removals when
/// [`Against::Modified`] carries word marks.
fn diff_lines(code: &Code, glyphs: Glyphs) -> Vec<Line> {
    let marks = match &code.against {
        Some(Against::Modified(Some(marks))) => marks.lines.as_slice(),
        _ => &[],
    };
    let text = code.lines.join("\n");
    let colored = highlighted(&text, Language::of(&code.at));
    let mut start = 0;
    code.lines
        .iter()
        .enumerate()
        .map(|(at, line)| {
            let range = start..start + line.len();
            start = range.end + 1;
            match marks.get(at) {
                Some(parts) => marked_diff(parts, glyphs, &text, range.start, &colored),
                None => painted(&text, range, &colored),
            }
        })
        .collect()
}

fn marked_diff(
    parts: &[Part],
    glyphs: Glyphs,
    text: &str,
    start: usize,
    colored: &[(Range<usize>, Syntax)],
) -> Line {
    let mut line = Line::new();
    let mut at = start;
    for part in parts {
        line = match part {
            Part::Kept(kept) => {
                let stretch = at..at + kept.len();
                at = stretch.end;
                match text.get(stretch.clone()) {
                    Some(said) if said == kept => line.then(painted(text, stretch, colored)),
                    _ => line.plain(kept.as_str()),
                }
            }
            Part::Added(added) => {
                at += added.len();
                let [open, close] = glyphs.added();
                line.push(Tone::Added, format!("{open}{added}{close}"))
            }
            Part::Removed(removed) => {
                let [open, close] = glyphs.removed();
                line.push(Tone::Removed, format!("{open}{removed}{close}"))
            }
        };
    }
    line
}

#[cfg(test)]
mod tests {
    use surco_core::components::{Code, Section};
    use surco_core::{Doc, Line, Surface};

    use crate::Markdown;

    #[test]
    fn a_fence_the_code_holds_never_closes_the_one_around_it() {
        let code = Code::whole("notes/install.md", None, "```bash\nmy-tool run\n```\n");
        let after = Section {
            lead: None,
            title: Line::new().plain("proof"),
            blocks: Vec::new(),
        };
        let drawn = Markdown.draw(&Doc::new().with(code).with(after));
        assert!(drawn.contains("````markdown\n```bash"), "{drawn}");
        let open = drawn.matches("````").count();
        assert_eq!(open, 2, "{drawn}");
        assert!(drawn.trim_end().ends_with("\n\n## proof"), "{drawn}");
    }

    #[test]
    fn a_modified_code_is_fenced_with_its_marks_and_said_under_the_fence() {
        let code = Code::whole(
            "crates/engine/src/catalog.rs",
            Some("accept global packs root and search local before global".to_string()),
            "pub fn resolve_workflow(repo_root: &Path, global_packs_root: &Path, name: &str) -> Result<ResolvedWorkflow, CatalogError>;",
        )
        .within(["resolve_workflow"])
        .against(Some(
            "pub fn resolve_workflow(repo_root: &Path, name: &str) -> Result<ResolvedWorkflow, CatalogError>;",
        ));
        assert_eq!(
            Markdown.draw(&Doc::new().with(code)),
            "`crates/engine/src/catalog.rs › resolve_workflow`: accept global packs root and search local before global\n\
             \n\
             ```rust\n\
             pub fn resolve_workflow(repo_root: &Path, {+global_packs_root: &Path+}, name: &str) -> Result<ResolvedWorkflow, CatalogError>;\n\
             ```\n\
             \n\
             _modified · 1 line_\n"
        );
    }
}
