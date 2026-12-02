//! Word-diff and syntax-highlighted code lines for terminal rendering.

use std::ops::Range;

use surco_core::code::{Against, Language, Part, highlighted, painted};
use surco_core::{Code, Glyphs, Line, Syntax, Tone};

/// Renders each line of `code`, syntax-highlighted in its detected language
/// and interleaved with word-diff additions/removals when [`Against::Modified`]
/// carries word marks.
#[must_use]
pub fn lines(code: &Code, glyphs: Glyphs) -> Vec<Line> {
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
                Some(parts) => marked(parts, glyphs, &text, range.start, &colored),
                None => painted(&text, range, &colored),
            }
        })
        .collect()
}

fn marked(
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
