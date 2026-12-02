//! A diagram an author wrote, as each surface draws it: a file keeps the
//! Mermaid source as written, and a terminal draws what it can read of
//! it.

mod across;
mod down;
pub mod flowchart;
mod grid;
pub mod layer;
pub mod nest;
pub mod outline;
pub mod place;
pub mod split;

pub use flowchart::{Direction, Flowchart, Group, Link, Node, Shape, Stroke, flowchart};

use crate::glyphs::InAscii;

/// A diagram as an author wrote it, and the flowchart it reads as.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Diagram {
    /// The Mermaid source, as written.
    pub source: String,
    /// The flowchart it reads as; `None` for anything this does not read.
    pub chart: Option<Flowchart>,
}

impl Diagram {
    /// The diagram `source` writes.
    #[must_use]
    pub fn of(source: &str) -> Self {
        Diagram {
            source: source.to_string(),
            chart: flowchart(source),
        }
    }

    /// A drawing, left to right, of a box for each of `labels` and an arrow
    /// for each of `links`, from one box to another by their places. Its
    /// source is written here, each box named by its place, so no label is
    /// ever read as a word of the drawing's own.
    #[must_use]
    pub fn linked(labels: &[&str], links: &[(usize, usize)]) -> Self {
        let mut source = String::from("flowchart LR");
        for (at, label) in labels.iter().enumerate() {
            source.push_str(&format!("\n  n{at}[\"{}\"]", label.replace('"', "#quot;")));
        }
        for (from, to) in links {
            source.push_str(&format!("\n  n{from} --> n{to}"));
        }
        Diagram::of(&source)
    }

    /// A diagram built from a programmatic [`Flowchart`] AST, generating its
    /// Mermaid source automatically.
    #[must_use]
    pub fn from_flowchart(chart: Flowchart) -> Self {
        Diagram {
            source: chart.to_mermaid(),
            chart: Some(chart),
        }
    }

    /// A left-to-right linear chain of boxes (`n0 -> n1 -> ...`) built from
    /// `labels`. Returns an empty diagram when `labels` yields no items.
    #[must_use]
    pub fn chain(labels: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let mut chart = Flowchart::new(Direction::Right);
        for (idx, label) in labels.into_iter().enumerate() {
            chart.add_node(Node::new(format!("n{idx}"), label));
            if idx > 0 {
                chart.add_link(Link::new(idx - 1, idx));
            }
        }
        if chart.nodes.is_empty() {
            Diagram {
                source: String::new(),
                chart: None,
            }
        } else {
            Diagram::from_flowchart(chart)
        }
    }

    /// Closes a parsed flowchart into a cycle by linking the last node back to
    /// the first node (`n{last} -> n0`) when not already linked.
    #[must_use]
    pub fn cyclic(mut self) -> Self {
        if let Some(chart) = &mut self.chart
            && let Some(last) = chart.nodes.len().checked_sub(1)
        {
            let already_linked = chart
                .links
                .iter()
                .any(|link| link.from == last && link.to == 0);
            if !already_linked {
                chart.add_link(Link::new(last, 0));
                self.source = chart.to_mermaid();
            }
        }
        self
    }
}

impl InAscii for Diagram {
    fn in_ascii(&self) -> Self {
        Diagram {
            source: self.source.in_ascii(),
            chart: self.chart.in_ascii(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::split::{Part, parts};
    use super::*;
    use crate::glyphs::Glyphs;
    use crate::width::cell_width;

    /// Markdown with a paragraph, a flowchart in a list item, and a
    /// paragraph after it.
    const AUTHORED: &str = "The pipeline plans, then asks.\n\n- the flow:\n  ```mermaid\n  graph LR\n    plan -->|tasks| gate{Approve?}\n    gate -->|yes| build\n    gate -- no --> plan\n  ```\n\nThen it builds.";

    /// A chart written to read across, with a question and a link back.
    const LR: &str = "graph LR\n  plan[Write the plan] --> spec[Write its tests] --> gate{Approve?}\n  gate -->|yes| build[Build each task]\n  gate -->|no| plan";

    /// A chart written to read down, its question answered both ways.
    const DECIDED: &str = "graph TD\n  idea[Read the idea] --> clear{Is it clear?}\n  clear -->|yes| plan(Plan it)\n  clear -.->|no| ask[Ask a question]\n  ask ==> idea";

    /// A chart whose loop back carries a label longer than the box it
    /// reaches is wide.
    const LOOPED: &str = "graph LR\n  add[install --global] --> user[user config]\n  user --> find{a project checks config}\n  find -->|its own| project[project config]\n  find -->|none of its own| user";

    /// A group of two checks the build leads to: one of them goes on to a fix, and
    /// the group as a whole to the ship.
    const GROUPED: &str = "graph TD\n  build --> checks\n  subgraph checks[the checks]\n    lint\n    test\n  end\n  checks --> ship\n  lint -.-> fix";

    /// The same group, read across: a box a link reaches from outside, and one a
    /// link leaves from a node inside it.
    const GROUPED_ACROSS: &str = "graph LR\n  subgraph checks[the checks]\n    lint\n    test\n  end\n  build --> lint\n  checks --> ship\n  test -.-> fix";

    #[test]
    fn authored_markdown_reads_as_its_text_and_its_diagrams_in_order() {
        let read = parts(AUTHORED);
        assert_eq!(read.len(), 3, "{read:?}");
        assert_eq!(
            read[0],
            Part::Text("The pipeline plans, then asks.\n\n- the flow:".to_string())
        );
        let Part::Diagram(diagram) = &read[1] else {
            panic!("{read:?}");
        };
        assert!(
            diagram.source.starts_with("graph LR\n  plan -->|tasks|"),
            "{}",
            diagram.source
        );
        assert!(diagram.chart.is_some());
        assert_eq!(read[2], Part::Text("Then it builds.".to_string()));
    }

    #[test]
    fn split_handles_unclosed_mermaid_fence() {
        let read = parts("Intro\n```mermaid\ngraph TD\n  a --> b");
        assert_eq!(read.len(), 2);
        assert_eq!(read[0], Part::Text("Intro".to_string()));
        assert!(matches!(&read[1], Part::Diagram(d) if d.chart.is_some()));
    }

    #[test]
    fn a_chart_reads_as_one_line_per_chain_in_the_order_it_flows() {
        let chart = flowchart("graph LR\n plan -->|tasks| gate{Approve?}\n gate -->|yes| build\n gate -- no --> plan\n lone").unwrap();
        assert_eq!(
            outline::outline(&chart, Glyphs::Unicode),
            [
                "plan → (tasks) Approve?",
                "Approve? → (yes) build",
                "Approve? → (no) plan",
                "lone",
            ]
        );
        let open = flowchart("graph TD\n a --- b --> c").unwrap();
        assert_eq!(outline::outline(&open, Glyphs::Ascii), ["a -- b -> c"]);
    }

    #[test]
    fn diagram_linked_and_unrecognized_mermaid_behave_as_expected() {
        let linked = Diagram::linked(&["A \"1\"", "B"], &[(0, 1)]);
        let chart = linked.chart.as_ref().expect("parses linked chart");
        assert_eq!(chart.nodes[0].label, "A \"1\"");
        assert_eq!(chart.nodes[1].label, "B");
        assert_eq!(chart.links.len(), 1);

        let seq = Diagram::of("sequenceDiagram\n  A->>B: hi");
        assert!(seq.chart.is_none());
        assert!(seq.source.contains("A->>B: hi"));
    }

    #[test]
    fn place_drawn_respects_width_ascii_and_renders_cycles_groups_and_labels() {
        for (name, source, across) in [
            ("lr", LR, true),
            ("decided", DECIDED, false),
            ("looped", LOOPED, true),
            ("grouped", GROUPED, false),
            ("grouped-across", GROUPED_ACROSS, true),
        ] {
            let chart = flowchart(source).expect(name);
            for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
                let rows = place::drawn(&chart, across, 120, glyphs)
                    .unwrap_or_else(|| panic!("{name} should draw in 120 cells ({glyphs:?})"));
                assert!(!rows.is_empty(), "{name} produced empty drawing");
                for row in &rows {
                    assert!(cell_width(row) <= 120, "{name} exceeded 120 cells: {row:?}");
                    if glyphs == Glyphs::Ascii {
                        assert!(row.is_ascii(), "{name} non-ASCII row: {row:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn place_drawn_supports_edge_labels_self_loops_and_fallbacks() {
        let chart = Flowchart::new(Direction::Right)
            .with_node(Node::new("a", "parser.rs").with_shape(Shape::Round))
            .with_node(Node::new("b", "types.rs"))
            .with_link(
                Link::new(0, 1)
                    .with_stroke(Stroke::Dotted)
                    .with_label("type-only edge"),
            )
            .with_link(
                Link::new(1, 0)
                    .with_stroke(Stroke::Arrow)
                    .with_label("cycle"),
            );

        let diagram = Diagram::from_flowchart(chart.clone());
        assert_eq!(diagram.chart.as_ref(), Some(&chart));

        let rows_across =
            place::drawn(&chart, true, 100, Glyphs::Unicode).expect("should draw across");
        let joined = rows_across.join("\n");
        assert!(joined.contains("type-only edge"), "{joined}");
        assert!(joined.contains("cycle"), "{joined}");

        let rows_down = place::drawn(&chart, false, 100, Glyphs::Ascii).expect("should draw down");
        assert!(rows_down.join("\n").contains("type-only edge"));

        // Self-loop cycle
        let self_loop = flowchart("graph LR\n  a -->|again| a").unwrap();
        let rows =
            place::drawn(&self_loop, true, 80, Glyphs::Unicode).expect("self-loop should draw");
        assert!(
            rows.join("\n").contains("again"),
            "rows:\n{}",
            rows.join("\n")
        );

        // Width too narrow falls back to None
        assert_eq!(place::drawn(&chart, true, 10, Glyphs::Ascii), None);

        // Edge label longer than LABEL_CELLS (24) falls back to None
        let long_label = Flowchart::new(Direction::Right)
            .with_node(Node::new("a", "A"))
            .with_node(Node::new("b", "B"))
            .with_link(Link::new(0, 1).with_label("this edge label exceeds twenty four cells"));
        assert_eq!(place::drawn(&long_label, true, 120, Glyphs::Unicode), None);
        assert!(!outline::outline(&long_label, Glyphs::Ascii).is_empty());
    }

    #[test]
    fn diagram_and_parts_convert_to_ascii() {
        let chart = Flowchart::new(Direction::Right)
            .with_node(Node::new("a", "Café › Start"))
            .with_node(Node::new("b", "Señor — End"))
            .with_link(Link::new(0, 1).with_label("über"));
        let diagram = Diagram::from_flowchart(chart);
        let ascii = diagram.in_ascii();
        assert!(ascii.source.is_ascii(), "{}", ascii.source);
        let ascii_chart = ascii.chart.as_ref().expect("chart present");
        assert_eq!(ascii_chart.nodes[0].label, "Cafe :: Start");
        assert_eq!(ascii_chart.nodes[1].label, "Senor -- End");
        assert_eq!(ascii_chart.links[0].label.as_deref(), Some("uber"));

        let part = Part::Diagram(diagram);
        assert!(matches!(part.in_ascii(), Part::Diagram(d) if d.source.is_ascii()));
    }

    #[test]
    fn diagram_chain_and_cyclic_build_linear_and_closed_graphs() {
        let empty = Diagram::chain(std::iter::empty::<&str>()).cyclic();
        assert!(empty.chart.is_none());
        assert!(empty.source.is_empty());

        let linear = Diagram::chain(["invoice", "tax", "pricing"]);
        let Some(linear_chart) = linear.chart.as_ref() else {
            assert!(linear.chart.is_some());
            return;
        };
        assert_eq!(linear_chart.nodes.len(), 3);
        assert_eq!(linear_chart.links.len(), 2);
        assert_eq!(linear_chart.links[0].from, 0);
        assert_eq!(linear_chart.links[0].to, 1);
        assert_eq!(linear_chart.links[1].from, 1);
        assert_eq!(linear_chart.links[1].to, 2);

        let cycle = linear.cyclic();
        let Some(cycle_chart) = cycle.chart.as_ref() else {
            assert!(cycle.chart.is_some());
            return;
        };
        assert_eq!(cycle_chart.links.len(), 3);
        assert_eq!(cycle_chart.links[2].from, 2);
        assert_eq!(cycle_chart.links[2].to, 0);
        assert!(cycle.source.contains("n2 --> n0"));

        // Calling cyclic() again does not duplicate the closing edge.
        let idempotent = cycle.cyclic();
        let Some(idempotent_chart) = idempotent.chart.as_ref() else {
            assert!(idempotent.chart.is_some());
            return;
        };
        assert_eq!(idempotent_chart.links.len(), 3);
    }

    #[test]
    fn place_drawn_aligns_cjk_and_wide_utf8_within_width() {
        let single = Flowchart::new(Direction::Right).with_node(Node::new("a", "実装機能"));
        let rows = place::drawn(&single, true, 12, Glyphs::Unicode)
            .expect("CJK box should fit in exact width=12");
        assert_eq!(rows, ["┌──────────┐", "│ 実装機能 │", "└──────────┘"]);
        for row in &rows {
            assert!(cell_width(row) <= 12, "row exceeded width=12: {row:?}");
        }

        let linked = Flowchart::new(Direction::Right)
            .with_node(Node::new("a", "実装機能"))
            .with_node(Node::new("b", "テスト"))
            .with_link(Link::new(0, 1).with_label("確認"));
        for across in [true, false] {
            let rows = place::drawn(&linked, across, 40, Glyphs::Unicode)
                .expect("CJK linked chart should draw");
            let joined = rows.join("\n");
            assert!(joined.contains("実装機能"), "{joined}");
            assert!(joined.contains("テスト"), "{joined}");
            assert!(joined.contains("確認"), "{joined}");
            for row in &rows {
                assert!(cell_width(row) <= 40, "row exceeded width=40: {row:?}");
            }
        }

        for label in [
            "cafe\u{301}",
            "\u{2600}\u{fe0f}",
            "x\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}y",
        ] {
            let chart = Flowchart::new(Direction::Down).with_node(Node::new("n", label));
            let rows = place::drawn(&chart, false, 20, Glyphs::Unicode)
                .expect("cluster label should draw");
            assert_eq!(rows.len(), 3);
            assert_eq!(cell_width(&rows[0]), cell_width(&rows[1]), "{rows:?}");
            assert_eq!(cell_width(&rows[1]), cell_width(&rows[2]), "{rows:?}");
            assert!(cell_width(&rows[0]) <= 20, "{rows:?}");
        }

        let grouped = Flowchart::new(Direction::Right)
            .with_node(Node::new("g", "実装"))
            .with_node(Node::new("m", "項目"))
            .with_group(Group::new(0, vec![1]));
        for across in [true, false] {
            let rows =
                place::drawn(&grouped, across, 20, Glyphs::Unicode).expect("CJK group should draw");
            assert_eq!(
                cell_width(rows.first().unwrap()),
                cell_width(rows.last().unwrap())
            );
            for row in &rows {
                assert!(cell_width(row) <= 20, "group row exceeded width: {row:?}");
                if !row.is_empty() {
                    assert_eq!(cell_width(row), cell_width(&rows[0]), "{rows:?}");
                }
            }
        }
    }

    #[test]
    fn place_drawn_aligns_fitzpatrick_skin_tone_emoji_and_zwj_sequences() {
        let woman = Flowchart::new(Direction::Down).with_node(Node::new("n", "\u{1f469}\u{1f3fd}"));
        assert_eq!(
            place::drawn(&woman, false, 6, Glyphs::Unicode),
            Some(vec![
                "┌────┐".to_string(),
                "│ 👩🏽 │".to_string(),
                "└────┘".to_string(),
            ])
        );

        for label in ["\u{1f469}\u{1f3fd}", "\u{1f469}\u{1f3fd}\u{200d}\u{1f680}"] {
            let chart = Flowchart::new(Direction::Down).with_node(Node::new("n", label));
            for across in [true, false] {
                let rows = place::drawn(&chart, across, 6, Glyphs::Unicode)
                    .expect("skin-tone emoji node should draw in width=6");
                assert_eq!(rows.len(), 3, "{rows:?}");
                assert_eq!(rows[0], "┌────┐");
                assert_eq!(rows[2], "└────┘");
                assert!(
                    rows[1].starts_with("│ ") && rows[1].ends_with(" │"),
                    "{rows:?}"
                );
                for row in &rows {
                    assert_eq!(cell_width(row), 6, "{rows:?}");
                    assert!(cell_width(row) <= 6, "{rows:?}");
                }
            }
        }
    }
}
