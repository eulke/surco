//! ANSI SGR painting, row-indexed OSC 8 hyperlinks, incremental synchronized
//! frame diffing (`BSU`/`ESU`), text sanitization, and escape stripping.
//!
//! `surco-tty::paint` is the sole emitter of SGR and OSC 8 escape sequences
//! over [`CellGrid`] across the entire workspace.

use core::fmt::Write;

use surco_core::{Link, Target};
use surco_term::{CellGrid, ColorDepth, ResolvedTermStyle, TermColor, resolve_cell_style};
use surco_tokens::Theme;

use crate::control::{
    CLEAR_DOWN, CLEAR_LINE, OSC8_CLOSE, SYNC_BEGIN, SYNC_END, move_to, osc8_open,
};

/// Resets SGR attributes (`ESC [ 0 m`).
pub const SGR_RESET: &str = "\x1b[0m";

/// A contiguous single-row OSC 8 hyperlink span extracted from a [`CellGrid`] row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSpan {
    pub row: u16,
    pub start_col: u16,
    pub end_col: u16,
    pub url: String,
}

/// Renders an entire [`CellGrid`] into ANSI SGR + optional OSC 8 text joined by `\n`.
///
/// Emits incremental SGR changes within each row, trims trailing unstyled spaces
/// cleanly when a row carries no trailing background fill, and guarantees every
/// opened SGR state and OSC 8 hyperlink closes before each newline.
#[must_use]
pub fn render_ansi(grid: &CellGrid, theme: &Theme, depth: ColorDepth, hyperlinks: bool) -> String {
    let lines = render_ansi_lines(grid, theme, depth, hyperlinks);
    lines.join("\n")
}

/// Renders every row of `grid` into an individual ANSI-painted string (without `\n`).
#[must_use]
pub fn render_ansi_lines(
    grid: &CellGrid,
    theme: &Theme,
    depth: ColorDepth,
    hyperlinks: bool,
) -> Vec<String> {
    let mut lines = Vec::with_capacity(usize::from(grid.height()));
    for y in 0..grid.height() {
        let (line, _) = render_row(grid, y, theme, depth, hyperlinks);
        lines.push(line);
    }
    lines
}

/// Extracts contiguous row-indexed [`LinkSpan`]s from `grid` row `y`.
#[must_use]
pub fn extract_row_link_spans(grid: &CellGrid, y: u16) -> Vec<LinkSpan> {
    let Some(row) = grid.row(y) else {
        return Vec::new();
    };
    let mut spans = Vec::new();
    let mut current: Option<(u16, String)> = None;
    for (x, cell) in row.iter().enumerate() {
        let col = x as u16;
        if cell.is_continuation() {
            continue;
        }
        let url = cell.link.as_ref().and_then(terminal_link_url);
        match (&mut current, url) {
            (Some((_, active_url)), Some(next_url)) if *active_url == next_url => {}
            (Some((start, active_url)), Some(next_url)) => {
                spans.push(LinkSpan {
                    row: y,
                    start_col: *start,
                    end_col: col,
                    url: core::mem::take(active_url),
                });
                current = Some((col, next_url));
            }
            (Some((start, active_url)), None) => {
                spans.push(LinkSpan {
                    row: y,
                    start_col: *start,
                    end_col: col,
                    url: core::mem::take(active_url),
                });
                current = None;
            }
            (None, Some(next_url)) => {
                current = Some((col, next_url));
            }
            (None, None) => {}
        }
    }
    if let Some((start, url)) = current {
        spans.push(LinkSpan {
            row: y,
            start_col: start,
            end_col: grid.width(),
            url,
        });
    }
    spans
}

/// Renders an incremental synchronized full-screen frame (`BSU`..`ESU`),
/// repainting only rows that changed compared to `prev` and clearing any
/// trailing rows if the grid shrank vertically.
#[must_use]
pub fn render_synchronized_frame(
    grid: &CellGrid,
    prev: Option<&CellGrid>,
    theme: &Theme,
    depth: ColorDepth,
    hyperlinks: bool,
) -> String {
    let mut out = String::with_capacity(usize::from(grid.height()) * usize::from(grid.width()));
    out.push_str(SYNC_BEGIN);
    let same_dims = prev.is_some_and(|p| p.width() == grid.width() && p.height() == grid.height());
    for y in 0..grid.height() {
        if same_dims
            && let Some(prev_grid) = prev
            && prev_grid.row(y) == grid.row(y)
        {
            continue;
        }
        out.push_str(&move_to(0, y));
        let (line, filled_width) = render_row(grid, y, theme, depth, hyperlinks);
        out.push_str(&line);
        // Only emit EL (`\x1b[K`) when the row stopped before the final column;
        // on full-width rows the cursor sits on column `width - 1` in pending-wrap
        // state, where EL 0 would erase the rightmost cell.
        if !filled_width {
            out.push_str(CLEAR_LINE);
        }
    }
    if let Some(prev_grid) = prev
        && prev_grid.height() > grid.height()
    {
        out.push_str(&move_to(0, grid.height()));
        out.push_str(CLEAR_DOWN);
    }
    out.push_str(SYNC_END);
    out
}

fn render_row(
    grid: &CellGrid,
    y: u16,
    theme: &Theme,
    depth: ColorDepth,
    hyperlinks: bool,
) -> (String, bool) {
    let Some(row) = grid.row(y) else {
        return (String::new(), false);
    };
    let use_links = hyperlinks && depth != ColorDepth::Plain;

    // Trim trailing plain default-background blank spaces so stream output has
    // zero trailing whitespace noise while preserving explicit background washes.
    let mut end = row.len();
    while end > 0 {
        let cell = &row[end - 1];
        if cell.is_continuation() {
            break;
        }
        if cell.symbol == " " && cell.style.bg.is_none() && cell.link.is_none() {
            end -= 1;
        } else {
            break;
        }
    }
    let filled_width = !row.is_empty() && end == row.len();

    let mut out = String::with_capacity(end + 32);
    let mut active_style = ResolvedTermStyle::default();
    let mut active_link: Option<String> = None;

    for cell in &row[..end] {
        if cell.is_continuation() {
            continue;
        }
        let next_link = if use_links {
            cell.link.as_ref().and_then(terminal_link_url)
        } else {
            None
        };
        if next_link != active_link {
            if active_link.is_some() {
                out.push_str(OSC8_CLOSE);
            }
            if let Some(url) = &next_link {
                out.push_str(&osc8_open(url));
            }
            active_link = next_link;
        }

        let target_style = resolve_cell_style(cell.style, theme, depth);
        if target_style != active_style {
            write_sgr_transition(&mut out, target_style, depth);
            active_style = target_style;
        }

        let clean = harmless(&cell.symbol);
        out.push_str(&clean);
    }

    if active_link.is_some() {
        out.push_str(OSC8_CLOSE);
    }
    if active_style != ResolvedTermStyle::default() {
        out.push_str(SGR_RESET);
    }
    (out, filled_width)
}

/// Formats an SGR escape sequence for `style` (or empty string if default / `Plain`).
#[must_use]
pub fn sgr_sequence(style: ResolvedTermStyle, depth: ColorDepth) -> String {
    if depth == ColorDepth::Plain || style == ResolvedTermStyle::default() {
        return String::new();
    }
    let mut out = String::with_capacity(32);
    write_sgr_transition(&mut out, style, depth);
    out
}

fn write_sgr_transition(out: &mut String, style: ResolvedTermStyle, depth: ColorDepth) {
    if depth == ColorDepth::Plain {
        return;
    }
    if style == ResolvedTermStyle::default() {
        out.push_str(SGR_RESET);
        return;
    }
    out.push_str("\x1b[0");
    if style.bold {
        out.push_str(";1");
    }
    if style.dim {
        out.push_str(";2");
    }
    if style.italic {
        out.push_str(";3");
    }
    if style.underline {
        out.push_str(";4");
    }
    if style.reverse {
        out.push_str(";7");
    }
    if style.strikethrough {
        out.push_str(";9");
    }
    write_color_param(out, style.fg, false);
    write_color_param(out, style.bg, true);
    out.push('m');
}

fn write_color_param(out: &mut String, color: TermColor, is_bg: bool) {
    match color {
        TermColor::Default => {}
        TermColor::Ansi16(slot) => {
            let code = if is_bg {
                slot.sgr_bg_code()
            } else {
                slot.sgr_fg_code()
            };
            let _ = write!(out, ";{code}");
        }
        TermColor::Ansi256(idx) => {
            let prefix = if is_bg { 48 } else { 38 };
            let _ = write!(out, ";{prefix};5;{idx}");
        }
        TermColor::Rgb(r, g, b) => {
            let prefix = if is_bg { 48 } else { 38 };
            let _ = write!(out, ";{prefix};2;{r};{g};{b}");
        }
    }
}

/// Resolves a typed [`Link`] into a terminal OSC 8 URL, or `None` for
/// in-document anchors, relative paths, or disallowed targets.
#[must_use]
pub fn terminal_link_url(link: &Link) -> Option<String> {
    match link.target() {
        Target::Web(url) => sanitize_url(url).map(str::to_string),
        Target::Mail(addr) => sanitize_url(addr).map(str::to_string),
        Target::File(path) => {
            let encoded = Link::file_url(path);
            sanitize_url(&encoded).map(str::to_string)
        }
        Target::Within(_) | Target::Relative(_) => None,
    }
}

fn sanitize_url(raw: &str) -> Option<&str> {
    if raw.chars().any(char::is_control) {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|ch| ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | '`' | '\\'))
    {
        return None;
    }
    let delim = trimmed.find([':', '/', '?', '#'])?;
    if trimmed.as_bytes().get(delim) != Some(&b':') {
        return None;
    }
    let scheme = &trimmed[..delim];
    let rest = &trimmed[delim + 1..];
    if scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http") {
        let after_slashes = rest.strip_prefix("//")?;
        if after_slashes.is_empty() || after_slashes.starts_with(['/', '?', '#']) {
            return None;
        }
        Some(trimmed)
    } else if scheme.eq_ignore_ascii_case("mailto") {
        (!rest.is_empty()).then_some(trimmed)
    } else if scheme.eq_ignore_ascii_case("file") {
        let after_slashes = rest.strip_prefix("//")?;
        (!after_slashes.is_empty()).then_some(trimmed)
    } else {
        None
    }
}

/// Sanitizes `text` for safe terminal output by replacing control characters
/// (except `\n` and `\t`) with spaces so untrusted strings cannot inject
/// escape sequences or move the cursor.
#[must_use]
pub fn harmless(text: &str) -> String {
    text.replace(
        |sign: char| sign.is_control() && !matches!(sign, '\n' | '\t'),
        " ",
    )
}

/// Strips every SGR escape, erase-to-end-of-line, and OSC 8 hyperlink sequence
/// from `text`, returning the visible text alone.
#[must_use]
pub fn strip_sgr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\x1b') {
        out.push_str(&rest[..at]);
        rest = skip_escape(&rest[at..]);
    }
    out.push_str(rest);
    out
}

fn skip_escape(escape: &str) -> &str {
    let mut bytes = escape.char_indices().skip(1);
    match bytes.next() {
        Some((_, ']')) => {
            let after_intro = &escape[2..];
            let bel = after_intro.find('\x07').map(|end| end + 1);
            let st = after_intro.find("\x1b\\").map(|end| end + 2);
            match (bel, st) {
                (Some(a), Some(b)) => &after_intro[a.min(b)..],
                (Some(a), None) | (None, Some(a)) => &after_intro[a..],
                (None, None) => "",
            }
        }
        Some((_, '[')) => bytes
            .find(|(_, c)| ('@'..='~').contains(c))
            .map_or("", |(end, _)| &escape[end + 1..]),
        _ => &escape[1..],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use surco_term::CellStyle;
    use surco_tokens::Tone;

    #[test]
    fn render_ansi_emits_truecolor_osc8_and_strips_cleanly() {
        let theme = Theme::dark();
        let mut grid = CellGrid::new(30, 2);
        let web = Link::parse("https://example.com/docs").expect("web link");
        let file = Link::file(PathBuf::from("/tmp/hello world.rs"));
        let _ = grid.write_str(
            0,
            0,
            12,
            "docs",
            CellStyle::plain().tone(Tone::Accent),
            Some(&web),
        );
        let _ = grid.write_str(
            0,
            1,
            20,
            "src/lib.rs",
            CellStyle::plain().tone(Tone::Success),
            Some(&file),
        );

        let spans = extract_row_link_spans(&grid, 0);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].start_col, 0);
        assert_eq!(spans[0].end_col, 4);
        assert_eq!(spans[0].url, "https://example.com/docs");

        let ansi = render_ansi(&grid, &theme, ColorDepth::Truecolor, true);
        assert!(ansi.contains("\x1b]8;;https://example.com/docs\x1b\\"));
        assert!(ansi.contains("\x1b]8;;file:///tmp/hello%20world.rs\x1b\\"));
        assert!(ansi.contains("\x1b[0;38;2;"));
        assert_eq!(strip_sgr(&ansi), "docs\nsrc/lib.rs");

        // Plain mode emits zero escape sequences and zero hyperlinks.
        let plain = render_ansi(&grid, &theme, ColorDepth::Plain, true);
        assert!(!plain.contains('\x1b'));
        assert_eq!(plain, "docs\nsrc/lib.rs");
    }

    #[test]
    fn synchronized_frame_diffs_unchanged_rows() {
        let theme = Theme::dark();
        let mut a = CellGrid::new(10, 2);
        let _ = a.write_str(0, 0, 10, "same", CellStyle::plain(), None);
        let _ = a.write_str(0, 1, 10, "old", CellStyle::plain(), None);

        let mut b = CellGrid::new(10, 2);
        let _ = b.write_str(0, 0, 10, "same", CellStyle::plain(), None);
        let _ = b.write_str(0, 1, 10, "new", CellStyle::plain(), None);

        let frame = render_synchronized_frame(&b, Some(&a), &theme, ColorDepth::Truecolor, false);
        assert!(frame.starts_with(SYNC_BEGIN));
        assert!(frame.ends_with(SYNC_END));
        assert!(!frame.contains("same"));
        assert!(frame.contains("new"));

        // Full-width row must NOT append CLEAR_LINE (which would erase the rightmost cell).
        let mut full = CellGrid::new(6, 1);
        let _ = full.write_str(0, 0, 6, "+----+", CellStyle::plain(), None);
        let full_frame =
            render_synchronized_frame(&full, None, &theme, ColorDepth::Truecolor, false);
        assert!(
            !full_frame.contains(CLEAR_LINE),
            "full-width row must not emit CLEAR_LINE: {full_frame:?}"
        );

        // Shrinking vertically clears trailing rows below the new height.
        let shrink =
            render_synchronized_frame(&full, Some(&b), &theme, ColorDepth::Truecolor, false);
        assert!(shrink.contains(CLEAR_DOWN));
    }

    #[test]
    fn ansi16_selection_and_reverse_emit_sgr_reverse() {
        let theme = Theme::dark();
        let mut grid = CellGrid::new(10, 1);
        let _ = grid.write_str(
            0,
            0,
            10,
            "picked",
            CellStyle::plain().bg(surco_term::CellBg::ControlSelected),
            None,
        );
        let ansi16 = render_ansi(&grid, &theme, ColorDepth::Ansi16, false);
        assert!(
            ansi16.contains(";7"),
            "ANSI-16 ControlSelected must emit SGR reverse (;7): {ansi16:?}"
        );
        let rev = sgr_sequence(
            ResolvedTermStyle {
                reverse: true,
                ..ResolvedTermStyle::default()
            },
            ColorDepth::Truecolor,
        );
        assert_eq!(rev, "\x1b[0;7m");
    }
}
