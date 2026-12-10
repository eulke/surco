//! Minimum-lightness WCAG 2.x AA contrast solver for Surco's dark and light palettes.
//!
//! For every token failing `assert_wcag_aa_floors`, searches along lightness
//! (blending monotonically toward white on dark ground or toward black on light
//! ground) for the closest RGB color satisfying `>= 4.5:1` for text tones and
//! `>= 3.0:1` for graphical strokes (`Tone::Faint`, `Page::focus`).

use surco_tokens::{Fill, Ground, Rgb, Syntax, Theme, Tone, assert_wcag_aa_floors, contrast};

fn blend(color: Rgb, toward: Rgb, t: f64) -> Rgb {
    let mix = |a: u8, b: u8| -> u8 {
        let v = (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round();
        v.clamp(0.0, 255.0) as u8
    };
    Rgb(
        mix(color.0, toward.0),
        mix(color.1, toward.1),
        mix(color.2, toward.2),
    )
}

fn solve_min_move(color: Rgb, ground: Ground, against: &[Rgb], floor: f64) -> Rgb {
    if against.iter().all(|&bg| contrast(color, bg) >= floor) {
        return color;
    }
    let toward = match ground {
        Ground::Dark => Rgb(255, 255, 255),
        Ground::Light => Rgb(0, 0, 0),
    };
    for step in 1..=1000 {
        let t = f64::from(step) / 1000.0;
        let candidate = blend(color, toward, t);
        if against.iter().all(|&bg| contrast(candidate, bg) >= floor) {
            return candidate;
        }
    }
    toward
}

pub fn solve_theme(mut theme: Theme) -> Theme {
    let ground = theme.ground;
    let pg = theme.page.ground;
    let text_bgs = [
        pg,
        theme.fills.tint,
        theme.fills.selection,
        theme.fills.code,
    ];
    let code_bgs = [pg, theme.fills.code];

    theme.tones.faint = solve_min_move(theme.tones.faint, ground, &[pg], 3.0);
    theme.tones.muted = solve_min_move(theme.tones.muted, ground, &text_bgs, 4.5);
    theme.tones.done = solve_min_move(theme.tones.done, ground, &text_bgs, 4.5);
    theme.tones.failed = solve_min_move(theme.tones.failed, ground, &text_bgs, 4.5);
    theme.tones.running = solve_min_move(theme.tones.running, ground, &text_bgs, 4.5);
    theme.tones.needs_you = solve_min_move(theme.tones.needs_you, ground, &text_bgs, 4.5);
    theme.tones.caution = solve_min_move(theme.tones.caution, ground, &text_bgs, 4.5);
    theme.tones.added = solve_min_move(
        theme.tones.added,
        ground,
        &[
            pg,
            theme.fills.tint,
            theme.fills.selection,
            theme.fills.code,
            theme.fills.added,
        ],
        4.5,
    );
    theme.tones.removed = solve_min_move(
        theme.tones.removed,
        ground,
        &[
            pg,
            theme.fills.tint,
            theme.fills.selection,
            theme.fills.code,
            theme.fills.removed,
        ],
        4.5,
    );

    theme.syntax.keyword = solve_min_move(theme.syntax.keyword, ground, &code_bgs, 4.5);
    theme.syntax.ty = solve_min_move(theme.syntax.ty, ground, &code_bgs, 4.5);
    theme.syntax.function = solve_min_move(theme.syntax.function, ground, &code_bgs, 4.5);
    theme.syntax.text = solve_min_move(theme.syntax.text, ground, &code_bgs, 4.5);
    theme.syntax.number = solve_min_move(theme.syntax.number, ground, &code_bgs, 4.5);
    theme.syntax.comment = solve_min_move(theme.syntax.comment, ground, &code_bgs, 4.5);
    theme.syntax.attribute = solve_min_move(theme.syntax.attribute, ground, &code_bgs, 4.5);
    theme.syntax.macro_name = solve_min_move(theme.syntax.macro_name, ground, &code_bgs, 4.5);
    theme
}

pub fn print_solution() {
    for (name, base) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let solved = solve_theme(base);
        println!("=== {name} palette WCAG AA swatches ===");
        let pairs: [(&str, Rgb, Rgb, Rgb); 18] = [
            (
                "tones.faint",
                base.tones.faint,
                solved.tones.faint,
                base.page.ground,
            ),
            (
                "tones.muted",
                base.tones.muted,
                solved.tones.muted,
                base.fills.code,
            ),
            (
                "tones.done",
                base.tones.done,
                solved.tones.done,
                base.fills.code,
            ),
            (
                "tones.failed",
                base.tones.failed,
                solved.tones.failed,
                base.fills.code,
            ),
            (
                "tones.running",
                base.tones.running,
                solved.tones.running,
                base.fills.code,
            ),
            (
                "tones.needs_you",
                base.tones.needs_you,
                solved.tones.needs_you,
                base.fills.code,
            ),
            (
                "tones.caution",
                base.tones.caution,
                solved.tones.caution,
                base.fills.code,
            ),
            (
                "tones.added",
                base.tones.added,
                solved.tones.added,
                base.fills.added,
            ),
            (
                "tones.removed",
                base.tones.removed,
                solved.tones.removed,
                base.fills.removed,
            ),
            (
                "syntax.keyword",
                base.syntax.keyword,
                solved.syntax.keyword,
                base.fills.code,
            ),
            (
                "syntax.ty",
                base.syntax.ty,
                solved.syntax.ty,
                base.fills.code,
            ),
            (
                "syntax.function",
                base.syntax.function,
                solved.syntax.function,
                base.fills.code,
            ),
            (
                "syntax.text",
                base.syntax.text,
                solved.syntax.text,
                base.fills.code,
            ),
            (
                "syntax.number",
                base.syntax.number,
                solved.syntax.number,
                base.fills.code,
            ),
            (
                "syntax.comment",
                base.syntax.comment,
                solved.syntax.comment,
                base.fills.code,
            ),
            (
                "syntax.attribute",
                base.syntax.attribute,
                solved.syntax.attribute,
                base.fills.code,
            ),
            (
                "syntax.macro_name",
                base.syntax.macro_name,
                solved.syntax.macro_name,
                base.fills.code,
            ),
            (
                "page.focus",
                base.page.focus,
                solved.page.focus,
                base.page.ground,
            ),
        ];
        for (label, before, after, ref_bg) in pairs {
            if before != after {
                println!(
                    "  {label:<18} {before} ({:.2}:1) -> {after} ({:.2}:1)  Rgb({}, {}, {})",
                    contrast(before, ref_bg),
                    contrast(after, ref_bg),
                    after.0,
                    after.1,
                    after.2,
                );
            }
        }
        let check = assert_wcag_aa_floors(&solved);
        println!("  strict AA check: {:?}", check);
        let _ = (Tone::Plain, Syntax::Comment, Fill::Code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solver_satisfies_strict_wcag_aa_on_both_grounds() {
        let dark = solve_theme(Theme::dark());
        let light = solve_theme(Theme::light());
        assert_eq!(assert_wcag_aa_floors(&dark), Ok(()));
        assert_eq!(assert_wcag_aa_floors(&light), Ok(()));
    }
}
