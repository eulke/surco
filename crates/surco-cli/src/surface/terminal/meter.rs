//! Resource usage meter with sparkline and timing figures.

use surco_core::bars::sparkline;
use surco_core::components::Meter;
use surco_core::width::cell_width;
use surco_core::{Glyphs, Line, Look, Tone};

pub(super) fn said(meter: &Meter, glyphs: Glyphs) -> Line {
    row(meter, glyphs, true, meter.times.len())
}

pub(super) fn meter_line(meter: &Meter, look: &Look) -> Line {
    let whole = said(meter, look.glyphs);
    match cell_width(&whole.text()) <= look.width.cells() {
        true => whole,
        false => meter_figures(meter, look),
    }
}

pub(super) fn meter_figures(meter: &Meter, look: &Look) -> Line {
    let glyphs = look.glyphs;
    let cells = look.width.cells();
    let fits = |line: &Line| cell_width(&line.text()) <= cells;
    (0..=meter.times.len())
        .rev()
        .map(|times| row(meter, glyphs, false, times))
        .find(fits)
        .unwrap_or_else(|| row(meter, glyphs, false, 0).cut(cells, glyphs))
}

fn row(meter: &Meter, glyphs: Glyphs, bars: bool, times: usize) -> Line {
    let mut out = Line::new().plain(meter.count.as_str());
    if bars && !meter.bars.is_empty() {
        out = out.plain(" ").push(Tone::Running, bars_str(meter, glyphs));
    }
    let sep = glyphs.spaced_sep();
    for time in meter.times.iter().take(times) {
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

fn bars_str(meter: &Meter, glyphs: Glyphs) -> String {
    match meter.bars.iter().any(|bar| *bar > 0.0) {
        true => sparkline(&meter.bars, meter.bars.len(), glyphs),
        false => glyphs.ramp()[0].to_string().repeat(meter.bars.len()),
    }
}
