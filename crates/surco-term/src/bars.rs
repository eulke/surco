//! [`Bars`] in cells: a column of labels, a column of bars at one scale, and the
//! figures against the right edge of the last one.
//!
//! The labels and the figures never go. A terminal too narrow for them and a bar
//! worth reading keeps the words, and one too narrow for two columns writes
//! `label: value`. The legend goes with the bars, and a name in it longer than
//! the row is cut.

use surco_core::bars::{Bars, BarsLegendEntry, BarsRow, PartMark};
use surco_core::text::{RichText, WrapMode};
use surco_tokens::{Tone, TypeRole};

use crate::color::CellStyle;
use crate::glyph::{GlyphSet, display_width};
use crate::grid::{CellGrid, Rect};
use crate::meter::{GAP, NARROWEST_BAR, WIDEST_BAR};
use crate::render::{render_paragraph_grid, stack_grids};
use crate::text::paint_text_node;

/// Columns between two names of the legend: wider than the gap inside a name, so
/// each mark stays with its own.
const LEGEND_GAP: usize = 3;

const fn mark_character(mark: PartMark, glyphs: GlyphSet) -> char {
    match glyphs {
        GlyphSet::Unicode => mark.unicode,
        GlyphSet::Ascii => mark.ascii,
    }
}

pub(crate) fn render_bars_grid(bars: &Bars, width: u16, glyphs: GlyphSet) -> CellGrid {
    if bars.rows.is_empty() {
        return CellGrid::new(width, 0);
    }
    let mut grids = Vec::with_capacity(bars.rows.len() + 2);
    if let Some(title) = bars.title.as_deref().filter(|title| !title.is_empty()) {
        let title = RichText::plain(title);
        grids.push(render_paragraph_grid(
            &title,
            TypeRole::Label,
            WrapMode::Wrap,
            width,
            glyphs,
        ));
    }

    let label_width = widest(bars.rows.iter().map(|row| row.label.as_str()));
    let value_width = widest(bars.rows.iter().map(|row| row.value.as_str()));
    let gap = usize::from(GAP);
    let words = label_width + gap + value_width;
    if words > usize::from(width) {
        for row in &bars.rows {
            let line = RichText::new()
                .push_tone(Tone::Muted, format!("{}: ", row.label))
                .push_plain(row.value.clone());
            grids.push(render_paragraph_grid(
                &line,
                TypeRole::Body,
                WrapMode::Wrap,
                width,
                glyphs,
            ));
        }
        return stack_grids(width, &grids, 0);
    }

    let room = usize::from(width).saturating_sub(words + gap);
    let has_parts = bars.rows.iter().any(|row| !row.parts.is_empty());
    let bar_width = if has_parts && room >= usize::from(NARROWEST_BAR) {
        room.min(usize::from(WIDEST_BAR))
    } else {
        0
    };
    let columns = Columns {
        label: label_width as u16,
        bar: bar_width as u16,
        value: value_width as u16,
    };
    for row in &bars.rows {
        grids.push(render_row(bars, row, columns, width, glyphs));
    }
    if bar_width > 0 {
        grids.extend(render_legend(&bars.legend(), width, glyphs));
    }
    stack_grids(width, &grids, 0)
}

#[derive(Debug, Clone, Copy)]
struct Columns {
    label: u16,
    bar: u16,
    value: u16,
}

fn render_row(
    bars: &Bars,
    row: &BarsRow,
    columns: Columns,
    width: u16,
    glyphs: GlyphSet,
) -> CellGrid {
    let mut grid = CellGrid::new(width, 1);
    let plain = CellStyle::plain();
    grid.write_str(0, 0, columns.label, &row.label, plain, None);
    let mut x = columns.label + GAP;
    if columns.bar > 0 {
        for (at, (mark, tone)) in (x..).zip(bars.cells(row, columns.bar)) {
            let mut buffer = [0; 4];
            let character = mark_character(mark, glyphs).encode_utf8(&mut buffer);
            grid.put_grapheme(at, 0, character, plain.tone(tone), None);
        }
        x += columns.bar + GAP;
    }
    let indent = columns
        .value
        .saturating_sub(display_width(&row.value) as u16);
    let strong = plain.tone(Tone::Strong);
    grid.write_str(x + indent, 0, columns.value, &row.value, strong, None);
    grid
}

/// The legend in as few rows as it fits, never splitting a mark from its name.
fn render_legend(legend: &[BarsLegendEntry<'_>], width: u16, glyphs: GlyphSet) -> Option<CellGrid> {
    let mut lines: Vec<RichText> = Vec::new();
    let mut taken = 0;
    for entry in legend {
        let needed = display_width(entry.label) + 2;
        let line = match lines.last_mut() {
            Some(line) if taken + LEGEND_GAP + needed <= usize::from(width) => {
                taken += LEGEND_GAP + needed;
                *line = std::mem::take(line).push_plain(" ".repeat(LEGEND_GAP));
                line
            }
            Some(_) | None => {
                taken = needed;
                lines.push(RichText::new());
                lines.last_mut()?
            }
        };
        *line = std::mem::take(line)
            .push_tone(entry.tone, mark_character(entry.mark, glyphs))
            .push_tone(Tone::Muted, format!(" {}", entry.label));
    }
    let height = u16::try_from(lines.len()).ok().filter(|rows| *rows > 0)?;
    let mut grid = CellGrid::new(width, height);
    for (y, line) in (0u16..).zip(&lines) {
        paint_text_node(
            &mut grid,
            Rect::new(0, y, width, 1),
            line,
            WrapMode::Truncate,
            CellStyle::plain(),
            glyphs,
        );
    }
    Some(grid)
}

fn widest<'a>(texts: impl Iterator<Item = &'a str>) -> usize {
    texts.map(display_width).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::bars::BarsPart;

    fn drawn(bars: &Bars, width: u16) -> String {
        render_bars_grid(bars, width, GlyphSet::Ascii).to_plain_string()
    }

    fn by_step() -> Bars {
        let step =
            |name: &str, time: &str, seconds| BarsRow::new(name, time).part(BarsPart::new(seconds));
        Bars::new(742)
            .title("By step")
            .row(step("compile", "12m 22s", 742))
            .row(step("tests", "4m 41s", 281))
            .row(step("format", "2s", 2))
    }

    #[test]
    fn figures_line_up_after_bars_at_one_scale() {
        assert_eq!(
            drawn(&by_step(), 34),
            "By step\n\
             compile  ################  12m 22s\n\
             tests    ######             4m 41s\n\
             format   #                      2s"
        );
    }

    #[test]
    fn a_narrow_row_keeps_its_words_and_drops_the_bar() {
        assert_eq!(
            drawn(&by_step(), 27),
            "By step\ncompile  12m 22s\ntests     4m 41s\nformat        2s"
        );
        assert_eq!(
            drawn(&by_step(), 12),
            "By step\ncompile: 12m\n22s\ntests: 4m\n41s\nformat: 2s"
        );
    }

    #[test]
    fn the_legend_names_the_mark_of_each_part() {
        let part = |amount, name: &str| BarsPart::new(amount).label(name);
        let bars = Bars::new(10)
            .row(
                BarsRow::new("a", "10")
                    .part(part(6, "read"))
                    .part(part(4, "written")),
            )
            .row(BarsRow::new("b", "5").part(part(5, "written")));
        assert_eq!(
            drawn(&bars, 17),
            "a  ######====  10\n\
             b  =====        5\n\
             # read\n\
             = written"
        );
    }

    #[test]
    fn nothing_to_compare_draws_nothing() {
        assert_eq!(
            render_bars_grid(&Bars::new(10).title("Empty"), 40, GlyphSet::Ascii).height(),
            0
        );
    }
}
