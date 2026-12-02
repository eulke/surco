//! Classification of a region's document into its pane layout strategy.

use super::fed::Foot;
use super::listed::Listed;
use surco_core::components::{Card, Form, Horizon, KeyList, Region};
use surco_core::doc::{Block, Doc};

pub(super) enum Laying<'a> {
    Card {
        blocks: &'a [Block],
        at: usize,
        card: &'a Card,
        shorter: &'a [Vec<Block>],
    },
    Horizon {
        above: &'a [Block],
        horizon: &'a Horizon,
        shorter: &'a [Vec<Block>],
    },
    Keys(&'a KeyList),
    Fed {
        blocks: &'a [Block],
        foot: Foot<'a>,
        shorter: &'a [Vec<Block>],
    },
    Form {
        blocks: &'a [Block],
        form: &'a Form,
    },
    Prompted {
        blocks: &'a [Block],
        at: usize,
    },
    Listed(Listed<'a>),
    Page {
        blocks: &'a [Block],
        shorter: &'a [Vec<Block>],
    },
}

impl<'a> Laying<'a> {
    pub(super) fn of(region: &'a Region) -> Laying<'a> {
        Laying::of_a_doc(&region.doc, &region.abridged, region.lists_items)
    }

    pub(super) fn of_a_doc(
        doc: &'a Doc,
        shorter: &'a [Vec<Block>],
        lists_items: bool,
    ) -> Laying<'a> {
        let blocks = doc.blocks();
        if let Some(at) = doc.prompt_at()
            && let Block::Card(card) = &blocks[at]
        {
            return Laying::Card {
                blocks,
                at,
                card,
                shorter,
            };
        }
        let ended = match blocks.last().map(ending) {
            Some(Ending::Horizon(horizon)) => Some(Laying::Horizon {
                above: &blocks[..blocks.len() - 1],
                horizon,
                shorter,
            }),
            Some(Ending::Keys(list)) if blocks.len() == 1 => Some(Laying::Keys(list)),
            Some(Ending::Feed) => Foot::of(doc).map(|foot| Laying::Fed {
                blocks,
                foot,
                shorter,
            }),
            Some(Ending::Keys(_) | Ending::Held) | None => None,
        };
        ended.unwrap_or_else(|| Laying::by_what_it_holds(doc, shorter, lists_items))
    }

    fn by_what_it_holds(doc: &'a Doc, shorter: &'a [Vec<Block>], lists_items: bool) -> Laying<'a> {
        let blocks = doc.blocks();
        match (doc.prompt_at(), blocks) {
            (Some(_), [Block::Form(form)]) => Laying::Form { blocks, form },
            (Some(at), _) => Laying::Prompted { blocks, at },
            (None, _) if lists_items => Laying::Listed(Listed::of(doc)),
            (None, _) => Laying::Page { blocks, shorter },
        }
    }
}

enum Ending<'a> {
    Horizon(&'a Horizon),
    Keys(&'a KeyList),
    Feed,
    Held,
}

fn ending(last: &Block) -> Ending<'_> {
    match last {
        Block::Horizon(horizon) => Ending::Horizon(horizon),
        Block::KeyList(list) => Ending::Keys(list),
        Block::Feed(_) | Block::Section(_) => Ending::Feed,
        Block::Headline(_)
        | Block::SegmentBar(_)
        | Block::Gist(_)
        | Block::Fields(_)
        | Block::Labelled(_)
        | Block::Table(_)
        | Block::Evidence(_)
        | Block::Said(_)
        | Block::Paths(_)
        | Block::Diffstat(_)
        | Block::Decision(_)
        | Block::Card(_)
        | Block::Desk(_)
        | Block::TypedAnswer(_)
        | Block::ChoiceList(_)
        | Block::WordChoice(_)
        | Block::Form(_)
        | Block::Survey(_)
        | Block::Checklist(_)
        | Block::Findings(_)
        | Block::Problem(_)
        | Block::Refusal(_)
        | Block::Next(_)
        | Block::SameAtAShell(_)
        | Block::Legend(_)
        | Block::Attention(_)
        | Block::Noted(_)
        | Block::Title(_)
        | Block::Heading(_)
        | Block::Fold(_)
        | Block::Prose(_)
        | Block::Note(_)
        | Block::Markdown(_)
        | Block::Marked(_)
        | Block::Concern(_)
        | Block::Diagram(_)
        | Block::Code(_)
        | Block::Lines(_)
        | Block::Rows(_)
        | Block::Meter(_)
        | Block::Wordmark(_)
        | Block::Element(_) => Ending::Held,
    }
}

pub(super) fn holds_a_desk(blocks: &[Block]) -> bool {
    matches!(
        blocks.iter().find(|block| block.is_prompt()),
        Some(Block::Desk(_))
    )
}
