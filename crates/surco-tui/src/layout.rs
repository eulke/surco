//! Pure geometry solver for full-screen [`surco_core::Screen`] layouts.
//!
//! Computes exact [`Rect`] areas for the breadcrumb trail, top rule, spanning
//! `about` band, optional side region and vertical divider, primary region,
//! resource meter, attention/noted row, key legend, and centered modal overlay.

use ratatui::layout::{Constraint, Layout, Margin, Rect};
use surco_core::SideAt;

use crate::app::Room;

/// Horizontal margin in terminal cells on each edge of the screen.
pub const MARGIN: u16 = 1;

/// Minimum terminal columns required to display a side region beside `main`.
pub const SIDE_FROM: u16 = 102;

/// Default width in columns of a left-edge side region.
pub const SIDE_AT_LEFT: u16 = 31;

/// Default width in columns of a right-edge side region.
pub const SIDE_AT_RIGHT: u16 = 39;

/// Maximum width in columns of a modal overlay box.
pub const BOX_MOST: u16 = 84;

/// Maximum width in columns of a confirmation overlay box.
pub const CONFIRMATION: u16 = 64;

/// Minimum horizontal inset from terminal edges for modal overlay boxes.
pub const BOX_INSIDE: u16 = 2;

/// Rows reserved on every laid-out screen: trail, rule, attention row, and legend.
pub const ALWAYS: u16 = 4;

/// Rows a modal overlay leaves visible (trail + rule above, meter + attention + legend below).
pub const BOX_LEAVES: u16 = 5;

/// Minimum vertical rows retained for the region area before `about` yields.
pub const LEAST_REGIONS: u16 = 6;

/// Minimum terminal columns required to lay out a full screen.
pub const LEAST_COLUMNS: u16 = 60;

/// Minimum terminal rows required to lay out a full screen.
pub const LEAST_ROWS: u16 = 14;

/// Screen elements that affect cell allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Holds {
    /// Total rows required by `about` at inner width (`0` when absent).
    pub about: u16,
    /// Optional companion side region.
    pub side: Option<Beside>,
    /// Whether the main region has a header title row.
    pub main_titled: bool,
    /// Whether a resource meter row is present.
    pub meter: bool,
    /// Optional modal overlay dimensions.
    pub overlay: Option<Boxed>,
}

/// Companion region placement parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beside {
    /// Edge where the side region sits relative to `main`.
    pub at: SideAt,
    /// Explicit measured column width, or `None` for edge default.
    pub cells: Option<u16>,
    /// Width of the vertical divider between side and main regions.
    pub edge: u16,
    /// Whether the side region has a header title row.
    pub titled: bool,
}

/// Desired dimensions for a modal overlay box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Boxed {
    pub columns: u16,
    pub rows: u16,
}

/// Solved [`Rect`] coordinates for every part of a laid-out screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Areas {
    pub trail: Rect,
    pub rule: Rect,
    pub about: Option<Rect>,
    pub side_title: Option<Rect>,
    pub side: Option<Rect>,
    pub edge: Option<Rect>,
    pub main_title: Option<Rect>,
    pub main: Rect,
    pub meter: Option<Rect>,
    pub attention: Rect,
    pub legend: Rect,
    pub boxed: Option<Rect>,
    /// Whether vertical pressure forced compact layout (blank gap dropped or
    /// standing at minimum rows with no `about` band).
    pub short_of_rows: bool,
}

/// Returns whether a terminal of `size` has enough room to lay out a full screen.
#[must_use]
pub fn room(size: Rect) -> Room {
    if size.width < LEAST_COLUMNS || size.height < LEAST_ROWS {
        Room::Short
    } else {
        Room::Enough
    }
}

/// Solves screen [`Areas`] for `size` and `holds`, returning `None` when [`room`]
/// is [`Room::Short`].
#[must_use]
pub fn areas(size: Rect, holds: Holds) -> Option<Areas> {
    if room(size) == Room::Short {
        return None;
    }
    let side = holds.side.filter(|_| size.width >= SIDE_FROM);
    let rows = Rows::of(size.height, holds);
    let [trail, rule, about, _, regions, meter, attention, legend] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(rows.about),
        Constraint::Length(u16::from(rows.blank)),
        Constraint::Length(rows.regions),
        Constraint::Length(u16::from(holds.meter)),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(size);
    let inside = |area: Rect| area.inner(Margin::new(MARGIN, 0));
    let (beside_main, main) = beside(inside(regions), side);
    let titled = |column: Rect, titled: bool| match titled {
        true => {
            let [title, under] =
                Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(column);
            (Some(title), under)
        }
        false => (None, column),
    };
    let (main_title, main) = titled(main, holds.main_titled);
    let side_titled = side.is_some_and(|side| side.titled);
    let side_areas = beside_main.map(|(column, _)| titled(column, side_titled));
    Some(Areas {
        trail: inside(trail),
        rule,
        about: (rows.about > 0).then(|| inside(about)),
        side_title: side_areas.and_then(|(title, _)| title),
        side: side_areas.map(|(_, side)| side),
        edge: beside_main.map(|(_, edge)| edge),
        main_title,
        main,
        meter: holds.meter.then(|| inside(meter)),
        attention: inside(attention),
        legend: inside(legend),
        boxed: holds.overlay.map(|needs| boxed(size, needs)),
        short_of_rows: match holds.about {
            0 => size.height <= LEAST_ROWS,
            _ => !rows.blank,
        },
    })
}

struct Rows {
    about: u16,
    blank: bool,
    regions: u16,
}

impl Rows {
    fn of(height: u16, holds: Holds) -> Self {
        let left = height.saturating_sub(ALWAYS + u16::from(holds.meter));
        let mut rows = Rows {
            about: holds.about,
            blank: holds.about > 0,
            regions: 0,
        };
        loop {
            let across = rows.about.saturating_add(u16::from(rows.blank));
            rows.regions = left.saturating_sub(across);
            if rows.regions >= LEAST_REGIONS || across == 0 {
                return rows;
            }
            if rows.blank {
                rows.blank = false;
            } else {
                rows.about = rows.about.saturating_sub(1);
            }
        }
    }
}

fn beside(area: Rect, side: Option<Beside>) -> (Option<(Rect, Rect)>, Rect) {
    let Some(side) = side else {
        return (None, area);
    };
    let edge = Constraint::Length(side.edge);
    let main = Constraint::Fill(1);
    match side.at {
        SideAt::Left => {
            let cells = Constraint::Length(side.cells.unwrap_or(SIDE_AT_LEFT));
            let [side, edge, main] = Layout::horizontal([cells, edge, main]).areas(area);
            (Some((side, edge)), main)
        }
        SideAt::Right => {
            let cells = Constraint::Length(side.cells.unwrap_or(SIDE_AT_RIGHT));
            let [main, edge, side] = Layout::horizontal([main, edge, cells]).areas(area);
            (Some((side, edge)), main)
        }
    }
}

fn boxed(size: Rect, needs: Boxed) -> Rect {
    let columns = needs.columns.min(box_columns(size.width));
    let rows = needs.rows.min(size.height.saturating_sub(BOX_LEAVES));
    let top = (size.height.saturating_sub(rows) / 3).max(2);
    Rect::new(
        size.x
            .saturating_add(size.width.saturating_sub(columns) / 2),
        size.y.saturating_add(top),
        columns,
        rows,
    )
}

/// Returns the inner content column width inside horizontal screen margins.
#[must_use]
pub fn inner_columns(columns: u16) -> u16 {
    columns.saturating_sub(2 * MARGIN)
}

/// Returns the maximum width in columns available for a modal overlay box.
#[must_use]
pub fn box_columns(columns: u16) -> u16 {
    BOX_MOST.min(columns.saturating_sub(2 * BOX_INSIDE))
}

#[cfg(test)]
mod tests;
