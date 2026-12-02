//! Prompt goldens: `card`, `desk`, `choice_list`, `form`, `typed_answer`,
//! `word_choice`, and `finding_list` across terminal matrix, Markdown, and HTML.

use std::path::Path;

use surco_cli::{PaintExt, Terminal};
use surco_core::components::{Card, CardBody, ChoiceRow, Legend, Prose};
use surco_core::{Doc, Glyphs, Look, Motion, Paint, Surface, Width};
use surco_markdown::Markdown;
use surco_test::{ALL_ENVIRONMENTS, ENVIRONMENTS, GoldenSuite, RICH, fixtures};
use surco_web::Html;

fn suite() -> GoldenSuite {
    GoldenSuite::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("goldens"))
}

fn in_pane_drawn(card: &Card, glyphs: Glyphs, cells: usize, rows: usize) -> String {
    let look = Look {
        glyphs,
        paint: Paint::Plain,
        width: Width::exact(cells),
        motion: Motion::Moves,
    };
    Terminal::on(look)
        .draw_card(card, rows)
        .lines
        .iter()
        .map(|line| format!("{}\n", line.text()))
        .collect()
}

#[test]
fn card_goldens_match_on_every_surface() {
    let card_suite = suite().subdir("card");

    for (name, card) in [
        ("choosing", fixtures::card_choosing()),
        ("saying", fixtures::card_saying()),
        ("round", fixtures::card_round()),
    ] {
        let doc = Doc::new().with(card);
        card_suite.assert(format!("{name}.md"), &Markdown::new().draw(&doc));
        card_suite.assert(format!("{name}.html"), &Html::new().body(&doc));
        if name != "choosing" {
            for env in ALL_ENVIRONMENTS {
                card_suite.assert_terminal(&env, name, &Terminal::on(env.look()).draw(&doc));
            }
        }
    }

    // Choosing card rendered via Terminal::draw_card in 5-env matrix
    let choosing = fixtures::card_choosing();
    for env in ENVIRONMENTS.iter().chain(&RICH) {
        let drawn: String = Terminal::on(env.look())
            .draw_card(&choosing, usize::MAX)
            .lines
            .iter()
            .map(|line| format!("{}\n", env.paint.line(line)))
            .collect();
        card_suite.assert_terminal(env, "choosing", &drawn);
    }

    // Scope card at target pane sizes
    let scope = fixtures::card_scope();
    for (size, glyphs, cells, rows) in [
        ("unicode-120", Glyphs::Unicode, 84, 7),
        ("ascii-120", Glyphs::Ascii, 84, 7),
        ("unicode-80", Glyphs::Unicode, 78, 7),
        ("unicode-60", Glyphs::Unicode, 58, 6),
    ] {
        card_suite.assert(
            format!("scope.{size}.txt"),
            &in_pane_drawn(&scope, glyphs, cells, rows),
        );
    }

    // Round cards at target pane sizes
    for (name, card, [wide, narrow]) in [
        ("ask", fixtures::card_ask(), [24usize, 13usize]),
        ("ask-answered", fixtures::card_ask_answered(), [24, 13]),
        ("ask-refused", fixtures::card_ask_refused(), [26, 14]),
    ] {
        for (size, glyphs, cells, rows) in [
            ("unicode-120", Glyphs::Unicode, 110, wide),
            ("ascii-120", Glyphs::Ascii, 110, wide),
            ("unicode-80", Glyphs::Unicode, 78, narrow),
            ("unicode-60", Glyphs::Unicode, 58, 6),
        ] {
            card_suite.assert(
                format!("{name}.{size}.txt"),
                &in_pane_drawn(&card, glyphs, cells, rows),
            );
        }
    }

    // Card with embedded blocks + CardBadge::verified
    let verified_card = Card::decide("Apply safe fix?")
        .edge("fix 1 of 2 · safe")
        .about_line("crates/core/src/legacy.rs:14")
        .with_block(Prose::new("only used inside this module"))
        .verified("tree-sitter-rust: 0 errors")
        .choice_row(
            ChoiceRow::new("apply")
                .said("write edit")
                .cost("safe")
                .key("y"),
        )
        .choice("skip", "leave untouched")
        .legend(Legend::new().arrows("choose").key("enter", "confirm"));
    let doc = Doc::new().with(verified_card);
    assert!(Markdown::new().draw(&doc).contains("syntax verified"));
    assert!(Html::new().body(&doc).contains("syntax verified"));
    assert!(
        Terminal::on(ENVIRONMENTS[0].look())
            .draw(&doc)
            .contains("syntax verified")
    );
}

#[test]
fn desk_goldens_match_on_every_surface() {
    let desk_suite = suite().subdir("desk");
    let plan_doc = Doc::new().with(fixtures::desk_plan());
    desk_suite.assert_doc_matrix("plan", &plan_doc, &ALL_ENVIRONMENTS);

    let saying_doc = Doc::new().with(fixtures::desk_saying("keep the lock"));
    desk_suite.assert("saying.md", &Markdown::new().draw(&saying_doc));
    desk_suite.assert("saying.html", &Html::new().body(&saying_doc));
}

#[test]
fn choice_list_goldens_match_on_every_surface() {
    let cl_suite = suite().subdir("choice_list");
    let shapes_doc = Doc::new().with(fixtures::choice_list_shapes());
    cl_suite.assert_doc_matrix("shapes", &shapes_doc, &ALL_ENVIRONMENTS);

    let palette = fixtures::choice_list_palette();
    for (size, cells, rows) in [("unicode-80", 74usize, 13usize), ("unicode-60", 54, 7)] {
        let look = Look {
            glyphs: Glyphs::Unicode,
            paint: Paint::Plain,
            width: Width::exact(cells),
            motion: Motion::Moves,
        };
        let drawn: String = Terminal::on(look)
            .draw_choice_list(&palette, rows)
            .lines
            .iter()
            .map(|line| format!("{}\n", line.text()))
            .collect();
        cl_suite.assert(format!("palette.{size}.txt"), &drawn);
    }
}

#[test]
fn form_goldens_match_on_every_surface() {
    let form_suite = suite().subdir("form");
    for (case, form) in [
        ("new-run", fixtures::form_new_run()),
        ("an-input", fixtures::form_an_input()),
    ] {
        form_suite.assert_doc_matrix(case, &Doc::new().with(form), &ALL_ENVIRONMENTS);
    }
}

#[test]
fn typed_answer_goldens_match_on_every_surface() {
    let ta_suite = suite().subdir("typed_answer");
    for (case, answer) in [
        ("named", fixtures::typed_answer_named()),
        ("requested", fixtures::typed_answer_requested()),
    ] {
        ta_suite.assert_doc_matrix(case, &Doc::new().with(answer), &ALL_ENVIRONMENTS);
    }
}

#[test]
fn word_choice_goldens_match_on_every_surface() {
    let wc_suite = suite().subdir("word_choice");
    for (case, choice) in [
        ("modes", fixtures::word_choice_modes()),
        ("adapters", fixtures::word_choice_adapters()),
    ] {
        wc_suite.assert_doc_matrix(case, &Doc::new().with(choice), &ALL_ENVIRONMENTS);
    }
}

#[test]
fn finding_list_goldens_match_on_every_surface() {
    let fl_suite = suite().subdir("finding_list");
    let answered = fixtures::finding_list_answered();
    let answered_doc = Doc::new().with(answered.clone());
    fl_suite.assert("answered.md", &Markdown::new().draw(&answered_doc));
    fl_suite.assert("answered.html", &Html::new().body(&answered_doc));

    let regions = [84usize, 78, 58];
    for (case, list) in [
        ("posted", fixtures::finding_list_posted()),
        ("answered", answered),
    ] {
        let doc = Doc::new().with(list);
        for env in ENVIRONMENTS {
            let blocks: Vec<String> = regions
                .into_iter()
                .map(|cells| {
                    Terminal::on(env.exact_look(cells))
                        .lines(&doc)
                        .iter()
                        .map(|row| format!("{}\n", env.paint.line(row)))
                        .collect()
                })
                .collect();
            fl_suite.assert_terminal(&env, case, &blocks.join("\n"));
        }
    }

    // Also keep CardBody::Choosing import used cleanly
    let _ = CardBody::Round(Vec::new());
}
