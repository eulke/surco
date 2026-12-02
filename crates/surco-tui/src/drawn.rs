//! Renders a [`surco_core::Screen`] into a Ratatui [`Frame`].
//!
//! Coordinates come from [`crate::layout`], line layout comes from
//! [`surco_cli::Terminal`], and cells are written through [`crate::cells`].
//! When `look.glyphs` is [`Glyphs::Ascii`], the screen (and fallback
//! `room_needed` document) are normalized via [`InAscii::in_ascii`] prior to
//! measuring or rendering.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use surco_cli::{Paned, Terminal};
use surco_core::components::{Legend, Prose, Region, Screen, ScreenLaid};
use surco_core::width::cell_width;
use surco_core::{Doc, Glyphs, InAscii, Line, Look, Theme, Width};

use crate::cells;
use crate::layout::{self, Areas, Beside, Boxed, Holds, LEAST_COLUMNS, LEAST_ROWS};

/// Default document shown when the terminal is smaller than
/// [`LEAST_COLUMNS`] by [`LEAST_ROWS`].
#[must_use]
pub fn default_room_needed(least: (usize, usize), has: (usize, usize)) -> Doc {
    Doc::new().with(Prose::new(format!(
        "this screen needs a terminal of {} by {} at least, and this one is {} by {}: resize it, or press q to leave",
        least.0, least.1, has.0, has.1
    )))
}

/// Renders `screen` into `frame` using `look` and [`default_room_needed`].
pub fn drawn(frame: &mut Frame, screen: &Screen, look: &Look) -> ScreenLaid {
    drawn_with(frame, screen, look, None, &default_room_needed)
}

/// Renders `screen` into `frame` using `look` and a custom `room_doc` builder
/// when the terminal is smaller than the minimum size.
pub fn drawn_with_room_needed(
    frame: &mut Frame,
    screen: &Screen,
    look: &Look,
    room_doc: &dyn Fn((usize, usize), (usize, usize)) -> Doc,
) -> ScreenLaid {
    drawn_with(frame, screen, look, None, room_doc)
}

/// Renders `screen` into `frame` using `look`, optional explicit `theme`, and
/// a custom `room_doc` builder for undersized terminals.
pub fn drawn_with(
    frame: &mut Frame,
    screen: &Screen,
    look: &Look,
    theme: Option<&Theme>,
    room_doc: &dyn Fn((usize, usize), (usize, usize)) -> Doc,
) -> ScreenLaid {
    drawn_with_cursor(frame, screen, look, theme, room_doc).0
}

pub(crate) fn drawn_with_cursor(
    frame: &mut Frame,
    screen: &Screen,
    look: &Look,
    theme: Option<&Theme>,
    room_doc: &dyn Fn((usize, usize), (usize, usize)) -> Doc,
) -> (ScreenLaid, Option<Position>) {
    match look.glyphs {
        Glyphs::Ascii => laid_out(frame, &screen.in_ascii(), look, theme, room_doc),
        Glyphs::Unicode => laid_out(frame, screen, look, theme, room_doc),
    }
}

fn laid_out(
    frame: &mut Frame,
    screen: &Screen,
    look: &Look,
    theme: Option<&Theme>,
    room_doc: &dyn Fn((usize, usize), (usize, usize)) -> Doc,
) -> (ScreenLaid, Option<Position>) {
    let Some(mut areas) = layout::areas(frame.area(), holds(screen, look, frame.area())) else {
        room_needed(frame, look, theme, room_doc);
        return (ScreenLaid::default(), None);
    };
    let on_main = terminal(look, theme, areas.main.width);
    let title_given_way = title_given_way(screen, &on_main, &mut areas);
    around(frame, screen, look, theme, &areas);
    let main_rows = usize::from(areas.main.height);
    let instead = screen
        .side
        .as_ref()
        .filter(|_| areas.side.is_none())
        .map_or(&[][..], |side| side.instead.as_slice());
    let main = match title_given_way {
        Some(_) if instead.is_empty() => {
            on_main.pane_in_place_of_its_title(&screen.main, main_rows, areas.short_of_rows)
        }
        Some(_) => {
            let mut untitled = screen.main.clone();
            untitled.title.clear();
            on_main.pane_holding(&untitled, instead, main_rows, areas.short_of_rows)
        }
        None => on_main.pane_holding(&screen.main, instead, main_rows, areas.short_of_rows),
    };
    write_lines(frame, &main.lines, areas.main, look, theme);
    let level = level_with(screen, &main.lines);
    let side = screen.side.as_ref().zip(areas.side).map(|(side, at)| {
        side_drawn(
            frame,
            &side.region,
            level(at),
            look,
            theme,
            areas.short_of_rows,
        )
    });
    let over = terminal(look, theme, areas.legend.width);
    let boxed = screen
        .overlay
        .as_ref()
        .zip(areas.boxed)
        .map(|(overlay, at)| {
            let boxed = over.boxed(overlay, usize::from(at.width), usize::from(at.height));
            write_lines(frame, &boxed.lines, at, look, theme);
            (boxed, at)
        });
    let held = boxed
        .as_ref()
        .or(side.as_ref().filter(|(paned, _)| paned.cursor.is_some()))
        .map_or((&main, areas.main), |(paned, at)| (paned, *at));
    let cursor = placed_cursor(frame, held);
    (
        ScreenLaid {
            main: main.laid,
            side: side.map(|(paned, _)| paned.laid),
            overlay: boxed.map(|(boxed, _)| boxed.laid),
        },
        cursor,
    )
}

fn side_drawn(
    frame: &mut Frame,
    region: &Region,
    at: Rect,
    look: &Look,
    theme: Option<&Theme>,
    short_of_rows: bool,
) -> (Paned, Rect) {
    let on_side = terminal(look, theme, at.width);
    let rows = usize::from(at.height);
    let paned = if short_of_rows {
        on_side.pane_short_of_rows(region, rows)
    } else {
        on_side.pane(region, rows)
    };
    write_lines(frame, &paned.lines, at, look, theme);
    (paned, at)
}

fn level_with(screen: &Screen, main: &[Line]) -> impl Fn(Rect) -> Rect {
    let opens_blank = main.first().is_some_and(|line| line.text().is_empty());
    let lower = u16::from(screen.main.title.is_empty() && opens_blank);
    move |area| Rect {
        y: area.y.saturating_add(lower),
        height: area.height.saturating_sub(lower),
        ..area
    }
}

fn title_given_way(screen: &Screen, on_main: &Terminal, areas: &mut Areas) -> Option<Rect> {
    let rows = usize::from(areas.main.height);
    let title = areas
        .main_title
        .filter(|_| !on_main.keeps_its_title(&screen.main, rows, areas.short_of_rows))?;
    areas.main_title = None;
    areas.main = title.union(areas.main);
    Some(title)
}

fn holds(screen: &Screen, look: &Look, area: Rect) -> Holds {
    let inner = layout::inner_columns(area.width);
    let about = screen.about.as_ref().map_or(0, |about| {
        terminal(look, None, inner).across(about, usize::MAX).len()
    });
    let edge = cell_width(&terminal(look, None, area.width).edge().text());
    let overlay = screen.overlay.as_ref().map(|overlay| {
        let most = layout::box_columns(area.width);
        let given = if overlay.confirms {
            most.min(layout::CONFIRMATION)
        } else {
            most
        };
        let size = terminal(look, None, inner).box_size(overlay, usize::from(given));
        Boxed {
            columns: cells_or_rows(size.cells),
            rows: cells_or_rows(size.rows),
        }
    });
    Holds {
        about: cells_or_rows(about),
        side: screen.side.as_ref().map(|side| Beside {
            at: side.at,
            cells: side
                .region
                .measure
                .map(|measure| cells_or_rows(measure.cells)),
            edge: cells_or_rows(edge),
            titled: !side.region.title.is_empty(),
        }),
        main_titled: !screen.main.title.is_empty(),
        meter: screen.meter.is_some(),
        overlay,
    }
}

fn around(frame: &mut Frame, screen: &Screen, look: &Look, theme: Option<&Theme>, areas: &Areas) {
    let at = |area: Rect| terminal(look, theme, area.width);
    write_lines(
        frame,
        &[at(areas.trail).trail(&screen.trail, &screen.tally)],
        areas.trail,
        look,
        theme,
    );
    write_lines(frame, &[at(areas.rule).rule()], areas.rule, look, theme);
    if let Some((about, area)) = screen.about.as_ref().zip(areas.about) {
        let band = at(area).across(about, usize::from(area.height));
        write_lines(frame, &band, area, look, theme);
    }
    let side_focused =
        areas.side.is_some() && screen.side.as_ref().is_some_and(|side| side.focused);
    let titles = [
        areas
            .main_title
            .map(|area| (&screen.main, !side_focused, area)),
        (screen.side.as_ref().zip(areas.side_title))
            .map(|(side, area)| (&side.region, side_focused, area)),
    ];
    for (region, focused, area) in titles.into_iter().flatten() {
        write_lines(frame, &[at(area).title(region, focused)], area, look, theme);
    }
    if let Some(area) = areas.edge {
        let edge = at(area).edge();
        let rows: Vec<Line> = (0..area.height).map(|_| edge.clone()).collect();
        write_lines(frame, &rows, area, look, theme);
    }
    under_the_regions(frame, screen, look, theme, areas);
}

fn under_the_regions(
    frame: &mut Frame,
    screen: &Screen,
    look: &Look,
    theme: Option<&Theme>,
    areas: &Areas,
) {
    let at = |area: Rect| terminal(look, theme, area.width);
    if let Some((meter, area)) = screen.meter.as_ref().zip(areas.meter) {
        let row = if areas.short_of_rows {
            at(area).meter_figures(meter)
        } else {
            at(area).meter(meter)
        };
        write_lines(frame, &[row], area, look, theme);
    }
    let area = areas.attention;
    let over_the_legend = match (&screen.noted, &screen.attention) {
        (Some(noted), _) => Some(at(area).noted(noted)),
        (None, Some(attention)) => Some(at(area).attention(attention)),
        (None, None) => None,
    };
    write_lines(frame, over_the_legend.as_slice(), area, look, theme);
    let on_the_legend = at(areas.legend);
    let keys = match (&screen.overlay, screen.typed) {
        (Some(overlay), _) => on_the_legend.legend(&overlay.legend, &Legend::new()),
        (None, true) => on_the_legend.typed_legend(&screen.legend),
        (None, false) => on_the_legend.legend(&screen.legend, &screen.anywhere),
    };
    write_lines(frame, &[keys], areas.legend, look, theme);
}

fn placed_cursor(frame: &mut Frame, (held, at): (&Paned, Rect)) -> Option<Position> {
    let (row, cell) = held.cursor?;
    let position = Position::new(
        at.x.saturating_add(cells_or_rows(cell)),
        at.y.saturating_add(cells_or_rows(row)),
    );
    frame.set_cursor_position(position);
    Some(position)
}

fn room_needed(
    frame: &mut Frame,
    look: &Look,
    theme: Option<&Theme>,
    room_doc: &dyn Fn((usize, usize), (usize, usize)) -> Doc,
) {
    let area = frame.area();
    let said = room_doc(
        (usize::from(LEAST_COLUMNS), usize::from(LEAST_ROWS)),
        (usize::from(area.width), usize::from(area.height)),
    );
    let said = match look.glyphs {
        Glyphs::Ascii => said.in_ascii(),
        Glyphs::Unicode => said,
    };
    let lines = terminal(look, theme, layout::inner_columns(area.width)).lines(&said);
    let widest = lines.iter().map(|line| cell_width(&line.text())).max();
    let left = area.x.saturating_add(
        area.width
            .saturating_sub(cells_or_rows(widest.unwrap_or(0)))
            / 2,
    );
    let top = area
        .y
        .saturating_add(area.height.saturating_sub(cells_or_rows(lines.len())) / 2);
    let block = Rect::new(
        left,
        top,
        area.right().saturating_sub(left),
        cells_or_rows(lines.len()),
    );
    write_lines(frame, &lines, block.intersection(area), look, theme);
}

fn terminal(look: &Look, theme: Option<&Theme>, cells: u16) -> Terminal {
    let term = Terminal::on(Look {
        width: Width::exact(usize::from(cells)),
        ..*look
    });
    match theme {
        Some(theme) => term.with_theme(*theme),
        None => term,
    }
}

fn write_lines(frame: &mut Frame, lines: &[Line], area: Rect, look: &Look, theme: Option<&Theme>) {
    for (row, line) in lines.iter().take(usize::from(area.height)).enumerate() {
        let place = Rect::new(
            area.x,
            area.y.saturating_add(cells_or_rows(row)),
            area.width,
            1,
        );
        cells::write_with_theme(line, place, frame.buffer_mut(), look.paint, theme);
    }
}

fn cells_or_rows(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}
