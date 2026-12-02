use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use surco_core::{Fill, Ground, Layer, Line, Paint, Rgb, Syntax, Theme, Tone};
use surco_tokens::{Ansi, Color as TokenColor, erase as default_erase, style as default_style};

use super::{write, write_with_theme};

const TONES: [Tone; 20] = [
    Tone::Plain,
    Tone::Strong,
    Tone::Command,
    Tone::Muted,
    Tone::Faint,
    Tone::Done,
    Tone::Failed,
    Tone::Running,
    Tone::NeedsYou,
    Tone::Caution,
    Tone::Added,
    Tone::Removed,
    Tone::Code(Syntax::Keyword),
    Tone::Code(Syntax::Type),
    Tone::Code(Syntax::Function),
    Tone::Code(Syntax::Text),
    Tone::Code(Syntax::Number),
    Tone::Code(Syntax::Comment),
    Tone::Code(Syntax::Attribute),
    Tone::Code(Syntax::Macro),
];

const FILLS: [Option<Fill>; 7] = [
    None,
    Some(Fill::Tint),
    Some(Fill::Selection),
    Some(Fill::Code),
    Some(Fill::Added),
    Some(Fill::Removed),
    Some(Fill::Pill),
];

const LAYERS: [Layer; 3] = [
    Layer::Ansi16,
    Layer::Truecolor(Ground::Dark),
    Layer::Truecolor(Ground::Light),
];

fn to_ratatui_color(color: TokenColor) -> Color {
    match color {
        TokenColor::Ansi(Ansi::Red) => Color::Red,
        TokenColor::Ansi(Ansi::Green) => Color::Green,
        TokenColor::Ansi(Ansi::Yellow) => Color::Yellow,
        TokenColor::Ansi(Ansi::Magenta) => Color::Magenta,
        TokenColor::Ansi(Ansi::Cyan) => Color::Cyan,
        TokenColor::Rgb(red, green, blue) => Color::Rgb(red, green, blue),
    }
}

fn expected(layer: Layer, tone: Tone, own: Option<Fill>, line: Option<Fill>) -> Style {
    let style = default_style(layer, tone, own, line);
    let mut cell = Style::default();
    if let Some(fg) = style.fg {
        cell = cell.fg(to_ratatui_color(fg));
    }
    if let Some(bg) = style.bg {
        cell = cell.bg(to_ratatui_color(bg));
    }
    if style.bold {
        cell = cell.add_modifier(Modifier::BOLD);
    }
    if style.dim {
        cell = cell.add_modifier(Modifier::DIM);
    }
    cell
}

fn kept(style: Style) -> Style {
    let mut cell = Cell::default();
    cell.set_style(style);
    cell.style()
}

fn row(cells: u16) -> Buffer {
    Buffer::empty(Rect::new(0, 0, cells, 1))
}

#[test]
fn cells_style_matches_surco_tokens_across_all_layers_tones_and_fills() {
    for layer in LAYERS {
        let paint = Paint::Color {
            layer,
            links: false,
        };
        for tone in TONES {
            for own in FILLS {
                for filled in FILLS {
                    let mut line = match own {
                        Some(fill) => Line::new().push_filled(tone, fill, "ab"),
                        None => Line::new().push(tone, "ab"),
                    };
                    if let Some(fill) = filled {
                        line = line.filled(fill);
                    }
                    let mut buffer = row(4);
                    write(&line, Rect::new(0, 0, 4, 1), &mut buffer, paint);
                    let cell = &buffer[(0, 0)];
                    assert_eq!(cell.symbol(), "a");
                    assert_eq!(
                        cell.style(),
                        kept(expected(layer, tone, own, filled)),
                        "{layer:?} {tone:?} own {own:?} line {filled:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn explicit_theme_overrides_cell_colors_and_trailing_erase() {
    let custom = Theme::dark()
        .with_tone(Tone::Done, Rgb(10, 200, 30))
        .with_fill(Fill::Tint, Rgb(40, 50, 60));
    let paint = Paint::Color {
        layer: Layer::Truecolor(Ground::Dark),
        links: false,
    };
    let line = Line::new().push(Tone::Done, "ok").filled(Fill::Tint);
    let mut buffer = row(6);
    write_with_theme(
        &line,
        Rect::new(0, 0, 6, 1),
        &mut buffer,
        paint,
        Some(&custom),
    );
    assert_eq!(buffer[(0, 0)].fg, Color::Rgb(10, 200, 30));
    assert_eq!(buffer[(0, 0)].bg, Color::Rgb(40, 50, 60));
    assert_eq!(buffer[(4, 0)].bg, Color::Rgb(40, 50, 60));
}

#[test]
fn plain_paint_styles_no_cell() {
    let line = Line::new()
        .push(Tone::NeedsYou, "◆ needs you")
        .filled(Fill::Tint);
    let mut buffer = row(20);
    write(&line, Rect::new(0, 0, 20, 1), &mut buffer, Paint::Plain);
    for x in 0..20 {
        assert_eq!(buffer[(x, 0)].style(), kept(Style::default()), "cell {x}");
    }
    assert_eq!(buffer[(0, 0)].symbol(), "◆");
}

#[test]
fn filled_row_is_tinted_to_its_areas_edge() {
    let layer = Layer::Truecolor(Ground::Dark);
    let paint = Paint::Color {
        layer,
        links: false,
    };
    let line = Line::new().push(Tone::Plain, "ab").filled(Fill::Tint);
    let mut buffer = row(12);
    write(&line, Rect::new(0, 0, 10, 1), &mut buffer, paint);
    let ground = default_erase(layer, Some(Fill::Tint)).map(to_ratatui_color);
    assert!(ground.is_some());
    for x in 2..10 {
        assert_eq!(buffer[(x, 0)].style().bg, ground, "cell {x}");
    }
    assert_eq!(buffer[(10, 0)].style(), kept(Style::default()));
}

#[test]
fn line_stops_at_area_edge_and_ignores_out_of_bounds_rows() {
    let line = Line::new().plain("abcdefgh");
    let mut buffer = row(10);
    write(&line, Rect::new(2, 0, 4, 1), &mut buffer, Paint::Plain);
    let text: String = (0..10)
        .map(|x| buffer[(x, 0)].symbol().to_string())
        .collect();
    assert_eq!(text, "  abcd    ");

    // Out-of-bounds row must not panic.
    write(&line, Rect::new(0, 5, 10, 1), &mut buffer, Paint::Plain);
}

#[test]
fn line_replaces_every_cell_of_its_row_whole() {
    for layer in LAYERS {
        let paint = Paint::Color {
            layer,
            links: false,
        };
        let under = Line::new()
            .push_filled(Tone::NeedsYou, Fill::Selection, "xxxxxxxxxx")
            .filled(Fill::Selection);
        let mut buffer = row(10);
        write(&under, Rect::new(0, 0, 10, 1), &mut buffer, paint);
        let stood = buffer[(0, 0)].clone();
        let over = Line::new().push(Tone::Plain, "ab");
        write(&over, Rect::new(2, 0, 6, 1), &mut buffer, paint);
        let own = kept(expected(layer, Tone::Plain, None, None));
        assert_eq!(buffer[(2, 0)].symbol(), "a");
        assert_eq!(buffer[(2, 0)].style(), own);
        for x in 4..8 {
            assert_eq!(buffer[(x, 0)], Cell::EMPTY, "{layer:?}: cell {x}");
        }
        for x in [0, 1, 8, 9] {
            assert_eq!(buffer[(x, 0)], stood, "{layer:?}: cell {x}");
        }
    }
}

#[test]
fn wide_glyph_overflowing_into_area_is_cut_to_blank_preserving_ground() {
    let layer = Layer::Truecolor(Ground::Dark);
    let paint = Paint::Color {
        layer,
        links: false,
    };
    let mut terminal = Terminal::new(TestBackend::new(6, 1)).expect("test backend");
    terminal
        .draw(|frame| {
            let under = Line::new().push(Tone::Plain, "a界b").filled(Fill::Code);
            write(&under, Rect::new(0, 0, 6, 1), frame.buffer_mut(), paint);
            let over = Line::new().push(Tone::Muted, "│c");
            write(&over, Rect::new(2, 0, 4, 1), frame.buffer_mut(), paint);
        })
        .expect("draw");
    let shown = terminal.backend().buffer();
    let text: String = (0..6).map(|x| shown[(x, 0)].symbol().to_string()).collect();
    assert_eq!(text, "a │c  ");
    let ground = default_erase(layer, Some(Fill::Code)).map(to_ratatui_color);
    assert_eq!(Some(shown[(1, 0)].bg), ground);
}

#[test]
fn multispan_right_edge_wide_glyph_truncation_stops_subsequent_spans() {
    let line = Line::new().plain("a漢").plain("b");
    let mut buffer = row(2);
    write(&line, Rect::new(0, 0, 2, 1), &mut buffer, Paint::Plain);
    assert_eq!(buffer[(0, 0)].symbol(), "a");
    assert_eq!(buffer[(1, 0)].symbol(), " ");

    // Trailing erase fill still tints the unoccupied right-edge cell.
    let layer = Layer::Truecolor(Ground::Dark);
    let paint = Paint::Color {
        layer,
        links: false,
    };
    let filled = Line::new().plain("a漢").plain("b").filled(Fill::Tint);
    let mut filled_buf = row(2);
    write(&filled, Rect::new(0, 0, 2, 1), &mut filled_buf, paint);
    assert_eq!(filled_buf[(0, 0)].symbol(), "a");
    assert_eq!(filled_buf[(1, 0)].symbol(), " ");
    let ground = default_erase(layer, Some(Fill::Tint)).map(to_ratatui_color);
    assert_eq!(Some(filled_buf[(1, 0)].bg), ground);

    // Separate wide span that does not fit at remaining cell 1 must also stop following spans.
    let split = Line::new().plain("a").plain("漢").plain("b");
    let mut split_buf = row(2);
    write(&split, Rect::new(0, 0, 2, 1), &mut split_buf, Paint::Plain);
    assert_eq!(split_buf[(0, 0)].symbol(), "a");
    assert_eq!(split_buf[(1, 0)].symbol(), " ");
}

#[test]
fn non_zero_buffer_origin_and_left_clipped_area_render_cleanly() {
    let mut buffer = Buffer::empty(Rect::new(5, 2, 6, 1));

    // Aligned write inside non-zero origin buffer.
    let aligned = Line::new().plain("abcdef");
    write(&aligned, Rect::new(5, 2, 6, 1), &mut buffer, Paint::Plain);
    let text: String = (5..11).map(|x| buffer[(x, 2)].symbol()).collect();
    assert_eq!(text, "abcdef");

    // Left-clipped write (area.x < buffer.area.x) skips off-screen prefix and preserves untouched cells.
    let clipped = Line::new().plain("abcdef");
    write(&clipped, Rect::new(3, 2, 6, 1), &mut buffer, Paint::Plain);
    let clipped_text: String = (5..11).map(|x| buffer[(x, 2)].symbol()).collect();
    assert_eq!(clipped_text, "cdefef");

    let mut fresh = Buffer::empty(Rect::new(5, 2, 6, 1));
    write(&clipped, Rect::new(3, 2, 6, 1), &mut fresh, Paint::Plain);
    let fresh_text: String = (5..11).map(|x| fresh[(x, 2)].symbol()).collect();
    assert_eq!(fresh_text, "cdef  ");

    // Wide glyph straddling buffer.area.x is replaced with a space before remaining spans.
    let mut wide_buf = Buffer::empty(Rect::new(5, 2, 6, 1));
    let wide = Line::new().plain("a漢").plain("bc");
    write(&wide, Rect::new(3, 2, 6, 1), &mut wide_buf, Paint::Plain);
    let wide_text: String = (5..11).map(|x| wide_buf[(x, 2)].symbol()).collect();
    assert_eq!(wide_text, " bc   ");

    // Zero-height area is a no-op.
    write(
        &Line::new().plain("zzzzzz"),
        Rect::new(5, 2, 6, 0),
        &mut wide_buf,
        Paint::Plain,
    );
    let unchanged: String = (5..11).map(|x| wide_buf[(x, 2)].symbol()).collect();
    assert_eq!(unchanged, " bc   ");
}
