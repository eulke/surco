//! Reusable cross-surface quality guards run over every specimen in
//! `surco-catalog` and in downstream consumer catalogs.
//!
//! Six guards enforce Surco's portable document and design token contracts:
//! 1. [`check_ascii`] — zero non-ASCII bytes under `GlyphSet::Ascii` and zero word loss vs Unicode.
//! 2. [`check_width`] — zero row overflow across exact unclamped widths `40..=160`.
//! 3. [`check_plain`] — stripping ANSI/OSC escapes yields the exact plain-text render, and color changes nothing but the bar of a meter.
//! 4. [`check_facts`] — significant words/numbers survive across Terminal, Markdown, and HTML.
//! 5. [`check_contrast`] — theme satisfies all nine WCAG AA/OKLCH invariants.
//! 6. [`check_html_safety`] — valid CSP3 `<meta>`, zero `frame-ancestors`, zero `data:` URIs, zero `file://` hrefs, unique inline SVG `<defs>` IDs.

use std::collections::BTreeSet;

use surco_catalog::Specimen;
use surco_cli::Terminal;
use surco_core::Document;
use surco_term::{
    CellBg, CellGrid, CellStyle, ColorDepth, GlyphSet, TermOptions, display_width, render_document,
    render_plain,
};
use surco_tokens::{Theme, assert_wcag_aa_floors};
use surco_tty::strip_sgr;

use crate::golden::ALL_ENVIRONMENTS;

/// Guard 1 (ASCII): under `GlyphSet::Ascii`, no non-ASCII glyph is emitted by
/// the renderer for ASCII document content, and every alphanumeric word present
/// in Unicode cells survives ASCII rendering.
pub fn check_ascii(doc: &Document) -> Result<(), String> {
    let theme = Theme::dark();
    let ascii_grid = render_document(
        doc,
        &TermOptions::new(100, &theme)
            .color_depth(ColorDepth::Plain)
            .glyphs(GlyphSet::Ascii),
    );
    let ascii_text = render_plain(&ascii_grid);
    if let Some((idx, ch)) = ascii_text.char_indices().find(|&(_, c)| !c.is_ascii()) {
        return Err(format!(
            "ASCII guard failed: non-ASCII char {ch:?} (U+{:04X}) at byte {idx}",
            u32::from(ch)
        ));
    }

    let unicode_grid = render_document(
        doc,
        &TermOptions::new(100, &theme)
            .color_depth(ColorDepth::Plain)
            .glyphs(GlyphSet::Unicode),
    );
    let unicode_text = render_plain(&unicode_grid);

    let ascii_words = extract_words(&ascii_text);
    for word in extract_words(&unicode_text) {
        if !ascii_words.contains(&word) {
            return Err(format!(
                "ASCII guard failed: word {word:?} present in Unicode cells is missing in ASCII cells"
            ));
        }
    }
    Ok(())
}

/// Guard 2 (Width): no rendered row exceeds the requested exact width at any
/// tested width across `40..=160` in Unicode or ASCII.
pub fn check_width(doc: &Document) -> Result<(), String> {
    let theme = Theme::dark();
    let widths = [40u16, 45, 60, 80, 100, 120, 140, 160];
    for &w in &widths {
        for glyphs in [GlyphSet::Unicode, GlyphSet::Ascii] {
            let grid = render_document(
                doc,
                &TermOptions::new(w, &theme)
                    .color_depth(ColorDepth::Plain)
                    .glyphs(glyphs),
            );
            let plain = render_plain(&grid);
            for (row_idx, line) in plain.lines().enumerate() {
                let measured = display_width(line);
                if measured > usize::from(w) {
                    return Err(format!(
                        "Width guard failed ({glyphs:?} @ {w}): row {} is {measured} cells wide (> {w}): {line:?}",
                        row_idx + 1
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Guard 3 (Plain): stripping ANSI SGR and OSC 8 escapes from every painted
/// environment yields the exact plain text of its cells, and those cells say the
/// same as the ones of a terminal without color.
///
/// The bar of a meter is the one thing whose characters depend on color, so the
/// comparison between the two leaves out the cells it takes.
pub fn check_plain(doc: &Document) -> Result<(), String> {
    for env in ALL_ENVIRONMENTS {
        let theme = Theme::for_ground(env.ground);
        let options = TermOptions::new(env.width, &theme).glyphs(env.glyphs);
        let painted = render_document(doc, &options.color_depth(env.color_depth));
        let cells = render_plain(&painted);
        let painted_term = Terminal::new(
            env.width,
            theme,
            env.color_depth,
            env.glyphs,
            env.hyperlinks,
        );
        let stripped = strip_sgr(&painted_term.draw(doc));
        let exp_lines: Vec<&str> = cells.lines().map(str::trim_end).collect();
        let act_lines: Vec<&str> = stripped.lines().map(str::trim_end).collect();
        if exp_lines != act_lines {
            return Err(format!(
                "Plain guard failed in {}: stripping SGR/OSC changed text\nexpected: {exp_lines:?}\nactual:   {act_lines:?}",
                env.name
            ));
        }

        let colorless = render_document(doc, &options.color_depth(ColorDepth::Plain));
        check_color_changes_only_meters(&painted, &colorless)
            .map_err(|e| format!("Plain guard failed in {}: {e}", env.name))?;
    }
    Ok(())
}

fn check_color_changes_only_meters(painted: &CellGrid, colorless: &CellGrid) -> Result<(), String> {
    let expected = without_meter_bars(colorless, painted);
    let actual = without_meter_bars(painted, painted);
    if expected == actual {
        return Ok(());
    }
    Err(format!(
        "color changed what the cells say\nexpected: {expected:?}\nactual:   {actual:?}"
    ))
}

/// The text of `grid` with a space in each cell where `painted` has the bar of a
/// meter, which alone stands on these grounds.
fn without_meter_bars(grid: &CellGrid, painted: &CellGrid) -> String {
    let mut grid = grid.clone();
    for y in 0..painted.height() {
        for x in 0..painted.width() {
            let ground = painted.get(x, y).and_then(|cell| cell.style.bg);
            if matches!(
                ground,
                Some(CellBg::ToneFg(_) | CellBg::ToneSoft(_) | CellBg::Track)
            ) {
                grid.put_grapheme(x, y, " ", CellStyle::plain(), None);
            }
        }
    }
    render_plain(&grid)
}

/// Guard 4 (Facts): every significant alphanumeric token present in full
/// terminal output survives in both Markdown and HTML.
pub fn check_facts(specimen: &Specimen) -> Result<(), String> {
    let doc = (specimen.build)();
    let theme = Theme::dark();
    let grid = render_document(
        &doc,
        &TermOptions::new(120, &theme)
            .color_depth(ColorDepth::Plain)
            .glyphs(GlyphSet::Ascii),
    );
    let term_text = render_plain(&grid);
    let md_lower = surco_markdown::page(&doc).to_ascii_lowercase();
    let html_lower = surco_html::Page::new(&doc)
        .title(specimen.title)
        .render()
        .to_ascii_lowercase();

    for token in extract_fact_tokens(&term_text) {
        if !md_lower.contains(&token) {
            return Err(format!(
                "Facts guard failed on {}: token {token:?} from terminal cells missing in Markdown",
                specimen.id
            ));
        }
        if !html_lower.contains(&token) {
            return Err(format!(
                "Facts guard failed on {}: token {token:?} from terminal cells missing in HTML",
                specimen.id
            ));
        }
    }
    Ok(())
}

/// Guard 5 (Contrast): theme satisfies all nine WCAG AA/OKLCH invariants.
pub fn check_contrast(theme: &Theme) -> Result<(), String> {
    assert_wcag_aa_floors(theme).map_err(|e| format!("Contrast guard failed: {e}"))
}

/// Guard 6 (HTML Safety): static HTML output carries a valid CSP3 `<meta>`,
/// omits `frame-ancestors`, emits zero `data:` URIs and zero `href="file://`,
/// and assigns unique IDs to every inline SVG `<defs>` marker/pattern.
pub fn check_html_safety(doc: &Document, title: &str) -> Result<(), String> {
    let html = surco_html::Page::new(doc).title(title).render();
    if !html.contains("http-equiv=\"Content-Security-Policy\"") {
        return Err("HTML safety guard failed: missing CSP3 <meta> header".to_string());
    }
    if html.contains("frame-ancestors") {
        return Err("HTML safety guard failed: <meta> CSP must omit frame-ancestors".to_string());
    }
    let html_lower = html.to_ascii_lowercase();
    if html_lower.contains("href=\"data:")
        || html_lower.contains("src=\"data:")
        || html_lower.contains("url(data:")
        || html_lower.contains("url(\"data:")
        || html_lower.contains("url('data:")
    {
        return Err("HTML safety guard failed: emitted forbidden data: URI".to_string());
    }
    if html_lower.contains("href=\"file://") {
        return Err("HTML safety guard failed: leaked file:// href in HTML".to_string());
    }
    // Check uniqueness of every `id="s-svg-..."` inside SVG `<defs>`.
    let mut seen_ids = BTreeSet::new();
    let mut cursor = html.as_str();
    while let Some(pos) = cursor.find("id=\"s-svg-") {
        let rest = &cursor[pos + 4..];
        let Some(end) = rest.find('"') else {
            break;
        };
        let id = &rest[..end];
        if !seen_ids.insert(id.to_string()) {
            return Err(format!(
                "HTML safety guard failed: duplicate inline SVG id `{id}`"
            ));
        }
        cursor = &rest[end + 1..];
    }
    Ok(())
}

/// Runs all applicable document guards for a single [`Specimen`].
pub fn check_specimen_guards(specimen: &Specimen) -> Result<(), String> {
    let doc = (specimen.build)();
    check_ascii(&doc).map_err(|e| format!("{}: {e}", specimen.id))?;
    check_width(&doc).map_err(|e| format!("{}: {e}", specimen.id))?;
    check_plain(&doc).map_err(|e| format!("{}: {e}", specimen.id))?;
    check_facts(specimen)?;
    check_html_safety(&doc, specimen.title).map_err(|e| format!("{}: {e}", specimen.id))?;
    Ok(())
}

fn extract_words(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 2)
        .map(str::to_ascii_lowercase)
        .collect()
}

fn extract_fact_tokens(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '%'))
        .map(|w| w.trim_matches('.'))
        .filter(|w| {
            let has_alpha = w.chars().any(|c| c.is_ascii_alphabetic());
            let has_digit = w.chars().any(|c| c.is_ascii_digit());
            (has_alpha && w.len() >= 4)
                || (has_digit && (w.contains('.') || w.contains('%') || w.len() >= 3))
        })
        .map(str::to_ascii_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::doc::{Block, ProgressKind};
    use surco_core::meter::{Certainty, Meter, MeterBar};
    use surco_tokens::Tone;

    fn drawn(block: Block, color_depth: ColorDepth) -> CellGrid {
        let theme = Theme::dark();
        render_document(
            &Document::new().with(block),
            &TermOptions::new(60, &theme).color_depth(color_depth),
        )
    }

    fn meter() -> Block {
        let bar = MeterBar::new(2_500)
            .part(Certainty::Settled, 1_675)
            .part(Certainty::InProgress, 556);
        Block::Meter(Meter::new("Disk", "22.31 of 25 GB").bar(bar))
    }

    #[test]
    fn color_may_change_the_bar_of_a_meter() {
        let painted = drawn(meter(), ColorDepth::Truecolor);
        let colorless = drawn(meter(), ColorDepth::Plain);
        assert_ne!(render_plain(&painted), render_plain(&colorless));
        assert_eq!(
            check_color_changes_only_meters(&painted, &colorless),
            Ok(())
        );
    }

    #[test]
    fn color_may_not_change_the_words_of_a_meter() {
        let mut painted = drawn(meter(), ColorDepth::Truecolor);
        painted.put_grapheme(6, 0, "9", CellStyle::plain(), None);
        let colorless = drawn(meter(), ColorDepth::Plain);
        assert!(check_color_changes_only_meters(&painted, &colorless).is_err());
    }

    #[test]
    fn color_may_not_change_the_blocks_of_anything_else() {
        let progress = || Block::Progress {
            kind: ProgressKind::Bar {
                value: Some(0.5),
                label: String::from("tests"),
                tone: Tone::Accent,
            },
        };
        let mut painted = drawn(progress(), ColorDepth::Truecolor);
        let colorless = drawn(progress(), ColorDepth::Plain);
        assert_eq!(
            check_color_changes_only_meters(&painted, &colorless),
            Ok(())
        );
        painted.put_grapheme(10, 0, "░", CellStyle::plain().tone(Tone::Accent), None);
        assert!(check_color_changes_only_meters(&painted, &colorless).is_err());
    }
}
