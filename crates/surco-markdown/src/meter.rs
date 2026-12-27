//! [`Meter`] and [`Bars`] in Markdown: a bar is a code span of block characters,
//! so it keeps its width in any font, and the words stand beside it.
//!
//! The plain text of a chat message leaves the drawings out: read aloud, a bar is
//! a list of block names, and the words beside it already say the figure.

use surco_core::bars::Bars;
use surco_core::doc::{ColumnAlign, TableColumn, TableRow};
use surco_core::meter::{Meter, MeterCell};
use surco_core::text::RichText;

use super::{RenderMode, render_rich_text, render_table};

/// Stands for each backtick of a drawing until [`super::chat`] has made the plain
/// text, to tell the drawing from a code span of the writer's. It is a Unicode
/// noncharacter, kept for use inside a program and never for text.
pub(super) const DRAWING: char = '\u{FDD0}';

/// Cells of a meter: each is five percent of the bar.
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
        format!("{} ", drawing(&cells, mode))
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
                    RichText::plain(drawing(&bar, mode))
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
            let mark = drawing(entry.mark.unicode.encode_utf8(&mut [0; 4]), mode);
            format!("{mark} {}", entry.label)
        })
        .collect();
    if legend.is_empty() {
        table
    } else {
        format!("{table}\n\n{}", legend.join(", "))
    }
}

fn drawing(cells: &str, mode: RenderMode) -> String {
    let tick = match mode {
        RenderMode::Forge => '`',
        RenderMode::Chat => DRAWING,
    };
    format!("{tick}{cells}{tick}")
}

/// Whether `cell` of a table holds a drawing and nothing else.
pub(super) fn is_drawing(cell: &str) -> bool {
    !cell.is_empty() && without_drawings(cell).is_empty()
}

/// `line` without its drawings, each with the space after it, whole or cut before
/// its end. Text of the writer's between two [`DRAWING`] is no drawing, and stays.
pub(super) fn without_drawings(line: &str) -> String {
    let mut pieces = line.split(DRAWING);
    let mut kept = String::from(pieces.next().unwrap_or_default());
    let mut beside_a_drawing = false;
    for piece in pieces {
        let is_drawn = !piece.is_empty() && piece.chars().all(is_of_a_drawing);
        if !is_drawn {
            let after = piece.strip_prefix(' ').filter(|_| beside_a_drawing);
            kept.push_str(after.unwrap_or(piece));
        }
        beside_a_drawing = is_drawn;
    }
    kept
}

/// Whether `c` is of the Unicode blocks the marks of a bar come from, or says that
/// one was cut.
const fn is_of_a_drawing(c: char) -> bool {
    matches!(c, '\u{2500}'..='\u{25FF}' | '…')
}

#[cfg(test)]
mod tests {
    use crate::{Limits, chat, page};
    use surco_core::bars::{Bars, BarsPart, BarsRow};
    use surco_core::doc::{Block, Document, TableColumn, TableRow};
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
    fn a_code_span_of_blocks_the_writer_wrote_stays_in_the_plain_text() {
        let mark = RichText::plain("The mark ")
            .push_code("█")
            .push_plain(" means settled");
        let table = Block::Table {
            caption: None,
            columns: vec![TableColumn::new("Mark"), TableColumn::new("Meaning")],
            rows: vec![TableRow::new(vec![
                RichText::new().push_code("▓▓"),
                RichText::plain("in progress"),
            ])],
            empty: None,
        };
        let doc = disk().with(Block::paragraph(mark)).with(table);
        assert_eq!(
            chat(&doc, Limits::SLACK)[0].plain,
            "Disk: 22.31 of 25 GB, 2.69 GB left\n\n\
             The mark █ means settled\n\n\
             Mark  Meaning\n\
             ▓▓  in progress"
        );
    }

    #[test]
    fn no_mark_of_a_drawing_reaches_the_plain_text() {
        let parts = ["a", "b", "c", "d", "e", "f", "g", "h"];
        let row = parts.iter().fold(BarsRow::new("all", "8 GB"), |row, name| {
            row.part(BarsPart::new(1).label(*name))
        });
        let bar = MeterBar::new(4)
            .part(Certainty::Settled, 1)
            .part(Certainty::InProgress, 1)
            .part(Certainty::Reserved, 1)
            .part(Certainty::Expected, 2);
        let doc = Document::new()
            .with(Block::Bars(Bars::new(9).row(row)))
            .with(Block::Meter(Meter::new("Disk", "5 of 4 GB").bar(bar)));
        assert_eq!(
            chat(&doc, Limits::SLACK)[0].plain,
            "all  8 GB\n\na, b, c, d, e, f, g, h\n\nDisk: 5 of 4 GB"
        );
    }

    #[test]
    fn text_that_holds_the_marker_of_a_drawing_is_not_taken_for_one() {
        let value = "10\u{FDD0}and\u{FDD0}20 GB";
        let doc = Document::new().with(Block::Meter(Meter::new("Disk", value)));
        assert_eq!(chat(&doc, Limits::SLACK)[0].plain, "Disk: 10and20 GB");
    }

    #[test]
    fn a_pipe_in_a_label_stays_in_the_plain_text_of_a_table() {
        assert_eq!(
            chat(&cache(), Limits::SLACK)[0].plain,
            "By store\nhot | warm  10 GB\ncold    0 GB\n\nread, written"
        );
    }

    #[test]
    fn a_bar_cut_by_the_limit_of_a_message_stays_out_of_the_plain_text() {
        let [first, ..] = &chat(&disk(), Limits::new(20, 100))[..] else {
            panic!("one message");
        };
        assert_eq!(first.markdown, "**Disk**: `████████…");
        assert_eq!(first.plain, "Disk:");
    }
}
