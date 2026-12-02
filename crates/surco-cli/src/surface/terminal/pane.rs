//! Region layout in a bounded pane: prompt sizing, scrolling, feeds,
//! horizons, measured columns, and navigable item lists.

use super::Terminal;
use surco_core::Line;
use surco_core::components::{Laid, Measure, Region, Sight};
use surco_core::doc::{Block, Doc};

mod asked;
mod card_at_the_foot;
mod fed;
mod fitted;
mod horizon;
mod laying;
mod listed;
mod measured;

use asked::asked_on_a_page;
use card_at_the_foot::Room;
use laying::{Laying, holds_a_desk};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Spacing {
    Aired,
    Close,
}

/// Output of laying out a [`Region`] in a pane: rendered lines, optional cursor
/// position, and scroll state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paned {
    pub lines: Vec<Line>,
    pub cursor: Option<(usize, usize)>,
    pub laid: Laid,
}

impl Terminal {
    /// Renders `region` in a pane `rows` high at this terminal's width.
    #[must_use]
    pub fn pane(&self, region: &Region, rows: usize) -> Paned {
        self.region_paned(region, rows, false)
    }

    /// Renders `region` in a pane `rows` high in compact (short-of-rows) mode.
    #[must_use]
    pub fn pane_short_of_rows(&self, region: &Region, rows: usize) -> Paned {
        self.region_paned(region, rows, true)
    }

    /// Renders `region` in a pane `rows` high while holding fallback `instead`
    /// blocks from a hidden companion region.
    #[must_use]
    pub fn pane_holding(
        &self,
        region: &Region,
        instead: &[Block],
        rows: usize,
        short_of_rows: bool,
    ) -> Paned {
        if instead.is_empty() {
            return self.region_paned(region, rows, short_of_rows);
        }
        let spacing = match short_of_rows {
            true => Spacing::Close,
            false => Spacing::Aired,
        };
        match (region.title.is_empty(), Laying::of(region)) {
            (true, Laying::Form { form, .. }) => {
                let stead = closed_up(self.in_rhythm(instead), spacing);
                let held = self.form_held_with(form, stead, rows);
                return Paned {
                    lines: held.lines,
                    cursor: held.cursor,
                    laid: held.laid.unwrap_or_default(),
                };
            }
            (true, Laying::Listed(listed)) => {
                let (lines, laid) = self.listed(&listed.holding(instead), rows, spacing);
                return Paned {
                    lines,
                    cursor: None,
                    laid,
                };
            }
            (true | false, _) => {}
        }
        let held = closed_up(self.in_rhythm(instead), spacing);
        let parted = usize::from(spacing == Spacing::Aired);
        let left = rows.saturating_sub(held.len() + parted);
        let mut paned = self.region_paned(region, left, short_of_rows);
        if spacing == Spacing::Aired {
            paned.lines.push(Line::new());
        }
        paned.lines.extend(held);
        paned.lines.truncate(rows);
        paned
    }

    /// Whether `region` keeps its title row when laid out in `rows` rows.
    #[must_use]
    pub fn keeps_its_title(&self, region: &Region, rows: usize, short_of_rows: bool) -> bool {
        let laying = Laying::of(region);
        let Laying::Card {
            blocks,
            at,
            card,
            shorter,
        } = laying
        else {
            return true;
        };
        if region.title.is_empty() {
            return true;
        }
        let spacing = laying.spacing(short_of_rows, true);
        let room = Room::under_the_title(rows, true, spacing, short_of_rows);
        self.keeps_the_cards_least((blocks, shorter), (at, card), room, spacing)
    }

    /// Renders `region` without its title row (taking that row for content
    /// when [`Terminal::keeps_its_title`] returns `false`).
    #[must_use]
    pub fn pane_in_place_of_its_title(
        &self,
        region: &Region,
        rows: usize,
        short_of_rows: bool,
    ) -> Paned {
        self.paned_titled(region, rows, short_of_rows, false)
    }

    fn region_paned(&self, region: &Region, rows: usize, short_of_rows: bool) -> Paned {
        self.paned_titled(region, rows, short_of_rows, !region.title.is_empty())
    }

    fn paned_titled(
        &self,
        region: &Region,
        rows: usize,
        short_of_rows: bool,
        titled: bool,
    ) -> Paned {
        let laying = Laying::of(region);
        let spacing = laying.spacing(short_of_rows, titled);
        let parted = titled && spacing == Spacing::Aired;
        if let Laying::Card {
            blocks,
            at,
            card,
            shorter,
        } = laying
        {
            let room = Room::under_the_title(rows, titled, spacing, short_of_rows);
            return self.card_at_the_foot(
                (blocks, shorter),
                (at, card),
                region.sight,
                room,
                spacing,
            );
        }
        let (sight, measure) = (region.sight, region.measure);
        if !parted || rows == 0 {
            return self.spaced(&laying, sight, rows, spacing, measure);
        }
        let mut paned = self.spaced(&laying, sight, rows - 1, spacing, measure);
        paned.lines.insert(0, Line::new());
        paned.cursor = paned.cursor.map(|(row, cell)| (row + 1, cell));
        paned
    }

    pub(super) fn paned(&self, doc: &Doc, sight: Sight, rows: usize) -> Paned {
        let laying = Laying::of_a_doc(doc, &[], false);
        self.spaced(&laying, sight, rows, Spacing::Aired, None)
    }

    fn spaced(
        &self,
        laying: &Laying<'_>,
        sight: Sight,
        rows: usize,
        spacing: Spacing,
        measure: Option<Measure>,
    ) -> Paned {
        if let Laying::Horizon {
            above,
            horizon,
            shorter,
        } = laying
        {
            let over = (*above, *horizon);
            return self.over_a_horizon(over, shorter, sight, rows, spacing, measure);
        }
        match self.column(measure) {
            Some(column) => {
                let paned = column.words.laid_across(laying, sight, rows, spacing);
                column.placed(paned)
            }
            None => self.laid_across(laying, sight, rows, spacing),
        }
    }

    fn laid_across(
        &self,
        laying: &Laying<'_>,
        sight: Sight,
        rows: usize,
        spacing: Spacing,
    ) -> Paned {
        let scrolled = |(lines, laid): (Vec<Line>, Laid)| Paned {
            lines,
            cursor: None,
            laid,
        };
        match laying {
            Laying::Card {
                blocks,
                at,
                card,
                shorter,
            } => {
                let room = Room {
                    rows,
                    under_a_title: false,
                    shortest: true,
                };
                self.card_at_the_foot((*blocks, *shorter), (*at, *card), sight, room, spacing)
            }
            Laying::Horizon {
                above,
                horizon,
                shorter,
            } => self.over_a_horizon((*above, *horizon), shorter, sight, rows, spacing, None),
            Laying::Keys(list) => scrolled(super::key_list::held(list, &self.look, sight, rows)),
            Laying::Fed { foot, shorter, .. } => self.fed(foot, shorter, sight, rows, spacing),
            Laying::Form { blocks, .. } => self.prompted(blocks, 0, rows, spacing),
            Laying::Prompted { blocks, at } => self.prompted(blocks, *at, rows, spacing),
            Laying::Listed(listed) => scrolled(self.listed(listed, rows, spacing)),
            Laying::Page { blocks, shorter } => {
                let lines = self.fitted(blocks, shorter, rows, spacing);
                scrolled(self.scrolled_lines(&lines, sight, rows))
            }
        }
    }

    fn prompted(&self, blocks: &[Block], at: usize, rows: usize, spacing: Spacing) -> Paned {
        if let ([alone @ Block::TypedAnswer(_)], Spacing::Aired) = (blocks, spacing) {
            return self.line_asked_alone(alone, rows);
        }
        let below = parted(self.in_rhythm(&blocks[at + 1..]), Side::Below);
        if let Block::Survey(survey) = &blocks[at] {
            let above = parted(self.in_rhythm(&blocks[..at]), Side::Above);
            return self.survey_held(above, survey, below, rows);
        }
        let left = rows.saturating_sub(below.len());
        let above = self.in_rhythm(&blocks[..at]);
        let mut above = match spacing {
            Spacing::Close if asked_on_a_page(blocks) => closed_up(above, spacing),
            Spacing::Close | Spacing::Aired => parted(above, Side::Above),
        };
        let kept_above = above.len().min(left / 2);
        above.drain(..above.len() - kept_above);
        let held = match (&blocks[at], spacing) {
            (Block::Desk(desk), Spacing::Close) => {
                super::desk::drawn_close(desk, &self.look, left - kept_above)
            }
            _ => self.held_in(&blocks[at], self.look.width.cells(), left - kept_above),
        };
        let cursor = held
            .cursor
            .map(|(row, cell)| (row + kept_above, cell))
            .filter(|(row, _)| *row < rows);
        let mut lines = above;
        lines.extend(held.lines);
        lines.extend(below);
        lines.truncate(rows);
        Paned {
            lines,
            cursor,
            laid: held.laid.unwrap_or_default(),
        }
    }
}

impl Laying<'_> {
    fn spacing(&self, short_of_rows: bool, titled: bool) -> Spacing {
        let close_untitled = match self {
            Laying::Page { shorter, .. } => shorter.is_empty(),
            Laying::Listed(_) => true,
            Laying::Prompted { blocks, .. } => holds_a_desk(blocks) || asked_on_a_page(blocks),
            Laying::Horizon { above: blocks, .. } | Laying::Fed { blocks, .. } => {
                holds_a_desk(blocks)
            }
            Laying::Card { .. } | Laying::Keys(_) | Laying::Form { .. } => false,
        };
        match short_of_rows && (titled || close_untitled) {
            true => Spacing::Close,
            false => Spacing::Aired,
        }
    }
}

fn closed_up(mut lines: Vec<Line>, spacing: Spacing) -> Vec<Line> {
    if spacing == Spacing::Close {
        lines.retain(|line| !line.text().is_empty());
    }
    lines
}

enum Side {
    Above,
    Below,
}

fn parted(mut lines: Vec<Line>, side: Side) -> Vec<Line> {
    if lines.is_empty() {
        return lines;
    }
    match side {
        Side::Above => lines.push(Line::new()),
        Side::Below => lines.insert(0, Line::new()),
    }
    lines
}
