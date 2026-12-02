//! Screen, status bars, feeds, meters, wordmarks, and legends rendered as GFM Markdown.

use surco_core::components::{
    Answer, Attention, Binding, Feed, FeedRow, KeyList, Legend, Meter, Noted, Region, SameAtAShell,
    Screen, SegmentBar, Tally, WordChoice, Wordmark,
};
use surco_core::width::cell_width;
use surco_core::{Doc, Hidden, Line, Tone};

use super::element::sparkline_safe;
use super::{GLYPHS, NOTHING_NEEDS_YOU, Page, block, code_span, drawn, plain_text, rows};

/// The commands that do the same at a shell, a command an item, each as code on one line.
pub(super) fn same_at_a_shell(same: &SameAtAShell) -> String {
    same.0
        .iter()
        .map(|command| format!("- {}", code_span(&surco_core::text::one_line(command))))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A row of words, apart by the separator, the chosen one named after the pointer, in bold.
pub(super) fn word_choice(choice: &WordChoice) -> String {
    let chosen = choice.chosen_word();
    choice
        .words
        .iter()
        .enumerate()
        .map(|(at, word)| match at == chosen {
            true => format!("{} **{}**", GLYPHS.pointer(), plain_text(word)),
            false => plain_text(word),
        })
        .collect::<Vec<_>>()
        .join(&GLYPHS.spaced_sep())
}

/// A multi-segment status bar rendered semantically in Markdown without terminal track art.
pub(super) fn segment_bar(bar: &SegmentBar) -> String {
    let sep = GLYPHS.spaced_sep();
    let label = bar.label.as_deref().filter(|l| !l.trim().is_empty());
    if bar.segments.is_empty() {
        return label.map(plain_text).unwrap_or_default();
    }
    let total: u64 = bar.segments.iter().map(|seg| u64::from(seg.weight)).sum();
    let show_weights = total > 0
        && (bar.segments.iter().any(|seg| seg.weight > 1)
            || (!bar.gapped && bar.segments.len() > 1));
    let parts: Vec<String> = bar
        .segments
        .iter()
        .map(|seg| {
            let base = format!(
                "{} {}",
                GLYPHS.mark(seg.status.mark),
                plain_text(&seg.status.label)
            );
            if show_weights && seg.weight > 0 {
                let pct = ((seg.weight as f64 / total as f64) * 100.0).round() as u32;
                format!("{base} ({pct}%)")
            } else {
                base
            }
        })
        .collect();
    let mut out = parts.join(&sep);
    if let Some(lbl) = label {
        out.push_str(&format!("{sep}{}", plain_text(lbl)));
    }
    out
}

/// A legend as a line: each key as code, beside what it does.
pub(super) fn legend(legend: &Legend) -> String {
    let sep = GLYPHS.spaced_sep();
    legend
        .0
        .iter()
        .map(|binding| {
            let keys = code_span(binding.keys.spelled(GLYPHS));
            format!("{keys} {}", plain_text(&binding.does))
        })
        .collect::<Vec<_>>()
        .join(&sep)
}

/// A list of keys: its sentence, then a key an item, the key as code beside what it does.
pub(super) fn key_list(list: &KeyList) -> String {
    keys_under(list.said.as_deref(), &list.keys.0)
}

/// `keys` under `said`, in italics where there is one: a key an item, the key as code beside
/// what it does.
fn keys_under(said: Option<&str>, keys: &[Binding]) -> String {
    let keys: Vec<String> = keys
        .iter()
        .map(|binding| {
            let keys = code_span(binding.keys.spelled(GLYPHS));
            format!("- {keys} {}", plain_text(&binding.does))
        })
        .collect();
    said.map(|said| format!("_{}_", plain_text(said)))
        .into_iter()
        .chain((!keys.is_empty()).then(|| keys.join("\n")))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// An attention notice: its resolved status mark and label, optional subject in bold,
/// and the answer mechanism (shell command, keybinding, elsewhere, or unkeyed).
pub(super) fn attention(attention: &Attention) -> String {
    if attention.asks.trim().is_empty() {
        return String::new();
    }
    let status = attention.resolved_status();
    let mark = GLYPHS.mark(status.mark);
    let word = plain_text(&status.label);
    let head = match &attention.subject {
        None => format!("{mark} {word}: "),
        Some(subject) => format!("{mark} **{}** {word}: ", plain_text(subject)),
    };
    let asks = plain_text(&attention.asks);
    match &attention.answer {
        Answer::Command(command) => format!("{head}{} ({asks})", code_span(command)),
        Answer::Elsewhere | Answer::Unkeyed => format!("{head}{asks}"),
        Answer::Key(binding) => format!(
            "{head}{asks} {} {} {}",
            GLYPHS.sep(),
            code_span(binding.keys.spelled(GLYPHS)),
            plain_text(&binding.does)
        ),
    }
}

/// A note as a line: its mark, then what the act did.
pub(super) fn noted(noted: &Noted) -> String {
    rows(&[noted.said(GLYPHS)])
}

/// Formats an activity [`Feed`] without terminal truncation.
pub(super) fn feed(feed: &Feed) -> String {
    rows(&feed_lines(feed))
}

fn feed_lines(feed: &Feed) -> Vec<Line> {
    Line::hidden(feed.before, Hidden::Above, GLYPHS)
        .into_iter()
        .chain(subjected_feed(feed))
        .chain(Line::hidden(feed.after, Hidden::Under, GLYPHS))
        .collect()
}

fn subjected_feed(feed: &Feed) -> Vec<Line> {
    if feed.rows.iter().all(|row| row.subject.is_none()) {
        return feed.rows.iter().map(|row| row.line.clone()).collect();
    }
    let widest = feed
        .rows
        .iter()
        .map(|row| cell_width(row_subject(row)))
        .max()
        .unwrap_or(0);
    let column = widest + 2;
    feed.rows
        .iter()
        .map(|row| {
            let tone = row
                .line
                .spans()
                .first()
                .map_or(Tone::Plain, |span| span.tone);
            let subj = row_subject(row);
            let pad = column.saturating_sub(cell_width(subj));
            let opening = format!("{subj}{}", " ".repeat(pad));
            Line::new().push(tone, opening).then(row.line.clone())
        })
        .collect()
}

fn row_subject(row: &FeedRow) -> &str {
    row.subject.as_deref().unwrap_or_default()
}

/// Formats a telemetry [`Meter`] as a single Markdown line.
pub(super) fn meter(meter: &Meter) -> String {
    rows(&[meter_line(meter)])
}

fn meter_line(meter: &Meter) -> Line {
    let mut out = Line::new().plain(meter.count.as_str());
    if !meter.bars.is_empty() {
        let bars_str = match meter.bars.iter().any(|bar| *bar > 0.0) {
            true => sparkline_safe(&meter.bars, meter.bars.len()),
            false => GLYPHS.ramp()[0].to_string().repeat(meter.bars.len()),
        };
        out = out.plain(" ").push(Tone::Running, bars_str);
    }
    let sep = GLYPHS.spaced_sep();
    for time in &meter.times {
        let tone = match time.by_person {
            true => Tone::NeedsYou,
            false => Tone::Plain,
        };
        out = out
            .push(Tone::Faint, sep.as_str())
            .push(tone, time.figure.as_str())
            .push(Tone::Muted, format!(" {}", time.label));
    }
    out
}

/// Formats a [`Wordmark`] without Unicode half-block art: emits metadata when
/// `version` or `tagline` is present, and nothing when decorative art only.
pub(super) fn wordmark(wordmark: &Wordmark) -> String {
    let version = wordmark
        .version
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let tagline = wordmark
        .tagline
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    if version.is_none() && tagline.is_none() {
        return String::new();
    }
    let mut head = if wordmark.ascii.trim().is_empty() {
        String::new()
    } else {
        format!("**{}**", plain_text(wordmark.ascii.trim()))
    };
    if let Some(ver) = version {
        if !head.is_empty() {
            head.push(' ');
        }
        head.push_str(&code_span(ver));
    }
    match (head.is_empty(), tagline) {
        (true, Some(tag)) => format!("_{}_", plain_text(tag)),
        (false, Some(tag)) => format!("{head}  \n_{}_", plain_text(tag)),
        (_, None) => head,
    }
}

/// `screen` written as `page` says, its parts separated by a blank line.
pub(super) fn written(screen: &Screen, page: Page) -> String {
    let mut parts = vec![place(screen)];
    parts.extend(screen.about.iter().map(|about| drawn(about, page)));
    if let Some(side) = &screen.side {
        parts.push(region(heading(&side.region), &side.region.doc, page));
    }
    parts.push(region(heading(&screen.main), &screen.main.doc, page));
    parts.extend(screen.meter.iter().map(meter));
    parts.extend(match &screen.noted {
        Some(said) => Some(noted(said)),
        None => screen.attention.as_ref().map(attention),
    });
    parts.push(keys(&screen.legend, &screen.anywhere));
    if let Some(overlay) = &screen.overlay {
        let title = (!overlay.title.trim().is_empty()).then(|| plain_text(&overlay.title));
        parts.push(region(title, &overlay.doc, page));
        parts.push(legend(&overlay.legend));
    }
    let said: Vec<&str> = parts
        .iter()
        .map(|part| part.trim_end())
        .filter(|part| !part.is_empty())
        .collect();
    match said.is_empty() {
        true => String::new(),
        false => format!("{}\n", said.join("\n\n")),
    }
}

/// Where the person is, the outermost place in bold, then status counts.
fn place(screen: &Screen) -> String {
    let within = format!(" {} ", GLYPHS.within());
    let trail: Vec<String> = screen
        .trail
        .iter()
        .enumerate()
        .map(|(at, place)| match at {
            0 => format!("**{}**", plain_text(place)),
            _ => plain_text(place),
        })
        .collect();
    let counts: Vec<String> = match &screen.tally {
        Tally::Uncounted => Vec::new(),
        Tally::Counted(counts) if counts.is_empty() => vec![NOTHING_NEEDS_YOU.to_string()],
        Tally::Counted(counts) => counts
            .iter()
            .map(|count| {
                format!(
                    "{} {}",
                    GLYPHS.mark(count.status.mark),
                    plain_text(&count.said())
                )
            })
            .collect(),
    };
    (!trail.is_empty())
        .then(|| trail.join(&within))
        .into_iter()
        .chain(counts)
        .collect::<Vec<_>>()
        .join(&GLYPHS.spaced_sep())
}

/// A screen's keys as a line: its own, then the global keys after the separator.
fn keys(own: &Legend, anywhere: &Legend) -> String {
    [legend(own), legend(anywhere)]
        .into_iter()
        .filter(|said| !said.is_empty())
        .collect::<Vec<_>>()
        .join(&GLYPHS.spaced_sep())
}

/// A region's title as a heading says it: its parts, then its edge, the separator between
/// two. None for a region with no non-empty title parts.
fn heading(region: &Region) -> Option<String> {
    let sep = GLYPHS.spaced_sep();
    let parts: Vec<String> = region
        .title
        .iter()
        .chain(&region.edge)
        .map(|part| plain_text(part.trim()))
        .filter(|part| !part.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(&sep))
}

/// A region as a section: its heading, of the second level, when it has one, and each block
/// of its document under it.
fn region(heading: Option<String>, doc: &Doc, page: Page) -> String {
    let depth = usize::from(heading.is_some());
    heading
        .map(|heading| format!("## {heading}"))
        .into_iter()
        .chain(doc.blocks().iter().map(|inner| block(inner, depth, page)))
        .filter(|drawn| !drawn.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}
