//! Feed-footed pane layout.

use super::{Paned, Spacing, Terminal, closed_up};
use surco_core::Line;
use surco_core::components::{Feed, Section, Sight};
use surco_core::doc::{Block, Doc};
use surco_core::width::INDENT;

const FEED_LEAST: usize = 3;

pub(super) struct Foot<'d> {
    above: &'d [Block],
    heading: Option<Heading<'d>>,
    feed: &'d Feed,
}

enum Heading<'d> {
    Over(&'d Block),
    Section(&'d Section),
}

impl<'d> Foot<'d> {
    pub(super) fn of(doc: &'d Doc) -> Option<Foot<'d>> {
        match doc.blocks().split_last()? {
            (Block::Feed(feed), above) => match above.split_last() {
                Some((heading @ Block::Heading(_), above)) => Some(Foot {
                    above,
                    heading: Some(Heading::Over(heading)),
                    feed,
                }),
                _ => Some(Foot {
                    above,
                    heading: None,
                    feed,
                }),
            },
            (Block::Section(section), above) => match section.blocks.as_slice() {
                [Block::Feed(feed)] => Some(Foot {
                    above,
                    heading: Some(Heading::Section(section)),
                    feed,
                }),
                _ => None,
            },
            _ => None,
        }
    }

    fn under(&self) -> bool {
        matches!(self.heading, Some(Heading::Section(_)))
    }
}

impl Terminal {
    pub(super) fn fed(
        &self,
        foot: &Foot<'_>,
        abridged: &[Vec<Block>],
        sight: Sight,
        rows: usize,
        spacing: Spacing,
    ) -> Paned {
        let least = FEED_LEAST.min(super::super::feed::whole(foot.feed));
        let mut said = std::iter::once(foot.above)
            .chain(abridged.iter().map(Vec::as_slice))
            .map(|above| self.over_the_feed(above, foot));
        let mut over = said.next().unwrap_or_default();
        while over.len() + least > rows {
            match said.next() {
                Some(fewer) => over = fewer,
                None => break,
            }
        }
        let keeps_whole = spacing == Spacing::Close && !abridged.is_empty();
        let mut lines = match keeps_whole {
            true => {
                let mut lines = closed_up(over, spacing);
                let kept = lines.len().min(rows.saturating_sub(1.min(least)));
                lines.drain(..lines.len() - kept);
                lines
            }
            false => {
                let kept = over.len().min(rows.saturating_sub(least));
                over.drain(..over.len() - kept);
                let opens = over
                    .iter()
                    .position(|line| !line.text().is_empty())
                    .unwrap_or(over.len());
                over.drain(..opens);
                closed_up(over, spacing)
            }
        };
        let left = rows - lines.len();
        let (window, laid) = match foot.under() {
            false => super::super::feed::windowed(foot.feed, &self.look, sight, left),
            true => {
                let inner = self.one_step_under();
                let (window, laid) =
                    super::super::feed::windowed(foot.feed, &inner.look, sight, left);
                let window = window.into_iter().map(|line| line.under(INDENT)).collect();
                (window, laid)
            }
        };
        lines.extend(window);
        Paned {
            lines,
            cursor: None,
            laid,
        }
    }

    fn over_the_feed(&self, above: &[Block], foot: &Foot<'_>) -> Vec<Line> {
        let mut lines = self.in_rhythm(above);
        match &foot.heading {
            Some(Heading::Over(heading)) => lines.extend(self.block(heading)),
            Some(Heading::Section(section)) => lines.extend(self.section_title(section)),
            None => {
                if lines.last().is_some_and(|line| !line.text().is_empty()) {
                    lines.push(Line::new());
                }
            }
        }
        lines
    }
}
