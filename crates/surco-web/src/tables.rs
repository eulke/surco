//! Tables (0-column and ragged-row safe), command evidence, checklists, and diffstats.

use surco_core::bars::{BAR_WIDTH, fine_bar};
use surco_core::components::{
    COLUMNS, Cell, Check, Checklist, Column, Diffstat, Evidence, Found, Holds, Row, Table, Whole,
};
use surco_core::figures::signed_lines;
use surco_core::line::Tone;

use super::GLYPHS;
use super::notices::hung;
use super::text::{self, sanitize_url};

/// Renders a [`Table`], safely skipping 0-column or 0-row tables and padding ragged rows.
pub(super) fn table(table: &Table) -> String {
    if table.columns.is_empty() || table.rows.is_empty() {
        return String::new();
    }
    let rows: String = table
        .rows
        .iter()
        .map(|row| row_html(row, &table.columns))
        .collect();
    format!(
        r#"<div class="scroll"><table>{}<tbody>{rows}</tbody></table></div>"#,
        head(&table.columns)
    )
}

fn holds_class(holds: Holds) -> Option<&'static str> {
    match holds {
        Holds::State => Some("state"),
        Holds::Id => Some("id"),
        Holds::Figure => Some("figure"),
        Holds::Rest => Some("rest"),
        Holds::Words | Holds::Prose => None,
    }
}

fn element(name: &str, class: Option<&str>, inner: &str) -> String {
    match class {
        Some(class) => format!(r#"<{name} class="{class}">{inner}</{name}>"#),
        None => format!("<{name}>{inner}</{name}>"),
    }
}

fn toned(tone: Tone, text: &str) -> String {
    match (text::class_of(tone), tone) {
        (Some(class), _) => format!(r#"<span class="{class}">{text}</span>"#),
        (None, Tone::Strong) => format!("<b>{text}</b>"),
        (None, Tone::Command) => format!(r#"<code class="command">{text}</code>"#),
        (None, Tone::Added) => format!("<ins>{text}</ins>"),
        (None, Tone::Removed) => format!("<del>{text}</del>"),
        (None, _) => text.to_string(),
    }
}

fn head(columns: &[Column]) -> String {
    if columns.iter().all(|column| column.title.is_empty()) {
        return String::new();
    }
    let titles: String = columns
        .iter()
        .map(|column| element("th", holds_class(column.holds), &text::esc(&column.title)))
        .collect();
    format!("<thead><tr>{titles}</tr></thead>")
}

fn row_html(row: &Row, columns: &[Column]) -> String {
    let cells: String = (0..columns.len())
        .map(|at| {
            let column = &columns[at];
            let text = match row.cells.get(at) {
                Some(cell) => cell_html(cell, column.holds),
                None => String::new(),
            };
            let text = match (at, row.mark) {
                (0, Some(mark)) if text.is_empty() => text::mark(mark),
                (0, Some(mark)) => format!("{} {text}", text::mark(mark)),
                _ => text,
            };
            element("td", holds_class(column.holds), &text)
        })
        .collect();
    format!("<tr>{cells}</tr>")
}

fn cell_html(cell: &Cell, holds: Holds) -> String {
    let text = match holds {
        Holds::Id => id_cell(cell),
        Holds::State | Holds::Words | Holds::Figure | Holds::Rest | Holds::Prose => {
            if cell.tone == Tone::Command {
                text::esc(&cell.text).replace('\n', "<br>")
            } else {
                text::words(&cell.text)
            }
        }
    };
    toned(cell.tone, &text)
}

fn id_cell(cell: &Cell) -> String {
    let Some(id) = &cell.id else {
        return text::esc(&cell.text);
    };
    let Some(mid) = cell.text.get(id.clone()) else {
        return text::esc(&cell.text);
    };
    let before = cell.text.get(..id.start).unwrap_or_default();
    let after = cell.text.get(id.end..).unwrap_or_default();
    if cell.tone == Tone::Command {
        format!(
            "{}{}{}",
            text::esc(before).replace('\n', "<br>"),
            text::esc(mid),
            text::esc(after).replace('\n', "<br>")
        )
    } else {
        format!(
            "{}<code>{}</code>{}",
            text::words(before),
            text::esc(mid),
            text::words(after)
        )
    }
}

/// Renders command [`Evidence`] with quoted output and safe whole-output reference.
pub(super) fn evidence(evidence: &Evidence) -> String {
    let quoted = evidence.quoted();
    if quoted.is_empty() && evidence.whole.is_none() {
        return String::new();
    }
    let lines: Vec<String> = quoted.iter().map(|line| text::esc(line)).collect();
    let mut out = format!(r#"<div class="evidence"><pre>{}</pre>"#, lines.join("\n"));
    let above = evidence.above();
    if above > 0 {
        out.push_str(&format!(
            r#"<p class="above">{} above</p>"#,
            surco_core::text::counted(above, "line")
        ));
    }
    if let Some(whole) = &evidence.whole {
        out.push_str(&whole_output(whole));
    }
    out.push_str("</div>");
    out
}

fn whole_output(whole: &Whole) -> String {
    match whole {
        Whole::Command(command) => format!(
            r#"<div class="steps">{} <span class="does">whole output</span></div>"#,
            text::command(command)
        ),
        Whole::File { shown, path } => {
            let file_uri = surco_core::line::file_url(path);
            match sanitize_url(&file_uri) {
                Some(safe) => format!(
                    r#"<p class="above">whole output: <a href="{}"><code>{}</code></a></p>"#,
                    text::esc(&safe),
                    text::esc(shown)
                ),
                None => format!(
                    r#"<p class="above">whole output: <code>{}</code></p>"#,
                    text::esc(shown)
                ),
            }
        }
    }
}

/// Renders a verification [`Checklist`].
pub(super) fn checklist(list: &Checklist) -> String {
    let folded = list
        .fold()
        .map(|fold| fold_row(&fold.subject, &fold.names))
        .unwrap_or_default();
    let rows: String = list
        .unfolded()
        .map(|check| check_row(check, list.points_at(check)))
        .collect();
    if folded.is_empty() && rows.is_empty() {
        return String::new();
    }
    format!(r#"<ul class="checks">{folded}{rows}</ul>"#)
}

fn fold_row(subject: &str, names: &[&str]) -> String {
    let names: Vec<String> = names.iter().map(|name| text::words(name)).collect();
    let separator = GLYPHS.spaced_sep();
    format!(
        r#"<li>{} <span class="subject">{}</span> <span>{}</span></li>"#,
        text::mark(Found::Holds.mark()),
        text::words(&surco_core::text::one_line(subject)),
        names.join(separator.as_str()),
    )
}

fn check_row(check: &Check, pointed: bool) -> String {
    let pointer = match pointed {
        true => format!("{} ", text::esc(&GLYPHS.pointer().to_string())),
        false => String::new(),
    };
    let details: String = check
        .details
        .iter()
        .flat_map(|detail| detail.lines())
        .filter(|line| !line.trim().is_empty())
        .map(|line| format!("<li>{}</li>", text::words(line)))
        .collect();
    let details = match details.is_empty() {
        true => String::new(),
        false => format!(r#"<ul class="details">{details}</ul>"#),
    };
    format!(
        r#"<li>{pointer}{} <span class="subject">{}</span> <span>{}</span>{}{details}</li>"#,
        text::mark(check.found.mark()),
        text::words(&surco_core::text::one_line(&check.subject)),
        text::words(&check.said),
        hung(check.so.as_deref(), check.fix.as_ref()),
    )
}

/// Renders a per-file [`Diffstat`] including optional [`FileRow::note`] and overflow summary.
pub(super) fn diffstat(stat: &Diffstat) -> String {
    let more = stat
        .more
        .as_ref()
        .map(|more| format!(r#"<p class="foot">{}</p>"#, text::esc(&more.said(GLYPHS))))
        .unwrap_or_default();
    if stat.files.is_empty() {
        return more;
    }
    let [path, added, removed] = COLUMNS;
    let has_notes = stat
        .files
        .iter()
        .any(|file| file.note.as_deref().is_some_and(|n| !n.trim().is_empty()));
    let column = |title: &str, holds| Column::new(title, holds);
    let mut header_cols = vec![
        column(path, Holds::Id),
        column(added, Holds::Figure),
        column(removed, Holds::Figure),
        column("", Holds::Words),
    ];
    if has_notes {
        header_cols.push(column("note", Holds::Words));
    }
    let titles = head(&header_cols);
    let figure = |said: String, class| match said.is_empty() {
        true => r#"<td class="figure"></td>"#.to_string(),
        false => format!(r#"<td class="figure"><span class="{class}">{said}</span></td>"#),
    };
    let scale = stat.scale() as f64;
    let bar = |count: u64| fine_bar(count as f64, scale, BAR_WIDTH, GLYPHS).drawn();
    let rows: String = stat
        .files
        .iter()
        .map(|file| {
            let [added, removed] = signed_lines(file.added, file.removed, GLYPHS);
            let note_cell = if has_notes {
                let text = file
                    .note
                    .as_deref()
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .map(text::words)
                    .unwrap_or_default();
                format!(r#"<td class="rest">{text}</td>"#)
            } else {
                String::new()
            };
            format!(
                r#"<tr><td class="id"><code>{}</code></td>{}{}<td class="bar"><span class="done">{}</span><span class="failed">{}</span></td>{note_cell}</tr>"#,
                text::esc(&file.path),
                figure(added, "done"),
                figure(removed, "failed"),
                text::esc(&bar(file.added)),
                text::esc(&bar(file.removed)),
            )
        })
        .collect();
    format!(
        r#"<div class="scroll diffstat"><table>{titles}<tbody>{rows}</tbody></table>{more}</div>"#
    )
}
