use super::*;
use crate::text::{code_pairs, esc, line, title_words};
use surco_core::components::{
    Attention, Card, Checklist, ChoiceList, Code, Concern, Decision, DecisionOption, Diffstat,
    Evidence, Feed, FeedRow, Fields, FileRow, FindingList, FindingRow, Fix, Fold, Form, FormFoot,
    FormRow, FormStep, FormValue, Gist, Headline, Horizon, KeyList, Labelled, Legend, Marked,
    Meter, MoreFiles, Next, Note, Noted, Overlay, PathNote, Paths, Place, Problem, Prose, Refusal,
    Region, Said, SameAtAShell, Screen, Section, SegmentBar, Severity, Side, StatusMark, Table,
    Tally, Title, TypedAnswer, TypedRow, Whole, WordChoice, Wordmark,
};
use surco_core::diagram::{Diagram, Direction, Flowchart, Group, Link, Node, Shape, Stroke};
use surco_core::{Block, Doc, Element, Fill, Line, Mark, Surface, Tone};
use surco_tokens::{Rgb, Theme};

#[test]
fn default_title_is_surco_and_with_title_overrides_and_escapes() {
    let empty = Doc::new();
    let html = Html::new().draw(&empty);
    assert!(html.contains("<title>surco</title>"), "{html}");
    assert!(!html.to_ascii_lowercase().contains("yunta"), "{html}");

    let custom = Html::new()
        .with_title("My <script>Report</script> & 'Check'")
        .draw(&Doc::new().with(Headline::done("ignored")));
    assert!(
        custom.contains(
            "<title>My &lt;script&gt;Report&lt;/script&gt; &amp; &#39;Check&#39;</title>"
        ),
        "{custom}"
    );
}

#[test]
fn adaptive_and_custom_theme_stylesheets_emit_all_surco_tokens() {
    let adaptive = adaptive_token_stylesheet();
    assert!(adaptive.contains(":root{color-scheme:light;"), "{adaptive}");
    assert!(
        adaptive.contains("@media (prefers-color-scheme:dark){:root{color-scheme:dark;"),
        "{adaptive}"
    );
    assert!(adaptive.contains("--s-ground:#fbfaf6;"), "{adaptive}");
    assert!(adaptive.contains("--s-ground:#15131a;"), "{adaptive}");
    assert!(adaptive.contains("--s-kw:#93a9d7;"), "{adaptive}");
    assert!(adaptive.contains("--s-str:#c9b794;"), "{adaptive}");
    assert!(adaptive.contains("--s-num:#dca37f;"), "{adaptive}");
    assert!(adaptive.contains("--s-cmt:#6f6a73;"), "{adaptive}");
    assert!(adaptive.contains("--s-space-md:12px;"), "{adaptive}");
    assert!(adaptive.contains("--s-radius-lg:8px;"), "{adaptive}");
    assert!(adaptive.contains("--s-motion-fast:120ms;"), "{adaptive}");

    let custom_theme = Theme::dark()
        .with_tone(Tone::Done, Rgb(1, 2, 3))
        .with_fill(Fill::Tint, Rgb(4, 5, 6));
    let custom_css = token_stylesheet(&custom_theme);
    assert!(custom_css.contains("--s-done:#010203;"), "{custom_css}");
    assert!(custom_css.contains("--s-tint:#040506;"), "{custom_css}");
    assert!(!custom_css.contains("prefers-color-scheme"), "{custom_css}");

    let drawn = Html::new().with_theme(custom_theme).draw(&Doc::new());
    assert!(drawn.contains("--s-done:#010203;"), "{drawn}");
    assert!(!drawn.contains("prefers-color-scheme"), "{drawn}");
}

#[test]
fn esc_strips_control_chars_normalizes_newlines_and_escapes_quotes() {
    let raw = "a & b < c > \"d\" 'e'\r\nf\rg\x1b[31mh\x00i\x7fj";
    assert_eq!(
        esc(raw),
        "a &amp; b &lt; c &gt; &quot;d&quot; &#39;e&#39;\nf\ng[31mhij"
    );
}

#[test]
fn sanitize_url_blocks_dangerous_and_file_schemes_and_allows_safe_targets() {
    assert_eq!(
        sanitize_url("https://example.com/a?x=1&y=2"),
        Some("https://example.com/a?x=1&y=2".into())
    );
    assert_eq!(
        sanitize_url("http://localhost:8080/path"),
        Some("http://localhost:8080/path".into())
    );
    assert_eq!(
        sanitize_url("mailto:dev@example.com"),
        Some("mailto:dev@example.com".into())
    );
    assert_eq!(sanitize_url("#s-1"), Some("#s-1".into()));
    assert_eq!(sanitize_url("/docs/guide"), Some("/docs/guide".into()));
    assert_eq!(sanitize_url("./local.html"), Some("./local.html".into()));
    assert_eq!(
        sanitize_url("../parent.html"),
        Some("../parent.html".into())
    );

    for bad in [
        "",
        "   ",
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        "  javascript:alert(1)",
        "java\tscript:alert(1)",
        "java\nscript:alert(1)",
        "vbscript:msgbox(1)",
        "data:text/html,<script>alert(1)</script>",
        "file:///etc/passwd",
        "//evil.example/payload",
        "https://evil.com\"onclick=\"alert(1)",
        "https://evil.com'onfocus='alert(1)",
        "https://evil.com/<script>",
        "https://",
        "mailto:",
    ] {
        assert_eq!(sanitize_url(bad), None, "expected None for {bad:?}");
    }
}

#[test]
fn code_pairs_never_corrupts_href_attributes() {
    let titled = Line::new()
        .link(
            Tone::Plain,
            "https://example.com/docs",
            "`backticks` in link",
        )
        .plain(" and `code`");
    let rendered = title_words(&titled);
    assert_eq!(
        rendered,
        r#"<a href="https://example.com/docs"><code>backticks</code> in link</a> and <code>code</code>"#
    );

    // Unpaired backtick inside link stays isolated and does not pair across spans.
    let unpaired = Line::new()
        .link(Tone::Plain, "https://example.com/a", "foo`bar")
        .plain(" baz`qux");
    let rendered_unpaired = title_words(&unpaired);
    assert!(
        rendered_unpaired.contains(r#"<a href="https://example.com/a">foo`bar</a>"#),
        "{rendered_unpaired}"
    );
    assert_eq!(code_pairs("a `b` c `d"), "a <code>b</code> c `d");
}

#[test]
fn span_and_line_fills_render_cleanly() {
    let styled = Line::new()
        .push_filled(Tone::Done, Fill::Pill, "ready")
        .plain(" ")
        .push_filled(Tone::Strong, Fill::Tint, "selected")
        .filled(Fill::Selection);
    let rendered = line(&styled);
    assert!(
        rendered.contains(r#"<span class="fill-sel">"#),
        "{rendered}"
    );
    assert!(
        rendered.contains(r#"<span class="pill done">ready</span>"#),
        "{rendered}"
    );
    assert!(
        rendered.contains(r#"<span class="fill-tint"><b>selected</b></span>"#),
        "{rendered}"
    );
}

#[test]
fn toc_links_match_ids_and_empty_fold_withdraws() {
    let doc = Doc::new()
        .with(Headline::new(Mark::Done, "build", "passed"))
        .with(Section::new(Line::new().plain("Overview")).with(Prose::new("body 1")))
        .with(Fold::new(Section::new(Line::new().plain("Empty fold"))))
        .with(Section::new(Line::new().plain("Details")).with(Prose::new("body 2")));
    let body = Html::new().body(&doc);
    assert!(body.contains(r#"<nav class="toc""#), "{body}");
    assert!(toc_links_match_ids(&body), "{body}");
    assert!(!body.contains("Empty fold</a>"), "{body}");
    assert!(body.contains(r#"<p class="said">Empty fold</p>"#), "{body}");
}

#[test]
fn svg_diagram_renders_cycles_groups_and_fallbacks() {
    let mut chart = Flowchart::new(Direction::Left)
        .with_node(Node::new("a", "Start").with_shape(Shape::Round))
        .with_node(Node::new("b", "Check").with_shape(Shape::Decision))
        .with_node(Node::new("g", "Group <1>"))
        .with_node(Node::new("c", "Inner"))
        .with_group(Group::new(2, vec![3]))
        .with_link(Link::new(0, 1).with_stroke(Stroke::Thick).with_label("go"))
        .with_link(
            Link::new(1, 0)
                .with_stroke(Stroke::Dotted)
                .with_label("retry"),
        )
        .with_link(Link::new(1, 3).with_stroke(Stroke::Open));
    chart.add_node(Node::new("alone", "Standalone"));
    let drawn = diagram::diagram(&Diagram::from_flowchart(chart));
    assert!(drawn.contains(r#"<svg class="flow""#), "{drawn}");
    assert!(drawn.contains("Group &lt;1&gt;"), "{drawn}");
    assert!(drawn.contains(r#"class="thick""#), "{drawn}");
    assert!(drawn.contains(r#"class="dotted""#), "{drawn}");
    assert!(drawn.contains("Standalone"), "{drawn}");

    let fallback = diagram::diagram(&Diagram::of("sequenceDiagram\n  A->>B: <script>"));
    assert!(
        fallback.contains(r#"<pre class="lines">sequenceDiagram"#)
            && fallback.contains("&lt;script&gt;"),
        "{fallback}"
    );
    assert_eq!(diagram::diagram(&Diagram::of("   ")), "");
}

#[test]
fn unit_smoke_covers_remaining_blocks_and_elements() {
    let doc = Doc::new()
        .with(Title::named(Line::new().plain("t")))
        .with(SegmentBar::new([]))
        .with(Gist::new("g"))
        .with(Fields::new().push_if("k", "v"))
        .with(Labelled::new().row(Line::new().plain("l"), Some("v")))
        .with(Table::new(vec![]))
        .with(Evidence::new(vec!["out".into()]).whole(Whole::File {
            shown: "out.log".into(),
            path: std::path::PathBuf::from("/tmp/out.log"),
        }))
        .with(Said(vec!["s".into()]))
        .with(Paths {
            heading: "p".into(),
            paths: vec![PathNote {
                path: std::path::PathBuf::from("a.rs"),
                reason: None,
            }],
        })
        .with(
            Diffstat::new()
                .file(FileRow::new("a.rs", 1, 1).with_note("n"))
                .more(MoreFiles::new(1, 2, 3)),
        )
        .with(Block::Heading("h".into()))
        .with(Note::new("n"))
        .with(Block::Markdown(
            "# H\n- a\n1. b\n> q\n| p\n```css\nbody { color: red; }\n```".into(),
        ))
        .with(Marked::new(Mark::Done, ["m".into()]))
        .with(
            FindingList::new(vec![
                FindingRow::new(Mark::Failed, "err", "t").noted("note"),
            ])
            .more("more"),
        )
        .with(
            Problem::tagged(Severity::Warning, "w", "s")
                .at(Place::new("a.rs", 1, 1)
                    .with_source("x", 1)
                    .with_note("n")
                    .washed())
                .so("so")
                .fix(Fix::said("fix"))
                .help_item("h"),
        )
        .with(Refusal::new("r").detail("d"))
        .with(Concern::new("f", "s", Fix::said("fx")))
        .with(Checklist::aligned(vec![]).folded("ok"))
        .with(
            Decision::here(Default::default())
                .option(DecisionOption::new("x"))
                .otherwise("cmd", "do"),
        )
        .with(
            Card::decide("q")
                .with_block(Prose::new("b"))
                .verified("0 errors")
                .choice("a", "b"),
        )
        .with(TypedAnswer::new(
            Line::new().plain("a"),
            TypedRow::new("> "),
        ))
        .with(ChoiceList::empty())
        .with(WordChoice::new(["a".into()]))
        .with(
            Form::new()
                .row(FormRow::new(FormValue::Typed {
                    typed: TypedRow::new("> "),
                    placeholder: Some("p".into()),
                }))
                .foot(
                    FormFoot::new(Line::new().plain("f"))
                        .stroke(FormStep::new("s", StatusMark::new(Mark::Done, "d"))),
                ),
        )
        .with(Attention::elsewhere("ask"))
        .with(Noted::new(Mark::Done, "ok"))
        .with(Next::one("c", "g"))
        .with(SameAtAShell::new(["c".into()]))
        .with(Legend::new().key("q", "quit"))
        .with(KeyList::with_legend(Legend::new().key("q", "quit")))
        .with(Code::whole("a.html", None, "<div></div>").start_line(5))
        .with(
            Feed::new()
                .before(1)
                .row(FeedRow::about("s", Line::new().plain("l")))
                .after(1),
        )
        .with(Meter::new("1").bars([f64::NAN, 1.0]).waiting("1s", "w"))
        .with(
            Wordmark::new(["ab", "cd"], "surco")
                .version("0.1")
                .tagline("ui"),
        )
        .with(Horizon::new(Tone::Faint))
        .with(Element::Empty);

    let html = Html::new().draw(&doc);
    assert!(html.contains("default-src 'none'"));
    assert!(!html.contains('\x1b'));
    assert!(!html.contains("href=\"file://"));

    let screen_html = Html::new().screen(
        &Screen::new(Region::new(Doc::new()))
            .trail(["root"])
            .with_tally(Tally::Counted(Vec::new()))
            .side(Side::left(Region::new(Doc::new())))
            .overlay(Overlay::new("", Doc::new())),
    );
    assert!(screen_html.contains("nothing needs you"), "{screen_html}");
    assert!(!screen_html.contains("<h2></h2>"), "{screen_html}");

    let edge_only = Html::new().screen(&Screen::new(
        Region::new(Doc::new().with(Prose::new("body text"))).edge("edge_label_only"),
    ));
    assert!(
        edge_only.contains(r#"<h3><span class="edge">edge_label_only</span></h3>"#),
        "{edge_only}"
    );
    assert!(
        edge_only.contains(r#"<p class="prose">body text</p>"#),
        "{edge_only}"
    );

    let escaped_edge = Html::new().screen(&Screen::new(
        Region::new(Doc::new().with(Prose::new("body"))).edge("<script>x</script>"),
    ));
    assert!(
        escaped_edge
            .contains(r#"<h3><span class="edge">&lt;script&gt;x&lt;/script&gt;</span></h3>"#),
        "{escaped_edge}"
    );
}

#[test]
fn typed_row_separates_non_whitespace_prompt_from_placeholder_and_typed_text() {
    use surco_core::components::{CardBody, ChoiceRow, Choices, RoundRow};

    let answer_placeholder =
        TypedAnswer::new(Line::new().plain("User"), TypedRow::new("login")).placeholder("alice");
    let body_placeholder = Html::new().body(&Doc::new().with(answer_placeholder));
    assert!(
        body_placeholder
            .contains(r#"<span class="muted">login</span> <span class="faint">alice</span>"#),
        "{body_placeholder}"
    );

    let answer_empty_prompt =
        TypedAnswer::new(Line::new().plain("User"), TypedRow::new("")).placeholder("alice");
    let body_empty = Html::new().body(&Doc::new().with(answer_empty_prompt));
    assert!(
        body_empty.contains(r#"<span class="muted"></span><span class="faint">alice</span>"#),
        "{body_empty}"
    );

    let answer_spaced_prompt =
        TypedAnswer::new(Line::new().plain("User"), TypedRow::new("> ")).placeholder("alice");
    let body_spaced = Html::new().body(&Doc::new().with(answer_spaced_prompt));
    assert!(
        body_spaced.contains(r#"<span class="muted">&gt; </span><span class="faint">alice</span>"#),
        "{body_spaced}"
    );

    let form = Form::new().row(FormRow::new(FormValue::Typed {
        typed: TypedRow::new("host:"),
        placeholder: Some("localhost".into()),
    }));
    let body_form = Html::new().body(&Doc::new().with(form));
    assert!(
        body_form
            .contains(r#"<span class="muted">host:</span> <span class="faint">localhost</span>"#),
        "{body_form}"
    );

    let answer_typed = TypedAnswer::new(
        Line::new().plain("User"),
        TypedRow::new("login").before("alice"),
    );
    let body_typed = Html::new().body(&Doc::new().with(answer_typed));
    assert!(
        body_typed.contains(r#"<span class="muted">login</span> <code>alice</code>"#),
        "{body_typed}"
    );

    let card_saying = Card::new(
        "Confirm",
        CardBody::Saying {
            choices: Choices::new([ChoiceRow::new("ok")]),
            asks: "reason".into(),
            typed: TypedRow::new("why:").before("needed"),
            refused: None,
        },
    );
    let body_card = Html::new().body(&Doc::new().with(card_saying));
    assert!(
        body_card.contains(r#"<span class="muted">why:</span> <code>needed</code>"#),
        "{body_card}"
    );

    let card_round = Card::new(
        "Round",
        CardBody::Round(vec![RoundRow::typing(
            "User",
            TypedRow::new("login").before("bob"),
        )]),
    );
    let body_round = Html::new().body(&Doc::new().with(card_round));
    assert!(
        body_round.contains(r#"<span class="muted">login</span> <code>bob</code>"#),
        "{body_round}"
    );
}
