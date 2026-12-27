//! [`Bars`]: rows compared at one scale.
//!
//! Every row is drawn against the same amount, so a bar twice as long is twice
//! as much, across the rows and across two blocks of one [`Bars::scale`]. A row
//! says its figure in words beside the bar, and the parts of a bar are named
//! once, in the legend.
//!
//! Each name in the legend has a [`PartMark`] as well as a tone, so a surface
//! without color tells the parts apart, until the marks of [`PartMark::ALL`] run
//! out.
//!
//! Not [`crate::meter::Meter`], which holds one figure against a limit, nor
//! [`crate::doc::ChartSpec`], which has axes.

use surco_tokens::Tone;

use crate::lengths::{Portion, portion_ends};

/// Characters that fill the cells of one part, with and without Unicode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PartMark {
    pub unicode: char,
    pub ascii: char,
}

impl PartMark {
    /// Mark of the parts that have no name; a legend uses it only when all have one.
    const SOLID: Self = Self::new('█', '#');

    /// Every mark, in the order a legend hands them out, and again from its first
    /// once they run out. The ones as tall as the row come first, so a part does
    /// not look like less than its length says.
    pub const ALL: [Self; 8] = [
        Self::SOLID,
        Self::new('▒', '='),
        Self::new('░', '-'),
        Self::new('▓', '+'),
        Self::new('▄', 'o'),
        Self::new('▀', 'x'),
        Self::new('━', ':'),
        Self::new('┅', '~'),
    ];

    const fn new(unicode: char, ascii: char) -> Self {
        Self { unicode, ascii }
    }
}

/// One stretch of a [`BarsRow`].
///
/// Not [`crate::doc::BarSegment`], whose count is printed: this amount is only a
/// length, and the row says its figure in its own words.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BarsPart {
    /// Name in the legend, shared by every part of the same kind.
    pub label: Option<String>,
    pub tone: Tone,
    pub amount: u64,
}

impl BarsPart {
    /// Creates an accent stretch with no name in the legend.
    #[must_use]
    pub const fn new(amount: u64) -> Self {
        Self {
            label: None,
            tone: Tone::Accent,
            amount,
        }
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    fn name(&self) -> Option<&str> {
        self.label.as_deref().filter(|label| !label.is_empty())
    }
}

/// One row of [`Bars`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BarsRow {
    /// What the row measures: `compile`, `linux`.
    pub label: String,
    /// The figure of the row, in the words a person reads.
    pub value: String,
    pub parts: Vec<BarsPart>,
}

impl BarsRow {
    #[must_use]
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            parts: Vec::new(),
        }
    }

    #[must_use]
    pub fn part(mut self, part: BarsPart) -> Self {
        self.parts.push(part);
        self
    }
}

/// A name in the legend of [`Bars`], in the tone of the first part that has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BarsLegendEntry<'a> {
    pub label: &'a str,
    pub tone: Tone,
    pub mark: PartMark,
}

/// Rows compared at one scale, inside [`crate::doc::Block::Bars`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Bars {
    /// What the rows are, as the heading of the comparison.
    pub title: Option<String>,
    /// Amount a full bar stands for. A row past it stretches the scale of all.
    pub of: u64,
    pub rows: Vec<BarsRow>,
}

impl Bars {
    /// Creates an empty comparison where a full bar is `of`.
    #[must_use]
    pub const fn new(of: u64) -> Self {
        Self {
            title: None,
            of,
            rows: Vec::new(),
        }
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub fn row(mut self, row: BarsRow) -> Self {
        self.rows.push(row);
        self
    }

    /// Amount a full bar stands for once every row fits: [`Bars::of`], or the
    /// longest row when that is more.
    #[must_use]
    pub fn scale(&self) -> u64 {
        self.rows
            .iter()
            .map(|row| {
                row.parts
                    .iter()
                    .fold(0, |sum: u64, part| sum.saturating_add(part.amount))
            })
            .fold(self.of, u64::max)
    }

    /// Where each part of `row` ends, in steps, in a bar of `cells` cells with
    /// `steps` steps to a cell.
    ///
    /// A row with something in it takes one whole cell at least, and a row below
    /// the scale leaves the last step free. Under two cells every part ends at
    /// zero.
    #[must_use]
    pub fn ends(&self, row: &BarsRow, cells: u16, steps: u16) -> Vec<u32> {
        let portions: Vec<Portion> = row
            .parts
            .iter()
            .map(|part| Portion {
                amount: part.amount,
                always_seen: true,
            })
            .collect();
        portion_ends(&portions, self.scale(), cells, steps)
    }

    /// The filled cells of `row` in a bar of `count`, from left to right.
    #[must_use]
    pub fn cells(&self, row: &BarsRow, count: u16) -> Vec<(PartMark, Tone)> {
        let legend = self.legend();
        let mut cells = Vec::with_capacity(usize::from(count));
        for (part, end) in row.parts.iter().zip(self.ends(row, count, 1)) {
            let mark = legend
                .iter()
                .find(|entry| part.label.as_deref() == Some(entry.label))
                .map_or(PartMark::SOLID, |entry| entry.mark);
            cells.resize(end as usize, (mark, part.tone));
        }
        cells
    }

    /// Names of the parts in the order they first appear, each with its mark.
    /// Empty when no part has a label.
    #[must_use]
    pub fn legend(&self) -> Vec<BarsLegendEntry<'_>> {
        let parts = || self.rows.iter().flat_map(|row| &row.parts);
        let taken = usize::from(parts().any(|part| part.name().is_none()));
        let mut marks = PartMark::ALL.iter().copied().skip(taken).cycle();
        let mut legend: Vec<BarsLegendEntry<'_>> = Vec::new();
        for part in parts() {
            let Some(label) = part.name() else {
                continue;
            };
            if legend.iter().any(|entry| entry.label == label) {
                continue;
            }
            if let Some(mark) = marks.next() {
                legend.push(BarsLegendEntry {
                    label,
                    tone: part.tone,
                    mark,
                });
            }
        }
        legend
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ascii(bars: &Bars, row: usize, count: u16) -> String {
        bars.cells(&bars.rows[row], count)
            .into_iter()
            .map(|(mark, _)| mark.ascii)
            .collect()
    }

    #[test]
    fn rows_share_one_scale_and_a_longer_row_stretches_it() {
        let bars = Bars::new(100)
            .row(BarsRow::new("whole", "100").part(BarsPart::new(100)))
            .row(BarsRow::new("half", "50").part(BarsPart::new(50)))
            .row(BarsRow::new("tiny", "0.1").part(BarsPart::new(1)))
            .row(BarsRow::new("none", "0"));
        assert_eq!(ascii(&bars, 0, 10), "##########");
        assert_eq!(ascii(&bars, 1, 10), "#####");
        assert_eq!(ascii(&bars, 2, 10), "#");
        assert_eq!(ascii(&bars, 3, 10), "");

        let stretched = bars.row(BarsRow::new("double", "200").part(BarsPart::new(200)));
        assert_eq!(stretched.scale(), 200);
        assert_eq!(ascii(&stretched, 0, 10), "#####");
        assert_eq!(ascii(&stretched, 4, 10), "##########");
    }

    #[test]
    fn a_name_keeps_its_mark_in_every_row() {
        let read = |amount| BarsPart::new(amount).label("read").tone(Tone::Info);
        let write = |amount| BarsPart::new(amount).label("write").tone(Tone::Accent);
        let bars = Bars::new(10)
            .row(BarsRow::new("a", "10").part(read(6)).part(write(4)))
            .row(BarsRow::new("b", "5").part(write(5)));
        assert_eq!(ascii(&bars, 0, 10), "######====");
        assert_eq!(ascii(&bars, 1, 10), "=====");
        let legend: Vec<(&str, Tone, char)> = bars
            .legend()
            .iter()
            .map(|entry| (entry.label, entry.tone, entry.mark.unicode))
            .collect();
        assert_eq!(
            legend,
            [("read", Tone::Info, '█'), ("write", Tone::Accent, '▒')]
        );
    }

    #[test]
    fn a_part_without_a_name_shares_its_mark_with_none_of_the_names() {
        let mut row = BarsRow::new("a", "10").part(BarsPart::new(1));
        for name in ["b", "c", "d", "e", "f", "g", "h", "i"] {
            row = row.part(BarsPart::new(1).label(name));
        }
        let bars = Bars::new(9).row(row);
        assert_eq!(ascii(&bars, 0, 9), "#=-+ox:~=");
    }

    #[test]
    fn unnamed_parts_leave_the_legend_empty() {
        let bars = Bars::new(10).row(BarsRow::new("a", "10").part(BarsPart::new(10)));
        assert!(bars.legend().is_empty());
    }
}
