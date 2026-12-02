//! Component goldens: exhaustive 46-Block & 14-Element coverage, catalog,
//! every-block, pointed, and the 5 new Surco golden categories (`elements`,
//! `wordmark`, `problem`, `code`, `segment_bar`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use surco_cli::{PaintExt, Terminal};
use surco_core::components::{
    Cell, Checklist, Column, Evidence, Fields, FindingList, FindingRow, Found, Headline, Holds,
    Next, Row, Table, Whole, Wordmark,
};
use surco_core::width::cell_width;
use surco_core::{
    Block, Doc, Element, Glyphs, Line, Look, Mark, Motion, Paint, Surface, Tone, Width,
};
use surco_markdown::Markdown;
use surco_test::{ALL_ENVIRONMENTS, ENVIRONMENTS, GoldenSuite, assert_golden, fixtures};
use surco_web::Html;

fn suite() -> GoldenSuite {
    GoldenSuite::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("goldens"))
}

macro_rules! block_kinds {
    ($($variant:ident => $name:literal),* $(,)?) => {
        fn block_kind_of(block: &Block) -> &'static str {
            match block {
                $(Block::$variant(_) => $name,)*
            }
        }

        const BLOCK_KINDS: &[&str] = &[$($name),*];
    };
}

block_kinds!(
    Headline => "headline",
    SegmentBar => "segment_bar",
    Gist => "gist",
    Fields => "fields",
    Labelled => "labelled",
    Table => "table",
    Evidence => "evidence",
    Said => "said",
    Paths => "paths",
    Diffstat => "diffstat",
    Title => "title",
    Heading => "heading",
    Section => "section",
    Fold => "fold",
    Prose => "prose",
    Note => "note",
    Markdown => "markdown",
    Marked => "marked",
    Findings => "findings",
    Problem => "problem",
    Refusal => "refusal",
    Concern => "concern",
    Checklist => "checklist",
    Lines => "lines",
    Rows => "rows",
    Decision => "decision",
    Card => "card",
    Desk => "desk",
    TypedAnswer => "typed_answer",
    ChoiceList => "choice_list",
    WordChoice => "word_choice",
    Form => "form",
    Survey => "survey",
    Attention => "attention",
    Noted => "noted",
    Next => "next",
    SameAtAShell => "same_at_a_shell",
    Legend => "legend",
    KeyList => "key_list",
    Diagram => "diagram",
    Code => "code",
    Feed => "feed",
    Meter => "meter",
    Wordmark => "wordmark",
    Horizon => "horizon",
    Element => "element",
);

macro_rules! element_kinds {
    ($($variant:ident { .. } => $name:literal),* $(,)?) => {
        fn element_kind_of(element: &Element) -> &'static str {
            match element {
                $(Element::$variant { .. } => $name,)*
            }
        }

        const ELEMENT_KINDS: &[&str] = &[$($name),*];
    };
}

element_kinds!(
    Empty { .. } => "empty",
    Text { .. } => "text",
    Spacer { .. } => "spacer",
    Divider { .. } => "divider",
    Badge { .. } => "badge",
    Pill { .. } => "pill",
    Bar { .. } => "bar",
    Sparkline { .. } => "sparkline",
    Tree { .. } => "tree",
    VStack { .. } => "vstack",
    HStack { .. } => "hstack",
    Grid { .. } => "grid",
    Split { .. } => "split",
    Panel { .. } => "panel",
);

fn collect_block_kinds(blocks: &[Block], seen: &mut BTreeSet<&'static str>) {
    for block in blocks {
        seen.insert(block_kind_of(block));
        match block {
            Block::Section(section) => collect_block_kinds(&section.blocks, seen),
            Block::Fold(fold) => collect_block_kinds(&fold.0.blocks, seen),
            Block::Card(card) => collect_block_kinds(&card.blocks, seen),
            _ => {}
        }
    }
}

fn collect_element_kinds(element: &Element, seen: &mut BTreeSet<&'static str>) {
    seen.insert(element_kind_of(element));
    match element {
        Element::VStack { children, .. }
        | Element::HStack { children, .. }
        | Element::Grid { children, .. } => {
            for child in children {
                collect_element_kinds(child, seen);
            }
        }
        Element::Split { left, right, .. } => {
            collect_element_kinds(left, seen);
            collect_element_kinds(right, seen);
        }
        Element::Panel { child, .. } => collect_element_kinds(child, seen),
        Element::Empty
        | Element::Text { .. }
        | Element::Spacer { .. }
        | Element::Divider { .. }
        | Element::Badge { .. }
        | Element::Pill { .. }
        | Element::Bar { .. }
        | Element::Sparkline { .. }
        | Element::Tree { .. } => {}
    }
}

#[test]
fn every_kind_of_block_and_element_stands_in_the_catalog() {
    let doc = fixtures::catalog();
    let mut seen_blocks = BTreeSet::new();
    collect_block_kinds(doc.blocks(), &mut seen_blocks);
    assert_eq!(BLOCK_KINDS.len(), 46);
    let missing_blocks: Vec<&str> = BLOCK_KINDS
        .iter()
        .copied()
        .filter(|k| !seen_blocks.contains(k))
        .collect();
    assert!(
        missing_blocks.is_empty(),
        "catalog missing Block variants: {}",
        missing_blocks.join(", ")
    );

    let mut seen_elements = BTreeSet::new();
    collect_element_kinds(&fixtures::all_14_elements(), &mut seen_elements);
    assert_eq!(ELEMENT_KINDS.len(), 14);
    let missing_elements: Vec<&str> = ELEMENT_KINDS
        .iter()
        .copied()
        .filter(|k| !seen_elements.contains(k))
        .collect();
    assert!(
        missing_elements.is_empty(),
        "all_14_elements missing Element variants: {}",
        missing_elements.join(", ")
    );
}

#[test]
fn catalog_matches_its_goldens_in_every_environment() {
    let doc = fixtures::catalog();
    let root = suite();
    root.assert("markdown/catalog.md", &Markdown::new().draw(&doc));
    root.assert("html/catalog.html", &Html::new().body(&doc));
    let components = root.subdir("components");
    for env in ALL_ENVIRONMENTS {
        let look = env.look();
        let drawn = Terminal::on(look).draw(&doc);
        for line in surco_cli::strip_sgr(&drawn).lines() {
            assert!(
                cell_width(line) <= look.width.cells(),
                "{}: line exceeds {} cells: {line}",
                env.name,
                look.width.cells()
            );
        }
        components.assert_terminal(&env, "catalog", &drawn);
    }
}

fn every_block_doc() -> Doc {
    let headline = Headline::new(Mark::NeedsYou, "run PLAN-1", "needs you on a decision");
    let fields = Fields::new()
        .push_if("progress", "0 of 2 steps done, 1 failed")
        .push_if("tokens", "20.2k spent, 3 past runs, median 18k tokens");
    let mut checks = Checklist::default();
    checks.push(Found::Problem, "lint", "exit 101");
    checks.push(Found::NotApplicable, "fix-lint", "not run");
    let tasks = Table {
        columns: vec![
            Column::new("step", Holds::Words),
            Column::new("task", Holds::Id),
            Column::new("proven by", Holds::Words),
            Column::new("", Holds::Rest),
        ],
        rows: vec![
            Row {
                mark: Some(Mark::Caution),
                cells: vec![
                    Cell::plain("1"),
                    Cell::plain("cli-global"),
                    Cell::toned(Tone::Caution, "no test runs its spec"),
                    Cell::plain("Global and project flags for every plugin command"),
                ],
            },
            Row {
                mark: None,
                cells: vec![
                    Cell::plain("2"),
                    Cell::plain("docs"),
                    Cell::plain("1 spec test"),
                    Cell::plain("The guide says where a plugin installs"),
                ],
            },
        ],
    };
    let next = Next {
        steps: vec![
            (
                "acme status PLAN-1".to_string(),
                "where it stands".to_string(),
            ),
            (
                "acme release close REL-1".to_string(),
                "closes it for good".to_string(),
            ),
        ],
    };
    let mut tail: Vec<String> = (1..=8).map(|n| format!("line {n}")).collect();
    tail.push(
        "error[E0425]: cannot find value `undefined_variable_name` in this scope, \
         reported at src/lib.rs:3:5 by the compiler"
            .to_string(),
    );
    let printed = Evidence {
        tail,
        whole: Some(Whole::File {
            shown: "~/.config/acme/runs/RUN-1/objects/9f2c".to_string(),
            path: PathBuf::from("/home/me/.config/acme/runs/RUN-1/objects/9f2c"),
        }),
        kept: None,
    };
    let findings = FindingList::new(vec![FindingRow::new(
        Mark::Failed,
        "error",
        "lint failed with exit 101",
    )]);

    Doc::new()
        .with(headline)
        .with(checks)
        .with(findings)
        .with(tasks)
        .with(printed)
        .with(fixtures::decision_here())
        .with(fields)
        .with(fixtures::feed_scrolled_back())
        .with(next)
}

#[test]
fn every_block_matches_its_goldens() {
    let doc = every_block_doc();
    let root = suite();
    root.assert("markdown/every-block.md", &Markdown::new().draw(&doc));
    let components = root.subdir("components");
    for env in ENVIRONMENTS {
        let drawn = Terminal::on(env.look()).draw(&doc);
        components.assert_terminal(&env, "every-block", &drawn);
    }
}

#[test]
fn pointed_row_and_neighbours_match_golden() {
    let env = ENVIRONMENTS[0];
    let glyphs = Glyphs::Unicode;
    let rows = [
        ("approve", "resolve the gate"),
        ("adjust", "back to `plan`, with what you say"),
        ("abort", "pause here; nothing runs"),
    ];
    let drawn: String = rows
        .iter()
        .enumerate()
        .map(|(at, (name, said))| {
            let pointed = at == 1;
            let name_tone = if pointed { Tone::Strong } else { Tone::Plain };
            let row = Line::pointed(pointed, glyphs)
                .push(name_tone, format!("{name:<9}"))
                .plain(*said);
            format!("{}\n", env.paint.line(&row))
        })
        .collect();
    suite()
        .subdir("components")
        .assert_terminal(&env, "pointed", &drawn);
}

#[test]
fn new_golden_elements_primitives_match_all_surfaces() {
    let doc = fixtures::elements_doc();
    let el_suite = suite().subdir("elements");
    el_suite.assert_doc_matrix("primitives", &doc, &ALL_ENVIRONMENTS);

    let standalone = Html::new().with_title("Elements").draw(&doc);
    assert!(standalone.contains("--s-"));
    assert!(standalone.contains("el-panel"));
    assert!(standalone.contains("el-split"));
    assert!(standalone.contains("el-tree"));
    el_suite.assert("standalone.html", &standalone);
}

#[test]
fn new_golden_wordmark_parameterized_matches_all_surfaces() {
    let wm_suite = suite().subdir("wordmark");
    let surco_doc = Doc::new().with(fixtures::wordmark_surco());
    wm_suite.assert_doc_matrix("surco-banner", &surco_doc, &ALL_ENVIRONMENTS);

    let kndo_doc = Doc::new().with(fixtures::wordmark_kndo());
    for env in ALL_ENVIRONMENTS {
        wm_suite.assert_terminal(
            &env,
            "kndo-compact",
            &Terminal::on(env.look()).draw(&kndo_doc),
        );
    }

    let wide_look = Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Plain,
        width: Width::exact(120),
        motion: Motion::Still,
    };
    wm_suite.assert(
        "surco-banner.unicode-120.txt",
        &Terminal::on(wide_look).draw(&surco_doc),
    );
    wm_suite.assert(
        "kndo-compact.unicode-120.txt",
        &Terminal::on(wide_look).draw(&kndo_doc),
    );

    // Narrow fallback verification
    let wm: Wordmark = fixtures::wordmark_surco();
    let narrow_19 = Look {
        width: Width::exact(19),
        ..wide_look
    };
    let lines_19 = Terminal::on(narrow_19).wordmark(&wm);
    assert_eq!(lines_19[0].text().trim(), "surco  0.1.0");
    let too_narrow = Look {
        width: Width::exact(4),
        ..wide_look
    };
    assert!(Terminal::on(too_narrow).wordmark(&wm).is_empty());
}

#[test]
fn new_golden_problem_evolved_matches_all_surfaces() {
    let doc = fixtures::problem_evolved_doc();
    let prob_suite = suite().subdir("problem");
    prob_suite.assert_doc_matrix("evolved", &doc, &ALL_ENVIRONMENTS);

    // Verify 24-bit dark & light goldens capture Fill::Code background wash
    let dark_txt = std::fs::read_to_string(prob_suite.path("evolved.truecolor-dark-100.txt"));
    if let Ok(text) = dark_txt {
        assert!(
            text.contains("␛[48;2;"),
            "missing Fill::Code wash in dark truecolor"
        );
    }
    let html_body = Html::new().body(&doc);
    assert!(html_body.contains("<code>cycle</code>"));
    assert!(html_body.contains("wash"));
    assert_golden(&prob_suite.path("evolved.html"), &html_body);
}

#[test]
fn new_golden_code_css_and_html_match_all_surfaces() {
    let code_suite = suite().subdir("code");
    for (case, snippet) in [
        ("css", fixtures::code_css()),
        ("html", fixtures::code_html()),
    ] {
        let doc = Doc::new().with(snippet);
        code_suite.assert_doc_matrix(case, &doc, &ALL_ENVIRONMENTS);
    }
}

#[test]
fn new_golden_segment_bar_matches_all_surfaces() {
    let doc = fixtures::segment_bar_doc();
    let seg_suite = suite().subdir("segment_bar");
    seg_suite.assert_doc_matrix("all", &doc, &ALL_ENVIRONMENTS);
}
