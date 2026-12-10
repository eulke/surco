//! Facts family stories.

use std::path::PathBuf;

use surco_core::components::{
    Cell, Check, Checklist, Column, Concern, Diffstat, Excerpt, Fields, FileRow, Fix, Found, Gist,
    Headline, Holds, Labelled, MoreFiles, Next, Place, Problem, Refusal, Row, SameAtAShell, Table,
    Whole,
};
use surco_core::{Doc, Line, Mark, Tone};

use crate::story::{Family, Story, StoryKind};

pub fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "facts/headline",
            title: "Headline",
            family: Family::Facts,
            source: "Headline::new(Mark::Done, \"release\", \"all checks passed\").edge(\"42s\")",
            pieces: &["Headline"],
            exempt_facts: &[],
            kind: StoryKind::Document(headline_doc),
        },
        Story {
            id: "facts/gist",
            title: "Gist",
            family: Family::Facts,
            source: "Gist::new(\"workspace ready / 9 crates verified\")",
            pieces: &["Gist"],
            exempt_facts: &[],
            kind: StoryKind::Document(gist_doc),
        },
        Story {
            id: "facts/fields",
            title: "Fields",
            family: Family::Facts,
            source: "Fields::new().push_if(\"branch\", \"main\").push_command(\"cmd\", \"cargo test\")",
            pieces: &["Fields"],
            exempt_facts: &[],
            kind: StoryKind::Document(fields_doc),
        },
        Story {
            id: "facts/labelled",
            title: "Labelled",
            family: Family::Facts,
            source: "Labelled::new(vec![LabelledRow::new(...)])",
            pieces: &["Labelled"],
            exempt_facts: &[],
            kind: StoryKind::Document(labelled_doc),
        },
        Story {
            id: "facts/table",
            title: "Table",
            family: Family::Facts,
            source: "Table::new(vec![Column::new(\"Crate\", Holds::Words), Column::new(\"Tests\", Holds::Count)])",
            pieces: &["Table"],
            exempt_facts: &[],
            kind: StoryKind::Document(table_doc),
        },
        Story {
            id: "facts/diffstat",
            title: "Diffstat",
            family: Family::Facts,
            source: "Diffstat::new().file(FileRow::new(\"src/lib.rs\", 42, 11))",
            pieces: &["Diffstat"],
            exempt_facts: &[],
            kind: StoryKind::Document(diffstat_doc),
        },
        Story {
            id: "facts/checklist",
            title: "Checklist",
            family: Family::Facts,
            source: "Checklist::new().check(Check::new(Found::Ok, \"fmt\", \"clean\"))",
            pieces: &["Checklist"],
            exempt_facts: &[],
            kind: StoryKind::Document(checklist_doc),
        },
        Story {
            id: "facts/problem",
            title: "Problem and Refusal",
            family: Family::Facts,
            source: "Problem::new(Severity::Error, \"manifest check failed\")",
            pieces: &["Problem", "Refusal"],
            exempt_facts: &[],
            kind: StoryKind::Document(problem_doc),
        },
        Story {
            id: "facts/concern",
            title: "Concern",
            family: Family::Facts,
            source: "Concern::new(\"lockfile differs from previous check\")",
            pieces: &["Concern"],
            exempt_facts: &[],
            kind: StoryKind::Document(concern_doc),
        },
        Story {
            id: "facts/next",
            title: "Next and SameAtAShell",
            family: Family::Facts,
            source: "Next::one(\"cargo test --workspace\", \"run workspace tests\")",
            pieces: &["Next", "SameAtAShell"],
            exempt_facts: &[],
            kind: StoryKind::Document(next_doc),
        },
        Story {
            id: "facts/excerpt",
            title: "Excerpt",
            family: Family::Facts,
            source: "Excerpt::new(vec![\"error[E0308]: mismatched types\".into()])",
            pieces: &["Excerpt"],
            exempt_facts: &[],
            kind: StoryKind::Document(excerpt_doc),
        },
    ]
}

fn headline_doc() -> Doc {
    Doc::new().with(
        Headline::new(Mark::Done, "release", "all checks passed")
            .fact("9 crates")
            .edge("42s"),
    )
}

fn gist_doc() -> Doc {
    Doc::new().with(Gist::new("workspace ready / 9 crates verified"))
}

fn fields_doc() -> Doc {
    Doc::new().with(
        Fields::new()
            .push_if("branch", "main")
            .push_literal("target", "x86_64-unknown-linux-musl")
            .push_command("check", "cargo test --workspace"),
    )
}

fn labelled_doc() -> Doc {
    Doc::new().with(
        Labelled::new()
            .row(Line::new().push(Tone::Muted, "elapsed"), Some("1.4s"))
            .row(Line::new().push(Tone::Muted, "artifacts"), Some("12 files")),
    )
}

fn table_doc() -> Doc {
    let mut table = Table::new(vec![
        Column::new("Crate", Holds::Words),
        Column::new("Role", Holds::Words),
        Column::new("Tests", Holds::Figure),
    ]);
    table.rows.push(Row::new(vec![
        Cell::plain("surco-tokens"),
        Cell::plain("Design tokens and WCAG floors"),
        Cell::plain("13"),
    ]));
    table.rows.push(Row::new(vec![
        Cell::plain("surco-core"),
        Cell::plain("Pieces, layout, prompts, diagrams"),
        Cell::plain("248"),
    ]));
    table.rows.push(Row::new(vec![
        Cell::plain("surco-tty"),
        Cell::plain("Unified terminal device and painter"),
        Cell::plain("10"),
    ]));
    Doc::new().with(table)
}

fn diffstat_doc() -> Doc {
    Doc::new().with(
        Diffstat::new()
            .file(FileRow::new("crates/surco-core/src/lib.rs", 42, 11))
            .file(FileRow::new("crates/surco-web/src/style.rs", 18, 4))
            .more(MoreFiles::new(1, 5, 2)),
    )
}

fn checklist_doc() -> Doc {
    let mut list = Checklist::new();
    list.checks.push(Check::new(Found::Holds, "fmt", "clean"));
    list.checks
        .push(Check::new(Found::Holds, "clippy", "zero warnings"));
    list.checks.push(
        Check::new(Found::Problem, "test", "1 assertion failed")
            .so("verify golden output")
            .fix(Fix::said("cargo test --workspace")),
    );
    list.checks
        .push(Check::new(Found::NotApplicable, "deny", "skipped offline"));
    Doc::new().with(list)
}

fn problem_doc() -> Doc {
    Doc::new()
        .with(
            Problem::error(
                "manifest check failed",
                Some(Place::new("crates/surco-core/Cargo.toml", 12, 1)),
            )
            .code("E001")
            .help_item("remove the disallowed dependency and re-run checks"),
        )
        .with(Problem::info("compilation cache warmed"))
        .with(Refusal::new("cannot publish workspace crate").with_detail("publish = false is set"))
}

fn concern_doc() -> Doc {
    Doc::new().with(Concern::new(
        "lockfile differs from previous check",
        "reproducible builds may drift",
        Fix::said("cargo update --locked"),
    ))
}

fn next_doc() -> Doc {
    Doc::new()
        .with(Next::one(
            "cargo test --workspace",
            "run full workspace test suite",
        ))
        .with(SameAtAShell::new(vec![
            "cargo fmt --all -- --check".to_string(),
            "cargo clippy --workspace --all-targets -- -D warnings".to_string(),
        ]))
}

fn excerpt_doc() -> Doc {
    Doc::new().with(
        Excerpt::new(vec![
            "error[E0308]: mismatched types".to_string(),
            "  --> src/lib.rs:14:9".to_string(),
        ])
        .whole(Whole::File {
            shown: "target/build.log".to_string(),
            path: PathBuf::from("target/build.log"),
        }),
    )
}
