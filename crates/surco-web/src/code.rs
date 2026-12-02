//! Source code figures with syntax highlighting, word-diff `<ins>`/`<del>`,
//! and optional `start_line` line-number gutter.

use std::ops::Range;

use surco_core::code::{Against, Language, Part, highlighted, painted};
use surco_core::components::Code;
use surco_core::{Glyphs, Line, Syntax, Tone};

use super::GLYPHS;
use super::text;

/// Renders a [`Code`] snippet figure.
pub(super) fn code(code: &Code) -> String {
    format!(
        "<figure>{}{}{}{}</figure>",
        caption(code),
        lines(code),
        foot(code),
        more(code)
    )
}

fn code_title(code: &Code, glyphs: Glyphs) -> Vec<String> {
    std::iter::once(code.at.clone())
        .chain(
            code.within
                .iter()
                .map(|inner| format!("{} {inner}", glyphs.within())),
        )
        .collect()
}

fn caption(code: &Code) -> String {
    let title = code_title(code, GLYPHS).join(" ");
    let what = match &code.what {
        Some(what) => format!(" <span>{}</span>", text::words(what)),
        None => String::new(),
    };
    format!("<figcaption>{}{what}</figcaption>", text::esc(&title))
}

fn lines(code: &Code) -> String {
    if code.lines.is_empty() {
        return String::new();
    }
    let rendered = diff_lines(code, GLYPHS);
    let max_line_no = code
        .first_line()
        .saturating_add(rendered.len().saturating_sub(1));
    let gutter_w = max_line_no.to_string().len();
    let lines: Vec<String> = rendered
        .iter()
        .enumerate()
        .map(|(idx, line)| {
            let line_html = text::line(line);
            match code.start_line {
                Some(start) => {
                    let num = start.saturating_add(idx);
                    format!(r#"<span class="ln faint">{num:>gutter_w$}</span>{line_html}"#)
                }
                None => line_html,
            }
        })
        .collect();
    format!("<pre class=\"code\">{}</pre>", lines.join("\n"))
}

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
                let stretch = at..at.saturating_add(kept.len());
                at = stretch.end;
                match text.get(stretch.clone()) {
                    Some(said) if said == kept => line.then(painted(text, stretch, colored)),
                    _ => line.plain(kept.as_str()),
                }
            }
            Part::Added(added) => {
                at = at.saturating_add(added.len());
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

fn foot(code: &Code) -> String {
    let mut said = code.footer();
    if code.lines.is_empty()
        && let Some(start) = code.start_line
    {
        said.push(format!("from line {start}"));
    }
    if said.is_empty() {
        return String::new();
    }
    let sep = GLYPHS.spaced_sep();
    format!(
        "<p class=\"foot\">{}</p>",
        text::esc(&said.join(sep.as_str()))
    )
}

fn more(code: &Code) -> String {
    let Some(rest) = &code.rest else {
        return String::new();
    };
    let hidden = code.whole.saturating_sub(code.lines.len());
    format!(
        "<p class=\"foot\">{} more:</p>{}",
        text::esc(&surco_core::text::counted(hidden, "line")),
        text::command(rest)
    )
}
