//! Desktop element tree bridging [`surco_core::Element`] and [`surco_core::Block`]
//! into 24-bit styled, pixel-metric nodes ready for GPUI rendering.

use surco_core::code::{Language, highlighted, painted};
use surco_core::components::{Code, StatusMark};
use surco_core::{Align, BarKind, Block, Doc, Mark, Rgb, SplitRatio, TreeNode};

use crate::style::{Style, StyledLine};
use crate::theme::{ResolvedPanelStyle, Theme};

/// One weighted segment in a [`DesktopBarKind::Segmented`] track.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DesktopSegment {
    /// Semantic status mark and label.
    pub status: StatusMark,
    /// Resolved 24-bit color for this segment.
    pub color: Rgb,
    /// Relative proportional weight.
    pub weight: u32,
}

/// Data model for [`Element::Bar`].
#[derive(Debug, Clone)]
pub enum DesktopBarKind {
    /// Single value measured against `scale` in `color`.
    Fine { value: f64, scale: f64, color: Rgb },
    /// Multi-segment status track.
    Segmented {
        segments: Vec<DesktopSegment>,
        gapped: bool,
    },
}

fn f64_eq(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a == 0.0 && b == 0.0) || (a.is_nan() && b.is_nan())
}

impl PartialEq for DesktopBarKind {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Fine {
                    value: av,
                    scale: ascale,
                    color: ac,
                },
                Self::Fine {
                    value: bv,
                    scale: bscale,
                    color: bc,
                },
            ) => f64_eq(*av, *bv) && f64_eq(*ascale, *bscale) && ac == bc,
            (
                Self::Segmented {
                    segments: aseg,
                    gapped: ag,
                },
                Self::Segmented {
                    segments: bseg,
                    gapped: bg,
                },
            ) => aseg == bseg && ag == bg,
            _ => false,
        }
    }
}

impl Eq for DesktopBarKind {}

/// Node in an [`Element::Tree`] hierarchy with resolved desktop text runs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DesktopTreeNode {
    /// Primary node label.
    pub label: StyledLine,
    /// Optional trailing annotation.
    pub annotation: Option<StyledLine>,
    /// Nested child nodes.
    pub children: Vec<DesktopTreeNode>,
}

impl DesktopTreeNode {
    /// Converts a [`TreeNode`] into a [`DesktopTreeNode`] resolved against `theme`.
    #[must_use]
    pub fn from_core(node: &TreeNode, theme: &Theme) -> Self {
        Self {
            label: StyledLine::from_core(&node.label, theme),
            annotation: node
                .annotation
                .as_ref()
                .map(|ann| StyledLine::from_core(ann, theme)),
            children: node
                .children
                .iter()
                .map(|child| Self::from_core(child, theme))
                .collect(),
        }
    }
}

/// Pure GPUI-ready desktop UI node tree with resolved 24-bit colors and
/// logical-pixel metrics, plus a lossless [`Element::Block`] fallback for
/// domain-rich [`surco_core::Block`]s.
#[derive(Debug, Clone, Default)]
pub enum Element {
    /// Renders nothing and occupies zero space.
    #[default]
    Empty,
    /// Single styled line with optional wrapping and alignment.
    Text {
        line: StyledLine,
        wrap: bool,
        align: Align,
    },
    /// Fixed or flexible blank spacing in logical pixels.
    Spacer { size_px: Option<u16> },
    /// Horizontal or vertical rule with optional label.
    Divider {
        label: Option<String>,
        color: Rgb,
        vertical: bool,
    },
    /// Inline status badge with optional semantic mark.
    Badge {
        mark: Option<Mark>,
        label: String,
        style: Style,
    },
    /// High-contrast solid pill tag.
    Pill { label: String, style: Style },
    /// Progress or ratio bar with optional label and suggested pixel width.
    Bar {
        kind: DesktopBarKind,
        label: Option<String>,
        width_hint_px: Option<u32>,
    },
    /// Inline sparkline over numeric samples.
    Sparkline {
        values: Vec<f64>,
        color: Rgb,
        label: Option<String>,
        width_hint_px: Option<u32>,
    },
    /// Hierarchical tree of nodes.
    Tree { roots: Vec<DesktopTreeNode> },
    /// Vertical stack of child elements.
    VStack {
        children: Vec<Element>,
        gap_px: u16,
        align: Align,
    },
    /// Horizontal stack of child elements.
    HStack {
        children: Vec<Element>,
        gap_px: u16,
        align: Align,
    },
    /// Multi-column grid of child elements.
    Grid {
        columns: usize,
        children: Vec<Element>,
        row_gap_px: u16,
        col_gap_px: u16,
        align: Align,
    },
    /// Two-pane horizontal split.
    Split {
        left: Box<Element>,
        right: Box<Element>,
        ratio: SplitRatio,
        gap_px: u16,
        rule_color: Option<Rgb>,
    },
    /// Framed, tinted, or accent-edged container.
    Panel {
        title: Option<String>,
        subtitle: Option<String>,
        style: ResolvedPanelStyle,
        child: Box<Element>,
    },
    /// Lossless carrier for semantic [`surco_core::Block`] variants (such as
    /// `Code`, `Diagram`, `Table`, `Problem`, `Card`, `Desk`) so GPUI backends
    /// can render specialized native widgets without data loss.
    Block(Box<Block>),
}

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Empty, Self::Empty) => true,
            (
                Self::Text {
                    line: al,
                    wrap: aw,
                    align: aa,
                },
                Self::Text {
                    line: bl,
                    wrap: bw,
                    align: ba,
                },
            ) => al == bl && aw == bw && aa == ba,
            (Self::Spacer { size_px: a }, Self::Spacer { size_px: b }) => a == b,
            (
                Self::Divider {
                    label: al,
                    color: ac,
                    vertical: av,
                },
                Self::Divider {
                    label: bl,
                    color: bc,
                    vertical: bv,
                },
            ) => al == bl && ac == bc && av == bv,
            (
                Self::Badge {
                    mark: am,
                    label: al,
                    style: as_,
                },
                Self::Badge {
                    mark: bm,
                    label: bl,
                    style: bs,
                },
            ) => am == bm && al == bl && as_ == bs,
            (
                Self::Pill {
                    label: al,
                    style: as_,
                },
                Self::Pill {
                    label: bl,
                    style: bs,
                },
            ) => al == bl && as_ == bs,
            (
                Self::Bar {
                    kind: ak,
                    label: al,
                    width_hint_px: aw,
                },
                Self::Bar {
                    kind: bk,
                    label: bl,
                    width_hint_px: bw,
                },
            ) => ak == bk && al == bl && aw == bw,
            (
                Self::Sparkline {
                    values: av,
                    color: ac,
                    label: al,
                    width_hint_px: aw,
                },
                Self::Sparkline {
                    values: bv,
                    color: bc,
                    label: bl,
                    width_hint_px: bw,
                },
            ) => {
                av.len() == bv.len()
                    && av.iter().zip(bv).all(|(a, b)| f64_eq(*a, *b))
                    && ac == bc
                    && al == bl
                    && aw == bw
            }
            (Self::Tree { roots: a }, Self::Tree { roots: b }) => a == b,
            (
                Self::VStack {
                    children: ac,
                    gap_px: ag,
                    align: aa,
                },
                Self::VStack {
                    children: bc,
                    gap_px: bg,
                    align: ba,
                },
            ) => ac == bc && ag == bg && aa == ba,
            (
                Self::HStack {
                    children: ac,
                    gap_px: ag,
                    align: aa,
                },
                Self::HStack {
                    children: bc,
                    gap_px: bg,
                    align: ba,
                },
            ) => ac == bc && ag == bg && aa == ba,
            (
                Self::Grid {
                    columns: acol,
                    children: ach,
                    row_gap_px: arg,
                    col_gap_px: acg,
                    align: aa,
                },
                Self::Grid {
                    columns: bcol,
                    children: bch,
                    row_gap_px: brg,
                    col_gap_px: bcg,
                    align: ba,
                },
            ) => acol == bcol && ach == bch && arg == brg && acg == bcg && aa == ba,
            (
                Self::Split {
                    left: al,
                    right: ar,
                    ratio: ara,
                    gap_px: ag,
                    rule_color: arc,
                },
                Self::Split {
                    left: bl,
                    right: br,
                    ratio: bra,
                    gap_px: bg,
                    rule_color: brc,
                },
            ) => al == bl && ar == br && ara == bra && ag == bg && arc == brc,
            (
                Self::Panel {
                    title: at,
                    subtitle: asub,
                    style: as_,
                    child: ac,
                },
                Self::Panel {
                    title: bt,
                    subtitle: bsub,
                    style: bs,
                    child: bc,
                },
            ) => at == bt && asub == bsub && as_ == bs && ac == bc,
            (Self::Block(a), Self::Block(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Element {}

const PX_PER_CELL_HINT: usize = 8;

impl Element {
    /// Converts a [`surco_core::Element`] tree into a desktop [`Element`] tree
    /// resolved against `theme`.
    #[must_use]
    pub fn from_core(element: &surco_core::Element, theme: &Theme) -> Self {
        match element {
            surco_core::Element::Empty => Self::Empty,
            surco_core::Element::Text { line, wrap, align } => Self::Text {
                line: StyledLine::from_core(line, theme),
                wrap: *wrap,
                align: *align,
            },
            surco_core::Element::Spacer { size } => Self::Spacer {
                size_px: size
                    .map(|s| u16::try_from(s.saturating_mul(PX_PER_CELL_HINT)).unwrap_or(u16::MAX)),
            },
            surco_core::Element::Divider {
                label,
                tone,
                vertical,
            } => Self::Divider {
                label: label.clone(),
                color: theme.tone_color(*tone),
                vertical: *vertical,
            },
            surco_core::Element::Badge { mark, tone, label } => Self::Badge {
                mark: *mark,
                label: label.clone(),
                style: Style::for_tone(theme, *tone),
            },
            surco_core::Element::Pill { tone, label } => Self::Pill {
                label: label.clone(),
                style: Style::resolve(theme, *tone, Some(surco_core::Fill::Pill), None),
            },
            surco_core::Element::Bar { kind, label, cells } => Self::Bar {
                kind: match kind {
                    BarKind::Fine { value, scale, tone } => DesktopBarKind::Fine {
                        value: *value,
                        scale: *scale,
                        color: theme.tone_color(*tone),
                    },
                    BarKind::Segmented { segments, gapped } => DesktopBarKind::Segmented {
                        segments: segments
                            .iter()
                            .map(|seg| DesktopSegment {
                                color: theme.tone_color(seg.status.tone()),
                                status: seg.status.clone(),
                                weight: seg.weight,
                            })
                            .collect(),
                        gapped: *gapped,
                    },
                },
                label: label.clone(),
                width_hint_px: cells
                    .map(|c| u32::try_from(c.saturating_mul(PX_PER_CELL_HINT)).unwrap_or(u32::MAX)),
            },
            surco_core::Element::Sparkline {
                values,
                tone,
                label,
                cells,
            } => Self::Sparkline {
                values: values.clone(),
                color: theme.tone_color(*tone),
                label: label.clone(),
                width_hint_px: cells
                    .map(|c| u32::try_from(c.saturating_mul(PX_PER_CELL_HINT)).unwrap_or(u32::MAX)),
            },
            surco_core::Element::Tree { roots } => Self::Tree {
                roots: roots
                    .iter()
                    .map(|node| DesktopTreeNode::from_core(node, theme))
                    .collect(),
            },
            surco_core::Element::VStack {
                children,
                gap,
                align,
            } => Self::VStack {
                children: children
                    .iter()
                    .map(|child| Self::from_core(child, theme))
                    .collect(),
                gap_px: theme.gap_px(*gap),
                align: *align,
            },
            surco_core::Element::HStack {
                children,
                gap,
                align,
            } => Self::HStack {
                children: children
                    .iter()
                    .map(|child| Self::from_core(child, theme))
                    .collect(),
                gap_px: theme.gap_px(*gap),
                align: *align,
            },
            surco_core::Element::Grid {
                columns,
                children,
                row_gap,
                col_gap,
                align,
            } => Self::Grid {
                columns: *columns,
                children: children
                    .iter()
                    .map(|child| Self::from_core(child, theme))
                    .collect(),
                row_gap_px: theme.gap_px(*row_gap),
                col_gap_px: theme.gap_px(*col_gap),
                align: *align,
            },
            surco_core::Element::Split {
                left,
                right,
                ratio,
                gap,
                rule,
            } => Self::Split {
                left: Box::new(Self::from_core(left, theme)),
                right: Box::new(Self::from_core(right, theme)),
                ratio: *ratio,
                gap_px: theme.gap_px(*gap),
                rule_color: rule.then(|| theme.page().rule),
            },
            surco_core::Element::Panel {
                title,
                subtitle,
                style,
                child,
            } => Self::Panel {
                title: title.clone(),
                subtitle: subtitle.clone(),
                style: theme.panel_style(style),
                child: Box::new(Self::from_core(child, theme)),
            },
        }
    }

    /// Converts a single [`Block`] into a desktop [`Element`], unwrapping
    /// [`Block::Element`] directly and preserving all other semantic blocks
    /// inside [`Element::Block`].
    #[must_use]
    pub fn from_block(block: &Block, theme: &Theme) -> Self {
        match block {
            Block::Element(element) => Self::from_core(element, theme),
            other => Self::Block(Box::new(other.clone())),
        }
    }

    /// Converts a [`Doc`] into a desktop [`Element`] tree (returning [`Element::Empty`]
    /// for empty docs, unwrapping single blocks, or wrapping multiple blocks in a
    /// [`Element::VStack`]).
    #[must_use]
    pub fn from_doc(doc: &Doc, theme: &Theme) -> Self {
        let blocks = doc.blocks();
        match blocks {
            [] => Self::Empty,
            [single] => Self::from_block(single, theme),
            many => Self::VStack {
                children: many
                    .iter()
                    .map(|block| Self::from_block(block, theme))
                    .collect(),
                gap_px: theme.spacing().md_px,
                align: Align::Start,
            },
        }
    }

    /// Syntax-highlights `code` in its detected [`Language`] and resolves each
    /// line into a [`StyledLine`] with 24-bit [`Theme`] colors.
    #[must_use]
    pub fn styled_lines_from_code(code: &Code, theme: &Theme) -> Vec<StyledLine> {
        let text = code.lines.join("\n");
        let colored = highlighted(&text, Language::of(&code.at));
        let mut start = 0;
        code.lines
            .iter()
            .map(|line| {
                let range = start..start + line.len();
                start = range.end + 1;
                let core_line = painted(&text, range, &colored).filled(surco_core::Fill::Code);
                let mut styled = StyledLine::from_core(&core_line, theme);
                for run in &mut styled.runs {
                    run.style.monospace = true;
                }
                styled
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::Tone;
    use surco_core::components::{Prose, Segment};
    use surco_core::{
        Line, PanelStyle, badge, bar, divider, element::text, grid, hstack, panel, pill, spacer,
        sparkline, split, tree, vstack,
    };

    #[test]
    fn all_14_core_element_variants_convert_cleanly_to_desktop_elements() {
        let theme = Theme::dark();
        let tree_el = tree([TreeNode::new("root").child(TreeNode::new("leaf"))]);
        let core_root = vstack([
            surco_core::Element::Empty,
            text("hello"),
            spacer(2),
            divider().label("section"),
            badge(Tone::Done, "ok").mark(Mark::Done),
            pill(Tone::Running, "beta"),
            bar(0.5, 1.0).toned(Tone::Done).cells(10),
            surco_core::Element::Bar {
                kind: BarKind::Segmented {
                    segments: vec![Segment::new(StatusMark::new(Mark::Done, "pass"), 1)],
                    gapped: true,
                },
                label: Some("checks".into()),
                cells: None,
            },
            sparkline([1.0, 2.0, 3.0]).toned(Tone::Running).cells(6),
            tree_el,
            hstack([text("a"), text("b")]),
            grid(2, [text("1"), text("2")]),
            split(text("left"), text("right"))
                .ratio(SplitRatio::half())
                .rule(true),
            panel(text("body"))
                .title("Panel")
                .style(PanelStyle::rounded()),
        ]);

        let desktop = Element::from_core(&core_root, &theme);
        let Element::VStack { children, .. } = desktop else {
            assert!(matches!(desktop, Element::VStack { .. }));
            return;
        };
        assert_eq!(children.len(), 14);
        assert_eq!(children[0], Element::Empty);
        assert!(matches!(children[2], Element::Spacer { size_px: Some(16) }));
        assert!(matches!(
            children[6],
            Element::Bar {
                width_hint_px: Some(80),
                ..
            }
        ));
        assert!(matches!(
            children[12],
            Element::Split {
                rule_color: Some(_),
                ..
            }
        ));
        assert!(matches!(children[13], Element::Panel { .. }));
    }

    #[test]
    fn f64_eq_handles_nan_and_negative_zero() {
        let a = DesktopBarKind::Fine {
            value: -0.0,
            scale: f64::NAN,
            color: Rgb::new(1, 2, 3),
        };
        let b = DesktopBarKind::Fine {
            value: 0.0,
            scale: f64::NAN,
            color: Rgb::new(1, 2, 3),
        };
        assert_eq!(a, b);
    }

    #[test]
    fn doc_and_code_bridging_preserve_blocks_and_syntax_colors() {
        let theme = Theme::dark();
        let doc = Doc::new()
            .with(Prose::new("first"))
            .with_element(badge(Tone::Done, "second").mark(Mark::Done));
        let el = Element::from_doc(&doc, &theme);
        let Element::VStack {
            children, gap_px, ..
        } = el
        else {
            assert!(matches!(el, Element::VStack { .. }));
            return;
        };
        assert_eq!(gap_px, theme.spacing().md_px);
        assert!(matches!(children[0], Element::Block(_)));
        assert!(matches!(children[1], Element::Badge { .. }));

        let code = Code::whole(
            "src/lib.rs",
            None,
            "pub fn answer(a: i32, b: i32) -> i32 { a + b }",
        );
        let lines = Element::styled_lines_from_code(&code, &theme);
        assert_eq!(lines.len(), 1);
        assert_eq!(
            lines[0].plain_text(),
            "pub fn answer(a: i32, b: i32) -> i32 { a + b }"
        );
        assert!(
            lines[0]
                .runs
                .iter()
                .any(|r| r.style.fg == theme.syntax().keyword)
        );
        assert!(
            lines[0].runs.iter().all(|r| r.style.monospace),
            "all runs in Rust code line must be monospace: {:?}",
            lines[0].runs
        );

        for (path, src) in [
            ("styles/app.css", ".btn { color: red; margin: 4px; }"),
            ("public/index.html", "<div class=\"hero\">Hello</div>"),
            ("notes/plain.txt", "unhighlighted operators: a + b = c;"),
        ] {
            let file_code = Code::whole(path, None, src);
            let styled = Element::styled_lines_from_code(&file_code, &theme);
            assert_eq!(styled.len(), 1);
            assert!(
                styled[0].runs.iter().all(|r| r.style.monospace),
                "all runs in {path} must be monospace: {:?}",
                styled[0].runs
            );
        }
        let _ = Line::new().plain("checked");
    }
}
