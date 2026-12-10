use super::{Ends, Family, Nest};
use crate::diagram::{Direction, Edge, Flowchart, Group, Node, flowchart, layer, outline, place};
use crate::glyphs::Glyphs;

/// Each label of `nest`'s chart, in its order.
fn labels(nest: &Nest) -> Vec<&str> {
    nest.chart
        .nodes
        .iter()
        .map(|node| node.label.as_str())
        .collect()
}

/// Each link of `nest`'s chart, by its labels.
fn links(nest: &Nest) -> Vec<(&str, &str)> {
    let label = |at: usize| nest.chart.nodes[at].label.as_str();
    nest.chart
        .edges
        .iter()
        .map(|link| (label(link.from), label(link.to)))
        .collect()
}

/// Outside the group, it is one node: the links to and from it are the outside
/// chart's, and a link from a node it holds leaves the group from that node.
#[test]
fn a_group_is_one_node_outside_and_its_chart_inside() {
    let chart = flowchart(
        "graph TD\n build\n subgraph checks\n lint\n test\n end\n fix\n ship\n build --> checks\n checks --> ship\n lint -.-> fix",
    )
    .unwrap();
    let nest = Nest::of(&chart).unwrap();
    assert_eq!(labels(&nest), ["build", "checks", "fix", "ship"]);
    assert_eq!(
        links(&nest),
        [("build", "checks"), ("checks", "ship"), ("checks", "fix")]
    );
    assert_eq!(
        nest.ends,
        [
            Ends::default(),
            Ends::default(),
            Ends {
                from: Some(0),
                to: None
            }
        ]
    );
    let inner = nest.inner[1].as_ref().expect("the group's chart");
    assert_eq!(labels(inner), ["lint", "test"]);
    assert!(inner.chart.edges.is_empty());
    assert!(nest.inner[0].is_none() && nest.inner[2].is_none());
}

/// A link between two nodes of one group is the group's; a group held in another
/// is a node of the other's chart, and a link reaching a node inside it reaches
/// the inner group from the outer one.
#[test]
fn a_link_inside_a_group_and_a_group_inside_another_are_taken_apart_in_turn() {
    let chart = flowchart(
        "graph LR\n start\n subgraph outer\n a --> b\n subgraph inner\n c\n end\n end\n start --> c\n b --> c",
    )
    .unwrap();
    let nest = Nest::of(&chart).unwrap();
    assert_eq!(labels(&nest), ["start", "outer"]);
    assert_eq!(links(&nest), [("start", "outer")]);
    assert_eq!(
        nest.ends,
        [Ends {
            from: None,
            to: Some(2)
        }]
    );
    let outer = nest.inner[1].as_ref().expect("the outer group's chart");
    assert_eq!(labels(outer), ["a", "b", "inner"]);
    assert_eq!(links(outer), [("a", "b"), ("b", "inner")]);
    let inner = outer.inner[2].as_ref().expect("the inner group's chart");
    assert_eq!(labels(inner), ["c"]);
}

/// A link between a group and a node it holds is not taken apart.
#[test]
fn a_link_from_a_group_to_what_it_holds_is_not_taken_apart() {
    let chart = flowchart("graph TD\n subgraph g\n a\n end\n g --> a").unwrap();
    assert_eq!(Nest::of(&chart), None);
}

#[test]
fn out_of_bounds_links_and_groups_return_none_without_panicking() {
    let oob_link = Flowchart::new(Direction::Right)
        .with_node(Node::new("a", "A"))
        .with_edge(Edge::new(0, 99));
    assert_eq!(Nest::of(&oob_link), None);
    assert_eq!(place::drawn(&oob_link, true, 80, Glyphs::Ascii), None);
    let layered = layer::layered(&oob_link, &Vec::new());
    assert!(layered.routes.is_empty());
    assert!(layered.back.is_empty());
    assert_eq!(outline::outline(&oob_link, Glyphs::Ascii), ["A"]);

    let oob_member = Flowchart::new(Direction::Right)
        .with_node(Node::new("g", "G"))
        .with_group(Group::new(0, vec![99]));
    assert_eq!(Nest::of(&oob_member), None);
    assert_eq!(outline::outline(&oob_member, Glyphs::Ascii), ["G: "]);

    let oob_group = Flowchart::new(Direction::Right)
        .with_node(Node::new("a", "A"))
        .with_group(Group::new(99, vec![0]));
    assert_eq!(Nest::of(&oob_group), None);
    assert!(outline::outline(&oob_group, Glyphs::Ascii).is_empty());
}

#[test]
fn self_member_and_duplicate_groups_return_none() {
    let self_member = Flowchart::new(Direction::Right)
        .with_node(Node::new("g", "G"))
        .with_group(Group::new(0, vec![0]));
    assert_eq!(Nest::of(&self_member), None);

    let duplicate_group = Flowchart::new(Direction::Right)
        .with_node(Node::new("g", "G"))
        .with_node(Node::new("a", "A"))
        .with_node(Node::new("b", "B"))
        .with_group(Group::new(0, vec![1]))
        .with_group(Group::new(0, vec![2]));
    assert_eq!(Nest::of(&duplicate_group), None);

    let duplicate_member = Flowchart::new(Direction::Right)
        .with_node(Node::new("g1", "G1"))
        .with_node(Node::new("g2", "G2"))
        .with_node(Node::new("a", "A"))
        .with_group(Group::new(0, vec![2]))
        .with_group(Group::new(1, vec![2]));
    assert_eq!(Nest::of(&duplicate_member), None);
}

#[test]
fn cyclic_groups_return_none_and_family_guards_terminate() {
    let two_cycle = Flowchart::new(Direction::Right)
        .with_node(Node::new("g0", "G0"))
        .with_node(Node::new("g1", "G1"))
        .with_group(Group::new(0, vec![1]))
        .with_group(Group::new(1, vec![0]));
    assert_eq!(Nest::of(&two_cycle), None);

    let three_cycle = Flowchart::new(Direction::Right)
        .with_node(Node::new("g0", "G0"))
        .with_node(Node::new("g1", "G1"))
        .with_node(Node::new("g2", "G2"))
        .with_group(Group::new(0, vec![1]))
        .with_group(Group::new(1, vec![2]))
        .with_group(Group::new(2, vec![1]));
    assert_eq!(Nest::of(&three_cycle), None);

    let cyclic_family = Family {
        parent: vec![Some(1), Some(0)],
        rank: vec![0, 0],
    };
    assert!(!cyclic_family.holds(99, 0));
    assert!(!cyclic_family.holds(0, 99));
    assert_eq!(cyclic_family.held_within(0, Some(99)), None);
    assert_eq!(cyclic_family.held_within(0, None), None);
    assert_eq!(cyclic_family.inside(99, 0), None);
}
