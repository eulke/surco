//! [`Meter`]: one figure against a limit, in words and on a bar.
//!
//! The words carry every fact; the bar repeats them for the eye. That is why a
//! narrow surface may drop the bar and never the value, and why the bar has no
//! text of its own.
//!
//! The bar keeps certainty apart from amount: what is settled, what is still
//! being measured, what is set aside, and what is only expected each look
//! different, in color and without it. [`MeterBar`] owns every length, so a
//! terminal, a Markdown page and an HTML page agree on where each part ends.
//!
//! Not [`crate::doc::ProgressKind`], which says how much of a job is done.

use surco_tokens::Tone;

use crate::lengths::{Portion, limit_step, portion_ends};
use crate::text::RichText;

/// How close a [`Meter`] is to its limit.
///
/// The writer of the document decides it, because only they know what counts as
/// near; no renderer derives it from the bar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum MeterLevel {
    /// Far from the limit.
    #[default]
    Clear,
    /// Close enough to the limit to look at it.
    Near,
    /// At the limit or past it.
    Reached,
}

impl MeterLevel {
    /// Tone of the bar and of the sign beside the value.
    #[must_use]
    pub const fn tone(self) -> Tone {
        match self {
            Self::Clear => Tone::Accent,
            Self::Near => Tone::Warning,
            Self::Reached => Tone::Danger,
        }
    }
}

/// How sure the amount of a [`MeterPart`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Certainty {
    /// Final: it will not change.
    Settled,
    /// Used already, and still being measured.
    InProgress,
    /// Not used: set aside, so nothing else may take it.
    Reserved,
    /// Not used: an estimate of what is to come.
    Expected,
}

impl Certainty {
    /// Whether the amount is used, not only set aside or expected.
    #[must_use]
    pub const fn is_used(self) -> bool {
        match self {
            Self::Settled | Self::InProgress => true,
            Self::Reserved | Self::Expected => false,
        }
    }
}

/// One stretch of a [`MeterBar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MeterPart {
    pub certainty: Certainty,
    pub amount: u64,
}

/// What one cell of a [`MeterBar`] drawn in characters shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MeterCell {
    Part(Certainty),
    /// Free room below the limit.
    Unused,
    /// The limit itself, in a bar that is past it.
    Limit,
}

impl MeterCell {
    /// Every cell a bar can have.
    pub const ALL: [Self; 6] = [
        Self::Part(Certainty::Settled),
        Self::Part(Certainty::InProgress),
        Self::Part(Certainty::Reserved),
        Self::Part(Certainty::Expected),
        Self::Unused,
        Self::Limit,
    ];

    /// Block character of the cell, told apart from the others without color.
    #[must_use]
    pub const fn unicode(self) -> char {
        match self {
            Self::Part(Certainty::Settled) => '█',
            Self::Part(Certainty::InProgress) => '▓',
            Self::Part(Certainty::Reserved) => '═',
            Self::Part(Certainty::Expected) => '╌',
            Self::Unused => '░',
            Self::Limit => '┃',
        }
    }

    /// ASCII character of the cell.
    #[must_use]
    pub const fn ascii(self) -> char {
        match self {
            Self::Part(Certainty::Settled) => '#',
            Self::Part(Certainty::InProgress) => '=',
            Self::Part(Certainty::Reserved) => '-',
            Self::Part(Certainty::Expected) => '~',
            Self::Unused => '.',
            Self::Limit => '|',
        }
    }
}

/// The bar of a [`Meter`]: amounts laid end to end against a limit.
///
/// Amounts and limit are in one unit, whichever the writer picks. They measure
/// lengths, and give assistive technology the range in HTML: no renderer writes
/// them as text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MeterBar {
    /// Stretches from left to right, usually from the most certain to the least.
    pub parts: Vec<MeterPart>,
    pub limit: u64,
}

impl MeterBar {
    /// Creates an empty bar of `limit`.
    #[must_use]
    pub const fn new(limit: u64) -> Self {
        Self {
            parts: Vec::new(),
            limit,
        }
    }

    /// Appends one part after the ones the bar has.
    #[must_use]
    pub fn part(mut self, certainty: Certainty, amount: u64) -> Self {
        self.parts.push(MeterPart { certainty, amount });
        self
    }

    /// Sum of the parts that are used, whatever is set aside or expected.
    #[must_use]
    pub fn used(&self) -> u64 {
        self.parts
            .iter()
            .filter(|part| part.certainty.is_used())
            .fold(0, |sum, part| sum.saturating_add(part.amount))
    }

    /// Where each part ends, in steps, in a bar of `cells` cells with `steps`
    /// steps to a cell.
    ///
    /// The bar measures the limit, or the sum of its parts once that is past the
    /// limit. Something used takes one whole cell at least, and a sum below the
    /// limit leaves the last step free. Under two cells no bar can do both, and
    /// every part ends at zero.
    #[must_use]
    pub fn ends(&self, cells: u16, steps: u16) -> Vec<u32> {
        let portions: Vec<Portion> = self
            .parts
            .iter()
            .map(|part| Portion {
                amount: part.amount,
                always_seen: part.certainty.is_used(),
            })
            .collect();
        portion_ends(&portions, self.limit, cells, steps)
    }

    /// Step where the limit stands, when the sum of the parts is past it.
    ///
    /// `None` below the limit and exactly at it: there the end of the bar is the
    /// limit.
    #[must_use]
    pub fn limit_at(&self, cells: u16, steps: u16) -> Option<u32> {
        let total = self.parts.iter().map(|part| u128::from(part.amount)).sum();
        limit_step(total, self.limit, cells, steps)
    }

    /// The bar in `count` whole cells, from left to right.
    ///
    /// The limit takes the cell it stands in, or the one beside it when that is
    /// the only cell that shows something used.
    #[must_use]
    pub fn cells(&self, count: u16) -> Vec<MeterCell> {
        let ends = self.ends(count, 1);
        let mut cells: Vec<MeterCell> = (0..u32::from(count))
            .map(|cell| {
                self.parts
                    .iter()
                    .zip(&ends)
                    .find(|(_, end)| cell < **end)
                    .map_or(MeterCell::Unused, |(part, _)| {
                        MeterCell::Part(part.certainty)
                    })
            })
            .collect();
        if let Some(limit) = self.limit_at(count, 1) {
            let limit = limit as usize;
            let mut used = cells.iter().enumerate().filter_map(|(index, cell)| {
                matches!(cell, MeterCell::Part(certainty) if certainty.is_used()).then_some(index)
            });
            let stands = if used.next() == Some(limit) && used.next().is_none() {
                if limit + 1 < cells.len() {
                    limit + 1
                } else {
                    limit - 1
                }
            } else {
                limit
            };
            if let Some(cell) = cells.get_mut(stands) {
                *cell = MeterCell::Limit;
            }
        }
        cells
    }
}

/// One figure against a limit, inside [`crate::doc::Block::Meter`].
///
/// Without a [`MeterBar`] it is the words alone, for a figure with no limit.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Meter {
    /// What is measured: `Disk`, `Build minutes`.
    pub label: String,
    /// The figure, in the words a person reads: `42 of 50 GB`.
    pub value: RichText,
    /// What the figure leaves to know: `8 GB left`. A narrow surface drops it first.
    pub note: Option<String>,
    /// The whole meter in one sentence, for a screen reader. Without it the
    /// value and the note are read.
    pub description: Option<String>,
    pub level: MeterLevel,
    pub bar: Option<MeterBar>,
}

impl Meter {
    /// Creates a meter of words alone, far from any limit.
    #[must_use]
    pub fn new(label: impl Into<String>, value: impl Into<RichText>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            note: None,
            description: None,
            level: MeterLevel::Clear,
            bar: None,
        }
    }

    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    #[must_use]
    pub const fn level(mut self, level: MeterLevel) -> Self {
        self.level = level;
        self
    }

    #[must_use]
    pub fn bar(mut self, bar: MeterBar) -> Self {
        self.bar = Some(bar);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ascii(bar: &MeterBar, count: u16) -> String {
        bar.cells(count).into_iter().map(MeterCell::ascii).collect()
    }

    fn unicode(bar: &MeterBar, count: u16) -> String {
        bar.cells(count)
            .into_iter()
            .map(MeterCell::unicode)
            .collect()
    }

    /// 16.75 GB settled and 5.56 GB being measured, of 25 GB.
    fn running() -> MeterBar {
        MeterBar::new(2_500)
            .part(Certainty::Settled, 1_675)
            .part(Certainty::InProgress, 556)
    }

    #[test]
    fn each_part_ends_at_the_cell_its_running_sum_rounds_to() {
        assert_eq!(running().ends(14, 1), [9, 12]);
        assert_eq!(ascii(&running(), 14), "#########===..");
        assert_eq!(ascii(&running(), 9), "######==.");
        assert_eq!(unicode(&running(), 16), "███████████▓▓▓░░");
        assert_eq!(unicode(&running(), 20), "█████████████▓▓▓▓▓░░");
        assert_eq!(running().ends(14, 8), [75, 100]);
    }

    #[test]
    fn every_certainty_has_a_mark_of_its_own() {
        let bar = MeterBar::new(100)
            .part(Certainty::Settled, 30)
            .part(Certainty::InProgress, 20)
            .part(Certainty::Reserved, 20)
            .part(Certainty::Expected, 20);
        assert_eq!(ascii(&bar, 10), "###==--~~.");
        assert_eq!(unicode(&bar, 10), "███▓▓══╌╌░");
    }

    #[test]
    fn a_tiny_amount_is_seen_and_a_nearly_full_one_is_not_full() {
        let tiny = MeterBar::new(1_000_000).part(Certainty::Settled, 1);
        assert_eq!(ascii(&tiny, 10), "#.........");
        assert_eq!(tiny.ends(10, 8), [8], "one whole cell, not one eighth");

        let nearly = MeterBar::new(1_000_000).part(Certainty::Settled, 999_999);
        assert_eq!(ascii(&nearly, 10), "#########.");
        assert_eq!(nearly.ends(10, 8), [79], "one step short of the end");

        let nothing = MeterBar::new(100).part(Certainty::Settled, 0);
        assert_eq!(ascii(&nothing, 10), "..........");
    }

    #[test]
    fn something_used_is_seen_after_a_reservation_that_takes_the_bar() {
        let bar = MeterBar::new(1_000)
            .part(Certainty::Reserved, 998)
            .part(Certainty::InProgress, 1);
        assert_eq!(ascii(&bar, 10), "--------=.");
    }

    #[test]
    fn a_sum_past_the_limit_is_the_whole_bar_and_the_limit_is_marked() {
        let at = MeterBar::new(300).part(Certainty::Settled, 300);
        assert_eq!(ascii(&at, 10), "##########", "at the limit nothing is past");
        assert_eq!(at.limit_at(10, 1), None);

        let past = MeterBar::new(300).part(Certainty::Settled, 315);
        assert_eq!(unicode(&past, 11), "██████████┃");
        let far = MeterBar::new(300).part(Certainty::Settled, 600);
        assert_eq!(ascii(&far, 10), "#####|####");
        assert_eq!(far.limit_at(100, 100), Some(5_000));
    }

    #[test]
    fn the_limit_never_hides_the_only_cell_that_shows_something_used() {
        let bar = MeterBar::new(100)
            .part(Certainty::Settled, 90)
            .part(Certainty::Expected, 5_000);
        assert_eq!(ascii(&bar, 10), "#|~~~~~~~~");
    }

    #[test]
    fn a_bar_too_short_to_be_true_shows_nothing_used() {
        assert_eq!(ascii(&running(), 0), "");
        assert_eq!(ascii(&running(), 1), ".");
        assert_eq!(running().ends(1, 8), [0, 0]);
    }

    #[test]
    fn amounts_at_the_top_of_their_range_keep_their_lengths() {
        let bar = MeterBar::new(u64::MAX)
            .part(Certainty::Settled, u64::MAX)
            .part(Certainty::Expected, u64::MAX);
        assert_eq!(ascii(&bar, 10), "#####|~~~~");
        assert_eq!(bar.used(), u64::MAX);
        assert_eq!(bar.ends(u16::MAX, u16::MAX)[1], 65_535 * 65_535);
    }

    #[test]
    fn a_limit_of_zero_is_past_as_soon_as_something_is_used() {
        assert_eq!(ascii(&MeterBar::new(0), 4), "....");
        let used = MeterBar::new(0).part(Certainty::Settled, 1);
        assert_eq!(ascii(&used, 4), "|###");
    }
}
