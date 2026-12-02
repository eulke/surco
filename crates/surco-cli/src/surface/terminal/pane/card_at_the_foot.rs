//! Card-at-the-foot pane layout.

use super::{Paned, Side, Spacing, Terminal, closed_up, parted};
use surco_core::Line;
use surco_core::components::{Card, CardBody, Laid, Sight};
use surco_core::doc::Block;

const ROUND_MOST: usize = 110;

#[derive(Debug, Clone, Copy)]
pub(super) struct Room {
    pub(super) rows: usize,
    pub(super) under_a_title: bool,
    pub(super) shortest: bool,
}

impl Room {
    pub(super) fn under_the_title(
        rows: usize,
        titled: bool,
        spacing: Spacing,
        short_of_rows: bool,
    ) -> Room {
        Room {
            rows,
            under_a_title: titled && spacing == Spacing::Aired,
            shortest: short_of_rows,
        }
    }
}

struct Above {
    title_blank: bool,
    lines: Vec<Line>,
    page: usize,
}

struct Footing {
    on: Terminal,
    below: Vec<Line>,
    above: Above,
    card_rows: usize,
}

impl Terminal {
    pub(super) fn card_at_the_foot(
        &self,
        (blocks, abridged): (&[Block], &[Vec<Block>]),
        (at, card): (usize, &Card),
        sight: Sight,
        room: Room,
        spacing: Spacing,
    ) -> Paned {
        let Footing {
            on,
            below,
            above,
            card_rows,
        } = self.footing((blocks, abridged), (at, card), room, spacing);
        let title_blank = usize::from(above.title_blank);
        let most = above.lines.len() - above.page;
        let top = sight.top.min(most);
        let held = on.held_in(&blocks[at], on.look.width.cells(), card_rows);
        let unheld = card_rows.saturating_sub(held.lines.len());
        let (between, under) = match card.body {
            CardBody::Round(_) => (0, unheld),
            CardBody::Choosing { .. } | CardBody::Saying { .. } => (unheld, 0),
        };
        let cursor = held
            .cursor
            .map(|(row, cell)| (row + title_blank + above.page + between, cell))
            .filter(|(row, _)| *row < room.rows);
        let blank = |rows: usize| std::iter::repeat_with(Line::new).take(rows);
        let mut lines: Vec<Line> = blank(title_blank).collect();
        lines.extend(above.lines.into_iter().skip(top).take(above.page));
        lines.extend(blank(between));
        lines.extend(held.lines);
        lines.extend(blank(under));
        lines.extend(below);
        lines.truncate(room.rows);
        Paned {
            lines,
            cursor,
            laid: Laid {
                top,
                page: above.page,
                most,
            },
        }
    }

    pub(super) fn keeps_the_cards_least(
        &self,
        (blocks, abridged): (&[Block], &[Vec<Block>]),
        (at, card): (usize, &Card),
        room: Room,
        spacing: Spacing,
    ) -> bool {
        let footing = self.footing((blocks, abridged), (at, card), room, spacing);
        footing.card_rows >= super::super::card::least(card, &footing.on.look)
    }

    fn footing(
        &self,
        (blocks, abridged): (&[Block], &[Vec<Block>]),
        (at, card): (usize, &Card),
        room: Room,
        spacing: Spacing,
    ) -> Footing {
        let on = self.measured_for(card);
        let below = on.under_a_card(&blocks[at + 1..], spacing);
        let left = room.rows.saturating_sub(below.len());
        let forms = on.above_a_card((&blocks[..at], abridged), spacing);
        let parting = |lines: &[Line]| match spacing {
            Spacing::Aired => parted(lines.to_vec(), Side::Above),
            Spacing::Close => lines.to_vec(),
        };
        let above = match room.shortest {
            true => on.over_its_least(card, &forms, parting, (left, room.under_a_title)),
            false => on.over_it_whole(card, &forms, parting, (left, room.under_a_title)),
        };
        let card_rows = left.saturating_sub(usize::from(above.title_blank) + above.page);
        Footing {
            on,
            below,
            above,
            card_rows,
        }
    }

    fn measured_for(&self, card: &Card) -> Terminal {
        let width = match card.body {
            CardBody::Round(_) => self.look.width.within(ROUND_MOST),
            CardBody::Choosing { .. } | CardBody::Saying { .. } => self.look.width,
        };
        self.at_width(width)
    }

    fn under_a_card(&self, blocks: &[Block], spacing: Spacing) -> Vec<Line> {
        let below = closed_up(self.in_rhythm(blocks), spacing);
        match spacing {
            Spacing::Aired => parted(below, Side::Below),
            Spacing::Close => below,
        }
    }

    fn above_a_card(
        &self,
        (whole, abridged): (&[Block], &[Vec<Block>]),
        spacing: Spacing,
    ) -> Vec<Vec<Line>> {
        std::iter::once(whole)
            .chain(abridged.iter().map(Vec::as_slice))
            .map(|blocks| closed_up(self.in_rhythm(blocks), spacing))
            .collect()
    }

    fn over_its_least(
        &self,
        card: &Card,
        forms: &[Vec<Line>],
        parting: impl Fn(&[Line]) -> Vec<Line>,
        (left, under_a_title): (usize, bool),
    ) -> Above {
        let room = left
            .saturating_sub(usize::from(under_a_title))
            .saturating_sub(super::super::card::least(card, &self.look));
        let parted: Vec<Vec<Line>> = forms.iter().map(|form| parting(form)).collect();
        let lines = parted
            .iter()
            .find(|lines| lines.len() <= room)
            .unwrap_or(&parted[0])
            .clone();
        Above {
            title_blank: under_a_title,
            page: lines.len().min(room),
            lines,
        }
    }

    fn over_it_whole(
        &self,
        card: &Card,
        forms: &[Vec<Line>],
        parting: impl Fn(&[Line]) -> Vec<Line>,
        (left, under_a_title): (usize, bool),
    ) -> Above {
        let whole = super::super::card::whole(card, &self.look);
        let set_apart = std::iter::once((under_a_title, parting(&forms[0])));
        let close = forms.iter().map(|form| (under_a_title, form.clone()));
        let untitled = forms
            .iter()
            .filter(|_| under_a_title)
            .map(|form| (false, form.clone()));
        let fits = set_apart
            .chain(close)
            .chain(untitled)
            .find(|(title_blank, lines)| usize::from(*title_blank) + lines.len() + whole <= left);
        if let Some((title_blank, lines)) = fits {
            return Above {
                title_blank,
                page: lines.len(),
                lines,
            };
        }
        let room = left
            .saturating_sub(usize::from(under_a_title))
            .saturating_sub(whole);
        let lines = parting(&forms[0]);
        Above {
            title_blank: under_a_title,
            page: lines.len().min(room),
            lines,
        }
    }
}
