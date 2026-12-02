//! Key legend footer for a [`Card`].

use super::Keeping;
use surco_core::components::Card;
use surco_core::{Line, Look};

pub(super) fn lines(card: &Card, look: &Look, room: usize, keeping: Keeping) -> Vec<Line> {
    let gave_way = matches!(keeping, Keeping::TheQuestion | Keeping::TheRoundAlone);
    if card.legend.is_empty() || gave_way {
        return Vec::new();
    }
    (keeping == Keeping::Everything)
        .then(Line::new)
        .into_iter()
        .chain(super::super::legend::folded(&card.legend, look, room))
        .collect()
}
