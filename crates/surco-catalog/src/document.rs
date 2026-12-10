//! Document family stories.

use std::path::PathBuf;

use surco_core::components::{
    Code, Fold, Heading, Lines, Markdown, Marked, Note, PathNote, Paths, Prose, Rows, Said,
    Section, Title,
};
use surco_core::{Doc, Line, Mark, Tone};

use crate::story::{Family, Story, StoryKind};

pub fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "document/structure",
            title: "Title, Heading, Section, Fold, Prose, Note, Marked, Lines, Rows",
            family: Family::Document,
            source: "Doc::new().with(Title::named(...)).with(Section::new(...)).with(Fold::new(...))",
            pieces: &[
                "Title", "Heading", "Section", "Fold", "Prose", "Note", "Marked", "Lines", "Rows",
            ],
            exempt_facts: &[],
            kind: StoryKind::Document(structure_doc),
        },
        Story {
            id: "document/said-and-paths",
            title: "Said and Paths",
            family: Family::Document,
            source: "Doc::new().with(Said::new(...)).with(Paths::new(...))",
            pieces: &["Said", "Paths"],
            exempt_facts: &[],
            kind: StoryKind::Document(said_paths_doc),
        },
        Story {
            id: "document/code-annotated",
            title: "Code with diff anchors, marked lines, and embedded note",
            family: Family::Document,
            source: "Code::whole(\"src/greet.rs\", ...).with_line_numbers(...).mark_line(1).note_under(1, note)",
            pieces: &["Code"],
            exempt_facts: &[],
            kind: StoryKind::Document(code_doc),
        },
        Story {
            id: "document/markdown",
            title: "Markdown reader",
            family: Family::Document,
            source: "Markdown::new(\"## Summary\\n\\n- item one\\n- item two\")",
            pieces: &["Markdown"],
            exempt_facts: &[],
            kind: StoryKind::Document(markdown_doc),
        },
    ]
}

fn structure_doc() -> Doc {
    Doc::new()
        .with(Title::named(Line::new().push(Tone::Strong, "Release Guide")).fact("0.2.0"))
        .with(Heading::new("Overview"))
        .with(Prose::new(
            "Every piece renders across terminal cells, Markdown, and semantic boxes.",
        ))
        .with(Note::new("Keep each piece deterministic and pure."))
        .with(Marked::new(Mark::Done, ["All checks verified".to_string()]))
        .with(
            Section::new(Line::new().push(Tone::Strong, "Details"))
                .with(Lines::new(vec![
                    Line::new().plain("line one"),
                    Line::new().push(Tone::Muted, "line two"),
                ]))
                .with(Rows::new(vec![
                    Line::new().plain("row alpha"),
                    Line::new().plain("row beta"),
                ])),
        )
        .with(Fold::new(
            Section::new(Line::new().plain("Additional notes"))
                .with(Prose::new("Folded body stays accessible in every medium.")),
        ))
}

fn said_paths_doc() -> Doc {
    Doc::new()
        .with(Said::new(vec![
            "completed 3 checks in 0.4s without warnings".to_string(),
        ]))
        .with(Paths::new(
            "Changed files",
            vec![
                PathNote::new(PathBuf::from("crates/surco-core/src/lib.rs"))
                    .with_reason("public exports"),
                PathNote::new(PathBuf::from("crates/surco-web/src/style.rs"))
                    .with_reason("rem scale"),
            ],
        ))
}

fn code_doc() -> Doc {
    use surco_core::boxes::CodeLineRole;
    let source =
        "fn greet(name: &str) -> String {\n    let msg = format!(\"hello, {name}\");\n    msg\n}";
    let note = Doc::new().with(Note::new("Ensure `name` is trimmed before formatting."));
    let code = Code::whole("src/greet.rs", Some("modified".to_string()), source)
        .with_line_numbers([Some(10), Some(11), Some(12), None])
        .with_diff_anchor(0, Some(10), Some(10), CodeLineRole::Context)
        .with_diff_anchor(1, Some(11), Some(11), CodeLineRole::Added)
        .with_diff_anchor(2, None, Some(12), CodeLineRole::Added)
        .mark_line(1)
        .pick_line(1, "line-11")
        .note_under(1, note);
    Doc::new().with(code)
}

fn markdown_doc() -> Doc {
    Doc::new().with(Markdown::new(
        "## Summary\n\nA short paragraph with `inline code` and **emphasis**.\n\n- first item\n- second item\n\n> Quoted guidance stays clear.\n\n```rust\nlet total = 42;\n```",
    ))
}
