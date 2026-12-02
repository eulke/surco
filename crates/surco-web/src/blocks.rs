//! Exhaustive HTML rendering for all 46 [`surco_core::Block`] variants and
//! sequential TOC anchor tracking.

use surco_core::components::{
    Fields, FindingList, FindingRow, Fold, Headline, Lead, Next, PathNote, Paths, Reads, Section,
    Title,
};
use surco_core::{Block, Glyphs, Line, Mark, Tone};

use super::text::{class_of, command, esc, line, mark, steps, title_words, words};
use super::{
    GLYPHS, NEXT, asked, card, code, decision, desk, diagram, element, markdown, notices, screen,
    tables,
};

const SECTION_LEVEL: usize = 2;
const DEEPEST_LEVEL: usize = 6;

pub(super) struct Entry {
    pub(super) depth: usize,
    pub(super) id: String,
    pub(super) title: String,
}

pub(super) struct Reader {
    pub(super) toc: Vec<Entry>,
    named: usize,
    headlined: bool,
}

impl Reader {
    pub(super) fn new() -> Self {
        Reader {
            toc: Vec::new(),
            named: 0,
            headlined: false,
        }
    }

    pub(super) fn headed() -> Self {
        Reader {
            headlined: true,
            ..Reader::new()
        }
    }

    pub(super) fn after(reader: &Reader) -> Self {
        Reader {
            toc: Vec::new(),
            named: reader.named,
            headlined: reader.headlined,
        }
    }

    fn place(&mut self, title: String, depth: usize) -> String {
        self.named += 1;
        let id = format!("s-{}", self.named);
        self.toc.push(Entry {
            depth,
            id: id.clone(),
            title,
        });
        id
    }

    fn withdraw(&mut self) {
        self.toc.pop();
        self.named = self.named.saturating_sub(1);
    }
}

/// Exhaustively renders every [`Block`] variant at `depth`.
pub(super) fn block(reader: &mut Reader, block: &Block, depth: usize) -> String {
    match block {
        Block::Headline(head) => headline(reader, head),
        Block::SegmentBar(bar) => screen::segment_bar(bar),
        Block::Gist(gist) => paragraph("gist", &gist.said),
        Block::Fields(rows) => fields(rows),
        Block::Labelled(labelled) => lines(&labelled.laid(usize::MAX, GLYPHS)),
        Block::Table(table) => tables::table(table),
        Block::Evidence(evidence) => tables::evidence(evidence),
        Block::Said(said) => said_lines(&said.0),
        Block::Paths(listed) => paths(listed),
        Block::Diffstat(stat) => tables::diffstat(stat),
        Block::Title(doc_title) => title(reader, doc_title, depth),
        Block::Heading(text) => heading(reader, text, depth),
        Block::Section(part) => section(reader, part, depth),
        Block::Fold(Fold(part)) => fold(reader, part, depth),
        Block::Prose(prose) => paragraph("prose", &prose.0),
        Block::Note(note) => paragraph("note", &note.0),
        Block::Markdown(text) => markdown::markdown(text),
        Block::Marked(marked) => notices::marked(marked),
        Block::Findings(list) => findings(list),
        Block::Problem(problem) => notices::problem(problem),
        Block::Refusal(refusal) => notices::refusal(refusal),
        Block::Concern(concern) => notices::concern(concern),
        Block::Checklist(list) => tables::checklist(list),
        Block::Lines(rows) | Block::Rows(rows) => lines(rows),
        Block::Decision(asked) => decision::decision(asked),
        Block::Card(asked) => card::card(reader, asked, depth),
        Block::Desk(read) => desk::desk(reader, read),
        Block::TypedAnswer(_) | Block::ChoiceList(_) | Block::Form(_) | Block::Survey(_) => {
            asked::asked(reader, block, depth)
        }
        Block::WordChoice(choice) => screen::word_choice(choice),
        Block::Attention(attention) => screen::attention(attention),
        Block::Noted(noted) => screen::noted(noted),
        Block::Next(next) => next_steps(next, depth),
        Block::SameAtAShell(same) => screen::same_at_a_shell(same),
        Block::Legend(legend) => screen::legend(legend),
        Block::KeyList(list) => screen::key_list(list),
        Block::Diagram(drawn) => diagram::diagram(drawn),
        Block::Code(shown) => code::code(shown),
        Block::Feed(feed) => screen::feed(feed),
        Block::Meter(meter) => screen::meter(meter),
        Block::Wordmark(wordmark) => screen::wordmark(wordmark),
        Block::Horizon(_) => String::new(),
        Block::Element(el) => element::render(el),
    }
}

fn headline(reader: &mut Reader, head: &Headline) -> String {
    let tag = if reader.headlined { "h2" } else { "h1" };
    reader.headlined = true;
    let pill_html = if head.said.trim().is_empty() {
        String::new()
    } else {
        format!(
            r#"<span class="{}">{}</span>"#,
            pill_class(head.mark.tone()),
            words(&head.said)
        )
    };
    let facts: String = head
        .facts
        .iter()
        .enumerate()
        .map(|(idx, fact)| {
            let tone = head.fact_tone(idx);
            match class_of(tone) {
                Some(class) if tone != Tone::Muted => {
                    format!(r#" <span class="fact {class}">{}</span>"#, words(fact))
                }
                _ if tone == Tone::Strong => {
                    format!(r#" <span class="fact strong">{}</span>"#, words(fact))
                }
                _ => format!(r#" <span class="fact">{}</span>"#, words(fact)),
            }
        })
        .collect();
    let edge = match head.edge.as_deref().filter(|e| !e.trim().is_empty()) {
        Some(edge) => format!(r#" <span class="id">{}</span>"#, esc(edge)),
        None => String::new(),
    };
    format!(
        r#"<header class="head">{}<{tag}>{}</{tag}>{pill_html}{facts}{edge}</header>"#,
        mark(head.mark),
        words(&head.subject),
    )
}

fn pill_class(tone: Tone) -> String {
    match class_of(tone) {
        Some(class) => format!("pill {class}"),
        None => "pill".to_string(),
    }
}

fn paragraph(class: &str, text: &str) -> String {
    match text.trim().is_empty() {
        true => String::new(),
        false => format!(r#"<p class="{class}">{}</p>"#, words(text)),
    }
}

fn said_lines(lines: &[String]) -> String {
    if lines.iter().all(|line| line.trim().is_empty()) {
        return String::new();
    }
    let said: Vec<String> = lines.iter().map(|line| words(line)).collect();
    format!(r#"<p class="said">{}</p>"#, said.join("<br>"))
}

fn fields(fields: &Fields) -> String {
    let mut above: Option<&str> = None;
    let mut rows = String::new();
    for field in fields.rows() {
        let goes_on = field.label.is_empty() || above == Some(field.label.as_str());
        above = Some(field.label.as_str());
        let label = match goes_on {
            true => String::new(),
            false => esc(&field.label),
        };
        let value = field_value(field.reads, field.mark, &field.value);
        rows.push_str(&format!("<dt>{label}</dt><dd>{value}</dd>"));
    }
    match rows.is_empty() {
        true => String::new(),
        false => format!(r#"<dl class="fields">{rows}</dl>"#),
    }
}

fn field_value(reads: Reads, sign: Option<Mark>, text: &str) -> String {
    let said = match reads {
        Reads::Words => words(text),
        Reads::Literal => format!("<code>{}</code>", esc(text)),
        Reads::Command => command(text),
    };
    match sign {
        Some(sign) => format!("{} {said}", mark(sign)),
        None => said,
    }
}

fn paths(listed: &Paths) -> String {
    let items: String = listed.paths.iter().map(path_item).collect();
    format!(
        r#"<section class="paths-of"><p class="said">{}</p><ul class="paths">{items}</ul></section>"#,
        words(&listed.heading)
    )
}

fn path_item(note: &PathNote) -> String {
    let path = format!("<code>{}</code>", esc(&note.path.display().to_string()));
    match &note.reason {
        Some(reason) => format!(
            "<li>{path} <span>({})</span></li>",
            words(&surco_core::text::one_line(reason))
        ),
        None => format!("<li>{path}</li>"),
    }
}

fn findings(list: &FindingList) -> String {
    let items: String = list
        .rows
        .iter()
        .enumerate()
        .map(|(at, row)| finding_item(row, list.pointed == Some(at)))
        .collect();
    let list_html = if items.is_empty() {
        String::new()
    } else {
        format!(r#"<ul class="checks">{items}</ul>"#)
    };
    let more_html = list
        .more
        .as_deref()
        .filter(|m| !m.trim().is_empty())
        .map(|m| {
            format!(
                r#"<p class="foot">{} {}</p>"#,
                esc(GLYPHS.ellipsis()),
                words(m)
            )
        })
        .unwrap_or_default();
    format!("{list_html}{more_html}")
}

fn finding_item(row: &FindingRow, pointed: bool) -> String {
    let (pointer, title) = match pointed {
        true => (
            format!("{} ", esc(&GLYPHS.pointer().to_string())),
            format!("<b>{}</b>", words(&row.title)),
        ),
        false => (String::new(), format!("<span>{}</span>", words(&row.title))),
    };
    let note = row
        .note
        .as_ref()
        .filter(|n| !n.text.trim().is_empty())
        .map(|n| {
            let lead = n.mark.map_or_else(String::new, |m| format!("{} ", mark(m)));
            format!(
                r#" <span class="finding-note muted">{lead}{}</span>"#,
                words(&surco_core::text::one_line(&n.text))
            )
        })
        .unwrap_or_default();
    let answer = row
        .answer
        .as_deref()
        .map(|answer| format!(r#"<ul class="details"><li>{}</li></ul>"#, words(answer)))
        .unwrap_or_default();
    format!(
        r#"<li>{pointer}{} <span class="muted">{}</span> {title}{note}{answer}</li>"#,
        mark(row.mark()),
        esc(&row.severity),
    )
}

fn next_steps(next: &Next, depth: usize) -> String {
    if next.steps.is_empty() {
        return String::new();
    }
    let level = level(depth);
    format!(
        r#"<section class="next"><h{level} class="sec">{}</h{level}>{}</section>"#,
        esc(NEXT),
        steps(&next.steps)
    )
}

fn title(reader: &mut Reader, doc_title: &Title, depth: usize) -> String {
    let facts: String = doc_title
        .facts
        .iter()
        .map(|fact| format!(r#" <span class="fact">{}</span>"#, words(fact)))
        .collect();
    let name = title_words(&doc_title.name);
    if name.trim().is_empty() && facts.is_empty() {
        return String::new();
    }
    if reader.headlined {
        let toc_title = doc_title.name.text();
        let toc_title = toc_title.trim();
        if toc_title.is_empty() || name.trim().is_empty() {
            return format!(r#"<h2 class="title">{name}{facts}</h2>"#);
        }
        let id = reader.place(words(toc_title), depth);
        return format!(r#"<h2 class="title" id="{id}">{name}{facts}</h2>"#);
    }
    reader.headlined = true;
    format!(r#"<h1 class="title">{name}{facts}</h1>"#)
}

fn heading(reader: &mut Reader, text: &str, depth: usize) -> String {
    let title = text.trim();
    if title.is_empty() {
        return String::new();
    }
    let id = reader.place(words(title), depth);
    let level = level(depth);
    format!(
        r#"<h{level} class="sec" id="{id}">{}</h{level}>"#,
        words(title)
    )
}

fn level(depth: usize) -> usize {
    SECTION_LEVEL.saturating_add(depth).min(DEEPEST_LEVEL)
}

fn lead_text(lead: Option<Lead>) -> String {
    match lead {
        Some(Lead::Mark(sign)) => format!("{} ", mark(sign)),
        Some(Lead::Ordinal(at)) => format!("{at}  "),
        Some(Lead::Pointer { on: true }) => {
            format!("{} ", esc(&Glyphs::Unicode.pointer().to_string()))
        }
        Some(Lead::Pointer { on: false }) | None => String::new(),
    }
}

fn heading_line(section: &Section) -> String {
    format!(
        "{}{}",
        lead_text(section.lead),
        title_words(&section.title).trim()
    )
}

fn section(reader: &mut Reader, part: &Section, depth: usize) -> String {
    let title = part.title.text();
    if title.trim().is_empty() {
        let inner = draw_all(reader, &part.blocks, depth);
        return match inner.is_empty() {
            true => String::new(),
            false => format!("<section>{inner}</section>"),
        };
    }
    let id = reader.place(words(title.trim()), depth);
    let level = level(depth);
    let inner = draw_all(reader, &part.blocks, depth.saturating_add(1));
    format!(
        r#"<section id="{id}"><h{level} class="sec">{}</h{level}>{inner}</section>"#,
        heading_line(part)
    )
}

fn fold(reader: &mut Reader, part: &Section, depth: usize) -> String {
    if part.title.text().trim().is_empty() {
        return section(reader, part, depth);
    }
    let id = reader.place(words(part.title.text().trim()), depth);
    let inner = draw_all(reader, &part.blocks, depth.saturating_add(1));
    let summary = heading_line(part);
    if inner.is_empty() {
        reader.withdraw();
        return format!(r#"<p class="said">{summary}</p>"#);
    }
    format!(r#"<details id="{id}"><summary>{summary}</summary>{inner}</details>"#)
}

pub(super) fn lines(rows: &[Line]) -> String {
    if rows.iter().all(|row| row.text().trim().is_empty()) {
        return String::new();
    }
    let drawn: Vec<String> = rows.iter().map(line).collect();
    format!(r#"<pre class="lines">{}</pre>"#, drawn.join("\n"))
}

pub(super) fn draw_all(reader: &mut Reader, blocks: &[Block], depth: usize) -> String {
    blocks
        .iter()
        .map(|inner| block(reader, inner, depth))
        .filter(|drawn| !drawn.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
