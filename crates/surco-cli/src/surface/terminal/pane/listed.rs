//! Navigable item list windowing for regions with `Region::lists_items`.

use super::{Spacing, Terminal, closed_up};
use surco_core::components::Laid;
use surco_core::doc::{Block, Doc};
use surco_core::width::INDENT;
use surco_core::{Fill, Hidden, Line, Look, Width};

const INSET: usize = 1;

pub(super) struct Listed<'a> {
    above: &'a [Block],
    lists: Vec<(Option<&'a Block>, &'a Block)>,
    under: &'a [Block],
    instead: &'a [Block],
}

struct Row {
    line: Line,
    item: bool,
    pointed: bool,
}

fn is_item_list(block: &Block) -> bool {
    matches!(block, Block::Findings(_) | Block::Rows(_) | Block::Lines(_))
}

impl<'a> Listed<'a> {
    pub(super) fn of(doc: &'a Doc) -> Listed<'a> {
        let blocks = doc.blocks();
        let headed = |at: usize| matches!(blocks.get(at..at + 2), Some([Block::Heading(_), list]) if is_item_list(list));
        let first = (0..blocks.len())
            .find(|at| headed(*at) || is_item_list(&blocks[*at]))
            .unwrap_or(blocks.len());
        let mut at = first;
        let mut lists = Vec::new();
        while at < blocks.len() {
            if headed(at) {
                lists.push((Some(&blocks[at]), &blocks[at + 1]));
                at += 2;
            } else if is_item_list(&blocks[at]) {
                lists.push((None, &blocks[at]));
                at += 1;
            } else {
                break;
            }
        }
        Listed {
            above: &blocks[..first],
            lists,
            under: &blocks[at..],
            instead: &[],
        }
    }

    pub(super) fn holding(self, instead: &'a [Block]) -> Listed<'a> {
        Listed { instead, ..self }
    }
}

impl Terminal {
    pub(super) fn listed(
        &self,
        listed: &Listed<'_>,
        rows: usize,
        spacing: Spacing,
    ) -> (Vec<Line>, Laid) {
        let inside = self.at_width(Width::exact(
            self.look.width.cells().saturating_sub(2 * INSET),
        ));
        let aired = spacing == Spacing::Aired;
        let above = closed_up(inside.in_rhythm(listed.above), spacing);
        let under = closed_up(inside.in_rhythm(listed.under), spacing);
        let instead = closed_up(inside.in_rhythm(listed.instead), spacing);
        let under = one_after_the_other(under, instead, aired);
        let lists = inside.lists(listed);
        let listed_rows: usize = lists.iter().map(Vec::len).sum();
        let between = usize::from(aired) * lists.len().saturating_sub(1);
        let around = |above: &[Line], under: &[Line]| {
            parted(above.len(), aired) + parted(under.len(), aired)
        };
        if around(&above, &under) + listed_rows + between <= rows {
            let apart = lists.into_iter().enumerate().flat_map(|(at, list)| {
                let blank = (aired && at > 0).then(Line::new);
                blank
                    .into_iter()
                    .chain(list.into_iter().map(|row| row.line))
            });
            let lines = around_the_lists(above, apart.collect(), under, aired, rows);
            return (lines, whole(rows));
        }
        let above = match aired {
            true => above,
            false => Vec::new(),
        };
        let lists: Vec<Row> = lists.into_iter().flatten().collect();
        let around = (above, under);
        let (above, shown, under, laid) = windowed(&lists, around, rows, aired, &inside.look);
        let lines = around_the_lists(above, shown, under, aired, rows);
        (lines, laid)
    }

    fn lists(&self, listed: &Listed<'_>) -> Vec<Vec<Row>> {
        let pointer = self.look.glyphs.pointer();
        listed
            .lists
            .iter()
            .map(|(heading, items)| {
                let headed = heading
                    .iter()
                    .flat_map(|h| self.block(h))
                    .filter(|line| !line.text().is_empty())
                    .map(|line| Row {
                        line,
                        item: false,
                        pointed: false,
                    });
                let drawn = self.block(items);
                let item_rows = drawn.into_iter().map(|line| {
                    let pointed = line.fill() == Some(Fill::Selection)
                        || line.text().trim_start().starts_with(pointer);
                    Row {
                        line,
                        item: true,
                        pointed,
                    }
                });
                headed.chain(item_rows).collect()
            })
            .collect()
    }
}

fn one_after_the_other(mut first: Vec<Line>, then: Vec<Line>, aired: bool) -> Vec<Line> {
    if aired && !first.is_empty() && !then.is_empty() {
        first.push(Line::new());
    }
    first.extend(then);
    first
}

fn parted(count: usize, aired: bool) -> usize {
    match count {
        0 => 0,
        count => count + usize::from(aired),
    }
}

fn whole(rows: usize) -> Laid {
    Laid {
        top: 0,
        page: rows,
        most: 0,
    }
}

fn windowed(
    lists: &[Row],
    around: (Vec<Line>, Vec<Line>),
    rows: usize,
    aired: bool,
    look: &Look,
) -> (Vec<Line>, Vec<Line>, Vec<Line>, Laid) {
    let (above, under) = around;
    let giving_way = [
        (above, under.clone()),
        (Vec::new(), under),
        (Vec::new(), Vec::new()),
    ];
    let opened = giving_way.into_iter().find_map(|(above, under)| {
        let budget = rows.saturating_sub(parted(above.len(), aired) + parted(under.len(), aired));
        let top = opening(lists, budget)?;
        Some((above, under, top, budget))
    });
    match opened {
        Some((above, under, top, budget)) => {
            let (shown, laid) = window(lists, top, budget, look);
            (above, shown, under, laid)
        }
        None => {
            let (shown, laid) = alone(lists, rows, look);
            (Vec::new(), shown, Vec::new(), laid)
        }
    }
}

fn around_the_lists(
    above: Vec<Line>,
    shown: Vec<Line>,
    under: Vec<Line>,
    aired: bool,
    rows: usize,
) -> Vec<Line> {
    let gap = || aired.then(Line::new);
    let mut lines: Vec<Line> = Vec::new();
    if !above.is_empty() {
        lines.extend(above);
        lines.extend(gap());
    }
    lines.extend(shown);
    if !under.is_empty() {
        lines.extend(gap());
        lines.extend(under);
    }
    lines.truncate(rows);
    lines.into_iter().map(inset).collect()
}

fn opening(rows: &[Row], budget: usize) -> Option<usize> {
    let Some(pointed) = rows.iter().position(|row| row.pointed) else {
        return Some(0);
    };
    let keeps = |top: &usize| window_of(rows, *top, budget).0.contains(&pointed);
    let headings = (0..rows.len()).filter(|at| !rows[*at].item);
    let over_it = headings.clone().rfind(|heading| *heading <= pointed);
    headings
        .clone()
        .find(keeps)
        .or_else(|| (over_it?..=pointed).find(keeps))
}

fn window(rows: &[Row], top: usize, budget: usize, look: &Look) -> (Vec<Line>, Laid) {
    let (shown, room) = window_of(rows, top, budget);
    let items_in =
        |range: std::ops::Range<usize>| rows[range].iter().filter(|row| row.item).count();
    let above = counted(items_in(0..shown.start), Hidden::Above, look);
    let under = counted(items_in(shown.end..rows.len()), Hidden::Under, look);
    let laid = Laid {
        top: shown.start,
        page: room,
        most: rows.len().saturating_sub(room),
    };
    let lines = above
        .into_iter()
        .chain(rows[shown].iter().map(|row| row.line.clone()))
        .chain(under)
        .collect();
    (lines, laid)
}

fn alone(rows: &[Row], budget: usize, look: &Look) -> (Vec<Line>, Laid) {
    let pointed = rows.iter().position(|row| row.pointed).unwrap_or(0);
    let items_in =
        |range: std::ops::Range<usize>| rows[range].iter().filter(|row| row.item).count();
    let above = counted(items_in(0..pointed), Hidden::Above, look).filter(|_| budget > 1);
    let under = counted(items_in(pointed + 1..rows.len()), Hidden::Under, look);
    let under = under.filter(|_| budget > 1 + usize::from(above.is_some()));
    let laid = Laid {
        top: pointed,
        page: budget,
        most: rows.len().saturating_sub(budget),
    };
    let lines = above
        .into_iter()
        .chain(rows.get(pointed).map(|row| row.line.clone()))
        .chain(under)
        .take(budget)
        .collect();
    (lines, laid)
}

fn counted(items: usize, side: Hidden, look: &Look) -> Option<Line> {
    Line::hidden(items, side, look.glyphs).map(|count| Line::new().plain(INDENT).then(count))
}

fn window_of(rows: &[Row], top: usize, budget: usize) -> (std::ops::Range<usize>, usize) {
    let room = budget.saturating_sub(usize::from(top > 0));
    let left = rows.len() - top;
    if left <= room {
        return (top..rows.len(), room);
    }
    let mut end = top + room.saturating_sub(1);
    while end > top && !rows[end - 1].item {
        end -= 1;
    }
    (top..end, room)
}

fn inset(line: Line) -> Line {
    if line.text().is_empty() && line.fill().is_none() {
        return line;
    }
    let fill = line.fill();
    let inset = Line::new().plain(" ".repeat(INSET)).then(line);
    match fill {
        Some(fill) => inset.filled(fill),
        None => inset,
    }
}
