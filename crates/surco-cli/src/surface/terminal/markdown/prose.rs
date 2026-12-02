//! Prose spans as Markdown reads emphasis and inline code spans.

use std::ops::Range;

use surco_core::code::{code_spans, heading_level};
use surco_core::{Line, Tone};

pub(in crate::surface) fn spans(text: &str) -> Line {
    let code = code_spans(text);
    let marks = paired_marks(text, &code);
    let mut cuts: Vec<(Range<usize>, Cut)> = code
        .into_iter()
        .map(|span| (span, Cut::Code))
        .chain(marks.into_iter().map(|mark| (mark..mark + 2, Cut::Mark)))
        .collect();
    cuts.sort_by_key(|(range, _)| range.start);
    let mut line = Line::new();
    let mut strong = false;
    let mut at = 0;
    for (range, cut) in cuts {
        line = words(line, &text[at..range.start], strong);
        match cut {
            Cut::Code => line = line.push(Tone::Command, &text[range.clone()]),
            Cut::Mark => strong = !strong,
        }
        at = range.end;
    }
    words(line, &text[at..], strong)
}

enum Cut {
    Code,
    Mark,
}

fn paired_marks(text: &str, code: &[Range<usize>]) -> Vec<usize> {
    let mut marks = Vec::new();
    let mut at = 0;
    let gaps = code
        .iter()
        .map(|span| (span.start, span.end))
        .chain([(text.len(), text.len())]);
    for (start, end) in gaps {
        let found = text[at..start].match_indices("**");
        marks.extend(found.map(|(offset, _)| at + offset));
        at = end;
    }
    if marks.len() % 2 == 1 {
        marks.pop();
    }
    marks
}

fn words(line: Line, text: &str, strong: bool) -> Line {
    match strong {
        true => line.push(Tone::Strong, text),
        false => line.plain(text),
    }
}

pub(in crate::surface) fn marked_spans(line: &str, at: usize) -> Line {
    let read = spans(line);
    read.slice(at..read.text().len())
}

pub(super) fn heading_spans(line: &str, at: usize) -> Line {
    marked_spans(line, at)
        .spans()
        .iter()
        .fold(Line::new(), |words, span| {
            let tone = match span.tone {
                Tone::Command => Tone::Command,
                _ => Tone::Strong,
            };
            words.push(tone, span.text.as_str())
        })
}

pub(in crate::surface) fn list_item(line: &str) -> Option<(&str, &str)> {
    for mark in ["- ", "* ", "+ "] {
        if let Some(item) = line.strip_prefix(mark) {
            return Some((mark, item));
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && line[digits..].starts_with(". ") {
        return Some(line.split_at(digits + 2));
    }
    let level = heading_level(line)?;
    Some(("", line[level..].trim_start()))
}
