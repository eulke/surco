//! What a document is about, on its first line.

use std::borrow::Cow;

use surco_core::components::Headline;
use surco_core::width::{cell_width, middle_cut, truncate};
use surco_core::{Fill, Line, Look, Tone};

pub(super) fn lines(headline: &Headline, look: &Look) -> Vec<Line> {
    let glyphs = look.glyphs;
    let cells = look.width.cells();
    let tone = headline.mark.tone();
    let sep = glyphs.spaced_sep();
    let mark = format!("{} ", glyphs.mark(headline.mark));
    let raw_edge = edge_shown(headline, cells, &mark, &sep);
    let edge: Cow<'_, str> = if raw_edge.is_empty() {
        Cow::Borrowed("")
    } else {
        let max_edge = cells.saturating_sub(cell_width(&mark) + 2);
        if cell_width(raw_edge) > max_edge {
            if max_edge == 0 {
                Cow::Borrowed("")
            } else {
                Cow::Owned(middle_cut(raw_edge, max_edge, glyphs))
            }
        } else {
            Cow::Borrowed(raw_edge)
        }
    };
    let room = match edge.is_empty() {
        true => cells,
        false => cells.saturating_sub(cell_width(&edge) + 2),
    };
    let (said_shown, worded) = if headline.said.is_empty() {
        (Cow::Borrowed(""), false)
    } else {
        let said_budget = room.saturating_sub(cell_width(&mark) + cell_width(&sep));
        if said_budget == 0 {
            (Cow::Borrowed(""), false)
        } else if cell_width(&headline.said) > said_budget {
            if said_budget < cell_width(glyphs.ellipsis()) {
                (Cow::Borrowed(""), false)
            } else {
                let cut = truncate(&headline.said, said_budget, glyphs)
                    .trim_end()
                    .to_string();
                if cut.is_empty() {
                    (Cow::Borrowed(""), false)
                } else {
                    (Cow::Owned(cut), true)
                }
            }
        } else {
            (Cow::Borrowed(headline.said.as_str()), true)
        }
    };
    let word = match worded {
        true => cell_width(&sep) + cell_width(&said_shown),
        false => 0,
    };
    let fixed = cell_width(&mark) + word;
    let subject = match cell_width(&headline.subject) + fixed <= room {
        true => headline.subject.clone(),
        false => truncate(&headline.subject, room.saturating_sub(fixed), glyphs)
            .trim_end()
            .to_string(),
    };
    let mut used = fixed + cell_width(&subject);
    let facts = fitting(&headline.facts, &sep, &mut used, room);
    let line = Line::new()
        .push(tone, mark.trim_end())
        .plain(" ")
        .push(Tone::Strong, subject);
    let mut line = worded_line(
        headline,
        line,
        &sep,
        said_shown.as_ref(),
        worded,
        facts.is_empty() && edge.is_empty(),
    );
    for (at, fact) in facts.iter().enumerate() {
        let lead = match (at, worded) {
            (0, true) => sep.trim_start(),
            _ => sep.as_str(),
        };
        let fact_tone = headline.fact_tone(at);
        if fact_tone == Tone::Muted {
            line = line.push(Tone::Muted, format!("{lead}{fact}"));
        } else {
            line = line.push(Tone::Muted, lead).push(fact_tone, *fact);
        }
    }
    if !edge.is_empty() {
        let gap = cells.saturating_sub(used + cell_width(&edge)).max(2);
        let gap = gap - usize::from(worded && facts.is_empty());
        line = line.plain(" ".repeat(gap)).plain(edge.as_ref());
    }
    if cell_width(&line.text()) > cells {
        line = line.cut(cells, glyphs);
    }
    vec![line]
}

fn worded_line(
    headline: &Headline,
    line: Line,
    sep: &str,
    said: &str,
    worded: bool,
    last: bool,
) -> Line {
    if !worded {
        return line;
    }
    let after = match last {
        true => "",
        false => " ",
    };
    line.push(Tone::Muted, sep.trim_end()).push_filled(
        headline.mark.tone(),
        Fill::Pill,
        format!(" {said}{after}"),
    )
}

fn edge_shown<'a>(headline: &'a Headline, cells: usize, mark: &str, sep: &str) -> &'a str {
    let edge = headline.edge.as_deref().unwrap_or_default();
    let facts: usize = headline
        .facts
        .iter()
        .map(|fact| cell_width(sep) + cell_width(fact))
        .sum();
    let whole = cell_width(mark)
        + cell_width(&headline.subject)
        + cell_width(sep)
        + cell_width(&headline.said)
        + facts;
    match headline.edge_said_elsewhere && whole + 2 + cell_width(edge) > cells {
        true => "",
        false => edge,
    }
}

fn fitting<'a>(facts: &'a [String], sep: &str, used: &mut usize, room: usize) -> Vec<&'a str> {
    let mut taken = Vec::new();
    for fact in facts {
        let takes = cell_width(sep) + cell_width(fact);
        if *used + takes > room {
            break;
        }
        *used += takes;
        taken.push(fact.as_str());
    }
    taken
}
