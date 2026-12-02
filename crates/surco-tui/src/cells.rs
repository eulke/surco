//! Cell-level bridge from [`surco_core::Line`] to [`ratatui::buffer::Buffer`].
//!
//! Each span is styled using Surco's token table (`surco_tokens`) for the active
//! [`Layer`] and filled lines erase trailing cells with the fill's background color.
//! Every row written replaces its area completely and trims any wide glyph whose
//! trailing half overflows into the row's first cell, preserving that glyph's
//! background color.

use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use surco_core::width::{cell_width, clusters};
use surco_core::{Line, Paint};
use surco_tokens::{
    Ansi, Color as TokenColor, Layer, Style as TokenStyle, Theme, erase as default_erase,
    style as default_style,
};

/// Writes `line` into `buffer` on `area`'s first row using `paint` and the
/// built-in Surco theme for the paint's ground.
pub fn write(line: &Line, area: Rect, buffer: &mut Buffer, paint: Paint) {
    write_with_theme(line, area, buffer, paint, None);
}

/// Writes `line` into `buffer` on `area`'s first row using `paint` and an
/// optional explicit `theme`.
pub fn write_with_theme(
    line: &Line,
    area: Rect,
    buffer: &mut Buffer,
    paint: Paint,
    theme: Option<&Theme>,
) {
    if area.is_empty() {
        return;
    }
    let row = Rect::new(area.x, area.y, area.width, 1).intersection(buffer.area);
    if row.is_empty() {
        return;
    }

    let layer = match paint {
        Paint::Plain => None,
        Paint::Color { layer, .. } => Some(layer),
    };
    emptied(row, buffer);

    let right = row.right();
    let mut x = row.x;
    let mut skip = usize::from(row.x.saturating_sub(area.x));
    for span in line.spans() {
        if x >= right {
            break;
        }
        let style = layer.map_or_else(Style::default, |layer| {
            let resolved = match theme {
                Some(theme) => theme.style(layer, span.tone, span.fill, line.fill()),
                None => default_style(layer, span.tone, span.fill, line.fill()),
            };
            cell_style(resolved)
        });
        let (pad, rest) = if skip == 0 {
            (0, span.text.as_str())
        } else {
            clipped_left(&span.text, &mut skip)
        };
        for _ in 0..pad {
            if x >= right {
                break;
            }
            if let Some(cell) = buffer.cell_mut(Position::new(x, row.y)) {
                cell.set_symbol(" ").set_style(style);
            }
            x = x.saturating_add(1);
        }
        if x >= right {
            break;
        }
        if rest.is_empty() {
            continue;
        }
        let room = usize::from(right - x);
        let (after, _) = buffer.set_stringn(x, row.y, rest, room, style);
        let written = usize::from(after.saturating_sub(x));
        x = after;
        if cell_width(rest) > room || written < cell_width(rest) {
            break;
        }
    }

    if let Some(ground) = layer.and_then(|layer: Layer| match theme {
        Some(theme) => theme.erase(layer, line.fill()),
        None => default_erase(layer, line.fill()),
    }) {
        let rest = Rect::new(x, row.y, right.saturating_sub(x), 1);
        buffer.set_style(rest, Style::default().bg(cell_color(ground)));
    }
}

/// Resets every cell of `row` in `buffer` and cuts any wide glyph immediately to
/// the left that reaches into `row`'s first cell, preserving its background.
fn emptied(row: Rect, buffer: &mut Buffer) {
    for at in row.positions() {
        buffer[at].reset();
    }
    let before = row.x.checked_sub(1).map(|x| Position::new(x, row.y));
    if let Some(cell) = before.and_then(|at| buffer.cell_mut(at))
        && cell_width(cell.symbol()) > 1
    {
        cell.set_symbol(" ");
    }
}

/// Drops `skip` leading display cells from `text` when `area.x < buffer.area.x`,
/// returning any trailing padding cells if a wide cluster straddles `row.x`
/// together with the remaining slice inside the buffer.
fn clipped_left<'a>(text: &'a str, skip: &mut usize) -> (usize, &'a str) {
    let mut byte = 0;
    for cluster in clusters(text) {
        if *skip == 0 {
            return (0, text.get(byte..).unwrap_or(""));
        }
        let width = cell_width(cluster);
        if width == 0 {
            byte += cluster.len();
            continue;
        }
        if *skip >= width {
            *skip -= width;
            byte += cluster.len();
        } else {
            let pad = width - *skip;
            *skip = 0;
            byte += cluster.len();
            return (pad, text.get(byte..).unwrap_or(""));
        }
    }
    (0, "")
}

fn cell_style(style: TokenStyle) -> Style {
    let mut cell = Style::default();
    if let Some(fg) = style.fg {
        cell = cell.fg(cell_color(fg));
    }
    if let Some(bg) = style.bg {
        cell = cell.bg(cell_color(bg));
    }
    if style.bold {
        cell = cell.add_modifier(Modifier::BOLD);
    }
    if style.dim {
        cell = cell.add_modifier(Modifier::DIM);
    }
    cell
}

fn cell_color(color: TokenColor) -> Color {
    match color {
        TokenColor::Ansi(Ansi::Red) => Color::Red,
        TokenColor::Ansi(Ansi::Green) => Color::Green,
        TokenColor::Ansi(Ansi::Yellow) => Color::Yellow,
        TokenColor::Ansi(Ansi::Magenta) => Color::Magenta,
        TokenColor::Ansi(Ansi::Cyan) => Color::Cyan,
        TokenColor::Rgb(red, green, blue) => Color::Rgb(red, green, blue),
    }
}

#[cfg(test)]
mod tests;
