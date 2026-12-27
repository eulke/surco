//! [`Meter`] and [`Bars`] in Markdown: a bar is a code span of block characters,
//! so it keeps its width in any font, and the words stand beside it.
//!
//! The plain text of a chat message leaves the drawings out: read aloud, a bar is
//! a list of block names, and the words beside it already say the figure.

use surco_core::bars::{Bars, PartMark};
use surco_core::doc::{ColumnAlign, TableColumn, TableRow};
use surco_core::meter::{Meter, MeterCell};
use surco_core::text::RichText;

use super::{RenderMode, inline_code_span, render_rich_text, render_table};

/// Cells of a meter: a twentieth of the limit each, and short enough that the
/// words stay on the same line in a chat on a phone.
const METER_CELLS: u16 = 20;

/// Cells of a full bar in a row of a table, which shares the line with a label
/// and a figure.
const BARS_CELLS: u16 = 12;

pub(super) fn render_meter(meter: &Meter, mode: RenderMode) -> String {
    let mut words = render_rich_text(&meter.value, mode);
    if let Some(note) = meter.note.as_deref().filter(|note| !note.is_empty()) {
        words.push_str(", ");
        words.push_str(note);
    }
    let bar = meter.bar.as_ref().map(|bar| {
        let cells: String = bar
            .cells(METER_CELLS)
            .into_iter()
            .map(MeterCell::unicode)
            .collect();
        format!("{} ", inline_code_span(&cells))
    });
    let label = if meter.label.is_empty() {
        String::new()
    } else {
        format!("**{}**: ", meter.label)
    };
    format!("{label}{}{words}", bar.unwrap_or_default())
}

pub(super) fn render_bars(bars: &Bars, mode: RenderMode) -> String {
    if bars.rows.is_empty() {
        return String::new();
    }
    let mut columns = vec![
        TableColumn::new(bars.title.as_deref().unwrap_or_default()),
        TableColumn::new(""),
        TableColumn::new("").align(ColumnAlign::Right),
    ];
    let has_parts = bars.rows.iter().any(|row| !row.parts.is_empty());
    if !has_parts {
        columns.remove(1);
    }
    let rows: Vec<TableRow> = bars
        .rows
        .iter()
        .map(|row| {
            let mut cells = vec![RichText::plain(row.label.as_str())];
            if has_parts {
                let bar: String = bars
                    .cells(row, BARS_CELLS)
                    .into_iter()
                    .map(|(mark, _)| mark.unicode)
                    .collect();
                cells.push(if bar.is_empty() {
                    RichText::new()
                } else {
                    RichText::new().push_code(bar)
                });
            }
            cells.push(RichText::plain(row.value.as_str()));
            TableRow::new(cells)
        })
        .collect();
    let table = render_table(None, &columns, &rows, None, mode);

    let legend: Vec<String> = bars
        .legend()
        .iter()
        .map(|entry| {
            let mark = inline_code_span(entry.mark.unicode.encode_utf8(&mut [0; 4]));
            format!("{mark} {}", entry.label)
        })
        .collect();
    if legend.is_empty() {
        table
    } else {
        format!("{table}\n\n{}", legend.join(", "))
    }
}

/// Whether `cell` of a table holds a bar and nothing else.
pub(super) fn is_drawing(cell: &str) -> bool {
    !cell.is_empty() && without_drawings(cell).is_empty()
}

/// `line` without the code spans that hold a bar or a mark of a legend, and
/// nothing else.
pub(super) fn without_drawings(line: &str) -> String {
    let mut kept = String::with_capacity(line.len());
    let mut rest = line;
    while let Some((before, inside)) = rest.split_once('`') {
        kept.push_str(before);
        let drawn = inside
            .find(|character| !is_bar_character(character))
            .unwrap_or(inside.len());
        let (_, after) = inside.split_at(drawn);
        rest = match after.strip_prefix('`') {
            Some(after) if drawn > 0 && !kept.ends_with('`') => {
                after.strip_prefix(' ').unwrap_or(after)
            }
            Some(_) | None => {
                kept.push('`');
                inside
            }
        };
    }
    kept.push_str(rest);
    kept
}

fn is_bar_character(character: char) -> bool {
    MeterCell::ALL
        .iter()
        .any(|cell| cell.unicode() == character)
        || PartMark::ALL.iter().any(|mark| mark.unicode == character)
}

#[cfg(test)]
mod tests {
    use crate::{Limits, chat, page};
    use surco_core::bars::{Bars, BarsPart, BarsRow};
    use surco_core::doc::{Block, Document};
    use surco_core::meter::{Certainty, Meter, MeterBar};
    use surco_core::text::{RichText, TextRun};

    fn disk() -> Document {
        let value = RichText::new()
            .push_run(TextRun::plain("22.31").strong())
            .push_plain(" of 25 GB");
        Document::new().with(Block::Meter(
            Meter::new("Disk", value).note("2.69 GB left").bar(
                MeterBar::new(2_500)
                    .part(Certainty::Settled, 1_675)
                    .part(Certainty::InProgress, 556),
            ),
        ))
    }

    fn cache() -> Document {
        let read = |amount| BarsPart::new(amount).label("read");
        let written = |amount| BarsPart::new(amount).label("written");
        Document::new().with(Block::Bars(
            Bars::new(10)
                .title("By store")
                .row(
                    BarsRow::new("hot | warm", "10 GB")
                        .part(read(6))
                        .part(written(4)),
                )
                .row(BarsRow::new("cold", "0 GB")),
        ))
    }

    #[test]
    fn a_meter_is_its_label_a_bar_in_code_and_its_words() {
        assert_eq!(
            page(&disk()).trim(),
            "**Disk**: `█████████████▓▓▓▓▓░░` **22.31** of 25 GB, 2.69 GB left"
        );
        let words = Document::new().with(Block::Meter(Meter::new("", "18 files")));
        assert_eq!(page(&words).trim(), "18 files");
    }

    #[test]
    fn bars_are_a_table_with_a_legend() {
        assert_eq!(
            page(&cache()).trim(),
            "| By store |  |  |\n\
             | :--- | :--- | ---: |\n\
             | hot \\| warm | `███████▒▒▒▒▒` | 10 GB |\n\
             | cold |  | 0 GB |\n\n\
             `█` read, `▒` written"
        );
    }

    #[test]
    fn the_plain_text_of_a_message_has_the_words_and_no_drawing() {
        let [disk] = &chat(&disk(), Limits::SLACK)[..] else {
            panic!("one message");
        };
        assert!(disk.markdown.contains("`█████████████▓▓▓▓▓░░`"));
        assert_eq!(disk.plain, "Disk: 22.31 of 25 GB, 2.69 GB left");

        let rows =
            Document::new()
                .with(Block::Bars(Bars::new(10).row(
                    BarsRow::new("cold", "4 GB").part(BarsPart::new(4).label("read")),
                )));
        let [rows] = &chat(&rows, Limits::SLACK)[..] else {
            panic!("one message");
        };
        assert_eq!(rows.plain, "cold  4 GB\n\nread");
    }

    #[test]
    fn code_that_is_not_a_bar_stays_in_the_plain_text() {
        let doc = Document::new().with(Block::paragraph(
            RichText::plain("run ")
                .push_code("cargo █ test")
                .push_plain(" now"),
        ));
        assert_eq!(chat(&doc, Limits::SLACK)[0].plain, "run cargo █ test now");
    }
}
