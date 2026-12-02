//! Pure GitHub-Flavored Markdown rendering surface for Surco.
//!
//! `surco-markdown` renders [`Doc`] documents, all 46 [`Block`] variants,
//! [`Element`](surco_core::Element) trees, and [`Screen`]
//! layouts into clean GitHub-Flavored Markdown with zero ANSI escapes, zero
//! fixed-width wrapping, and zero terminal dependencies.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

mod asked;
mod card;
mod code;
mod decision;
mod description;
mod desk;
mod diffstat;
mod element;
mod fence;
mod findings;
mod fold;
mod headline;
mod problem;
mod screen;
mod text;

pub use description::{Description, Leaves};
pub use surco_core::{Depth, Doc, Glyphs, Look, Motion, Paint, Surface, Width};

use surco_core::components::{
    Cell, Check, Checklist, Concern, Evidence, Fields, Fold, Holds, Marked, Next, Paths, Reads,
    Section, Table, Whole,
};
use surco_core::{Block, Mark, Screen};

use text::{
    cell, cell_code_span, code_span, item, line, literal, normalize_newlines, plain_text, rows,
};

const SO: &str = "so";
const FIX: &str = "fix";
const NEXT: &str = "next";
const HELP: &str = "help:";
const REFUSED: &str = "error:";
const NOTHING_NEEDS_YOU: &str = "nothing needs you";

/// The glyph set a Markdown reader is drawn with: any viewer renders Unicode.
const GLYPHS: Glyphs = Glyphs::Unicode;

/// How one page is written: as a standalone Markdown file or as a forge
/// description, what detail layers it omits, and whether the current block
/// sits inside an HTML `<details>` fold.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Page {
    description: bool,
    leaves: Leaves,
    folded: bool,
}

/// Pure GitHub-Flavored Markdown rendering surface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Markdown;

impl Markdown {
    /// Creates a [`Markdown`] surface instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// The [`Look`] a document is built with for a Markdown reader: Unicode
    /// glyphs, plain paint, unbounded width (viewers wrap prose), and no motion.
    #[must_use]
    pub fn look(&self) -> Look {
        Look {
            glyphs: GLYPHS,
            paint: Paint::Plain,
            width: Width::of(None, None),
            motion: Motion::Still,
        }
    }

    /// Renders a full-screen [`Screen`] layout into GFM Markdown in reading order.
    #[must_use]
    pub fn screen(&self, screen: &Screen) -> String {
        screen::written(
            screen,
            Page {
                description: false,
                leaves: Leaves::Nothing,
                folded: false,
            },
        )
    }
}

impl Surface for Markdown {
    /// The rendered Markdown document, with non-empty blocks separated by a blank line.
    type Output = String;

    fn draw(&self, doc: &Doc) -> String {
        drawn(
            doc,
            Page {
                description: false,
                leaves: Leaves::Nothing,
                folded: false,
            },
        )
    }
}

/// `doc` written as `page` says, its blocks separated by a blank line.
fn drawn(doc: &Doc, page: Page) -> String {
    let blocks: Vec<String> = doc
        .blocks()
        .iter()
        .enumerate()
        .map(|(at, b)| match (at, b) {
            (0, Block::Headline(headline)) => headline::first(headline, page),
            _ => block(b, 0, page),
        })
        .filter(|rendered| !rendered.trim().is_empty())
        .collect();
    match blocks.is_empty() {
        true => String::new(),
        false => format!("{}\n", blocks.join("\n\n")),
    }
}

/// Exhaustively renders every [`Block`] variant at `depth` under `page`.
fn block(block: &Block, depth: usize, page: Page) -> String {
    match block {
        Block::Headline(headline) => headline::headline(headline),
        Block::SegmentBar(bar) => screen::segment_bar(bar),
        Block::Gist(gist) => plain_text(&gist.said),
        Block::Fields(fields) => self::fields(fields),
        Block::Labelled(labelled) => rows(&labelled.laid(usize::MAX, GLYPHS)),
        Block::Table(table) => self::table(table),
        Block::Evidence(evidence) => self::evidence(evidence),
        Block::Said(said) => self::said(&said.0),
        Block::Paths(paths) => self::paths(paths),
        Block::Diffstat(stat) => diffstat::diffstat(stat),
        Block::Title(title) => headline::title(title, page),
        Block::Heading(title) => {
            if title.trim().is_empty() {
                String::new()
            } else {
                format!("{} {}", "#".repeat((2 + depth).min(6)), plain_text(title))
            }
        }
        Block::Section(section) => self::section(section, depth, page),
        Block::Fold(Fold(section)) => fold::fold(section, depth, page),
        Block::Prose(prose) => plain_text(&prose.0),
        Block::Note(note) => {
            if note.0.trim().is_empty() {
                String::new()
            } else {
                format!("_{}_", plain_text(&note.0))
            }
        }
        Block::Markdown(text) => fence::closed(text.trim()),
        Block::Marked(marked) => self::marked(marked, page),
        Block::Findings(list) => findings::findings(list),
        Block::Problem(problem) => problem::problem(problem),
        Block::Refusal(refusal) => problem::refusal(refusal),
        Block::Concern(concern) => self::concern(concern),
        Block::Checklist(list) => self::checklist(list),
        Block::Lines(lines) | Block::Rows(lines) => rows(lines),
        Block::Decision(decision) => decision::decision(decision),
        Block::Card(card) => card::card(card, page),
        Block::Desk(desk) => desk::desk(desk),
        Block::TypedAnswer(asked) => asked::typed_answer(asked),
        Block::ChoiceList(list) => asked::choice_list(list),
        Block::WordChoice(choice) => screen::word_choice(choice),
        Block::Form(form) => asked::form(form),
        Block::Survey(survey) => asked::survey(survey, depth, page),
        Block::Attention(attention) => screen::attention(attention),
        Block::Noted(noted) => screen::noted(noted),
        Block::Next(next) => self::next(next),
        Block::SameAtAShell(same) => screen::same_at_a_shell(same),
        Block::Legend(legend) => screen::legend(legend),
        Block::KeyList(list) => screen::key_list(list),
        Block::Diagram(diagram) => code::diagram(diagram),
        Block::Code(shown) => code::drawn(shown, page),
        Block::Feed(feed) => screen::feed(feed),
        Block::Meter(meter) => screen::meter(meter),
        Block::Wordmark(wordmark) => screen::wordmark(wordmark),
        Block::Horizon(_) => String::new(),
        Block::Element(element) => element::render(element, depth, page),
    }
}

/// Lines a message says whole, each kept on its own line by a hard break.
fn said(lines: &[String]) -> String {
    lines
        .iter()
        .map(|entry| plain_text(entry))
        .collect::<Vec<_>>()
        .join("  \n")
}

fn fields(fields: &Fields) -> String {
    let mut items: Vec<String> = Vec::new();
    let mut above: Option<&str> = None;
    for field in fields.rows() {
        let value = match field.reads {
            Reads::Words => plain_text(&field.value),
            Reads::Literal => literal(&field.value),
            Reads::Command => code_span(&field.value),
        };
        let value = match field.mark {
            Some(mark) => format!("{} {value}", GLYPHS.mark(mark)),
            None => value,
        };
        let goes_on = field.label.is_empty() || above == Some(field.label.as_str());
        above = Some(field.label.as_str());
        match (goes_on, items.last_mut()) {
            (true, Some(existing)) => {
                existing.push_str("  \n");
                existing.push_str(&item("  ", "  ", &value));
            }
            _ => items.push(item(
                &format!("- {}: ", plain_text(&field.label)),
                "  ",
                &value,
            )),
        }
    }
    items.join("\n")
}

/// What leads a section's title, with the space that sets it apart: its
/// mark, its place in a numbered list, or the pointer where it stands on it.
fn lead(section: &Section) -> String {
    match section.lead {
        Some(surco_core::components::Lead::Mark(mark)) => format!("{} ", GLYPHS.mark(mark)),
        Some(surco_core::components::Lead::Ordinal(at)) => format!("{at}  "),
        Some(surco_core::components::Lead::Pointer { on: true }) => {
            format!("{} ", GLYPHS.pointer())
        }
        Some(surco_core::components::Lead::Pointer { on: false }) | None => String::new(),
    }
}

/// A section: its title as a heading a level under the document's, and
/// each of its blocks a level deeper.
fn section(section: &Section, depth: usize, page: Page) -> String {
    let title_text = line(&section.title);
    let lead_text = lead(section);
    let mut parts = Vec::new();
    let body_depth = if title_text.trim().is_empty() && lead_text.trim().is_empty() {
        depth
    } else {
        let heading_level = "#".repeat((2 + depth).min(6));
        let heading_body = format!("{lead_text}{}", title_text.trim());
        parts.push(format!("{heading_level} {}", heading_body.trim_end()));
        depth + 1
    };
    parts.extend(
        section
            .blocks
            .iter()
            .map(|inner| block(inner, body_depth, page))
            .filter(|drawn| !drawn.trim().is_empty()),
    );
    parts.join("\n\n")
}

/// A list of items that each carry the same mark. A caution outside a fold
/// is an alert; anywhere else, each item is a list item with its mark beside
/// it, and each further line of an item kept under the item's first line.
fn marked(marked: &Marked, page: Page) -> String {
    match (marked.mark, page.folded) {
        (Mark::Caution, false) if !marked.items.is_empty() => alert(marked),
        _ => {
            let first = format!("- {} ", GLYPHS.mark(marked.mark));
            marked
                .items
                .iter()
                .map(|entry| item(&first, "  ", &plain_text(entry)))
                .collect::<Vec<_>>()
                .join("\n")
        }
    }
}

/// A caution as an alert: its tag on a line of its own, then each item as a
/// list item within the quote, each further line of it kept inside the quote.
fn alert(marked: &Marked) -> String {
    std::iter::once("> [!CAUTION]".to_string())
        .chain(
            marked
                .items
                .iter()
                .map(|entry| item("> - ", ">   ", &plain_text(entry))),
        )
        .collect::<Vec<_>>()
        .join("\n")
}

/// A table with its header: an id as code, a row's mark in front of its
/// first cell. Handles 0-column tables and ragged rows safely.
fn table(table: &Table) -> String {
    if table.columns.is_empty() {
        return String::new();
    }
    let mut out = String::from("|");
    for column in &table.columns {
        match column.title.as_str() {
            "" => out.push_str(" |"),
            title => out.push_str(&format!(" {} |", cell(title))),
        }
    }
    out.push_str(&format!("\n|{}", "---|".repeat(table.columns.len())));
    for row in &table.rows {
        out.push_str("\n|");
        for (at, column) in table.columns.iter().enumerate() {
            let mut said = match row.cells.get(at) {
                Some(cell_val) => match column.holds {
                    Holds::Id => id_cell(cell_val),
                    Holds::State | Holds::Words | Holds::Figure | Holds::Rest | Holds::Prose => {
                        cell(&cell_val.text)
                    }
                },
                None => String::new(),
            };
            if let (0, Some(mark)) = (at, row.mark) {
                said = match said.is_empty() {
                    true => GLYPHS.mark(mark).to_string(),
                    false => format!("{} {said}", GLYPHS.mark(mark)),
                };
            }
            out.push_str(&format!(" {said} |"));
        }
    }
    out
}

/// A cell of an id column: its id as code, and whatever the cell says around it as words.
fn id_cell(said: &Cell) -> String {
    let Some(id) = &said.id else {
        return cell_code_span(&said.text);
    };
    let Some(mid) = said.text.get(id.clone()) else {
        return cell_code_span(&said.text);
    };
    let before = said.text.get(..id.start).unwrap_or_default();
    let after = said.text.get(id.end..).unwrap_or_default();
    [cell(before), cell_code_span(mid), cell(after)]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn evidence(evidence: &Evidence) -> String {
    let quoted = normalize_newlines(&evidence.quoted().join("\n"));
    let fence = code::fence(&quoted);
    let mut out = format!("{fence}\n{quoted}\n{fence}");
    let mut rest = Vec::new();
    let above = evidence.above();
    if above > 0 {
        rest.push(format!(
            "{} above",
            surco_core::text::counted(above, "line")
        ));
    }
    if let Some(whole) = &evidence.whole {
        rest.push(match whole {
            Whole::File { shown, .. } => format!("whole output: {}", code_span(shown)),
            Whole::Command(command) => format!("whole output: {}", code_span(command)),
        });
    }
    if !rest.is_empty() {
        out.push_str(&format!("\n\n{}", rest.join(&GLYPHS.spaced_sep())));
    }
    out
}

fn paths(paths: &Paths) -> String {
    std::iter::once(plain_text(&paths.heading))
        .chain(paths.paths.iter().map(|note| {
            let path = code_span(&note.path.display().to_string());
            match &note.reason {
                Some(reason) => format!(
                    "- {path} ({})",
                    plain_text(&surco_core::text::one_line(reason))
                ),
                None => format!("- {path}"),
            }
        }))
        .collect::<Vec<_>>()
        .join("\n")
}

fn checklist(list: &Checklist) -> String {
    let sep = GLYPHS.spaced_sep();
    let fold = list.fold().map(|fold| {
        let names: Vec<String> = fold.names.iter().map(|name| plain_text(name)).collect();
        let head = format!(
            "- {} **{}** ",
            GLYPHS.mark(surco_core::components::Found::Holds.mark()),
            plain_text(&surco_core::text::one_line(&fold.subject))
        );
        item(&head, "  ", &names.join(&sep))
    });
    fold.into_iter()
        .chain(
            list.unfolded()
                .map(|check| check_item(check, list.points_at(check))),
        )
        .collect::<Vec<_>>()
        .join("\n")
}

/// One check as a list item: the pointer where it is `pointed` at, its mark,
/// its subject and what it found, with what it means, how to make it hold and
/// what says more under it.
fn check_item(check: &Check, pointed: bool) -> String {
    let subject = plain_text(&surco_core::text::one_line(&check.subject));
    let pointer = match pointed {
        true => format!("{} ", GLYPHS.pointer()),
        false => String::new(),
    };
    let head = format!(
        "- {pointer}{} **{subject}** ",
        GLYPHS.mark(check.found.mark())
    );
    let mut row = item(&head, "  ", &plain_text(&check.said));
    row.push_str(&hung(check.so.as_deref(), check.fix.as_ref()));
    for detail in check
        .details
        .iter()
        .flat_map(|detail| detail.split(['\n', '\r']))
    {
        if !detail.trim().is_empty() {
            row.push_str(&format!("\n  - {}", plain_text(detail)));
        }
    }
    row
}

fn next(next: &Next) -> String {
    if next.steps.is_empty() {
        return String::new();
    }
    format!("**{NEXT}**\n\n{}", steps(&next.steps))
}

/// Each command beside what it does, one to an item: the command on one line,
/// and each further line of what it does kept under the item's first.
fn steps(steps: &[(String, String)]) -> String {
    steps
        .iter()
        .map(|(command, gloss)| {
            let command = surco_core::text::one_line(command);
            item(
                &format!("- {}: ", code_span(&command)),
                "  ",
                &plain_text(gloss),
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A caution as a list item, with what it means and what fixes it under it.
fn concern(concern: &Concern) -> String {
    let fact = item(
        &format!("- {} ", GLYPHS.mark(Mark::Caution)),
        "  ",
        &plain_text(&concern.fact),
    );
    format!("{fact}{}", hung(Some(&concern.so), Some(&concern.fix)))
}

/// What a finding means and how to make it hold, as the items under its
/// own, each beside its label, the lines to paste fenced under the fix.
fn hung(so: Option<&str>, fix: Option<&surco_core::components::Fix>) -> String {
    let mut out = String::new();
    if let Some(so) = so {
        out.push('\n');
        out.push_str(&item(&format!("  - {SO}: "), "    ", &plain_text(so)));
    }
    if let Some(fix) = fix {
        out.push('\n');
        out.push_str(&item(
            &format!("  - {FIX}: "),
            "    ",
            &plain_text(&fix.said),
        ));
        if !fix.paste.is_empty() {
            let paste = normalize_newlines(&fix.paste.join("\n"));
            let fence = code::fence(&paste);
            let indented = item("    ", "    ", &paste);
            out.push_str(&format!("\n\n    {fence}\n{indented}\n    {fence}"));
        }
    }
    out
}

#[cfg(test)]
mod tests;
