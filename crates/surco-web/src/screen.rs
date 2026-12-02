//! Screen grid, status bars, feeds, meters, wordmarks, legends, and attention notices.

use surco_core::components::{
    Answer, Attention, Binding, Feed, FeedRow, KeyList, Legend, Meter, Noted, Region, SameAtAShell,
    Screen, SegmentBar, Tally, WordChoice, Wordmark,
};
use surco_core::glyphs::Plow;
use surco_core::{Hidden, Line, Tone};

use super::blocks::{Reader, draw_all};
use super::element::sparkline_safe;
use super::text::{self, class_of, command, esc, mark, words};
use super::{GLYPHS, NOTHING_NEEDS_YOU};

/// Commands equivalent to an interactive action at a shell.
pub(super) fn same_at_a_shell(same: &SameAtAShell) -> String {
    if same.0.is_empty() {
        return String::new();
    }
    let rows: String = same
        .0
        .iter()
        .map(|said| command(&surco_core::text::one_line(said)))
        .collect();
    format!(r#"<div class="shell">{rows}</div>"#)
}

/// Horizontal word selector, chosen word bold with pointer, others muted.
pub(super) fn word_choice(choice: &WordChoice) -> String {
    if choice.words.is_empty() {
        return String::new();
    }
    let chosen = choice.chosen_word();
    let row: Vec<String> = choice
        .words
        .iter()
        .enumerate()
        .map(|(at, word)| match at == chosen {
            true => format!("<b>{} {}</b>", GLYPHS.pointer(), words(word)),
            false => format!(r#"<span class="muted">{}</span>"#, words(word)),
        })
        .collect();
    format!("<p>{}</p>", row.join(&GLYPHS.spaced_sep()))
}

/// Multi-segment status or ratio bar with accessible `aria-label`.
pub(super) fn segment_bar(bar: &SegmentBar) -> String {
    let label = bar
        .label
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty());
    let gapped = if bar.gapped { " gapped" } else { "" };
    let (track, aria) = if bar.segments.is_empty() {
        let aria = label.unwrap_or("progress");
        (r#"<i class="seg ahead"></i>"#.to_string(), aria.to_string())
    } else {
        let strokes: String = bar
            .segments
            .iter()
            .map(|seg| {
                let tone = match seg.status.tone() {
                    Tone::Muted | Tone::Faint => None,
                    other => class_of(other),
                };
                let plow = match seg.status.plow {
                    Plow::Plowed => "",
                    Plow::Ahead => " ahead",
                    Plow::Skipped => " skipped",
                };
                let weight = seg.weight.max(1);
                match tone {
                    Some(class) => {
                        format!(r#"<i class="seg {class}{plow}" style="flex:{weight}"></i>"#)
                    }
                    None => format!(r#"<i class="seg{plow}" style="flex:{weight}"></i>"#),
                }
            })
            .collect();
        let total: u64 = bar.segments.iter().map(|s| u64::from(s.weight)).sum();
        let show_pct = total > 0
            && (bar.segments.iter().any(|s| s.weight > 1)
                || (!bar.gapped && bar.segments.len() > 1));
        let mut labels: Vec<String> = bar
            .segments
            .iter()
            .map(|s| {
                if show_pct && s.weight > 0 {
                    let pct = ((s.weight as f64 / total as f64) * 100.0).round() as u32;
                    format!("{} ({pct}%)", s.status.label)
                } else {
                    s.status.label.clone()
                }
            })
            .collect();
        if let Some(lbl) = label {
            labels.push(lbl.to_string());
        }
        (strokes, labels.join(", "))
    };
    let label_html = label
        .map(|lbl| format!(r#"<span class="seg-label">{}</span>"#, words(lbl)))
        .unwrap_or_default();
    format!(
        r#"<div class="segbar" role="img" aria-label="{}"><span class="seg-track{gapped}">{track}</span>{label_html}</div>"#,
        esc(&aria)
    )
}

/// Inline key-binding legend.
pub(super) fn legend(legend: &Legend) -> String {
    if legend.is_empty() {
        return String::new();
    }
    let bindings: Vec<String> = legend.0.iter().map(key).collect();
    format!(r#"<div class="legend">{}</div>"#, bindings.join(" "))
}

fn keys(own: &Legend, anywhere: &Legend) -> String {
    if anywhere.is_empty() {
        return legend(own);
    }
    let buttons = |keys: &Legend| keys.0.iter().map(key).collect::<Vec<_>>().join(" ");
    format!(
        r#"<div class="legend">{} <span class="far">{}</span></div>"#,
        buttons(own),
        buttons(anywhere)
    )
}

/// Grouped vertical key-binding list.
pub(super) fn key_list(list: &KeyList) -> String {
    keys_under(list.said.as_deref(), &list.keys.0)
}

fn keys_under(said: Option<&str>, keys: &[Binding]) -> String {
    let said = said
        .filter(|s| !s.trim().is_empty())
        .map(|said| format!(r#"<p class="muted">{}</p>"#, words(said)))
        .unwrap_or_default();
    let keys: String = keys
        .iter()
        .map(|binding| format!("<li>{}</li>", key(binding)))
        .collect();
    match keys.is_empty() {
        true => said,
        false => format!(r#"{said}<ul class="keys">{keys}</ul>"#),
    }
}

fn key(binding: &Binding) -> String {
    format!(
        r#"<button type="button" class="key" data-key="{}">{}</button> {}"#,
        esc(binding.keys.named()),
        esc(binding.keys.spelled(GLYPHS)),
        esc(&binding.does)
    )
}

/// Attention banner requesting human response, using [`Attention::resolved_status`].
pub(super) fn attention(attention: &Attention) -> String {
    if attention.asks.trim().is_empty() {
        return String::new();
    }
    let status = attention.resolved_status();
    let status_mark = mark(status.mark);
    let word = words(&status.label);
    let head = match &attention.subject {
        None => format!("{status_mark} {word}: "),
        Some(subject) => format!("{status_mark} <b>{}</b> {word}: ", esc(subject)),
    };
    let asks = words(&attention.asks);
    let said = match &attention.answer {
        Answer::Command(typed) => format!(
            r#"{head}{} <span class="asks">({asks})</span>"#,
            command(typed)
        ),
        Answer::Key(binding) => format!("{head}{asks} {}", key(binding)),
        Answer::Elsewhere | Answer::Unkeyed => format!("{head}{asks}"),
    };
    format!(r#"<p class="attention" role="status">{said}</p>"#)
}

/// Transient outcome notice pairing a mark with a sentence.
pub(super) fn noted(noted: &Noted) -> String {
    format!(
        r#"<p class="noted" role="status">{} {}</p>"#,
        mark(noted.mark),
        words(&noted.said)
    )
}

/// Windowed activity event stream (`Feed`).
pub(super) fn feed(feed: &Feed) -> String {
    if feed.is_empty() {
        return String::new();
    }
    let mut parts = Vec::new();
    if let Some(above) = Line::hidden(feed.before, Hidden::Above, GLYPHS) {
        parts.push(format!(
            r#"<p class="feed-hidden muted">{}</p>"#,
            text::line(&above)
        ));
    }
    for row in &feed.rows {
        parts.push(feed_row(row));
    }
    if let Some(under) = Line::hidden(feed.after, Hidden::Under, GLYPHS) {
        parts.push(format!(
            r#"<p class="feed-hidden muted">{}</p>"#,
            text::line(&under)
        ));
    }
    format!(r#"<div class="feed">{}</div>"#, parts.join(""))
}

fn feed_row(row: &FeedRow) -> String {
    let subj = row
        .subject
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!(r#"<span class="subject muted">{}</span> "#, esc(s)))
        .unwrap_or_default();
    format!(
        r#"<div class="feed-row">{subj}<span class="feed-line">{}</span></div>"#,
        text::line(&row.line)
    )
}

/// Single-row resource usage meter with sparkline and labelled durations.
pub(super) fn meter(meter: &Meter) -> String {
    let mut parts = Vec::new();
    if !meter.count.trim().is_empty() {
        parts.push(format!(
            r#"<span class="meter-count">{}</span>"#,
            esc(&meter.count)
        ));
    }
    if !meter.bars.is_empty() {
        let bars_str = match meter.bars.iter().any(|bar| bar.is_finite() && *bar > 0.0) {
            true => sparkline_safe(&meter.bars, meter.bars.len()),
            false => GLYPHS.ramp()[0].to_string().repeat(meter.bars.len()),
        };
        if !bars_str.is_empty() {
            parts.push(format!(
                r#"<code class="sparkline running">{}</code>"#,
                esc(&bars_str)
            ));
        }
    }
    let sep = format!(
        r#"<span class="faint">{}</span>"#,
        esc(&GLYPHS.spaced_sep())
    );
    for time in &meter.times {
        let cls = if time.by_person {
            r#" class="needs""#
        } else {
            ""
        };
        parts.push(format!(
            r#"{sep}<span{cls}>{}</span> <span class="muted">{}</span>"#,
            esc(&time.figure),
            esc(&time.label)
        ));
    }
    if parts.is_empty() {
        return String::new();
    }
    format!(r#"<div class="meter">{}</div>"#, parts.join(" "))
}

/// Parameterized two-row wordmark with optional version and tagline metadata.
pub(super) fn wordmark(wordmark: &Wordmark) -> String {
    let [r0, r1] = wordmark.lines_for(GLYPHS);
    let has_art = !r0.trim().is_empty() || !r1.trim().is_empty();
    let ascii = wordmark.ascii.trim();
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
    if !has_art && ascii.is_empty() && version.is_none() && tagline.is_none() {
        return String::new();
    }
    let centered = if wordmark.centered { " centered" } else { "" };
    let art_html = if has_art {
        format!(
            r#"<pre class="wm-art" aria-hidden="true">{}</pre>"#,
            esc(&format!("{r0}\n{r1}"))
        )
    } else {
        String::new()
    };
    let mut meta = Vec::new();
    if !ascii.is_empty() {
        if has_art {
            meta.push(format!(
                r#"<strong class="wm-name sr-only">{}</strong>"#,
                esc(ascii)
            ));
        } else {
            meta.push(format!(
                r#"<strong class="wm-name">{}</strong>"#,
                esc(ascii)
            ));
        }
    }
    if let Some(ver) = version {
        meta.push(format!("<code>{}</code>", esc(ver)));
    }
    if let Some(tag) = tagline {
        meta.push(format!(r#"<span class="muted">{}</span>"#, words(tag)));
    }
    let meta_html = if meta.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="wm-meta">{}</div>"#, meta.join(""))
    };
    format!(r#"<header class="wordmark{centered}">{art_html}{meta_html}</header>"#)
}

/// Full-screen layout rendered as a semantic HTML grid.
pub(super) fn screen(screen: &Screen) -> String {
    let mut reader = Reader::headed();
    let mut lines = vec![r#"<div class="screen">"#.to_string()];
    lines.extend(place(screen));
    if let Some(about) = &screen.about {
        let drawn = draw_all(&mut reader, about.blocks(), 0);
        if !drawn.is_empty() {
            lines.push(format!("<div class=\"about\">\n{drawn}\n</div>"));
        }
    }
    lines.push(r#"<main class="regions">"#.to_string());
    if let Some(side) = &screen.side {
        lines.push(region(&mut reader, &side.region, "side", side.focused));
    }
    let main = &screen.main;
    lines.push(region(&mut reader, main, "main", screen.main_focused()));
    lines.push("</main>".to_string());
    if let Some(m) = &screen.meter {
        let drawn = meter(m);
        if !drawn.is_empty() {
            lines.push(drawn);
        }
    }
    let said = match &screen.noted {
        Some(said) => Some(noted(said)),
        None => screen.attention.as_ref().map(attention),
    };
    let act: Vec<String> = said
        .into_iter()
        .chain(std::iter::once(keys(&screen.legend, &screen.anywhere)))
        .filter(|drawn| !drawn.is_empty())
        .collect();
    if !act.is_empty() {
        lines.push(format!(
            "<footer class=\"act\">\n{}\n</footer>",
            act.join("\n")
        ));
    }
    if let Some(overlay) = &screen.overlay {
        let title_clean = overlay.title.trim();
        let (aria, heading) = if title_clean.is_empty() {
            (String::new(), String::new())
        } else {
            let escaped = esc(title_clean);
            (
                format!(r#" aria-label="{escaped}""#),
                format!("<h2>{escaped}</h2>"),
            )
        };
        lines.push(format!(
            r#"<dialog open{aria}>{heading}{}{}</dialog>"#,
            draw_all(&mut reader, overlay.doc.blocks(), 2),
            legend(&overlay.legend)
        ));
    }
    lines.push("</div>".to_string());
    lines.join("\n")
}

fn place(screen: &Screen) -> Option<String> {
    let within = format!(r#"<span class="within"> {} </span>"#, GLYPHS.within());
    let trail: Vec<String> = screen
        .trail
        .iter()
        .enumerate()
        .map(|(at, place)| match at {
            0 => format!("<b>{}</b>", esc(place)),
            _ => esc(place),
        })
        .collect();
    let trail = (!trail.is_empty()).then(|| {
        format!(
            r#"<nav class="trail" aria-label="where you are">{}</nav>"#,
            trail.join(&within)
        )
    });
    let sep = format!(r#"<span class="sep"> {} </span>"#, GLYPHS.sep());
    let counts: Vec<String> = match &screen.tally {
        Tally::Uncounted => Vec::new(),
        Tally::Counted(counts) if counts.is_empty() => vec![esc(NOTHING_NEEDS_YOU)],
        Tally::Counted(counts) => counts
            .iter()
            .map(|count| format!("{} {}", mark(count.status.mark), esc(&count.said())))
            .collect(),
    };
    let tally = (!counts.is_empty())
        .then(|| format!(r#"<span class="tally">{}</span>"#, counts.join(&sep)));
    let said: Vec<String> = trail.into_iter().chain(tally).collect();
    (!said.is_empty()).then(|| format!(r#"<header class="place">{}</header>"#, said.join(" ")))
}

fn region(reader: &mut Reader, region: &Region, part: &str, focused: bool) -> String {
    let sep = GLYPHS.spaced_sep();
    let non_empty_title: Vec<&str> = region
        .title
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let edge = region
        .edge
        .as_deref()
        .filter(|e| !e.trim().is_empty())
        .map(|edge| format!(r#"<span class="edge">{}</span>"#, esc(edge)));
    let (label, heading) = if non_empty_title.is_empty() {
        let heading = edge.map_or(String::new(), |edge| format!("<h3>{edge}</h3>"));
        (String::new(), heading)
    } else {
        let title = non_empty_title.join(&sep);
        let edge = edge.map_or(String::new(), |edge| format!(" {edge}"));
        (
            format!(r#" aria-label="{}""#, esc(&title)),
            format!("<h3>{}{edge}</h3>", esc(&title)),
        )
    };
    let current = if focused {
        r#" aria-current="true""#
    } else {
        ""
    };
    format!(
        r#"<section class="region {part}"{label}{current}>{heading}{}</section>"#,
        draw_all(reader, region.doc.blocks(), 2)
    )
}
