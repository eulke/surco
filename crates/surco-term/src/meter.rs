//! [`Meter`] in cells: the words in one row with the bar beside them, and the bar
//! on its own for a host that lays out its own rows.
//!
//! The bar is as fine as the terminal allows. With 24-bit color two stretches
//! can share a cell, one as its ink and one as its ground, so a part ends at an
//! eighth of a cell. With fewer colors, or none, a part takes whole cells and has
//! a block character of its own: in 256 colors the two shades of a tone can round
//! to one. In ASCII the bar stands between brackets. Every one of them says the
//! same, because the lengths come from [`MeterBar`] and the figure is in the
//! words.
//!
//! A reserved or expected part is an outline, which cannot share a cell: beside
//! one, a part ends at a whole cell in every terminal.

use surco_core::meter::{Certainty, Meter, MeterBar, MeterCell, MeterLevel};
use surco_core::text::{RichText, WrapMode};
use surco_tokens::{Tone, TypeRole};

use crate::color::{CellBg, CellStyle, ColorDepth};
use crate::glyph::{GlyphSet, display_width};
use crate::grid::CellGrid;
use crate::render::render_paragraph_grid;
use crate::text::paint_rich_line;

/// Fewest columns a bar is drawn in beside words: under this the parts of a bar
/// are too few cells to tell apart, and the words take the row.
pub(crate) const NARROWEST_BAR: u16 = 10;

/// Most columns a bar is drawn in beside words: past this it grows no clearer,
/// and it takes the note away from the value.
pub(crate) const WIDEST_BAR: u16 = 40;

pub(crate) const GAP: u16 = 2;

/// Steps of the finest bar: a terminal has a block for each eighth of a cell.
const EIGHTHS: u16 = 8;

const EIGHTH_BLOCKS: [&str; 9] = [" ", "▏", "▎", "▍", "▌", "▋", "▊", "▉", "█"];

/// Sign that goes before the value of a meter near its limit or at it, so its
/// color never says that alone. Drawn in [`MeterLevel::tone`].
#[must_use]
pub const fn meter_sign(level: MeterLevel) -> Option<&'static str> {
    match level {
        MeterLevel::Clear => None,
        MeterLevel::Near | MeterLevel::Reached => Some("!"),
    }
}

/// Draws the bar of a meter in one row of exactly `width` columns, brackets
/// included in ASCII, for a host that lays out its own rows.
///
/// The row is blank when `width` holds fewer than two cells of bar.
#[must_use]
pub fn render_meter_bar(
    bar: &MeterBar,
    level: MeterLevel,
    width: u16,
    color_depth: ColorDepth,
    glyphs: GlyphSet,
) -> CellGrid {
    let mut grid = CellGrid::new(width, 1);
    match (glyphs, color_depth) {
        (GlyphSet::Ascii, _) => {
            let inner = width.saturating_sub(2);
            if inner < 2 {
                return grid;
            }
            let bracket = CellStyle::plain().tone(Tone::Muted);
            grid.put_grapheme(0, 0, "[", bracket, None);
            draw_whole_cells(&mut grid, 1, bar, level, inner, MeterCell::ascii);
            grid.put_grapheme(width - 1, 0, "]", bracket, None);
        }
        (GlyphSet::Unicode, ColorDepth::Plain | ColorDepth::Ansi16 | ColorDepth::Ansi256) => {
            if width >= 2 {
                draw_whole_cells(&mut grid, 0, bar, level, width, MeterCell::unicode);
            }
        }
        (GlyphSet::Unicode, ColorDepth::Truecolor) => {
            if width >= 2 {
                draw_eighths(&mut grid, bar, level, width);
            }
        }
    }
    grid
}

fn draw_whole_cells(
    grid: &mut CellGrid,
    left: u16,
    bar: &MeterBar,
    level: MeterLevel,
    count: u16,
    character: fn(MeterCell) -> char,
) {
    for (cell, x) in bar.cells(count).into_iter().zip(left..) {
        let style = match cell {
            MeterCell::Part(_) => CellStyle::plain().tone(level.tone()),
            MeterCell::Unused => CellStyle::plain().tone(Tone::Muted).dim(),
            MeterCell::Limit => CellStyle::plain().tone(Tone::Strong),
        };
        put_char(grid, x, character(cell), style);
    }
}

fn put_char(grid: &mut CellGrid, x: u16, character: char, style: CellStyle) {
    let mut buffer = [0; 4];
    grid.put_grapheme(x, 0, character.encode_utf8(&mut buffer), style, None);
}

/// A stretch of solid color, which can end inside a cell; an outline cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fill {
    Settled,
    InProgress,
    Track,
}

impl Fill {
    const fn ink(self, tone: Tone) -> CellStyle {
        match self {
            Self::Settled => CellStyle::plain().tone(tone),
            Self::InProgress => CellStyle::plain().tone(tone).soft(),
            Self::Track => CellStyle::plain(),
        }
    }

    const fn ground(self, tone: Tone) -> CellBg {
        match self {
            Self::Settled => CellBg::ToneFg(tone),
            Self::InProgress => CellBg::ToneSoft(tone),
            Self::Track => CellBg::Track,
        }
    }
}

fn draw_eighths(grid: &mut CellGrid, bar: &MeterBar, level: MeterLevel, width: u16) {
    let tone = level.tone();
    let fills = fills_by_eighth(bar, width);
    for (cell, x) in bar.cells(width).into_iter().zip(0u16..) {
        match cell {
            // Reversed, the mark is a gap in the bar the color of the terminal, which
            // the tone is readable on by design.
            MeterCell::Limit => {
                let style = CellStyle::plain().tone(tone).reverse();
                put_char(grid, x, cell.unicode(), style);
            }
            MeterCell::Part(Certainty::Reserved | Certainty::Expected) => {
                let style = CellStyle::plain().tone(tone).bg(CellBg::Track);
                put_char(grid, x, cell.unicode(), style);
            }
            MeterCell::Part(Certainty::Settled | Certainty::InProgress) | MeterCell::Unused => {
                let shared = two_fills(&fills, x);
                let style = shared.ink.ink(tone).bg(shared.ground.ground(tone));
                let block = EIGHTH_BLOCKS.get(shared.eighths).copied().unwrap_or(" ");
                grid.put_grapheme(x, 0, block, style, None);
            }
        }
    }
}

/// Where each fill ends, in eighths of a cell. An outline is in the list as
/// [`Fill::Track`]: [`MeterBar::cells`] says which cells are its own.
fn fills_by_eighth(bar: &MeterBar, width: u16) -> Vec<(Fill, u32)> {
    struct Stretch {
        fill: Option<Fill>,
        whole: u32,
        fine: u32,
    }
    let stretches: Vec<Stretch> = bar
        .parts
        .iter()
        .zip(bar.ends(width, 1))
        .zip(bar.ends(width, EIGHTHS))
        .filter(|((part, _), _)| part.amount > 0)
        .map(|((part, cell), fine)| Stretch {
            fill: match part.certainty {
                Certainty::Settled => Some(Fill::Settled),
                Certainty::InProgress => Some(Fill::InProgress),
                Certainty::Reserved | Certainty::Expected => None,
            },
            whole: cell * u32::from(EIGHTHS),
            fine,
        })
        .collect();
    let ends_at_a_cell = |index: usize| {
        let around = index.saturating_sub(1)..=index + 1;
        around
            .filter_map(|near| stretches.get(near))
            .any(|stretch| stretch.fill.is_none())
    };

    let full = u32::from(width) * u32::from(EIGHTHS);
    let mut fills = Vec::with_capacity(stretches.len() + 1);
    let mut start = 0;
    for (index, stretch) in stretches.iter().enumerate() {
        let next_whole = (index..stretches.len())
            .find(|later| ends_at_a_cell(*later))
            .and_then(|later| stretches.get(later))
            .map_or(full, |later| later.whole);
        let end = if ends_at_a_cell(index) {
            next_whole
        } else {
            stretch.fine.max(start).min(next_whole)
        };
        fills.push((stretch.fill.unwrap_or(Fill::Track), end));
        start = end;
    }
    fills.push((Fill::Track, full));
    fills
}

/// What one cell shows: `ink` in its first `eighths`, and `ground` in the rest.
struct SharedCell {
    ink: Fill,
    eighths: usize,
    ground: Fill,
}

/// A cell has one ink and one ground, so when three fills meet in it the
/// thinnest gives its room to the one beside it. The track at the end never does:
/// it is what says that the bar is not full.
fn two_fills(fills: &[(Fill, u32)], x: u16) -> SharedCell {
    let cell = u32::from(EIGHTHS);
    let left = u32::from(x) * cell;
    let mut shown: Vec<(Fill, u32)> = Vec::with_capacity(fills.len());
    let mut start = left;
    for (fill, end) in fills {
        let end = (*end).clamp(start, left + cell);
        let eighths = end - start;
        start = end;
        if eighths == 0 {
            continue;
        }
        match shown.last_mut() {
            Some((last, room)) if last == fill => *room += eighths,
            Some(_) | None => shown.push((*fill, eighths)),
        }
    }
    while shown.len() > 2 {
        let ends_in_track = matches!(shown.last(), Some((Fill::Track, _)));
        let thinnest = shown
            .iter()
            .take(shown.len() - usize::from(ends_in_track))
            .enumerate()
            .min_by_key(|(_, (_, eighths))| *eighths)
            .map_or(0, |(index, _)| index);
        let (_, room) = shown.remove(thinnest);
        if let Some((_, eighths)) = shown.get_mut(thinnest.saturating_sub(1)) {
            *eighths += room;
        }
    }
    let (ink, eighths) = shown.first().copied().unwrap_or((Fill::Track, 0));
    let (ground, _) = shown.last().copied().unwrap_or((Fill::Track, 0));
    let eighths = match ink {
        Fill::Settled | Fill::InProgress => eighths as usize,
        Fill::Track => 0,
    };
    SharedCell {
        ink,
        eighths,
        ground,
    }
}

/// Lays out the words of a meter and its bar in one row of `width` columns.
///
/// Without room for all of it the note goes first and the bar next. Words that
/// do not fit in one row wrap: the value is never cut.
pub(crate) fn render_meter_grid(
    meter: &Meter,
    width: u16,
    color_depth: ColorDepth,
    glyphs: GlyphSet,
) -> CellGrid {
    let words = meter_words(meter);
    let plain = words.plain_text();
    let words_width = display_width(&plain);
    if words_width > usize::from(width) || plain.contains('\n') {
        return render_paragraph_grid(&words, TypeRole::Body, WrapMode::Wrap, width, glyphs);
    }

    let mut grid = CellGrid::new(width, 1);
    let mut x = paint_rich_line(
        &mut grid,
        0,
        0,
        width,
        &words,
        CellStyle::plain(),
        false,
        glyphs,
    );
    let note = meter.note.as_deref().filter(|note| !note.is_empty());
    let note_room = note.map_or(0, |note| display_width(note) + usize::from(GAP));

    if let Some(bar) = &meter.bar {
        let room = usize::from(width.saturating_sub(x.saturating_add(GAP)));
        let beside_the_note = room.saturating_sub(note_room);
        let bar_room = if beside_the_note >= usize::from(NARROWEST_BAR) {
            beside_the_note
        } else {
            room
        };
        if bar_room < usize::from(NARROWEST_BAR) {
            return grid;
        }
        let bar_width = bar_room.min(usize::from(WIDEST_BAR)) as u16;
        let drawn = render_meter_bar(bar, meter.level, bar_width, color_depth, glyphs);
        grid.composite_overlay((x + GAP, 0), &drawn, false);
        x += GAP + bar_width;
    }
    if let Some(note) = note
        && usize::from(x) + note_room <= usize::from(width)
    {
        let style = CellStyle::plain().tone(Tone::Muted);
        grid.write_str(x + GAP, 0, width - x - GAP, note, style, None);
    }
    grid
}

fn meter_words(meter: &Meter) -> RichText {
    let mut words = RichText::new();
    if !meter.label.is_empty() {
        words = words
            .push_tone(Tone::Muted, meter.label.clone())
            .push_plain("  ");
    }
    if let Some(sign) = meter_sign(meter.level) {
        words = words.push_tone(meter.level.tone(), sign).push_plain(" ");
    }
    for run in &meter.value.runs {
        let mut run = run.clone();
        if run.tone == Tone::Default {
            run.tone = Tone::Strong;
        }
        words = words.push_run(run);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::{TermColor, quantize, resolve_cell_style};
    use surco_tokens::Theme;

    fn running() -> MeterBar {
        MeterBar::new(2_500)
            .part(Certainty::Settled, 1_675)
            .part(Certainty::InProgress, 556)
    }

    fn drawn(bar: &MeterBar, width: u16, depth: ColorDepth, glyphs: GlyphSet) -> String {
        render_meter_bar(bar, MeterLevel::Near, width, depth, glyphs).to_plain_string()
    }

    #[test]
    fn each_terminal_draws_the_bar_as_finely_as_it_can() {
        let bar = running();
        assert_eq!(
            drawn(&bar, 16, ColorDepth::Plain, GlyphSet::Ascii),
            "[#########===..]"
        );
        assert_eq!(
            drawn(&bar, 11, ColorDepth::Plain, GlyphSet::Ascii),
            "[######==.]"
        );
        for depth in [ColorDepth::Plain, ColorDepth::Ansi16, ColorDepth::Ansi256] {
            assert_eq!(
                drawn(&bar, 16, depth, GlyphSet::Unicode),
                "███████████▓▓▓░░"
            );
        }
        assert_eq!(bar.ends(16, 8), [86, 114]);
        assert_eq!(
            drawn(&bar, 16, ColorDepth::Truecolor, GlyphSet::Unicode),
            "██████████▊███▎"
        );
    }

    #[test]
    fn a_shared_cell_has_the_ink_of_one_part_and_the_ground_of_the_next() {
        let theme = Theme::dark();
        let grid = render_meter_bar(
            &running(),
            MeterLevel::Near,
            16,
            ColorDepth::Truecolor,
            GlyphSet::Unicode,
        );
        let colors = |x| {
            let cell = grid.get(x, 0).expect("a cell of the bar");
            let style = resolve_cell_style(cell.style, &theme, ColorDepth::Truecolor);
            (style.fg, style.bg)
        };
        let color = |rgb| quantize(rgb, ColorDepth::Truecolor);
        let settled = color(theme.tone_fg(Tone::Warning));
        let in_progress = color(theme.tone_soft(Tone::Warning));
        let track = color(theme.track());
        assert_eq!(colors(0), (settled, settled));
        assert_eq!(colors(10), (settled, in_progress));
        assert_eq!(colors(12), (in_progress, in_progress));
        assert_eq!(colors(14), (in_progress, track));
        assert_eq!(colors(15), (TermColor::Default, track));
    }

    #[test]
    fn outlines_take_whole_cells_in_every_terminal() {
        let bar = MeterBar::new(1_000)
            .part(Certainty::Settled, 333)
            .part(Certainty::Reserved, 222)
            .part(Certainty::Expected, 222);
        assert_eq!(
            drawn(&bar, 12, ColorDepth::Plain, GlyphSet::Ascii),
            "[###---~~..]"
        );
        assert_eq!(
            drawn(&bar, 10, ColorDepth::Ansi16, GlyphSet::Unicode),
            "███═══╌╌░░"
        );
        assert_eq!(
            drawn(&bar, 10, ColorDepth::Truecolor, GlyphSet::Unicode),
            "███═══╌╌"
        );
    }

    #[test]
    fn a_used_part_keeps_its_cell_on_either_side_of_an_outline() {
        let before = MeterBar::new(1_000)
            .part(Certainty::Settled, 1)
            .part(Certainty::Reserved, 55);
        let after = MeterBar::new(1_000)
            .part(Certainty::Reserved, 55)
            .part(Certainty::Settled, 1);
        for (bar, expected) in [(before, "█"), (after, "═█")] {
            assert_eq!(
                drawn(&bar, 10, ColorDepth::Truecolor, GlyphSet::Unicode),
                expected
            );
        }
    }

    #[test]
    fn past_the_limit_the_bar_is_full_and_marked() {
        let bar = MeterBar::new(300).part(Certainty::Settled, 315);
        for (depth, glyphs, expected) in [
            (ColorDepth::Plain, GlyphSet::Ascii, "[########|]"),
            (ColorDepth::Ansi16, GlyphSet::Unicode, "██████████┃"),
            (ColorDepth::Truecolor, GlyphSet::Unicode, "██████████┃"),
        ] {
            assert_eq!(drawn(&bar, 11, depth, glyphs), expected);
        }
    }

    #[test]
    fn a_bar_below_its_limit_never_looks_full() {
        for settled in 900..1_000 {
            for in_progress in 0..1_000 - settled {
                let bar = MeterBar::new(1_000)
                    .part(Certainty::Settled, settled)
                    .part(Certainty::InProgress, in_progress);
                let grid = render_meter_bar(
                    &bar,
                    MeterLevel::Near,
                    10,
                    ColorDepth::Truecolor,
                    GlyphSet::Unicode,
                );
                let last = grid.get(9, 0).expect("the last cell").style.bg;
                assert_eq!(last, Some(CellBg::Track), "{settled} and {in_progress}");
            }
        }
    }

    #[test]
    fn the_widest_row_holds_a_bar() {
        for depth in [ColorDepth::Plain, ColorDepth::Truecolor] {
            for glyphs in [GlyphSet::Ascii, GlyphSet::Unicode] {
                let grid = render_meter_bar(&running(), MeterLevel::Near, u16::MAX, depth, glyphs);
                assert_eq!((grid.width(), grid.height()), (u16::MAX, 1));
            }
        }
    }

    #[test]
    fn a_width_too_small_for_a_bar_stays_blank() {
        for width in 0..4 {
            let bar = drawn(&running(), width, ColorDepth::Plain, GlyphSet::Ascii);
            assert_eq!(bar.trim_end(), "");
        }
        for depth in [ColorDepth::Ansi16, ColorDepth::Truecolor] {
            assert_eq!(
                drawn(&running(), 1, depth, GlyphSet::Unicode).trim_end(),
                ""
            );
        }
    }

    fn row(meter: &Meter, width: u16) -> String {
        render_meter_grid(meter, width, ColorDepth::Plain, GlyphSet::Ascii).to_plain_string()
    }

    #[test]
    fn a_narrow_row_drops_the_note_then_the_bar_and_never_the_value() {
        let meter = Meter::new("Disk", "44.6 of 50 GB")
            .note("5.4 GB left")
            .level(MeterLevel::Near)
            .bar(running());
        assert_eq!(
            row(&meter, 46),
            "Disk  ! 44.6 of 50 GB  [#####==.]  5.4 GB left"
        );
        assert_eq!(
            row(&meter, 45),
            "Disk  ! 44.6 of 50 GB  [#############=====..]"
        );
        assert_eq!(row(&meter, 33), "Disk  ! 44.6 of 50 GB  [#####==.]");
        assert_eq!(row(&meter, 32), "Disk  ! 44.6 of 50 GB");
        assert_eq!(row(&meter, 12), "Disk  ! 44.6\nof 50 GB");
        for width in 1..=60 {
            let words: String = row(&meter, width).split_whitespace().collect();
            assert!(words.contains("44.6of50GB"), "width {width}: {words}");
        }
    }

    #[test]
    fn a_meter_without_a_bar_is_its_words() {
        let meter = Meter::new("Artifacts", "18 files").note("212 MB");
        assert_eq!(row(&meter, 40), "Artifacts  18 files  212 MB");
        assert_eq!(row(&Meter::new("", "18 files"), 40), "18 files");
    }
}
