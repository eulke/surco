use std::collections::BTreeMap;

use surco_core::components::{
    Cell, Chosen, Code, Column, Concern, Decision, DecisionOption, Diffstat, Evidence, Fields,
    FileRow, Fix, Fold, Gist, Headline, Holds, Marked, MoreFiles, Prose, Row, Section, Table,
    Title,
};
use surco_core::{Block, Doc, Line, Mark, Surface, Tone};

use crate::{Description, Leaves, Markdown};

fn card() -> Fields {
    Fields::new()
        .push_literal("implies", "pkg/__init__.py")
        .push_literal("", "src/__tests__/catalog.test.ts")
        .push_literal(
            "changes",
            "crates/cli/src/commands/pack_audit.rs, docs/[slug]/a*b*.md",
        )
        .push_if(
            "keeps",
            "Pack commands accept `--global` only with `--run-tests`",
        )
}

#[test]
fn a_path_in_markdown_reads_as_the_path_and_words_keep_their_code() {
    let drawn = Markdown.draw(&Doc::new().with(card()));
    assert_eq!(
        drawn.lines().collect::<Vec<_>>(),
        [
            r"- implies: pkg/\_\_init\_\_.py  ",
            r"  src/\_\_tests\_\_/catalog.test.ts",
            r"- changes: crates/cli/src/commands/pack_audit.rs, docs/\[slug\]/a\*b\*.md",
            "- keeps: Pack commands accept `--global` only with `--run-tests`",
        ]
    );
}

#[test]
fn text_read_as_written_escapes_each_sign_markdown_would_read() {
    let names = Fields::new().push_literal("names", r"a\b `c` ~d~ <e> &f; snake_case _g_ h__i");
    assert_eq!(
        Markdown.draw(&Doc::new().with(names)),
        concat!(
            r"- names: a\\b \`c\` \~d\~ \<e> \&f; snake_case \_g\_ h__i",
            "\n"
        )
    );
}

fn section(title: &str, blocks: Vec<Block>) -> Section {
    Section {
        lead: None,
        title: Line::new().plain(title),
        blocks,
    }
}

fn card_fold() -> Fold {
    Fold(Section {
        lead: None,
        title: Line::new()
            .push(Tone::Strong, "T001")
            .plain(": Say `<b>` & go"),
        blocks: vec![Prose("inside".to_string()).into()],
    })
}

fn caution(items: &[&str]) -> Marked {
    Marked {
        mark: Mark::Caution,
        items: items.iter().map(|item| item.to_string()).collect(),
    }
}

fn option(id: &str, label: &str, tradeoff: &str) -> DecisionOption {
    DecisionOption {
        id: id.to_string(),
        label: Some(label.to_string()),
        tradeoff: Some(tradeoff.to_string()),
        asks: None,
    }
}

#[test]
fn a_file_heads_its_sections_under_its_title_and_a_description_under_the_forges() {
    let doc = Doc::new()
        .with(Headline::new(Mark::NeedsYou, "decision", "needs you"))
        .with(Title::named(Line::new().plain("t")))
        .with(section("s", vec![section("i", Vec::new()).into()]));
    assert_eq!(
        Markdown.draw(&doc),
        "# ◆ decision · needs you\n\n# t\n\n## s\n\n### i\n"
    );
    assert_eq!(
        Description::default().draw(&doc),
        "◆ **decision** · needs you\n\n## t\n\n## s\n\n### i\n"
    );
}

#[test]
fn a_fold_is_drawn_closed_under_a_summary_html_reads() {
    assert_eq!(
        Markdown.draw(&Doc::new().with(card_fold())),
        "<details>\n\n<summary><b>T001</b>: Say <code>&lt;b&gt;</code> &amp; go</summary>\n\ninside\n\n</details>\n"
    );
}

#[test]
fn a_caution_is_an_alert_outside_a_fold_and_an_item_inside_one() {
    let doc = Doc::new()
        .with(caution(&["a", "b"]))
        .with(Fold(section("card", vec![caution(&["c"]).into()])));
    assert_eq!(
        Markdown.draw(&doc),
        "> [!CAUTION]\n> - a\n> - b\n\n<details>\n\n<summary>card</summary>\n\n- ▲ c\n\n</details>\n"
    );
}

#[test]
fn a_decision_on_a_forge_is_a_table_of_answers_and_what_is_typed_elsewhere() {
    let decision = Decision {
        chosen: Chosen::OnTheForge {
            forge: "GitHub".to_string(),
            elsewhere: "on the machine".to_string(),
        },
        options: vec![
            option("approve", "approve it", "it passes"),
            option("close", "close it", "nothing runs"),
        ],
        otherwise: vec![("app resume x".to_string(), "reads it".to_string())],
    };
    assert_eq!(
        Markdown.draw(&Doc::new().with(decision)),
        concat!(
            "| answer | on GitHub | what happens |\n",
            "|---|---|---|\n",
            "| **approve** | approve it | it passes |\n",
            "| **close** | close it | nothing runs |\n",
            "\n",
            "on the machine\n",
            "\n",
            "- `app resume x`: reads it\n",
        )
    );
}

#[test]
fn a_decision_made_here_is_a_table_of_options_with_the_command_of_each() {
    let mut adjust = option("adjust", "Back to `plan`", "sends it back");
    adjust.asks = Some("what should change?".to_string());
    let commands = [
        ("approve", "app resolve-gate x approve"),
        ("adjust", "app resolve-gate x adjust --text \"<answer>\""),
    ]
    .into_iter()
    .map(|(id, command)| (id.to_string(), command.to_string()))
    .collect();
    let decision = Decision {
        chosen: Chosen::Here { commands },
        options: vec![
            option("approve", "On to `build`", "resolves this gate"),
            adjust,
        ],
        otherwise: vec![("app close x".to_string(), "closes it for good".to_string())],
    };
    assert_eq!(
        Markdown.draw(&Doc::new().with(decision)),
        concat!(
            "| option | what it does | what happens | command |\n",
            "|---|---|---|---|\n",
            "| **approve** | On to `build` | resolves this gate | `app resolve-gate x approve` |\n",
            "| **adjust** | Back to `plan` | sends it back<br>asks: what should change? | `app resolve-gate x adjust --text \"<answer>\"` |\n",
            "\n",
            "or\n",
            "\n",
            "- `app close x`: closes it for good\n",
        )
    );
}

#[test]
fn a_description_that_leaves_code_lines_out_keeps_what_is_said_around_them() {
    let doc = Doc::new()
        .with(Code::whole("a.rs", Some("what".to_string()), "fn a() {}"))
        .with(card_fold());
    let lean = Description {
        leaves: Leaves::CodeLines,
    };
    assert_eq!(
        lean.draw(&doc),
        "`a.rs`: what\n\n_1 line_\n\n<details>\n\n<summary><b>T001</b>: Say <code>&lt;b&gt;</code> &amp; go</summary>\n\ninside\n\n</details>\n"
    );
}

#[test]
fn a_description_that_leaves_folds_keeps_each_title_as_a_line() {
    let lean = Description {
        leaves: Leaves::Folds,
    };
    assert_eq!(
        lean.draw(&Doc::new().with(card_fold())),
        "**T001**: Say `<b>` & go\n"
    );
}

#[test]
fn plain_text_keeps_what_html_would_read_as_a_tag() {
    let doc = Doc::new()
        .with(Gist::new("Make Vec<T> generic"))
        .with(Prose("a `Vec<T>` stays code".to_string()))
        .with(section("T<x> for all", Vec::new()));
    assert_eq!(
        Markdown.draw(&doc),
        "Make Vec\\<T> generic.\n\na `Vec<T>` stays code\n\n## T\\<x> for all\n"
    );
}

#[test]
fn an_option_no_command_chooses_leaves_its_cell_empty() {
    let decision = Decision {
        chosen: Chosen::Here {
            commands: BTreeMap::new(),
        },
        options: vec![option("approve", "On to `build`", "resolves this gate")],
        otherwise: Vec::new(),
    };
    assert_eq!(
        Markdown.draw(&Doc::new().with(decision)),
        concat!(
            "| option | what it does | what happens | command |\n",
            "|---|---|---|---|\n",
            "| **approve** | On to `build` | resolves this gate |  |\n",
        )
    );
}

#[test]
fn words_keep_a_sign_html_would_read_as_a_tag_wherever_they_stand() {
    let table = Table {
        columns: vec![Column::new("task", Holds::Prose)],
        rows: vec![Row {
            mark: None,
            cells: vec![Cell::plain("Parse Vec<u8>")],
        }],
    };
    let decision = Decision {
        chosen: Chosen::Here {
            commands: BTreeMap::new(),
        },
        options: vec![DecisionOption {
            id: "approve".to_string(),
            label: Some("Keep Option<T>".to_string()),
            tradeoff: Some("returns Result<T>".to_string()),
            asks: Some("which <kind>?".to_string()),
        }],
        otherwise: Vec::new(),
    };
    let doc = Doc::new()
        .with(caution(&["risk: callers unwrap Option<String>"]))
        .with(Marked {
            mark: Mark::Absent,
            items: vec!["Vec<T> stays `Vec<T>`".to_string()],
        })
        .with(Fields::new().push_if("chose", "Return Option<String>"))
        .with(table)
        .with(decision);
    assert_eq!(
        Markdown.draw(&doc),
        concat!(
            "> [!CAUTION]\n",
            "> - risk: callers unwrap Option\\<String>\n",
            "\n",
            "- ◌ Vec\\<T> stays `Vec<T>`\n",
            "\n",
            "- chose: Return Option\\<String>\n",
            "\n",
            "| task |\n",
            "|---|\n",
            "| Parse Vec\\<u8> |\n",
            "\n",
            "| option | what it does | what happens | command |\n",
            "|---|---|---|---|\n",
            "| **approve** | Keep Option\\<T> | returns Result\\<T><br>asks: which \\<kind>? |  |\n",
        )
    );
}

#[test]
fn an_item_of_several_lines_stays_inside_its_alert_or_its_list_item() {
    let doc = Doc::new()
        .with(caution(&["risk: First.\n\nSecond."]))
        .with(Marked {
            mark: Mark::Absent,
            items: vec!["left out: one\ntwo".to_string()],
        });
    assert_eq!(
        Markdown.draw(&doc),
        concat!(
            "> [!CAUTION]\n",
            "> - risk: First.\n",
            ">\n",
            ">   Second.\n",
            "\n",
            "- ◌ left out: one\n",
            "  two\n",
        )
    );
}

#[test]
fn a_fence_a_markdown_block_leaves_open_is_closed_where_it_ends() {
    let doc = Doc::new()
        .with(Block::Markdown(
            "Intro.\n\n````rust\nlet a = \"```\";".to_string(),
        ))
        .with(Block::Markdown("~~~\nb\n~~~".to_string()))
        .with(Prose("after".to_string()));
    assert_eq!(
        Markdown.draw(&doc),
        "Intro.\n\n````rust\nlet a = \"```\";\n````\n\n~~~\nb\n~~~\n\nafter\n"
    );
}

#[test]
fn a_value_or_a_fact_of_several_lines_stays_inside_its_list_item() {
    let doc = Doc::new()
        .with(Fields::new().push_if("because", "It reads.\n\nIt holds."))
        .with(Concern {
            fact: "callers unwrap\n\nnone check".to_string(),
            so: "a panic".to_string(),
            fix: Fix::said("return a Result"),
        });
    assert_eq!(
        Markdown.draw(&doc),
        "- because: It reads.\n\n  It holds.\n\n\
         - ▲ callers unwrap\n\n  none check\n  - so: a panic\n  - fix: return a Result\n"
    );
}

#[test]
fn a_fence_around_quoted_or_pasted_text_outlasts_every_fence_in_it() {
    let quoted = Evidence {
        tail: ["expected:", "```rust", "fn main() {}", "```"]
            .map(str::to_string)
            .to_vec(),
        whole: None,
        kept: None,
    };
    let pasted = Concern {
        fact: "the hook is missing".to_string(),
        so: "nothing runs".to_string(),
        fix: Fix {
            said: "add it".to_string(),
            paste: ["```sh", "app run", "```"].map(str::to_string).to_vec(),
        },
    };
    assert_eq!(
        Markdown.draw(&Doc::new().with(quoted).with(pasted)),
        "````\nexpected:\n```rust\nfn main() {}\n```\n````\n\n\
         - ▲ the hook is missing\n  - so: nothing runs\n  - fix: add it\n\n\
         \x20   ````\n    ```sh\n    app run\n    ```\n    ````\n"
    );
}

#[test]
fn a_word_never_escapes_or_pairs_with_the_sign_written_after_it() {
    let line = Line::new()
        .push(Tone::Strong, "C:\\")
        .plain(" then ")
        .push(Tone::Strong, "a`")
        .plain(" x`<b>`y");
    assert_eq!(
        Markdown.draw(&Doc::new().with(Block::Lines(vec![line]))),
        "**C:\\\\** then **a\\`** x`<b>`y\n"
    );
}

#[test]
fn a_command_is_a_code_span_no_backtick_inside_it_closes() {
    let fields = Fields::new()
        .push_command("run", "echo `date` | wc")
        .push_command("then", "`ls`");
    assert_eq!(
        Markdown.draw(&Doc::new().with(fields)),
        "- run: ``echo `date` | wc``\n- then: `` `ls` ``\n"
    );
}

#[test]
fn a_change_is_a_table_and_what_the_rest_come_to() {
    let file = |path: &str, added, removed| FileRow::new(path, added, removed);
    let stat = Diffstat {
        files: vec![file("src/a|b.rs", 142, 38), file("logo.png", 0, 0)],
        more: Some(MoreFiles {
            files: 5,
            added: 123,
            removed: 16,
        }),
    };
    assert_eq!(
        Markdown.draw(&Doc::new().with(stat)),
        concat!(
            "| file | added | removed |\n",
            "|---|---|---|\n",
            r"| `src/a\|b.rs` | +142 | −38 |",
            "\n| `logo.png` |  |  |\n",
            "\n5 more files, +123 −16\n",
        )
    );
}

#[test]
fn typed_row_separates_non_whitespace_prompt_from_placeholder_and_typed_text() {
    use surco_core::components::{
        Card, CardBody, ChoiceRow, Choices, Form, FormRow, FormValue, Legend, RoundRow,
        TypedAnswer, TypedRow,
    };

    let answer_placeholder =
        TypedAnswer::new(Line::new().plain("User"), TypedRow::new("login")).placeholder("alice");
    assert_eq!(
        Markdown.draw(&Doc::new().with(answer_placeholder)),
        "User\n\nlogin _alice_\n"
    );

    let answer_empty_prompt =
        TypedAnswer::new(Line::new().plain("User"), TypedRow::new("")).placeholder("alice");
    assert_eq!(
        Markdown.draw(&Doc::new().with(answer_empty_prompt)),
        "User\n\n_alice_\n"
    );

    let answer_spaced_prompt =
        TypedAnswer::new(Line::new().plain("User"), TypedRow::new("> ")).placeholder("alice");
    assert_eq!(
        Markdown.draw(&Doc::new().with(answer_spaced_prompt)),
        "User\n\n> _alice_\n"
    );

    let form = Form::new().row(FormRow::new(FormValue::Typed {
        typed: TypedRow::new("host:"),
        placeholder: Some("localhost".into()),
    }));
    assert_eq!(Markdown.draw(&Doc::new().with(form)), "host: _localhost_\n");

    let answer_typed = TypedAnswer::new(
        Line::new().plain("User"),
        TypedRow::new("login").before("alice"),
    );
    assert_eq!(
        Markdown.draw(&Doc::new().with(answer_typed)),
        "User\n\nlogin alice\n"
    );

    let card_saying = Card::new(
        "Confirm",
        CardBody::Saying {
            choices: Choices::new([ChoiceRow::new("ok")]),
            asks: "reason".into(),
            typed: TypedRow::new("why:").before("needed"),
            refused: None,
        },
    )
    .legend(Legend::new());
    let drawn_card = Markdown.draw(&Doc::new().with(card_saying));
    assert!(drawn_card.contains("why: needed"), "{drawn_card}");

    let card_round = Card::new(
        "Round",
        CardBody::Round(vec![RoundRow::typing(
            "User",
            TypedRow::new("login").before("bob"),
        )]),
    );
    let drawn_round = Markdown.draw(&Doc::new().with(card_round));
    assert!(drawn_round.contains("login bob"), "{drawn_round}");
}
