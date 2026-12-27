//! [`Meter`] and [`Bars`] as HTML: markup and the style rules they need.
//!
//! A meter is its words over a `role="meter"` bar. The words are real text; the
//! bar tells assistive technology the figure in one sentence, and its parts are
//! drawing only. The bars of a comparison are drawing only too, and the rows are a
//! description list a screen reader reads as `label, value`.
//!
//! Every part takes its color from `currentColor`, so one tone class colors it.
//! With forced colors the tones are gone: the parts of a meter keep apart by
//! outline and stripes, and the parts of a comparison take a pattern by their
//! [`PartMark`], as do the swatches.

use core::fmt::Write;

use surco_core::bars::{Bars, BarsLegendEntry, PartMark};
use surco_core::icon::IconKind;
use surco_core::meter::{Certainty, Meter, MeterBar, MeterLevel};
use surco_tokens::TONE_SOFT_PERCENT;

use crate::escape::{write_escaped_attr, write_escaped_html};
use crate::icon::write_icon_svg;
use crate::page::{tone_class, write_rich_text};

/// Cells of a bar in HTML, so the used parts together take one percent at least.
const CELLS: u16 = 100;

/// Steps to a cell: a width is written in hundredths of a percent, finer than a
/// pixel on a bar as wide as the page.
const STEPS: u16 = 100;

/// Patterns the style rules have for a page without colors; the next mark starts
/// over.
const PATTERNS: usize = 4;

pub(crate) fn write_meter(out: &mut String, meter: &Meter) {
    let description = meter.description.as_deref().filter(|text| !text.is_empty());
    // Whoever tabs to a link has to hear it.
    let has_a_link = meter.value.runs.iter().any(|run| run.link.is_some());
    let instead_of_the_words = description.filter(|_| meter.bar.is_none() && !has_a_link);
    out.push_str("<div class=\"s-meter\">\n<div class=\"s-meter-head\"");
    if instead_of_the_words.is_some() {
        out.push_str(" aria-hidden=\"true\"");
    }
    out.push('>');
    if !meter.label.is_empty() {
        out.push_str("<span class=\"s-meter-label\">");
        write_escaped_html(out, &meter.label);
        out.push_str("</span> ");
    }
    out.push_str("<span class=\"s-meter-value\">");
    write_sign(out, meter.level);
    write_rich_text(out, &meter.value);
    out.push_str("</span>");
    if let Some(note) = note(meter) {
        out.push_str(" <span class=\"s-meter-note\">");
        write_escaped_html(out, note);
        out.push_str("</span>");
    }
    out.push_str("</div>\n");
    if let Some(bar) = &meter.bar {
        write_bar(out, meter, bar, description);
    } else if let Some(description) = instead_of_the_words {
        out.push_str("<span class=\"s-visually-hidden\">");
        write_escaped_html(out, description);
        out.push_str("</span>\n");
    }
    out.push_str("</div>\n");
}

fn note(meter: &Meter) -> Option<&str> {
    meter.note.as_deref().filter(|note| !note.is_empty())
}

/// The shape of the level, so its color never says it alone.
fn write_sign(out: &mut String, level: MeterLevel) {
    let (name, icon) = match level {
        MeterLevel::Clear => return,
        MeterLevel::Near => ("Near the limit", IconKind::Warning),
        MeterLevel::Reached => ("Limit reached", IconKind::LimitReached),
    };
    let tone = tone_class(level.tone());
    let _ = write!(
        out,
        "<span class=\"s-meter-sign {tone}\" role=\"img\" aria-label=\"{name}\">"
    );
    write_icon_svg(out, icon, "");
    out.push_str("</span> ");
}

fn write_bar(out: &mut String, meter: &Meter, bar: &MeterBar, description: Option<&str>) {
    let tone = tone_class(meter.level.tone());
    let value = meter.value.plain_text();
    let spoken = match (description, note(meter)) {
        (Some(description), _) => description.to_string(),
        (None, Some(note)) => format!("{value}, {note}"),
        (None, None) => value,
    };
    let _ = write!(
        out,
        "<div class=\"s-meter-bar {tone}\" role=\"meter\" aria-valuemin=\"0\" aria-valuemax=\"{}\" aria-valuenow=\"{}\" aria-valuetext=\"",
        bar.limit,
        bar.used().min(bar.limit)
    );
    write_escaped_attr(out, &spoken);
    out.push_str("\" aria-label=\"");
    let label = if meter.label.is_empty() {
        "Meter"
    } else {
        meter.label.as_str()
    };
    write_escaped_attr(out, label);
    out.push_str("\"><div class=\"s-meter-parts\">");
    let mut start = 0;
    for (part, end) in bar.parts.iter().zip(bar.ends(CELLS, STEPS)) {
        if end > start {
            let certainty = match part.certainty {
                Certainty::Settled => "s-meter-settled",
                Certainty::InProgress => "s-meter-in-progress",
                Certainty::Reserved => "s-meter-reserved",
                Certainty::Expected => "s-meter-expected",
            };
            let _ = write!(
                out,
                "<span class=\"s-meter-part {certainty}\" style=\"width: {}%\"></span>",
                percent(end - start)
            );
        }
        start = end;
    }
    out.push_str("</div>");
    if let Some(limit) = bar.limit_at(CELLS, STEPS) {
        let _ = write!(
            out,
            "<span class=\"s-meter-limit\" style=\"left: {}%\"></span>",
            percent(limit)
        );
    }
    out.push_str("</div>\n");
}

fn percent(steps: u32) -> String {
    let whole = steps / u32::from(STEPS);
    let hundredths = steps % u32::from(STEPS);
    format!("{whole}.{hundredths:02}")
}

pub(crate) fn write_bars(out: &mut String, bars: &Bars) {
    if bars.rows.is_empty() {
        return;
    }
    let legend = bars.legend();
    out.push_str("<figure class=\"s-bars\">\n");
    if let Some(title) = bars.title.as_deref().filter(|title| !title.is_empty()) {
        out.push_str("<figcaption class=\"s-figure-head\"><span class=\"s-figure-title\">");
        write_escaped_html(out, title);
        out.push_str("</span></figcaption>\n");
    }
    out.push_str("<dl class=\"s-bars-rows\">\n");
    for row in &bars.rows {
        out.push_str("<div class=\"s-bars-row\"><dt>");
        write_escaped_html(out, &row.label);
        out.push_str("</dt> <dd class=\"s-bars-bar\" aria-hidden=\"true\">");
        let mut start = 0;
        for (part, end) in row.parts.iter().zip(bars.ends(row, CELLS, STEPS)) {
            if end > start {
                let name = part.label.as_deref().filter(|name| !name.is_empty());
                let tone = tone_class(part.tone);
                let pattern = name.map_or(0, |name| pattern_of(&legend, name));
                let _ = write!(
                    out,
                    "<span class=\"s-bars-part s-pattern-{pattern} {tone}\" style=\"width: {}%\"",
                    percent(end - start)
                );
                if let Some(name) = name {
                    out.push_str(" title=\"");
                    write_escaped_attr(out, name);
                    out.push('"');
                }
                out.push_str("></span>");
            }
            start = end;
        }
        out.push_str("</dd> <dd class=\"s-bars-value\">");
        write_escaped_html(out, &row.value);
        out.push_str("</dd></div>\n");
    }
    out.push_str("</dl>\n");
    if !legend.is_empty() {
        out.push_str("<ul class=\"s-progress-legend\">");
        for entry in &legend {
            let tone = tone_class(entry.tone);
            let pattern = pattern_of(&legend, entry.label);
            let _ = write!(
                out,
                "<li class=\"s-legend-item {tone}\"><span class=\"s-legend-swatch s-pattern-{pattern}\" aria-hidden=\"true\"></span>"
            );
            write_escaped_html(out, entry.label);
            out.push_str("</li>");
        }
        out.push_str("</ul>\n");
    }
    out.push_str("</figure>\n");
}

fn pattern_of(legend: &[BarsLegendEntry<'_>], name: &str) -> usize {
    legend
        .iter()
        .find(|entry| entry.label == name)
        .and_then(|entry| PartMark::ALL.iter().position(|mark| *mark == entry.mark))
        .unwrap_or(0)
        % PATTERNS
}

pub(crate) fn write_meter_css(css: &mut String) {
    let opacity = f32::from(TONE_SOFT_PERCENT) / 100.0;
    css.push_str(&METER_CSS.replace("$TONE_SOFT", &opacity.to_string()));
}

const METER_CSS: &str = r#"
.s-visually-hidden {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
}

.s-meter {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: var(--s-space-xs);
}

.s-meter-head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  column-gap: var(--s-space-sm);
  font-variant-numeric: tabular-nums;
}

.s-meter-label, .s-meter-note { color: var(--s-ink-muted); }
.s-meter-value { color: var(--s-ink-primary); }
.s-meter-note { margin-left: auto; }
.s-meter-sign { display: inline-block; }
.s-meter-sign .s-icon { display: block; width: 0.95em; height: 0.95em; transform: translateY(0.12em); }

.s-meter-bar { position: relative; height: 0.5rem; }

.s-meter-parts {
  display: flex;
  height: 100%;
  overflow: hidden;
  border-radius: var(--s-radius-sm);
  background: var(--s-border-subtle);
}

.s-meter-part, .s-bars-part { flex: none; }
.s-meter-part + .s-meter-part, .s-bars-part + .s-bars-part { padding-left: 2px; }
.s-meter-part::before, .s-bars-part::before { content: ""; display: block; height: 100%; }
.s-meter-settled::before, .s-bars-part::before { background: currentColor; }
.s-meter-in-progress::before { background: currentColor; opacity: $TONE_SOFT; }
.s-meter-reserved::before { border: 1px solid currentColor; }
.s-meter-expected::before { border: 1px dashed currentColor; }

.s-meter-limit {
  position: absolute;
  top: -3px;
  bottom: -3px;
  width: 2px;
  margin-left: -1px;
  background: var(--s-ink-primary);
  box-shadow: 0 0 0 2px var(--s-surface-canvas);
}

.s-bars {
  margin: 0;
  display: flex;
  flex-direction: column;
  gap: var(--s-space-sm);
}

.s-bars-rows {
  display: grid;
  grid-template-columns: fit-content(40%) minmax(4rem, 1fr) fit-content(40%);
  align-items: center;
  gap: var(--s-space-xs) var(--s-space-md);
  margin: 0;
}

.s-bars-row { display: contents; }
.s-bars-row dt { color: var(--s-ink-body); overflow-wrap: anywhere; }
.s-bars-row dd { margin: 0; }
.s-bars-bar { display: flex; height: 0.5rem; border-radius: var(--s-radius-sm); overflow: hidden; }
.s-bars-value { color: var(--s-ink-primary); font-variant-numeric: tabular-nums; text-align: right; overflow-wrap: anywhere; }

@media (max-width: 30rem) {
  .s-bars-rows { display: flex; flex-direction: column; align-items: stretch; gap: var(--s-space-sm); }
  .s-bars-row { display: grid; grid-template-columns: minmax(0, 1fr) fit-content(60%); gap: var(--s-space-xs) var(--s-space-md); }
  .s-bars-row .s-bars-bar { grid-row: 2; grid-column: 1 / -1; }
}

@media (forced-colors: active) {
  .s-meter-parts { outline: 1px solid CanvasText; }
  .s-meter-part::before, .s-bars-part::before, .s-meter-limit, .s-legend-swatch { forced-color-adjust: none; }
  .s-meter-settled::before, .s-pattern-0.s-bars-part::before, .s-pattern-0.s-legend-swatch { background: CanvasText; }
  .s-meter-in-progress::before, .s-pattern-1.s-bars-part::before, .s-pattern-1.s-legend-swatch {
    background: repeating-linear-gradient(135deg, CanvasText 0 2px, Canvas 2px 4px);
    opacity: 1;
  }
  .s-meter-reserved::before, .s-pattern-2.s-bars-part::before, .s-pattern-2.s-legend-swatch {
    border: 1px solid CanvasText;
    background: Canvas;
  }
  .s-meter-expected::before { border: 1px dashed CanvasText; }
  .s-pattern-3.s-bars-part::before, .s-pattern-3.s-legend-swatch {
    background: repeating-linear-gradient(90deg, CanvasText 0 1px, Canvas 1px 4px);
  }
  .s-meter-limit { background: CanvasText; box-shadow: 0 0 0 2px Canvas; }
}
"#;
