use std::cell::Cell;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use surco_tokens::v2::{Density, Space, Syntax, Tone, TypeRole};

use super::*;

#[test]
fn nested_view_ctx_memo_preserves_transitive_deps_invalidates_on_env_or_heading_and_sweeps_stale() {
    let cache = MemoCache::new();
    let env = Env::default();
    let outer_calls = Cell::new(0usize);
    let inner_calls = Cell::new(0usize);

    // Frame 1: both outer and nested inner memos miss and evaluate cleanly (zero BorrowMutError).
    cache.begin_frame();
    let cx = ViewCtx::new(env, &cache);
    let tree1 = cx.memo("outer", 1, |outer_cx| {
        outer_calls.set(outer_calls.get() + 1);
        let inner = outer_cx.memo("inner", 10, |inner_cx| {
            inner_calls.set(inner_calls.get() + 1);
            Node::text(format!(
                "id={} vp={:?} h={}",
                inner_cx.scope(),
                inner_cx.env().viewport,
                inner_cx.heading_level().as_u8()
            ))
        });
        Node::column().with(inner)
    });
    cache.sweep();
    assert_eq!(outer_calls.get(), 1);
    assert_eq!(inner_calls.get(), 1);
    assert_eq!(cache.len(), 2);

    // Frame 2: same outer revision skips BOTH outer and inner closures, yet keeps
    // transitive inner dependency alive across sweep.
    cache.begin_frame();
    let cx2 = ViewCtx::new(env, &cache);
    let tree2 = cx2.memo("outer", 1, |_outer_cx| {
        outer_calls.set(outer_calls.get() + 1);
        Node::Empty
    });
    cache.sweep();
    assert_eq!(outer_calls.get(), 1, "outer cache hit must skip build()");
    assert_eq!(inner_calls.get(), 1, "inner must not re-run on outer hit");
    assert_eq!(tree1, tree2);
    assert_eq!(
        cache.len(),
        2,
        "transitive inner memo must survive outer hit sweep"
    );

    // Frame 3: bumping outer revision while keeping inner revision unchanged hits
    // the preserved inner entry without re-running inner's closure.
    cache.begin_frame();
    let cx3 = ViewCtx::new(env, &cache);
    let _tree3 = cx3.memo("outer", 2, |outer_cx| {
        outer_calls.set(outer_calls.get() + 1);
        outer_cx.memo("inner", 10, |_| {
            inner_calls.set(inner_calls.get() + 1);
            Node::text("should-hit-cache")
        })
    });
    cache.sweep();
    assert_eq!(outer_calls.get(), 2);
    assert_eq!(
        inner_calls.get(),
        1,
        "preserved inner entry must hit when outer bumps revision"
    );
    assert_eq!(cache.len(), 2);

    // Frame 4: changing Env invalidates the memo even when revision is unchanged.
    let compact_env = Env {
        viewport: ViewportClass::Compact,
        ..env
    };
    cache.begin_frame();
    let cx4 = ViewCtx::new(compact_env, &cache);
    let tree4 = cx4.memo("outer", 2, |outer_cx| {
        outer_calls.set(outer_calls.get() + 1);
        Node::text(format!("{:?}", outer_cx.env().viewport))
    });
    cache.sweep();
    assert_eq!(outer_calls.get(), 3, "Env change must invalidate memo");
    assert_eq!(
        cache.len(),
        1,
        "unused inner entry swept when no longer rendered"
    );
    let Node::Memo { child, .. } = &tree4 else {
        panic!("expected Memo");
    };
    assert_eq!(child.as_ref(), &Node::text("Compact"));

    // Frame 5: changing heading_level invalidates the memo even when env and revision match.
    cache.begin_frame();
    let cx5 = ViewCtx::new(compact_env, &cache).deeper_heading();
    let tree5 = cx5.memo("outer", 2, |outer_cx| {
        outer_calls.set(outer_calls.get() + 1);
        Node::text(format!("h={}", outer_cx.heading_level().as_u8()))
    });
    cache.sweep();
    assert_eq!(
        outer_calls.get(),
        4,
        "heading_level change must invalidate memo"
    );
    let Node::Memo { child, .. } = &tree5 else {
        panic!("expected Memo");
    };
    assert_eq!(child.as_ref(), &Node::text("h=2"));

    // Frame 6: rendering without touching any memos evicts all stale entries.
    cache.begin_frame();
    cache.sweep();
    assert!(cache.is_empty());
}

#[test]
fn node_and_shell_at_depth_filters_prunes_empty_containers_and_never_poisons_memo() {
    let cache = MemoCache::new();
    let cx = ViewCtx::new(Env::default(), &cache);
    let unchanged_memo = cx.memo("stable", 7, |_| Node::text("always-stable"));
    let Node::Memo {
        child: orig_stable_arc,
        ..
    } = &unchanged_memo
    else {
        panic!("expected Memo");
    };
    let orig_stable_arc = Arc::clone(orig_stable_arc);

    let mutated_memo = cx.memo("mixed", 9, |_| {
        Node::column()
            .with(Node::text("keep"))
            .with(Node::text("dig-inside-memo").depth(Depth::Dig))
    });

    let all_dig_stack = Node::column()
        .padding(Space::Md)
        .with(Node::text("only-dig-1").depth(Depth::Dig))
        .with(Node::text("only-dig-2").depth(Depth::Dig));

    let all_dig_grid = Node::Grid {
        columns: GridColumns::Fixed(2),
        gap: Space::Sm,
        items: vec![GridItem::new(Node::text("grid-dig").depth(Depth::Dig))],
    };

    let tabs = Node::Tabs {
        id: cx.id("tabs"),
        style: TabStyle::Underline,
        active: String::from("a"),
        tabs: vec![
            TabItem {
                id: cx.id("tab-a"),
                key: String::from("a"),
                label: Node::text("Overview"),
                badge: Some(Node::text("3").depth(Depth::Dig)),
                disabled: false,
            },
            TabItem {
                id: cx.id("tab-b"),
                key: String::from("b"),
                label: Node::text("Diagnostics").depth(Depth::Dig),
                badge: None,
                disabled: false,
            },
        ],
        panel: Box::new(Node::text("panel")),
    };

    let tree = Node::column()
        .with(Node::text("glance-ok").depth(Depth::Glance))
        .with(Node::text("full-only").depth(Depth::Full))
        .with(Node::Card {
            id: Some(cx.id("card")),
            surface: CardSurface::Bordered,
            padding: Space::Md,
            header: Some(Box::new(Node::text("hdr").depth(Depth::Glance))),
            body: Box::new(
                Node::column()
                    .with(Node::text("always"))
                    .with(Node::text("dig-only").depth(Depth::Dig)),
            ),
            footer: Some(Box::new(Node::text("dig-footer").depth(Depth::Dig))),
            interactive: false,
            selected: false,
            disabled: false,
        })
        .with(cx.memo("m", 1, |_| Node::text("memo-dig").depth(Depth::Dig)))
        .with(unchanged_memo)
        .with(mutated_memo)
        .with(all_dig_stack)
        .with(all_dig_grid)
        .with(tabs);

    let at_glance = tree.at_depth(Depth::Glance);
    let Node::Stack { children, .. } = &at_glance else {
        panic!("expected Stack");
    };
    // Surviving children: glance-ok, Card, unchanged_memo, unwrapped mutated_memo, Tabs.
    // Pruned: full-only, memo-dig, all_dig_stack (collapsed to Empty), all_dig_grid (collapsed).
    assert_eq!(children.len(), 5);
    assert_eq!(children[0].node, Node::text("glance-ok"));

    let Node::Card {
        header,
        body,
        footer,
        ..
    } = &children[1].node
    else {
        panic!("expected Card");
    };
    assert_eq!(header.as_deref(), Some(&Node::text("hdr")));
    assert!(footer.is_none(), "Dig footer must prune at Glance");
    let Node::Stack {
        children: body_kids,
        ..
    } = body.as_ref()
    else {
        panic!("expected inner Stack");
    };
    assert_eq!(body_kids.len(), 1);
    assert_eq!(body_kids[0].node, Node::text("always"));

    // Unchanged Memo keeps Memo wrapper and reuses Arc handle in O(1).
    let Node::Memo {
        id: stable_id,
        revision: stable_rev,
        child: stable_arc,
    } = &children[2].node
    else {
        panic!("unchanged Memo must remain Node::Memo");
    };
    assert_eq!(stable_id.as_str(), "stable");
    assert_eq!(*stable_rev, 7);
    assert!(
        Arc::ptr_eq(&orig_stable_arc, stable_arc),
        "unchanged Memo must reuse Arc without cloning subtree"
    );

    // Mutated Memo unwraps Node::Memo so host caches cannot be poisoned.
    assert!(
        !matches!(&children[3].node, Node::Memo { .. }),
        "mutated Memo must unwrap Node::Memo"
    );
    let Node::Stack {
        children: memo_kids,
        ..
    } = &children[3].node
    else {
        panic!("expected unwrapped Stack from mutated Memo");
    };
    assert_eq!(memo_kids.len(), 1);
    assert_eq!(memo_kids[0].node, Node::text("keep"));

    // Tabs pruned the Dig tab and cleared the Dig badge on the Glance tab.
    let Node::Tabs {
        tabs: filtered_tabs,
        ..
    } = &children[4].node
    else {
        panic!("expected Tabs");
    };
    assert_eq!(filtered_tabs.len(), 1);
    assert_eq!(filtered_tabs[0].key, "a");
    assert!(filtered_tabs[0].badge.is_none());

    // Shell::at_depth propagates depth filtering into header, panes, footer, and layers.
    let shell = Shell::new("App", Node::text("dig-main").depth(Depth::Dig))
        .header(Node::text("dig-header").depth(Depth::Dig))
        .left_pane(Pane::new(
            cx.id("nav"),
            Node::text("glance-nav").depth(Depth::Glance),
        ))
        .right_pane(Pane::new(
            cx.id("insp"),
            Node::text("dig-insp").depth(Depth::Dig),
        ))
        .footer(Node::text("glance-footer").depth(Depth::Glance))
        .push_layer(
            Layer::new(
                cx.id("dlg"),
                LayerKind::Dialog,
                Node::text("Title"),
                Node::text("dig-body").depth(Depth::Dig),
            )
            .footer(Node::text("dig-actions").depth(Depth::Dig)),
        );
    let filtered_shell = shell.at_depth(Depth::Glance);
    assert_eq!(filtered_shell.header, Some(Node::Empty));
    assert_eq!(filtered_shell.panes.primary.body, Node::Empty);
    assert_eq!(
        filtered_shell.panes.left.as_ref().map(|p| &p.body),
        Some(&Node::text("glance-nav"))
    );
    assert_eq!(
        filtered_shell.panes.right.as_ref().map(|p| &p.body),
        Some(&Node::Empty)
    );
    assert_eq!(filtered_shell.footer, Some(Node::text("glance-footer")));
    assert_eq!(filtered_shell.layers[0].body, Node::Empty);
    assert_eq!(filtered_shell.layers[0].footer, Some(Node::Empty));
}

#[test]
fn markdown_parse_handles_gfm_tables_code_tasks_blockquotes_and_strips_unsafe_links() {
    let src = "\
# Release Notes

See [Docs](https://surco.example/docs) and [XSS](javascript:alert(1)) and [Data](data:text/html,<script>) and **bold** `code` ~~old~~ *italic*.

| Metric | Value | Delta |
| :--- | :---: | ---: |
| WASM | `347 KiB` | -12% |
| P95 | **2.1ms** | +0% |

- [x] Ship tokens
- [ ] Ship hosts

> Nested quote
> with [safe](mailto:ops@surco.example)

```rust
fn main() {}
```

---
";
    let parsed = markdown::parse(src);
    let Node::Stack { children, .. } = parsed else {
        panic!("expected multi-block vertical Stack");
    };
    assert_eq!(children.len(), 7);

    // 1. Heading H1
    assert!(matches!(
        &children[0].node,
        Node::Heading {
            level: Some(HeadingLevel::H1),
            ..
        }
    ));

    // 2. Paragraph with safe https link + stripped javascript:/data: links + formatting
    let Node::Text { content, .. } = &children[1].node else {
        panic!("expected paragraph Text");
    };
    let links: Vec<&Link> = content
        .runs
        .iter()
        .filter_map(|r| r.link.as_ref())
        .collect();
    assert_eq!(
        links.len(),
        1,
        "only safe https:// link should survive; unsafe schemes must degrade to plain text"
    );
    assert_eq!(links[0].target(), Target::Web("https://surco.example/docs"));
    let plain = content.plain_text();
    assert!(plain.contains("XSS") && plain.contains("Data"));
    assert!(!plain.contains("javascript:") && !plain.contains("data:text/html"));
    assert!(content.runs.iter().any(|r| r.strong && r.text == "bold"));
    assert!(content.runs.iter().any(|r| r.code && r.text == "code"));
    assert!(
        content
            .runs
            .iter()
            .any(|r| r.strikethrough && r.text == "old")
    );
    assert!(
        content
            .runs
            .iter()
            .any(|r| r.emphasis && r.text == "italic")
    );

    // 3. GFM pipe table with Left / Center / Right alignments and 2 rows
    let Node::DataTable { columns, rows, .. } = &children[2].node else {
        panic!("expected DataTable");
    };
    assert_eq!(columns.len(), 3);
    assert_eq!(columns[0].align, ColumnAlign::Left);
    assert_eq!(columns[1].align, ColumnAlign::Center);
    assert_eq!(columns[2].align, ColumnAlign::Right);
    assert_eq!(rows.len(), 2);

    // 4. Task list with Checked & Unchecked Toggle checkboxes
    let Node::List { items, .. } = &children[3].node else {
        panic!("expected task List");
    };
    assert_eq!(items.len(), 2);
    assert!(matches!(
        &items[0].content,
        Node::Toggle {
            kind: ToggleKind::Checkbox,
            state: CheckState::Checked,
            ..
        }
    ));
    assert!(matches!(
        &items[1].content,
        Node::Toggle {
            kind: ToggleKind::Checkbox,
            state: CheckState::Unchecked,
            ..
        }
    ));

    // 5. Blockquote Card
    assert!(matches!(
        &children[4].node,
        Node::Card {
            surface: CardSurface::Subtle,
            ..
        }
    ));

    // 6. Fenced Rust CodeBlock
    let Node::CodeBlock {
        language,
        lines,
        copy_text,
        ..
    } = &children[5].node
    else {
        panic!("expected CodeBlock");
    };
    assert_eq!(language.as_deref(), Some("rust"));
    assert_eq!(lines.len(), 1);
    assert_eq!(copy_text.as_deref(), Some("fn main() {}"));

    // 7. Divider
    assert!(matches!(
        &children[6].node,
        Node::Divider {
            axis: Axis::Horizontal,
            ..
        }
    ));

    assert_eq!(markdown::parse(""), Node::Empty);
}

#[test]
fn markdown_edge_cases_utf8_escapes_commonmark_and_linear_time() {
    // Multi-byte UTF-8 after backslash inside emphasis/bold/code/tables must never panic.
    let utf8_em = markdown::parse_inline("*\\é* **\\🎉** `\\é` `\\` `C:\\`");
    assert!(utf8_em.runs.iter().any(|r| r.emphasis && r.text == "\\é"));
    assert!(utf8_em.runs.iter().any(|r| r.strong && r.text == "\\🎉"));
    assert!(utf8_em.runs.iter().any(|r| r.code && r.text == "\\é"));
    assert!(utf8_em.runs.iter().any(|r| r.code && r.text == "\\"));
    assert!(utf8_em.runs.iter().any(|r| r.code && r.text == "C:\\"));

    let utf8_table =
        markdown::parse("| \\é | **Title** | A \\| B |\n| --- | --- | --- |\n| 1 | 2 | 3 |");
    let Node::DataTable { columns, .. } = utf8_table else {
        panic!("expected DataTable for UTF-8/escaped table");
    };
    assert_eq!(columns[0].title, "\\é");
    assert_eq!(columns[1].title, "Title");
    assert_eq!(columns[2].title, "A | B");

    // ATX headings preserve trailing `#` when not preceded by whitespace (CommonMark §4.2).
    let headings = markdown::parse("# C#\n\n## F# ##\n\n### Title ###\n\n### ###");
    let Node::Stack { children, .. } = headings else {
        panic!("expected heading Stack");
    };
    let heading_text = |n: &Node| -> String {
        let Node::Heading { title, .. } = n else {
            panic!("expected Heading");
        };
        let Node::Text { content, .. } = title.as_ref() else {
            panic!("expected Text title");
        };
        content.plain_text()
    };
    assert_eq!(heading_text(&children[0].node), "C#");
    assert_eq!(heading_text(&children[1].node), "F#");
    assert_eq!(heading_text(&children[2].node), "Title");
    assert_eq!(heading_text(&children[3].node), "");

    // Paragraph containing a pipe followed by `---` must NOT become a table.
    let not_table = markdown::parse("Run `a | b`\n---");
    let Node::Stack { children, .. } = not_table else {
        panic!("expected paragraph + divider Stack");
    };
    assert_eq!(children.len(), 2);
    assert!(matches!(&children[0].node, Node::Text { .. }));
    assert!(matches!(&children[1].node, Node::Divider { .. }));

    // Balanced parentheses inside link URLs (e.g. Wikipedia URLs) stay intact.
    let wiki =
        markdown::parse_inline("[Rust](https://en.wikipedia.org/wiki/Rust_(programming_language))");
    let link = wiki
        .runs
        .iter()
        .find_map(|r| r.link.as_ref())
        .expect("expected balanced-paren link");
    assert_eq!(
        link.target(),
        Target::Web("https://en.wikipedia.org/wiki/Rust_(programming_language)")
    );

    // Intraword `__` and spaced `**` stay literal per CommonMark §6.2.
    let intraword = markdown::parse_inline("foo__bar__baz and a ** b ** c and (__ok__)");
    assert!(
        !intraword.runs.iter().any(|r| r.strong && r.text == "bar"),
        "intraword __ must not bold"
    );
    assert!(
        !intraword
            .runs
            .iter()
            .any(|r| r.strong && r.text.trim() == "b"),
        "whitespace-flanked ** must not bold"
    );
    assert!(
        intraword.runs.iter().any(|r| r.strong && r.text == "ok"),
        "punctuation-flanked __ must bold"
    );

    // Leading blank line in fenced code block is preserved in copy_text.
    let fenced_blank = markdown::parse("```text\n\nsecond\n```");
    let Node::CodeBlock {
        lines, copy_text, ..
    } = fenced_blank
    else {
        panic!("expected CodeBlock");
    };
    assert_eq!(lines.len(), 2);
    assert_eq!(copy_text.as_deref(), Some("\nsecond"));

    // Deeply nested blockquotes terminate at MAX_BLOCKQUOTE_DEPTH without looping.
    let deep_quote = "> ".repeat(40) + "deep";
    let quoted = markdown::parse(&deep_quote);
    assert!(matches!(quoted, Node::Card { .. }));

    // Adversarial unclosed inline inputs run in linear time without panic or DoS.
    let unclosed_brackets = "[a".repeat(20_000);
    assert_eq!(
        markdown::parse_inline(&unclosed_brackets)
            .plain_text()
            .len(),
        unclosed_brackets.len()
    );
    let unclosed_links = "[a](".repeat(10_000);
    assert_eq!(
        markdown::parse_inline(&unclosed_links).plain_text().len(),
        unclosed_links.len()
    );
    let unclosed_bold = "**a ".repeat(10_000);
    assert_eq!(
        markdown::parse_inline(&unclosed_bold).plain_text().len(),
        unclosed_bold.len()
    );
    let unclosed_under = " __a__x".repeat(10_000);
    assert_eq!(
        markdown::parse_inline(&unclosed_under).plain_text().len(),
        unclosed_under.len()
    );
}

#[test]
fn all_30_node_variants_are_distinct_cloneable_and_comparable() {
    let id = NodeId::new("root");
    let all_30: [Node; NODE_VARIANT_COUNT] = [
        Node::Empty,
        Node::column(),
        Node::Spacer,
        Node::Grid {
            columns: GridColumns::Fixed(2),
            gap: Space::Sm,
            items: vec![GridItem::new("a")],
        },
        Node::Split {
            id: id.child("split"),
            axis: Axis::Horizontal,
            ratio_percent: 30,
            collapse_below: ViewportClass::Medium,
            resizable: true,
            primary: Box::new(Node::text("left")),
            secondary: Box::new(Node::text("right")),
        },
        Node::Frame {
            max_width: Some(Measure::Viewport(ViewportClass::Expanded)),
            padding: Space::Md,
            drop_target: Some(DropTargetSpec {
                id: id.child("drop"),
                accept: vec![String::from(".json")],
                label: String::from("Drop JSON"),
            }),
            child: Box::new(Node::text("framed")),
        },
        Node::ScrollArea {
            id: id.child("scroll"),
            label: String::from("Logs"),
            anchor: ScrollAnchor::End,
            sticky_header: None,
            sticky_footer: None,
            child: Box::new(Node::text("row")),
        },
        Node::Divider {
            axis: Axis::Horizontal,
            label: None,
        },
        Node::Text {
            id: Some(id.child("txt")),
            role: TypeRole::Body,
            content: RichText::new().push_run(
                TextRun::plain("hi")
                    .bg(TextFill::Selected)
                    .syntax(Syntax::Keyword),
            ),
            wrap: WrapMode::Wrap,
        },
        Node::Heading {
            level: None,
            title: Box::new(Node::text("Title")),
            subtitle: None,
            trailing: None,
        },
        Node::Icon {
            icon: IconKind::Check,
            tone: Tone::Success,
            size: ControlSize::Md,
            label: None,
        },
        Node::Card {
            id: None,
            surface: CardSurface::Raised,
            padding: Space::Md,
            header: None,
            body: Box::new(Node::text("body")),
            footer: None,
            interactive: false,
            selected: false,
            disabled: false,
        },
        Node::Disclosure {
            id: id.child("disc"),
            open: false,
            summary: Box::new(Node::text("More")),
            body: Box::new(Node::text("Details")),
            disabled: false,
        },
        Node::Tabs {
            id: id.child("tabs"),
            style: TabStyle::Segmented,
            active: String::from("a"),
            tabs: vec![TabItem {
                id: id.child("tab-a"),
                key: String::from("a"),
                label: Node::text("A"),
                badge: None,
                disabled: false,
            }],
            panel: Box::new(Node::text("Panel A")),
        },
        Node::Callout {
            id: None,
            tone: Tone::Warning,
            icon: Some(IconKind::Warning),
            title: None,
            body: Box::new(Node::text("Careful")),
            actions: Vec::new(),
            dismissible: false,
        },
        Node::Button {
            id: id.child("btn"),
            variant: ButtonVariant::Solid,
            tone: Tone::Accent,
            size: ControlSize::Md,
            label: Box::new(Node::text("Run")),
            icon: Some(IconKind::Play),
            shortcut: Some(Shortcut::primary('r')),
            disabled: false,
            loading: false,
            hint: None,
        },
        Node::TextInput {
            id: id.child("input"),
            kind: InputKind::Password,
            label: String::from("Token"),
            value: String::from("secret"),
            selection: TextSelection::collapsed(6),
            placeholder: String::new(),
            field_meta: None,
            disabled: false,
            read_only: false,
            invalid: false,
            max_len: Some(64),
            clearable: false,
        },
        Node::Select {
            id: id.child("select"),
            label: String::from("Mode"),
            mode: SelectMode::Searchable,
            multiple: true,
            options: vec![SelectOption::new("fast", "Fast")],
            selected: vec![String::from("fast")],
            placeholder: None,
            filter: Some(String::new()),
            field_meta: None,
            disabled: false,
            invalid: false,
        },
        Node::Toggle {
            id: id.child("toggle"),
            kind: ToggleKind::Switch,
            state: CheckState::Indeterminate,
            label: Box::new(Node::text("Enable")),
            description: None,
            field_meta: None,
            disabled: false,
            invalid: true,
        },
        Node::Menu {
            id: id.child("menu"),
            label: String::from("Actions"),
            entries: vec![MenuEntry::Separator],
        },
        Node::Badge {
            variant: BadgeVariant::Soft,
            tone: Tone::Info,
            icon: None,
            dot: true,
            label: String::from("Beta"),
            remove_id: None,
        },
        Node::DataTable {
            id: id.child("table"),
            label: String::from("Runs"),
            columns: vec![TableColumn::new("id", "ID").sortable(true)],
            rows: vec![TableRow::new(vec![Node::text("1")])],
            virtual_window: Some(VirtualWindow::new(500, 0, Density::Default)),
            sticky_header: true,
            empty: None,
        },
        Node::List {
            id: id.child("list"),
            label: String::from("Items"),
            items: vec![ListItem::new(id.child("i0"), "one")],
            virtual_window: None,
            empty: None,
        },
        Node::Tree {
            id: id.child("tree"),
            label: String::from("Files"),
            nodes: vec![TreeNode {
                id: id.child("src"),
                label: Node::text("src"),
                icon: Some(IconKind::Folder),
                expanded: true,
                selected: false,
                children: Vec::new(),
            }],
        },
        Node::CodeBlock {
            id: id.child("code"),
            title: Some(String::from("main.rs")),
            caption: None,
            language: Some(String::from("rust")),
            copy_text: Some(String::from("fn main() {}")),
            lines: vec![CodeLine::new("fn main() {}").number(1)],
            virtual_window: None,
        },
        Node::Progress {
            kind: ProgressKind::Segmented {
                id: id.child("seg"),
                label: String::from("Checks"),
                denominator: 10,
                segments: vec![BarSegment {
                    id: Some(id.child("seg-pass")),
                    label: String::from("Passed"),
                    count: 10,
                    tone: Tone::Success,
                    selected: true,
                }],
                show_legend: true,
            },
        },
        Node::Chart(Box::new(ChartSpec::new(
            id.child("chart"),
            ChartKind::Bar {
                orientation: Axis::Vertical,
                mode: BarMode::Grouped,
            },
        ))),
        Node::FlowCanvas(Box::new(
            FlowSpec::new(id.child("flow"))
                .interactive(true)
                .node(FlowNode::new("a", "Start"))
                .node(FlowNode::new("b", "End"))
                .edge(FlowEdge::new("a", "b")),
        )),
        Node::AtDepth {
            depth: Depth::Full,
            child: Box::new(Node::text("detail")),
        },
        Node::Memo {
            id: id.child("memo"),
            revision: 1,
            child: Arc::new(Node::text("cached")),
        },
    ];

    let names: HashSet<&'static str> = all_30.iter().map(Node::variant_name).collect();
    assert_eq!(names.len(), NODE_VARIANT_COUNT);
    assert_eq!(all_30.clone(), all_30);
}

#[test]
fn composite_components_wire_field_meta_disabled_propagation_and_unique_icons() {
    let cache = MemoCache::new();
    let cx = ViewCtx::new(Env::default(), &cache);

    let make_btn = |name: &str| Node::Button {
        id: cx.id(name),
        variant: ButtonVariant::Outline,
        tone: Tone::Default,
        size: ControlSize::Md,
        label: Box::new(Node::text(name)),
        icon: None,
        shortcut: None,
        disabled: false,
        loading: false,
        hint: None,
    };

    // FormField links label/description/error IDs even through Frame/AtDepth/Memo/Stack wrappers.
    let wrapped_input = Node::Frame {
        max_width: None,
        padding: Space::None,
        drop_target: None,
        child: Box::new(cx.memo("memo-in", 1, |_| {
            Node::row()
                .with(Node::TextInput {
                    id: cx.id("email/input"),
                    kind: InputKind::Email,
                    label: String::from("Email"),
                    value: String::new(),
                    selection: TextSelection::collapsed(0),
                    placeholder: String::from("you@example.com"),
                    field_meta: None,
                    disabled: false,
                    read_only: false,
                    invalid: false,
                    max_len: None,
                    clearable: true,
                })
                .with(make_btn("verify"))
        })),
    };
    let field = FormField::new("email", "Email", wrapped_input)
        .required(true)
        .description("Used for alerts")
        .error("Email is required");

    let form_node = cx.render(&Form::new().disabled(true).field(cx.render(&field)));
    let Node::Stack {
        children: form_rows,
        ..
    } = form_node
    else {
        panic!("Form must render a Stack");
    };
    let Node::Stack {
        children: field_parts,
        ..
    } = &form_rows[0].node
    else {
        panic!("FormField must render a Stack");
    };
    let Node::Frame {
        child: frame_inner, ..
    } = &field_parts[1].node
    else {
        panic!("expected Frame wrapper");
    };
    // Memo was unwrapped when attach_field_meta mutated the inner control!
    let Node::Stack {
        children: row_kids, ..
    } = frame_inner.as_ref()
    else {
        panic!("expected unwrapped Stack inside Frame");
    };
    let Node::TextInput {
        field_meta,
        invalid,
        disabled,
        ..
    } = &row_kids[0].node
    else {
        panic!("expected inner TextInput");
    };
    let meta = field_meta
        .as_ref()
        .expect("FormField must attach FieldMeta through wrappers");
    assert_eq!(meta.labelled_by, Some(NodeId::new("email/label")));
    assert_eq!(
        meta.described_by,
        vec![NodeId::new("email/desc"), NodeId::new("email/error")]
    );
    assert!(meta.required);
    assert!(*invalid, "error text must mark inner control invalid");
    assert!(*disabled, "Form.disabled must propagate to inner controls");
    assert!(matches!(
        &row_kids[1].node,
        Node::Button { disabled: true, .. }
    ));

    // propagate_disabled reaches Menu, Heading.trailing, List/DataTable.empty, Disclosure.summary,
    // Callout.title, CodeLine.under, TreeNode.label, FlowCanvas.interactive, and unwraps Memo.
    let disabled_tree = propagate_disabled(
        Node::column()
            .with(Node::Menu {
                id: cx.id("m"),
                label: String::from("Menu"),
                entries: vec![MenuEntry::Group {
                    label: String::from("G"),
                    entries: vec![MenuEntry::Item {
                        id: cx.id("mi"),
                        label: String::from("Act"),
                        icon: None,
                        shortcut: None,
                        tone: Tone::Default,
                        disabled: false,
                        checked: None,
                    }],
                }],
            })
            .with(Node::Heading {
                level: None,
                title: Box::new(Node::text("H")),
                subtitle: None,
                trailing: Some(Box::new(make_btn("h-btn"))),
            })
            .with(Node::List {
                id: cx.id("lst"),
                label: String::from("L"),
                items: Vec::new(),
                virtual_window: None,
                empty: Some(Box::new(make_btn("lst-empty"))),
            })
            .with(Node::CodeBlock {
                id: cx.id("cb"),
                title: None,
                caption: None,
                language: None,
                copy_text: None,
                lines: vec![CodeLine {
                    under: Some(Box::new(make_btn("under-btn"))),
                    ..CodeLine::new("x")
                }],
                virtual_window: None,
            })
            .with(Node::Tree {
                id: cx.id("tr"),
                label: String::from("T"),
                nodes: vec![TreeNode {
                    id: cx.id("tn"),
                    label: make_btn("tree-btn"),
                    icon: None,
                    expanded: false,
                    selected: false,
                    children: Vec::new(),
                }],
            })
            .with(Node::FlowCanvas(Box::new(
                FlowSpec::new(cx.id("fl")).interactive(true),
            )))
            .with(cx.memo("memo-btn", 1, |_| make_btn("mb"))),
    );
    let Node::Stack {
        children: dis_kids, ..
    } = disabled_tree
    else {
        panic!("expected Stack");
    };
    let Node::Menu { entries, .. } = &dis_kids[0].node else {
        panic!("expected Menu");
    };
    let MenuEntry::Group {
        entries: g_entries, ..
    } = &entries[0]
    else {
        panic!("expected MenuEntry::Group");
    };
    assert!(matches!(
        &g_entries[0],
        MenuEntry::Item { disabled: true, .. }
    ));
    let Node::Heading { trailing, .. } = &dis_kids[1].node else {
        panic!("expected Heading");
    };
    assert!(matches!(
        trailing.as_deref(),
        Some(Node::Button { disabled: true, .. })
    ));
    let Node::List { empty, .. } = &dis_kids[2].node else {
        panic!("expected List");
    };
    assert!(matches!(
        empty.as_deref(),
        Some(Node::Button { disabled: true, .. })
    ));
    let Node::CodeBlock { lines, .. } = &dis_kids[3].node else {
        panic!("expected CodeBlock");
    };
    assert!(matches!(
        lines[0].under.as_deref(),
        Some(Node::Button { disabled: true, .. })
    ));
    let Node::Tree { nodes, .. } = &dis_kids[4].node else {
        panic!("expected Tree");
    };
    assert!(matches!(
        &nodes[0].label,
        Node::Button { disabled: true, .. }
    ));
    let Node::FlowCanvas(spec) = &dis_kids[5].node else {
        panic!("expected FlowCanvas");
    };
    assert!(!spec.interactive, "FlowCanvas must become non-interactive");
    assert!(
        matches!(&dis_kids[6].node, Node::Button { disabled: true, .. }),
        "propagate_disabled must unwrap Memo and disable inner control"
    );

    // Verify all 80 IconKind names are unique.
    let icon_names: HashSet<&'static str> = IconKind::ALL.iter().map(|i| i.name()).collect();
    assert_eq!(icon_names.len(), IconKind::ALL.len());
    assert_eq!(IconKind::ALL.len(), 80);

    // Structural assertions on remaining composite components.
    let kv_tbl = cx.render(&KeyValue::new(cx.id("kv"), "Facts").row("OS", "macOS"));
    assert!(matches!(kv_tbl, Node::DataTable { ref rows, .. } if rows.len() == 1));

    let kv_grid = cx.render(
        &KeyValue::new(cx.id("kvg"), "Grid")
            .layout(KeyValueLayout::Grid)
            .row("Arch", "arm64"),
    );
    assert!(matches!(kv_grid, Node::Grid { ref items, .. } if items.len() == 1));

    let copyable = cx.render(&Copyable::new(cx.id("cp"), "cargo xtask ci").copied(true));
    let Node::Card { body: cp_body, .. } = copyable else {
        panic!("Copyable must render a Card");
    };
    let Node::Stack {
        children: cp_kids, ..
    } = cp_body.as_ref()
    else {
        panic!("Copyable body must be a horizontal Stack");
    };
    assert_eq!(
        cp_kids.len(),
        2,
        "Copyable must have [Text(Grow(1)), Button] without redundant Spacer"
    );
    assert_eq!(cp_kids[0].flex, Flex::Grow(1));
    assert!(matches!(
        &cp_kids[1].node,
        Node::Button {
            tone: Tone::Success,
            icon: Some(IconKind::Check),
            ..
        }
    ));

    let bar = cx.render(&ActionBar::new().justify(Justify::End).item(make_btn("ok")));
    assert!(matches!(
        bar,
        Node::Stack {
            justify: Justify::End,
            ref children,
            ..
        } if children.len() == 1
    ));

    let shortcuts =
        cx.render(&ShortcutList::new(KeyLabelStyle::Apple).item(Shortcut::primary('k'), "Search"));
    let Node::Stack {
        children: sc_items, ..
    } = shortcuts
    else {
        panic!("ShortcutList must render a Stack");
    };
    let Node::Stack {
        children: pair_kids,
        ..
    } = &sc_items[0].node
    else {
        panic!("expected ShortcutList pair Stack");
    };
    assert!(matches!(
        &pair_kids[0].node,
        Node::Badge { label, .. } if label == "⌘K"
    ));

    let empty_state = cx.render(
        &EmptyState::new(IconKind::Search, "No results")
            .description("Try a broader query")
            .action(make_btn("reset")),
    );
    let Node::Stack {
        children: es_kids, ..
    } = empty_state
    else {
        panic!("EmptyState must render a Stack");
    };
    assert_eq!(es_kids.len(), 4);
    assert!(
        matches!(&es_kids[1].node, Node::Heading { level: None, .. }),
        "EmptyState heading must auto-rank via level: None"
    );

    let avatar = cx.render(&Avatar::initials("SR", Tone::Accent));
    assert!(matches!(
        avatar,
        Node::Badge {
            tone: Tone::Accent,
            ref label,
            ..
        } if label == "SR"
    ));

    let stat = cx.render(
        &StatCard::new(cx.id("stat"), "Latency", "2.1 ms")
            .delta("-14%", Tone::Success)
            .sparkline(vec![3.2, 2.8, 2.5, 2.1]),
    );
    let Node::Card {
        body: stat_body, ..
    } = stat
    else {
        panic!("StatCard must render a Card");
    };
    let Node::Stack {
        children: stat_kids,
        ..
    } = stat_body.as_ref()
    else {
        panic!("StatCard body must be a Stack");
    };
    assert_eq!(stat_kids.len(), 3);
    assert!(matches!(&stat_kids[2].node, Node::Chart(_)));
}

#[test]
fn session_drives_app_effects_mailbox_memo_prompt_and_safe_external_links() {
    struct CounterApp {
        count: u64,
        appearance_dark: bool,
    }

    enum Msg {
        Incremented(u64),
        LoopForever,
    }

    enum Eff {
        ComputeAdd(u64),
        ResendLoop,
    }

    impl App for CounterApp {
        type Message = Msg;
        type Effect = Eff;

        fn update(&mut self, input: Input<Self::Message>) -> Transition<Self::Effect> {
            match input {
                Input::Activate(id) if id.as_str() == "inc" => {
                    Transition::handled().with_effect(Eff::ComputeAdd(5))
                }
                Input::Activate(id) if id.as_str() == "toggle-theme" => {
                    self.appearance_dark = !self.appearance_dark;
                    let scheme = if self.appearance_dark {
                        ColorScheme::Dark
                    } else {
                        ColorScheme::Light
                    };
                    Transition::handled().with_host_effect(HostEffect::SetAppearance {
                        color_scheme: Some(scheme),
                        contrast: None,
                        density: None,
                    })
                }
                Input::Message(Msg::Incremented(delta)) => {
                    self.count += delta;
                    Transition::handled()
                }
                Input::Message(Msg::LoopForever) => {
                    self.count += 1;
                    Transition::handled().with_effect(Eff::ResendLoop)
                }
                Input::Closing(ClosingReason::Requested) => {
                    Transition::leave(ExitReason::Completed)
                }
                _ => Transition::ignored(),
            }
        }

        fn view(&self, cx: &ViewCtx<'_>) -> Shell {
            let body = cx.memo("counter", self.count, |_| {
                Node::text(format!("count={}", self.count))
            });
            Shell::new("Counter", body)
                .location(Location::replace("/counter"))
                .push_notice(Notice::new(cx.id("n1"), Tone::Info, "Ready"))
        }

        fn tick_interval(&self) -> Option<Duration> {
            Some(Duration::from_millis(250))
        }
    }

    struct SyncHandler;
    impl EffectHandler<CounterApp> for SyncHandler {
        fn handle(&mut self, effect: Eff, mailbox: &Mailbox<Msg>) {
            match effect {
                Eff::ComputeAdd(delta) => mailbox.send(Msg::Incremented(delta)),
                Eff::ResendLoop => mailbox.send(Msg::LoopForever),
            }
        }
    }

    let mut session = Session::new(
        CounterApp {
            count: 0,
            appearance_dark: true,
        },
        SyncHandler,
    );
    let woke = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let woke_clone = Arc::clone(&woke);
    session.mailbox().on_wake(move || {
        woke_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });

    assert_eq!(session.tick_interval(), Some(Duration::from_millis(250)));
    let out = session.step(Input::Activate(NodeId::new("inc")));
    assert!(out.handled);
    assert_eq!(woke.load(std::sync::atomic::Ordering::SeqCst), 1);
    let _ = session.drain_messages();
    assert_eq!(session.app().count, 5);

    // Runaway synchronous resend loop terminates cleanly at the drain round cap.
    session.mailbox().send(Msg::LoopForever);
    let _ = session.drain_messages();
    assert_eq!(
        session.app().count,
        5 + 32,
        "drain_messages must cap runaway feedback loops at 32 rounds"
    );
    // Clear leftover queued message before testing Leave.
    let _ = session.mailbox().drain();

    let out_theme = session.step(Input::Activate(NodeId::new("toggle-theme")));
    assert_eq!(
        out_theme.host_effects,
        vec![HostEffect::SetAppearance {
            color_scheme: Some(ColorScheme::Light),
            contrast: None,
            density: None,
        }]
    );

    let shell = session.view(&Env::default());
    assert_eq!(shell.title, "Counter");
    assert_eq!(shell.notices.len(), 1);
    assert_eq!(session.memo_cache().len(), 1);

    let _ = session.step(Input::Closing(ClosingReason::Requested));
    assert_eq!(session.exit_reason(), Some(ExitReason::Completed));
    let count_at_exit = session.app().count;
    session.mailbox().send(Msg::Incremented(99));
    let _ = session.drain_messages();
    assert_eq!(
        session.app().count,
        count_at_exit,
        "drain_messages must not dispatch messages after exit_reason is set"
    );

    // Safe external link validation (`https://` with non-empty host and `mailto:` only).
    assert!(
        HostEffect::open_external(Link::parse("https://surco.example").expect("https")).is_some()
    );
    assert!(
        HostEffect::open_external(Link::parse("HTTPS://SURCO.EXAMPLE/docs").expect("upper https"))
            .is_some()
    );
    assert!(
        HostEffect::open_external(Link::parse("mailto:ops@surco.example").expect("mailto"))
            .is_some()
    );
    assert!(
        HostEffect::open_external(Link::parse("https:///").expect("empty authority")).is_none()
    );
    assert!(
        HostEffect::open_external(Link::parse("https://?q=1").expect("query-only authority"))
            .is_none()
    );
    assert!(
        HostEffect::open_external(Link::parse("http://insecure.example").expect("http")).is_none()
    );
    assert!(HostEffect::open_external(Link::file("/etc/passwd")).is_none());
    assert!(HostEffect::open_external(Link::within("top")).is_none());

    // Inline Prompt contract test.
    struct ConfirmPrompt;
    impl Prompt for ConfirmPrompt {
        type Output = bool;

        fn update(&mut self, input: Input<()>) -> PromptStep<bool> {
            match input {
                Input::Activate(id) if id.as_str() == "yes" => PromptStep::Answered(true),
                Input::Key(s) if s.key == KeyCode::Escape => PromptStep::Cancelled,
                _ => PromptStep::Continue,
            }
        }

        fn view(&self, cx: &ViewCtx<'_>) -> Node {
            Node::text(format!("scope={}", cx.scope()))
        }

        fn initial_focus(&self) -> Option<NodeId> {
            Some(NodeId::new("yes"))
        }
    }
    let mut prompt = ConfirmPrompt;
    assert_eq!(prompt.initial_focus(), Some(NodeId::new("yes")));
    assert_eq!(
        prompt.update(Input::Focus(NodeId::new("yes"))),
        PromptStep::Continue
    );
    assert_eq!(
        prompt.update(Input::Activate(NodeId::new("yes"))),
        PromptStep::Answered(true)
    );
    assert_eq!(
        prompt.update(Input::Key(Shortcut::key(KeyCode::Escape))),
        PromptStep::Cancelled
    );
    let prompt_cache = MemoCache::new();
    assert_eq!(
        prompt.view(&ViewCtx::new(Env::default(), &prompt_cache)),
        Node::text("scope=")
    );
}

#[test]
fn node_id_location_viewport_shortcut_and_proportional_metrics_work_deterministically() {
    // NodeId normalizes consecutive and outer slashes cleanly.
    let norm = NodeId::new(" /runs//42/ ");
    assert_eq!(norm.as_str(), "runs/42");
    assert_eq!(norm.child(" //logs//tail/ ").as_str(), "runs/42/logs/tail");
    assert_eq!(norm.parent(), Some(NodeId::new("runs")));
    assert_eq!(NodeId::new("runs").parent(), Some(NodeId::root()));
    assert_eq!(NodeId::root().parent(), None);

    // ViewportClass breakpoints (graphical & terminal columns).
    assert_eq!(
        ViewportClass::from_logical_width(f32::NAN),
        ViewportClass::Compact
    );
    assert_eq!(
        ViewportClass::from_logical_width(639.9),
        ViewportClass::Compact
    );
    assert_eq!(
        ViewportClass::from_logical_width(640.0),
        ViewportClass::Medium
    );
    assert_eq!(
        ViewportClass::from_logical_width(1023.9),
        ViewportClass::Medium
    );
    assert_eq!(
        ViewportClass::from_logical_width(1024.0),
        ViewportClass::Expanded
    );
    assert_eq!(ViewportClass::from_columns(79), ViewportClass::Compact);
    assert_eq!(ViewportClass::from_columns(80), ViewportClass::Medium);
    assert_eq!(ViewportClass::from_columns(119), ViewportClass::Medium);
    assert_eq!(ViewportClass::from_columns(120), ViewportClass::Expanded);

    // Location parsing & formatting edge cases.
    let loc = Location::push("/runs/42?tab=logs&follow=1#tail");
    assert_eq!(loc.segments, vec!["runs", "42"]);
    assert_eq!(loc.query_param("tab"), Some("logs"));
    assert_eq!(loc.fragment.as_deref(), Some("tail"));
    assert!(!loc.replace);
    assert_eq!(loc.to_path_string(), "/runs/42?tab=logs&follow=1#tail");

    let empty_loc = Location::parse("");
    assert!(empty_loc.segments.is_empty());
    assert_eq!(empty_loc.to_path_string(), "/");
    let flag_loc = Location::parse("/a//b?flag&k=v#");
    assert_eq!(flag_loc.segments, vec!["a", "b"]);
    assert_eq!(flag_loc.query_param("flag"), Some(""));
    assert_eq!(flag_loc.fragment, None);
    assert_eq!(flag_loc.to_path_string(), "/a/b?flag&k=v");

    assert_eq!(
        Shortcut::primary('k').format_label(KeyLabelStyle::Standard),
        "Ctrl+K"
    );
    assert_eq!(
        Shortcut::primary('k').format_label(KeyLabelStyle::Apple),
        "⌘K"
    );
    assert_eq!(
        Shortcut::primary_shift('p').format_label(KeyLabelStyle::Apple),
        "⇧⌘P"
    );

    let metrics = DefaultProportionalMetrics::new();
    let (w_narrow, h) = metrics.measure_line("iiii", TypeRole::Body, 1.0);
    let (w_wide, _) = metrics.measure_line("MMMM", TypeRole::Body, 1.0);
    assert!(
        w_wide > w_narrow * 2.0,
        "proportional Sans must distinguish M vs i"
    );
    assert!((h - 21.0).abs() < 0.1);
    let (w_plain_e, _) = metrics.measure_line("e", TypeRole::Body, 1.0);
    let (w_combining_e, _) = metrics.measure_line("e\u{0301}", TypeRole::Body, 1.0);
    assert!(
        (w_plain_e - w_combining_e).abs() < 1e-4,
        "zero-width combining marks must not add horizontal advance"
    );
    let (w_nan_scale, h_nan_scale) = metrics.measure_line("abc", TypeRole::Body, f32::NAN);
    let (w_unit_scale, h_unit_scale) = metrics.measure_line("abc", TypeRole::Body, 1.0);
    assert!((w_nan_scale - w_unit_scale).abs() < 1e-4);
    assert!((h_nan_scale - h_unit_scale).abs() < 1e-4);
}
